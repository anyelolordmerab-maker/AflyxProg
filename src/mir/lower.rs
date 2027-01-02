//! HIR-to-MIR lowering. Produces explicit CFG and block-parameter SSA.
use std::collections::HashMap;

use super::{
    BlockId, MirBlock, MirContract, MirContractExpr, MirContractExprKind, MirContractKind,
    MirFunction, MirInstruction, MirOperation, MirProgram, MirSignature, MirTerminator, MirType,
    ValueId,
};
use crate::Span;
use crate::hir::{HirBlock, HirExpr, HirExprKind, HirFunction, HirProgram, HirStatement, HirType};
use crate::semantic::SemanticModel;
use crate::symbols::SymbolId;
use crate::typeck::{Adjustment, ExpressionResolution, OperatorResolution, TypeckResults};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirLoweringError {
    pub function: String,
    pub span: Span,
    pub message: String,
}

fn lower_type(ty: HirType) -> Option<MirType> {
    Some(match ty {
        HirType::Unit => MirType::Unit,
        HirType::Bool => MirType::Bool,
        HirType::Integer { bits, signed } => MirType::Integer { bits, signed },
        HirType::Numeric(ty) => MirType::Numeric(ty),
        HirType::Text => MirType::Text,
        HirType::Unknown => return None,
    })
}

fn lower_semantic_type(ty: crate::types::Type) -> Option<MirType> {
    Some(match ty {
        crate::types::Type::Unit => MirType::Unit,
        crate::types::Type::Bool => MirType::Bool,
        crate::types::Type::Integer { bits, signed } => MirType::Integer { bits, signed },
        crate::types::Type::Numeric(ty) => MirType::from_numeric_type(ty),
        crate::types::Type::Text => MirType::Text,
        crate::types::Type::Unknown => return None,
    })
}

fn signed_minimum_literal(ty: MirType, operand: &HirExpr) -> Option<i128> {
    let numeric = ty.numeric_type()?;
    if !numeric.is_signed_integer() {
        return None;
    }
    let bits = numeric.integer_bits()?;
    let HirExprKind::Integer(magnitude) = &operand.kind else {
        return None;
    };
    if crate::numeric::parse_integer_literal(magnitude) != Some(1_u128 << (bits - 1)) {
        return None;
    }
    if bits == 128 {
        Some(i128::MIN)
    } else {
        Some(-((1_i128) << (bits - 1)))
    }
}

fn lower_contract_expression(
    expression: &HirExpr,
    function_name: &str,
    parameters: &HashMap<SymbolId, usize>,
    functions: &HashMap<SymbolId, String>,
) -> Result<MirContractExpr, MirLoweringError> {
    let fail = |message: String| MirLoweringError {
        function: function_name.to_owned(),
        span: expression.span,
        message,
    };
    let ty = lower_type(expression.ty)
        .ok_or_else(|| fail("tipo de contrato no soportado por MIR".into()))?;
    let kind = match &expression.kind {
        HirExprKind::Integer(value) => {
            let magnitude = crate::numeric::parse_integer_literal(value)
                .ok_or_else(|| fail("literal entero de contrato fuera de rango MIR".into()))?;
            match ty.numeric_type() {
                Some(numeric) if numeric.is_signed_integer() => {
                    MirContractExprKind::Integer(i128::try_from(magnitude).map_err(|_| {
                        fail("literal entero de contrato fuera de rango MIR".into())
                    })?)
                }
                Some(numeric)
                    if numeric.integer_bits().is_some() && !numeric.is_signed_integer() =>
                {
                    MirContractExprKind::Natural(magnitude)
                }
                _ => return Err(fail("literal entero de contrato con tipo no entero".into())),
            }
        }
        HirExprKind::Quantized { .. } => {
            return Err(fail(
                "constructores cuantizados aún no se admiten en contratos MIR".into(),
            ));
        }
        HirExprKind::Decimal { ty, value } => MirContractExprKind::Decimal {
            ty: *ty,
            value: value.clone(),
        },
        HirExprKind::BigInteger(value) => MirContractExprKind::BigInteger(value.clone()),
        HirExprKind::Float32(bits) => MirContractExprKind::Float32(*bits),
        HirExprKind::Float64(bits) => MirContractExprKind::Float64(*bits),
        HirExprKind::Text(value) => MirContractExprKind::Text(value.clone()),
        HirExprKind::Bool(value) => MirContractExprKind::Boolean(*value),
        HirExprKind::Local(symbol) => {
            MirContractExprKind::Parameter(*parameters.get(symbol).ok_or_else(|| {
                fail("el contrato referencia un símbolo que no es parámetro".into())
            })?)
        }
        HirExprKind::Result => MirContractExprKind::Result,
        HirExprKind::Unary { operator, operand }
            if operator == "-"
                && let Some(value) = signed_minimum_literal(ty, operand) =>
        {
            MirContractExprKind::Integer(value)
        }
        HirExprKind::Unary { operator, operand } => MirContractExprKind::Unary {
            operator: operator.clone(),
            operand: Box::new(lower_contract_expression(
                operand,
                function_name,
                parameters,
                functions,
            )?),
        },
        HirExprKind::Binary {
            left,
            operator,
            right,
        } => MirContractExprKind::Binary {
            left: Box::new(lower_contract_expression(
                left,
                function_name,
                parameters,
                functions,
            )?),
            operator: operator.clone(),
            right: Box::new(lower_contract_expression(
                right,
                function_name,
                parameters,
                functions,
            )?),
        },
        HirExprKind::Call {
            function,
            arguments,
        } => {
            let name = functions
                .get(function)
                .cloned()
                .ok_or_else(|| fail("llamada de contrato a SymbolId no resuelto".into()))?;
            let arguments = arguments
                .iter()
                .map(|argument| {
                    lower_contract_expression(argument, function_name, parameters, functions)
                })
                .collect::<Result<Vec<_>, _>>()?;
            MirContractExprKind::Call {
                function: name,
                arguments,
            }
        }
        HirExprKind::Error => return Err(fail("la HIR contiene un error en contrato".into())),
    };
    Ok(MirContractExpr {
        ty,
        kind,
        span: expression.span,
    })
}

#[derive(Clone)]
struct LoopTargets {
    header: BlockId,
    exit: BlockId,
    variables: Vec<(SymbolId, MirType)>,
}

struct IfBranches<'a> {
    condition: &'a HirExpr,
    then_branch: &'a HirBlock,
    else_if: &'a [(HirExpr, HirBlock)],
    else_branch: Option<&'a HirBlock>,
}

struct Builder<'a> {
    name: String,
    result: MirType,
    blocks: Vec<MirBlock>,
    current: Option<BlockId>,
    next_value: u32,
    functions: &'a HashMap<SymbolId, String>,
    errors: Vec<MirLoweringError>,
    numeric_policy: crate::numeric::NumericPolicy,
    typeck: Option<&'a TypeckResults>,
}

impl Builder<'_> {
    fn error(&mut self, span: Span, message: impl Into<String>) {
        self.errors.push(MirLoweringError {
            function: self.name.clone(),
            span,
            message: message.into(),
        });
    }

    fn value(&mut self) -> ValueId {
        let id = ValueId(self.next_value);
        self.next_value = self
            .next_value
            .checked_add(1)
            .expect("MIR value id overflow");
        id
    }

    fn block(&mut self, parameter_types: &[MirType]) -> (BlockId, Vec<ValueId>) {
        let id = BlockId(self.blocks.len() as u32);
        let parameters = parameter_types
            .iter()
            .map(|ty| (self.value(), *ty))
            .collect::<Vec<_>>();
        let values = parameters.iter().map(|(id, _)| *id).collect();
        self.blocks.push(MirBlock {
            id,
            parameters,
            instructions: Vec::new(),
            terminator: MirTerminator::Unreachable,
        });
        (id, values)
    }

    fn emit(&mut self, ty: MirType, operation: MirOperation, span: Span) -> ValueId {
        let result = self.value();
        if let Some(block) = self
            .current
            .and_then(|id| self.blocks.get_mut(id.0 as usize))
        {
            block.instructions.push(MirInstruction {
                result,
                ty,
                operation,
                span,
            });
        } else {
            self.error(
                Span::new(0, 0),
                "instrucción generada fuera de un bloque activo",
            );
        }
        result
    }

    fn apply_adjustment(
        &mut self,
        value: ValueId,
        adjustment: &Adjustment,
        resolution: Option<OperatorResolution>,
    ) -> Option<ValueId> {
        let (source, target, kind, span) = match adjustment {
            Adjustment::NumericPromotion { from, to, span, .. } => {
                (*from, *to, crate::numeric::ConversionKind::Exact, *span)
            }
            Adjustment::ExplicitNumericCast {
                from,
                to,
                kind,
                span,
            } => (*from, *to, *kind, *span),
        };
        let (Some(from), Some(to)) = (lower_semantic_type(source), lower_semantic_type(target))
        else {
            self.error(span, "ajuste Typeck con tipo no representable en MIR");
            return None;
        };
        let (Some(source_numeric), Some(target_numeric)) = (from.numeric_type(), to.numeric_type())
        else {
            self.error(span, "ajuste Typeck no numérico en conversión MIR");
            return None;
        };
        let actual_kind = source_numeric.conversion_to(target_numeric);
        if actual_kind != kind || kind == crate::numeric::ConversionKind::Unsupported {
            self.error(
                span,
                format!(
                    "conversión Typeck inconsistente: {:?} -> {:?} ({:?})",
                    source_numeric, target_numeric, kind
                ),
            );
            return None;
        }
        if from == to {
            return Some(value);
        }
        let contract = match self.numeric_policy.apply_conversion(target_numeric) {
            Ok(contract) => contract,
            Err(error) => {
                self.error(
                    span,
                    format!(
                        "política numérica incompatible con cast a {target_numeric:?}: {error:?}"
                    ),
                );
                return None;
            }
        };
        Some(self.emit(
            to,
            MirOperation::NumericCast {
                operand: value,
                from,
                to,
                kind,
                contract,
                resolution,
            },
            span,
        ))
    }

    fn terminate(&mut self, terminator: MirTerminator) {
        if let Some(block) = self
            .current
            .and_then(|id| self.blocks.get_mut(id.0 as usize))
        {
            block.terminator = terminator;
            self.current = None;
        }
    }

    fn jump(&mut self, target: BlockId, arguments: Vec<ValueId>) {
        self.terminate(MirTerminator::Jump { target, arguments });
    }

    fn variable_layout(
        &mut self,
        env: &HashMap<SymbolId, ValueId>,
        types: &HashMap<SymbolId, MirType>,
        span: Span,
    ) -> Vec<(SymbolId, MirType, ValueId)> {
        let mut values = env
            .iter()
            .filter_map(|(symbol, value)| {
                types.get(symbol).copied().map(|ty| (*symbol, ty, *value))
            })
            .collect::<Vec<_>>();
        values.sort_by_key(|(symbol, _, _)| symbol.0);
        if values.len() != env.len() {
            self.error(span, "estado SSA local sin tipo asociado");
        }
        values
    }

    fn expression(
        &mut self,
        expression: &HirExpr,
        env: &HashMap<SymbolId, ValueId>,
        local_types: &HashMap<SymbolId, MirType>,
    ) -> Option<ValueId> {
        let (typed_resolution, typed_adjustments) = if let Some(typeck) = self.typeck {
            let Some(typed) = typeck.expression_for_hir(expression.id) else {
                self.error(
                    expression.span,
                    "TypeckResults no contiene la expresión HIR que MIR intenta bajar",
                );
                return None;
            };
            (typed.resolution.clone(), typed.adjustments.clone())
        } else {
            (None, Vec::new())
        };
        let result_type = match lower_type(expression.ty) {
            Some(ty) => ty,
            None => {
                self.error(
                    expression.span,
                    "tipo HIR desconocido; no se puede generar MIR",
                );
                return None;
            }
        };
        let operation = match &expression.kind {
            HirExprKind::Integer(value) => {
                let Some(magnitude) = crate::numeric::parse_integer_literal(value) else {
                    self.error(expression.span, "literal entero fuera del rango MIR");
                    return None;
                };
                match result_type.numeric_type() {
                    Some(ty) if ty.is_signed_integer() => {
                        let Ok(value) = i128::try_from(magnitude) else {
                            self.error(
                                expression.span,
                                "literal entero con signo fuera del rango MIR",
                            );
                            return None;
                        };
                        MirOperation::Integer(value)
                    }
                    Some(ty) if ty.integer_bits().is_some() && !ty.is_signed_integer() => {
                        MirOperation::Natural(magnitude)
                    }
                    _ => {
                        self.error(expression.span, "literal entero con tipo no entero");
                        return None;
                    }
                }
            }
            HirExprKind::BigInteger(value) => MirOperation::BigInteger(value.clone()),
            HirExprKind::Decimal { ty, value } => MirOperation::Decimal {
                ty: *ty,
                value: value.clone(),
            },
            HirExprKind::Quantized {
                ty,
                raw,
                scale,
                zero_point,
            } => MirOperation::Quantized {
                ty: *ty,
                raw: self.expression(raw, env, local_types)?,
                scale: self.expression(scale, env, local_types)?,
                zero_point: self.expression(zero_point, env, local_types)?,
            },
            HirExprKind::Float32(bits) => MirOperation::Float32(*bits),
            HirExprKind::Float64(bits) => MirOperation::Float64(*bits),
            HirExprKind::Text(value) => MirOperation::Text(value.clone()),
            HirExprKind::Bool(value) => MirOperation::Boolean(*value),
            HirExprKind::Local(symbol) => {
                let Some(value) = env.get(symbol).copied() else {
                    self.error(
                        expression.span,
                        "lectura local sin definición SSA (posible variable no inicializada)",
                    );
                    return None;
                };
                if local_types.get(symbol).copied() != Some(result_type) {
                    self.error(
                        expression.span,
                        "tipo de local inconsistente durante lowering MIR",
                    );
                    return None;
                }
                MirOperation::Copy(value)
            }
            HirExprKind::Call {
                function,
                arguments,
            } => {
                let Some(name) = self.functions.get(function).cloned() else {
                    self.error(
                        expression.span,
                        "llamada a SymbolId de función no representado en MIR",
                    );
                    return None;
                };
                let mut lowered = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    let value = self.expression(argument, env, local_types)?;
                    lowered.push(value);
                }
                let resolution = match typed_resolution.as_ref() {
                    Some(ExpressionResolution::Call(resolution)) => Some(resolution.clone()),
                    _ => None,
                };
                if self.typeck.is_some() && resolution.is_none() {
                    self.error(
                        expression.span,
                        "TypeckResults no contiene CallResolution para la llamada",
                    );
                    return None;
                }
                if !typed_adjustments.is_empty() {
                    self.error(
                        expression.span,
                        "ajustes de argumentos de llamada aún no materializados en MIR",
                    );
                    return None;
                }
                MirOperation::Call {
                    function: name,
                    arguments: lowered,
                    resolution,
                    adjustments: Vec::new(),
                }
            }
            HirExprKind::Unary { operator, operand } => {
                if operator == "cast" && self.typeck.is_some() {
                    let [adjustment @ Adjustment::ExplicitNumericCast { .. }] =
                        typed_adjustments.as_slice()
                    else {
                        self.error(
                            expression.span,
                            "cast Typeck sin un único ExplicitNumericCast válido",
                        );
                        return None;
                    };
                    let Some(ExpressionResolution::Operator(
                        resolution @ OperatorResolution::Unary {
                            operator: crate::typeck::UnaryOperator::NumericCast,
                            ..
                        },
                    )) = typed_resolution
                    else {
                        self.error(
                            expression.span,
                            "cast Typeck sin OperatorResolution::NumericCast",
                        );
                        return None;
                    };
                    let operand = self.expression(operand, env, local_types)?;
                    return self.apply_adjustment(operand, adjustment, Some(resolution));
                }
                if operator == "-"
                    && let Some(value) = signed_minimum_literal(result_type, operand)
                {
                    MirOperation::Integer(value)
                } else {
                    if !typed_adjustments.is_empty() {
                        self.error(
                            expression.span,
                            "ajuste unario inesperado sin operación de conversión",
                        );
                        return None;
                    }
                    let operand = self.expression(operand, env, local_types)?;
                    let contract = if let Some(target) = result_type.numeric_type() {
                        let policy = if operator == "cast" {
                            self.numeric_policy.apply_conversion(target)
                        } else {
                            self.numeric_policy.apply(target)
                        };
                        match policy {
                            Ok(contract) => Some(contract),
                            Err(error) => {
                                self.error(
                                    expression.span,
                                    format!(
                                        "política numérica incompatible con {target:?}: {error:?}"
                                    ),
                                );
                                return None;
                            }
                        }
                    } else {
                        None
                    };
                    let resolution = match typed_resolution.as_ref() {
                        Some(ExpressionResolution::Operator(
                            resolution @ OperatorResolution::Unary { .. },
                        )) => Some(*resolution),
                        _ => None,
                    };
                    if self.typeck.is_some() && resolution.is_none() {
                        self.error(
                            expression.span,
                            "TypeckResults no contiene OperatorResolution unaria",
                        );
                        return None;
                    }
                    MirOperation::Unary {
                        operator: operator.clone(),
                        operand,
                        contract,
                        resolution,
                        adjustments: Vec::new(),
                    }
                }
            }
            HirExprKind::Binary {
                left,
                operator,
                right,
            } => {
                let mut left_value = self.expression(left, env, local_types)?;
                let mut right_value = self.expression(right, env, local_types)?;
                for adjustment in &typed_adjustments {
                    match adjustment {
                        Adjustment::NumericPromotion { operand, .. } => match operand {
                            crate::typeck::OperandSide::Left => {
                                left_value = self.apply_adjustment(left_value, adjustment, None)?;
                            }
                            crate::typeck::OperandSide::Right => {
                                right_value =
                                    self.apply_adjustment(right_value, adjustment, None)?;
                            }
                        },
                        Adjustment::ExplicitNumericCast { .. } => {
                            self.error(
                                expression.span,
                                "ExplicitNumericCast no es válido como ajuste de operador binario",
                            );
                            return None;
                        }
                    }
                }
                let contract = if let Some(target) = result_type.numeric_type() {
                    match self.numeric_policy.apply(target) {
                        Ok(contract) => Some(contract),
                        Err(error) => {
                            self.error(
                                expression.span,
                                format!("política numérica incompatible con {target:?}: {error:?}"),
                            );
                            return None;
                        }
                    }
                } else {
                    None
                };
                let resolution = match typed_resolution.as_ref() {
                    Some(ExpressionResolution::Operator(
                        resolution @ OperatorResolution::Binary { .. },
                    )) => Some(*resolution),
                    _ => None,
                };
                if self.typeck.is_some() && resolution.is_none() {
                    self.error(
                        expression.span,
                        "TypeckResults no contiene OperatorResolution binaria",
                    );
                    return None;
                }
                MirOperation::Binary {
                    operator: operator.clone(),
                    left: left_value,
                    right: right_value,
                    contract,
                    resolution,
                    adjustments: Vec::new(),
                }
            }
            HirExprKind::Result => {
                self.error(
                    expression.span,
                    "resultado de contrato no es una expresión ejecutable MIR",
                );
                return None;
            }
            HirExprKind::Error => {
                self.error(expression.span, "la HIR contiene una expresión errónea");
                return None;
            }
        };
        Some(self.emit(result_type, operation, expression.span))
    }

    fn compile_block(
        &mut self,
        block: &HirBlock,
        env: &mut HashMap<SymbolId, ValueId>,
        local_types: &mut HashMap<SymbolId, MirType>,
        loops: &mut Vec<LoopTargets>,
    ) {
        for statement in &block.statements {
            if self.current.is_none() {
                break;
            }
            match statement {
                HirStatement::Let {
                    symbol,
                    ty: hir_ty,
                    value,
                    span,
                    ..
                } => {
                    let Some(value) = self.expression(value, env, local_types) else {
                        self.current = None;
                        continue;
                    };
                    let Some(value_ty) = lower_type(*hir_ty) else {
                        self.error(*span, "tipo local desconocido durante lowering MIR");
                        self.current = None;
                        continue;
                    };
                    env.insert(*symbol, value);
                    local_types.insert(*symbol, value_ty);
                }
                HirStatement::Declare {
                    symbol,
                    ty: hir_ty,
                    span,
                } => {
                    let Some(value_ty) = lower_type(*hir_ty) else {
                        self.error(
                            *span,
                            "tipo de declaración desconocido durante lowering MIR",
                        );
                        self.current = None;
                        continue;
                    };
                    local_types.insert(*symbol, value_ty);
                }
                HirStatement::Assign {
                    target,
                    value,
                    span,
                } => {
                    let Some(value) = self.expression(value, env, local_types) else {
                        self.current = None;
                        continue;
                    };
                    let Some(value_ty) = self.find_value_type(value) else {
                        self.error(*span, "asignación con tipo SSA desconocido");
                        self.current = None;
                        continue;
                    };
                    if let Some(expected) = local_types.get(target) {
                        if *expected != value_ty {
                            self.error(*span, "asignación cambia el tipo MIR de una variable");
                            self.current = None;
                            continue;
                        }
                    } else {
                        local_types.insert(*target, value_ty);
                    }
                    env.insert(*target, value);
                }
                HirStatement::Return { value, span } => {
                    let value = match value {
                        Some(expression) => match self.expression(expression, env, local_types) {
                            Some(value) => Some(value),
                            None => {
                                self.current = None;
                                continue;
                            }
                        },
                        None => None,
                    };
                    if value.is_none() && self.result != MirType::Unit {
                        self.error(*span, "retorno sin valor en función no-Unidad");
                        self.current = None;
                        continue;
                    }
                    self.terminate(MirTerminator::Return(value));
                }
                HirStatement::If {
                    condition,
                    then_branch,
                    else_if_branches,
                    else_branch,
                    span,
                } => {
                    self.compile_if(
                        IfBranches {
                            condition,
                            then_branch,
                            else_if: else_if_branches,
                            else_branch: else_branch.as_ref(),
                        },
                        *span,
                        env,
                        local_types,
                        loops,
                    );
                }
                HirStatement::While {
                    condition,
                    body,
                    span,
                } => {
                    self.compile_while(condition, body, *span, env, local_types, loops);
                }
                HirStatement::Break { span } => {
                    let Some(targets) = loops.last().cloned() else {
                        self.error(*span, "romper fuera de un bucle");
                        continue;
                    };
                    let args = targets
                        .variables
                        .iter()
                        .map(|(symbol, _)| env.get(symbol).copied())
                        .collect::<Option<Vec<_>>>();
                    if let Some(args) = args {
                        self.jump(targets.exit, args);
                    } else {
                        self.error(*span, "variable del bucle sin valor SSA al ejecutar romper");
                        self.current = None;
                    }
                }
                HirStatement::Continue { span } => {
                    let Some(targets) = loops.last().cloned() else {
                        self.error(*span, "continuar fuera de un bucle");
                        continue;
                    };
                    let args = targets
                        .variables
                        .iter()
                        .map(|(symbol, _)| env.get(symbol).copied())
                        .collect::<Option<Vec<_>>>();
                    if let Some(args) = args {
                        self.jump(targets.header, args);
                    } else {
                        self.error(
                            *span,
                            "variable del bucle sin valor SSA al ejecutar continuar",
                        );
                        self.current = None;
                    }
                }
            }
        }
    }

    fn find_value_type(&self, value: ValueId) -> Option<MirType> {
        for block in &self.blocks {
            if let Some((_, ty)) = block.parameters.iter().find(|(id, _)| *id == value) {
                return Some(*ty);
            }
            if let Some(instruction) = block
                .instructions
                .iter()
                .find(|instruction| instruction.result == value)
            {
                return Some(instruction.ty);
            }
        }
        None
    }

    fn compile_if(
        &mut self,
        branches: IfBranches<'_>,
        span: Span,
        env: &mut HashMap<SymbolId, ValueId>,
        local_types: &mut HashMap<SymbolId, MirType>,
        loops: &mut Vec<LoopTargets>,
    ) {
        let base_env = env.clone();
        let base_types = local_types.clone();
        let mut tests = Vec::with_capacity(branches.else_if.len() + 1);
        tests.push((branches.condition, branches.then_branch));
        tests.extend(branches.else_if.iter().map(|(c, b)| (c, b)));
        let mut incoming = Vec::<(BlockId, HashMap<SymbolId, ValueId>)>::new();

        for (test, branch) in tests {
            let Some(test_value) = self.expression(test, &base_env, &base_types) else {
                self.current = None;
                return;
            };
            let (then_id, _) = self.block(&[]);
            let (next_test, _) = self.block(&[]);
            self.terminate(MirTerminator::Branch {
                condition: test_value,
                then_target: then_id,
                then_arguments: Vec::new(),
                else_target: next_test,
                else_arguments: Vec::new(),
            });
            self.current = Some(then_id);
            let mut branch_env = base_env.clone();
            let mut branch_types = base_types.clone();
            self.compile_block(branch, &mut branch_env, &mut branch_types, loops);
            if let Some(from) = self.current.take() {
                incoming.push((from, branch_env));
            }
            self.current = Some(next_test);
        }

        if let Some(branch) = branches.else_branch {
            let mut branch_env = base_env.clone();
            let mut branch_types = base_types.clone();
            self.compile_block(branch, &mut branch_env, &mut branch_types, loops);
            if let Some(from) = self.current.take() {
                incoming.push((from, branch_env));
            }
        } else if let Some(from) = self.current.take() {
            incoming.push((from, base_env.clone()));
        }

        if incoming.is_empty() {
            self.current = None;
            return;
        }

        // Only symbols declared in the enclosing scope may cross this merge.
        // Keep a value only when every surviving predecessor defines it.
        let mut merge = base_types
            .keys()
            .copied()
            .filter_map(|symbol| {
                let value = incoming.first()?.1.get(&symbol).copied()?;
                incoming
                    .iter()
                    .all(|(_, state)| state.contains_key(&symbol))
                    .then_some((symbol, base_types[&symbol], value))
            })
            .collect::<Vec<_>>();
        merge.sort_by_key(|(symbol, _, _)| symbol.0);
        let parameter_types = merge.iter().map(|(_, ty, _)| *ty).collect::<Vec<_>>();
        let (join, join_values) = self.block(&parameter_types);
        for (from, state) in incoming {
            let arguments = merge.iter().map(|(symbol, _, _)| state[symbol]).collect();
            self.blocks[from.0 as usize].terminator = MirTerminator::Jump {
                target: join,
                arguments,
            };
        }
        *env = merge
            .iter()
            .zip(&join_values)
            .map(|((symbol, _, _), value)| (*symbol, *value))
            .collect();
        *local_types = base_types;
        self.current = Some(join);
        let _ = span;
    }

    fn compile_while(
        &mut self,
        condition: &HirExpr,
        body: &HirBlock,
        span: Span,
        env: &mut HashMap<SymbolId, ValueId>,
        local_types: &mut HashMap<SymbolId, MirType>,
        loops: &mut Vec<LoopTargets>,
    ) {
        let layout = self.variable_layout(env, local_types, span);
        let types = layout.iter().map(|(_, ty, _)| *ty).collect::<Vec<_>>();
        let initial = layout
            .iter()
            .map(|(_, _, value)| *value)
            .collect::<Vec<_>>();
        let (header, header_values) = self.block(&types);
        let (body_id, _) = self.block(&[]);
        let (exit, exit_values) = self.block(&types);
        self.jump(header, initial);

        self.current = Some(header);
        let header_env = layout
            .iter()
            .zip(&header_values)
            .map(|((symbol, _, _), value)| (*symbol, *value))
            .collect::<HashMap<_, _>>();
        let header_types = local_types.clone();
        let Some(test) = self.expression(condition, &header_env, &header_types) else {
            self.current = None;
            return;
        };
        self.terminate(MirTerminator::Branch {
            condition: test,
            then_target: body_id,
            then_arguments: Vec::new(),
            else_target: exit,
            else_arguments: header_values.clone(),
        });

        let variables = layout
            .iter()
            .map(|(symbol, ty, _)| (*symbol, *ty))
            .collect();
        loops.push(LoopTargets {
            header,
            exit,
            variables,
        });
        self.current = Some(body_id);
        let mut body_env = header_env;
        let mut body_types = header_types.clone();
        self.compile_block(body, &mut body_env, &mut body_types, loops);
        if self.current.is_some() {
            let args = layout
                .iter()
                .map(|(symbol, _, _)| body_env.get(symbol).copied())
                .collect::<Option<Vec<_>>>();
            if let Some(args) = args {
                self.jump(header, args);
            } else {
                self.error(
                    span,
                    "el cuerpo no proporciona todos los valores SSA del backedge",
                );
                self.current = None;
            }
        }
        loops.pop();

        *env = layout
            .iter()
            .zip(&exit_values)
            .map(|((symbol, _, _), value)| (*symbol, *value))
            .collect();
        *local_types = header_types;
        self.current = Some(exit);
    }
}

fn lower_function(
    function: &HirFunction,
    functions: &HashMap<SymbolId, String>,
    typeck: Option<&TypeckResults>,
) -> Result<MirFunction, Vec<MirLoweringError>> {
    let Some(result) = function.return_type.and_then(lower_type) else {
        return Err(vec![MirLoweringError {
            function: function.name.clone(),
            span: function.span,
            message: "tipo de retorno HIR no soportado por MIR".into(),
        }]);
    };
    let Some(parameters) = function
        .parameters
        .iter()
        .map(|p| lower_type(p.ty))
        .collect::<Option<Vec<_>>>()
    else {
        return Err(vec![MirLoweringError {
            function: function.name.clone(),
            span: function.span,
            message: "tipo de parámetro HIR no soportado por MIR".into(),
        }]);
    };
    let mut builder = Builder {
        name: function.name.clone(),
        result,
        blocks: Vec::new(),
        current: None,
        next_value: 0,
        functions,
        errors: Vec::new(),
        numeric_policy: function.numeric_policy,
        typeck,
    };
    let (entry, parameter_values) = builder.block(&parameters);
    builder.current = Some(entry);
    let mut env = HashMap::new();
    let mut local_types = HashMap::new();
    for (parameter, value) in function.parameters.iter().zip(parameter_values) {
        env.insert(parameter.symbol, value);
        local_types.insert(
            parameter.symbol,
            lower_type(parameter.ty).expect("checked parameter type"),
        );
    }
    builder.compile_block(&function.body, &mut env, &mut local_types, &mut Vec::new());
    if builder.current.is_some() {
        if result == MirType::Unit {
            builder.terminate(MirTerminator::Return(None));
        } else {
            builder.error(function.span, "la función no termina en retorno MIR");
        }
    }
    let parameter_indices = function
        .parameters
        .iter()
        .enumerate()
        .map(|(index, parameter)| (parameter.symbol, index))
        .collect::<HashMap<_, _>>();
    let mut contracts = Vec::new();
    for (kind, clauses) in [
        (
            MirContractKind::Precondition,
            function.preconditions.as_slice(),
        ),
        (
            MirContractKind::Postcondition,
            function.postconditions.as_slice(),
        ),
    ] {
        for (clause_index, clause) in clauses.iter().enumerate() {
            match lower_contract_expression(clause, &function.name, &parameter_indices, functions) {
                Ok(expression) => contracts.push(MirContract {
                    kind,
                    clause_index,
                    expression,
                }),
                Err(error) => builder.errors.push(error),
            }
        }
    }

    let lowered = MirFunction {
        name: function.name.clone(),
        signature: MirSignature { parameters, result },
        entry,
        blocks: builder.blocks,
        contracts,
    };
    if builder.errors.is_empty() {
        Ok(lowered)
    } else {
        Err(builder.errors)
    }
}

/// Lowers validated HIR into typed MIR with explicit CFG and SSA block parameters.
/// The principal block, when present, becomes a synthetic zero-argument Unit function.
pub fn lower(program: &HirProgram) -> Result<MirProgram, Vec<MirLoweringError>> {
    lower_internal(program, None)
}

/// Lower HIR using the verified TypeckResults as the source of call/operator resolution.
pub fn lower_with_typeck(
    program: &HirProgram,
    typeck: &TypeckResults,
    semantic: &SemanticModel,
) -> Result<MirProgram, Vec<crate::Diagnostic>> {
    typeck.verify_hir(program, semantic)?;
    lower_internal(program, Some(typeck)).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| crate::Diagnostic {
               code: None,

                code: None,
                message: format!("MIR inválida en '{}': {}", error.function, error.message),
                span: error.span,
            })
            .collect()
    })
}

fn lower_internal(
    program: &HirProgram,
    typeck: Option<&TypeckResults>,
) -> Result<MirProgram, Vec<MirLoweringError>> {
    if let Err(errors) = program.validate() {
        return Err(errors
            .into_iter()
            .map(|error| MirLoweringError {
                function: "<HIR>".into(),
                span: error.span,
                message: error.message,
            })
            .collect());
    }
    let names = program
        .functions
        .iter()
        .map(|function| (function.symbol, function.name.clone()))
        .collect::<HashMap<_, _>>();
    let mut lowered = Vec::new();
    let mut errors = Vec::new();
    for function in &program.functions {
        match lower_function(function, &names, typeck) {
            Ok(function) => lowered.push(function),
            Err(mut found) => errors.append(&mut found),
        }
    }
    if let Some(principal) = &program.principal {
        let synthetic = HirFunction {
            symbol: SymbolId(usize::MAX),
            name: "__aflyx_principal".into(),
            parameters: Vec::new(),
            return_type: Some(HirType::Unit),
            required_capabilities: Vec::new(),
            possible_failures: Vec::new(),
            numeric_policy: Default::default(),
            preconditions: Vec::new(),
            postconditions: Vec::new(),
            body: principal.clone(),
            span: principal.span,
        };
        match lower_function(&synthetic, &names, typeck) {
            Ok(function) => lowered.push(function),
            Err(mut found) => errors.append(&mut found),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let result = MirProgram { functions: lowered };
    if let Err(errors) = result.verify() {
        return Err(errors
            .into_iter()
            .map(|error| MirLoweringError {
                span: program
                    .functions
                    .iter()
                    .find(|f| f.name == error.function)
                    .map_or_else(
                        || {
                            program
                                .principal
                                .as_ref()
                                .map_or(Span::new(0, 0), |p| p.span)
                        },
                        |f| f.span,
                    ),
                function: error.function,
                message: error.message,
            })
            .collect());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hir::lower_program;
    use crate::mir::execute::{ExecutionLimits, RuntimeValue, execute};
    use crate::numeric_runtime::{NumericValue, float::BinaryFloat};
    use crate::program::parse_program;
    use crate::symbols::resolve;

    #[test]
    fn carries_typeck_call_resolution_and_numeric_adjustments_into_mir() {
        let source = concat!(
            "funcion suma(a: Real32, b: Real64) -> Real64:\n",
            "    retornar a + b\n",
            "funcion usar(a: Real32, b: Real64) -> Real64:\n",
            "    retornar suma(a, b)\n",
        );
        let (program, parse_errors) = parse_program(source);
        assert!(parse_errors.is_empty(), "{parse_errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
        let (semantic, diagnostics) = crate::semantic::analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let (hir, typeck) =
            crate::hir::lower_program_with_semantic_model_and_typeck(&program, &semantic)
                .expect("typed HIR lowering");
        let mir = lower_with_typeck(&hir, &typeck, &semantic)
            .expect("MIR should consume verified TypeckResults");

        let suma = mir
            .functions
            .iter()
            .find(|function| function.name == "suma")
            .expect("suma function");
        let promoted = suma
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .find(|instruction| {
                matches!(
                    &instruction.operation,
                    MirOperation::NumericCast {
                        from: MirType::Numeric(crate::numeric::NumericType::F32),
                        to: MirType::Numeric(crate::numeric::NumericType::F64),
                        kind: crate::numeric::ConversionKind::Exact,
                        resolution: None,
                        ..
                    }
                )
            })
            .expect("implicit numeric promotion must become an explicit MIR cast");
        assert_eq!(
            promoted.ty,
            MirType::Numeric(crate::numeric::NumericType::F64)
        );
        let addition = suma
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .find_map(|instruction| match &instruction.operation {
                MirOperation::Binary {
                    operator,
                    resolution:
                        Some(OperatorResolution::Binary {
                            operator: crate::typeck::BinaryOperator::Add,
                            common_type:
                                Some(crate::types::Type::Numeric(crate::numeric::NumericType::F64)),
                            ..
                        }),
                    adjustments,
                    ..
                } if operator == "+" => Some(adjustments),
                _ => None,
            })
            .expect("typed addition metadata in MIR");
        assert!(addition.is_empty(), "MIR must consume Typeck adjustments");
        let lir = crate::backend::lir::lower_verified(&mir)
            .expect("LIR must preserve materialized numeric casts");
        assert!(lir.functions.iter().any(|function| {
            function.blocks.iter().any(|block| {
                block.instructions.iter().any(|instruction| {
                    matches!(
                        &instruction.operation,
                        crate::backend::lir::LirOperation::NumericCast {
                            from: crate::backend::lir::LirType::Numeric(
                                crate::numeric::NumericType::F32
                            ),
                            to: crate::backend::lir::LirType::Numeric(
                                crate::numeric::NumericType::F64
                            ),
                            kind: crate::numeric::ConversionKind::Exact,
                            ..
                        }
                    )
                })
            })
        }));
        let result = execute(
            &mir,
            "suma",
            vec![
                RuntimeValue::Numeric(NumericValue::Float(BinaryFloat::F32(1.5_f32.to_bits()))),
                RuntimeValue::Numeric(NumericValue::Float(BinaryFloat::F64(2.25_f64.to_bits()))),
            ],
            ExecutionLimits::default(),
        )
        .expect("MIR interpreter must execute the explicit widening cast");
        assert_eq!(
            result,
            RuntimeValue::Numeric(NumericValue::Float(BinaryFloat::F64(3.75_f64.to_bits())))
        );

        let caller = mir
            .functions
            .iter()
            .find(|function| function.name == "usar")
            .expect("caller function");
        let call = caller
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .find_map(|instruction| match &instruction.operation {
                MirOperation::Call {
                    resolution: Some(resolution),
                    ..
                } => Some(resolution),
                _ => None,
            })
            .expect("typed call metadata in MIR");
        assert_eq!(call.callee, hir.functions[0].symbol);
        assert_eq!(call.argument_types.len(), 2);
    }

    fn lower_source(source: &str) -> MirProgram {
        let (program, diagnostics) = parse_program(source);
        assert!(
            diagnostics.is_empty(),
            "parse diagnostics: {diagnostics:#?}"
        );
        let resolution = resolve(&program);
        assert!(
            resolution.is_valid(),
            "resolution diagnostics: {:#?}",
            resolution.diagnostics
        );
        let hir = lower_program(&program, &resolution).expect("valid source should lower to HIR");
        lower(&hir).expect("valid HIR should lower to verified MIR")
    }

    #[test]
    fn lowers_if_else_with_uninitialized_local_into_ssa_merge() {
        let program = lower_source(
            "modulo prueba\n\
             funcion elegir(x: Entero64) -> Entero64:\n\
             \x20   var resultado: Entero64\n\
             \x20   si x > 0:\n\
             \x20       resultado = 1\n\
             \x20   sino:\n\
             \x20       resultado = 2\n\
             \x20   retornar resultado\n\
             principal:\n\
             \x20   let salida = elegir(3)\n",
        );
        let function = program
            .functions
            .iter()
            .find(|function| function.name == "elegir")
            .expect("function must be lowered");
        assert!(
            function
                .blocks
                .iter()
                .any(|block| block.parameters.len() >= 2),
            "branch merge must carry SSA block parameters"
        );
        assert!(program.verify().is_ok());
    }

    #[test]
    fn lowers_preconditions_and_postconditions_into_typed_mir_contracts() {
        let program = lower_source(concat!(
            "funcion incrementar(x: Entero64) -> Entero64:\n",
            "    requiere x < 9223372036854775807\n",
            "    garantiza resultado > x\n",
            "    retornar x + 1\n",
            "principal:\n",
            "    let salida = incrementar(2)\n",
        ));
        let function = program
            .functions
            .iter()
            .find(|function| function.name == "incrementar")
            .expect("function must be lowered");
        assert_eq!(function.contracts.len(), 2);
        assert_eq!(function.contracts[0].kind, MirContractKind::Precondition);
        assert_eq!(function.contracts[1].kind, MirContractKind::Postcondition);
        assert_eq!(function.contracts[0].expression.ty, MirType::Bool);
        assert!(matches!(
            &function.contracts[0].expression.kind,
            MirContractExprKind::Binary {
                left,
                operator,
                right,
            } if operator == "<"
                && matches!(&left.kind, MirContractExprKind::Parameter(0))
                && matches!(
                    &right.kind,
                    MirContractExprKind::Integer(value) if *value == i64::MAX as i128
                )
        ));
        assert!(matches!(
            &function.contracts[1].expression.kind,
            MirContractExprKind::Binary {
                left,
                operator,
                right,
            } if operator == ">"
                && matches!(&left.kind, MirContractExprKind::Result)
                && matches!(&right.kind, MirContractExprKind::Parameter(0))
        ));
        assert!(program.verify().is_ok());
    }

    #[test]
    fn lowers_loop_backedge_break_and_continue() {
        let program = lower_source(
            "modulo prueba\n\
             funcion contar(n: Entero64) -> Entero64:\n\
             \x20   var i: Entero64 = 0\n\
             \x20   mientras i < n:\n\
             \x20       i = i + 1\n\
             \x20       si i == 2:\n\
             \x20           continuar\n\
             \x20       si i == 5:\n\
             \x20           romper\n\
             \x20   retornar i\n\
             principal:\n\
             \x20   let salida = contar(8)\n",
        );
        let function = program
            .functions
            .iter()
            .find(|function| function.name == "contar")
            .expect("function must be lowered");
        let branch = function
            .blocks
            .iter()
            .find(|block| matches!(&block.terminator, MirTerminator::Branch { .. }))
            .expect("loop header must branch");
        let backedges = function
            .blocks
            .iter()
            .filter(|block| {
                matches!(
                    &block.terminator,
                    MirTerminator::Jump { target, .. } if *target == branch.id
                )
            })
            .count();
        assert!(backedges >= 2, "loop needs preheader and backedge");
        assert!(program.verify().is_ok());
    }

    #[test]
    fn lowers_radix_integer_literals_and_contracts() {
        let program = lower_source(concat!(
            "funcion identidad(x: Entero64) -> Entero64:\n",
            "    requiere x > 0xff_ff\n",
            "    retornar x\n",
            "principal:\n",
            "    let salida = identidad(0xff_ff)\n",
        ));
        assert!(program.verify().is_ok());
        let function = program
            .functions
            .iter()
            .find(|function| function.name == "identidad")
            .expect("identity function must be lowered");
        assert_eq!(function.contracts.len(), 1);
    }

    #[test]
    fn lowers_signed_i128_minimum_without_intermediate_overflow() {
        let program = lower_source(concat!(
            "funcion minimo() -> Entero128:\n",
            "    retornar -170141183460469231731687303715884105728\n",
            "principal:\n",
            "    let valor = minimo()\n",
        ));
        assert!(program.verify().is_ok());
        let function = program
            .functions
            .iter()
            .find(|function| function.name == "minimo")
            .expect("minimum function must be lowered");
        assert!(function.blocks.iter().any(|block| {
            block.instructions.iter().any(|instruction| {
                instruction.ty
                    == (MirType::Integer {
                        bits: 128,
                        signed: true,
                    })
                    && instruction.operation == MirOperation::Integer(i128::MIN)
            })
        }));
    }

    #[test]
    fn source_numeric_domains_reach_semantic_hir_and_mir_signatures() {
        let program = lower_source(concat!(
            "funcion conservar(x: Real64, r: Racional, d: Decimal32, z: Complejo128, ",
            "i: Intervalo64, q: CuantizadoInt8, b: EnteroArbitrario) -> Real64:\n",
            "    retornar x\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        let function = program
            .functions
            .iter()
            .find(|function| function.name == "conservar")
            .expect("numeric signature function must be lowered");
        let signature = &function.signature;
        assert_eq!(
            signature.parameters,
            vec![
                MirType::Numeric(crate::numeric::NumericType::F64),
                MirType::Numeric(crate::numeric::NumericType::Rational),
                MirType::Numeric(crate::numeric::NumericType::Decimal32),
                MirType::Numeric(crate::numeric::NumericType::C128),
                MirType::Numeric(crate::numeric::NumericType::Interval64),
                MirType::Numeric(crate::numeric::NumericType::QInt8),
                MirType::Numeric(crate::numeric::NumericType::BigInt),
            ]
        );
        assert_eq!(
            signature.result,
            MirType::Numeric(crate::numeric::NumericType::F64)
        );
        assert!(program.verify().is_ok());
    }

    #[test]
    fn checker_rejects_unsafe_promotions_and_accepts_quantized_same_type_arithmetic() {
        let (program, parse_diagnostics) = parse_program(concat!(
            "funcion sumar_real_entero(x: Real64, b: Entero64) -> Real64:\n",
            "    retornar x + b\n",
            "funcion sumar_cuantizado(x: CuantizadoInt8, b: CuantizadoInt8) -> CuantizadoInt8:\n",
            "    retornar x + b\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(parse_diagnostics.is_empty(), "{parse_diagnostics:#?}");
        let diagnostics = crate::semantic::analyze(&program);
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.message.contains("no está soportado"))
                .count(),
            1,
            "{diagnostics:#?}"
        );

        let quantized = lower_source(concat!(
            "funcion sumar_cuantizado(x: CuantizadoInt8, b: CuantizadoInt8) -> CuantizadoInt8:\n",
            "    retornar x + b\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(quantized.verify().is_ok());
    }

    #[test]
    fn lowers_promoted_numeric_arithmetic_to_typed_mir() {
        let program = lower_source(concat!(
            "funcion sumar_real(x: Real32, b: Real64) -> Real64:\n",
            "    retornar x + b\n",
            "funcion sumar_arbitrario(x: EnteroArbitrario, b: EnteroArbitrario) -> EnteroArbitrario:\n",
            "    retornar x + b\n",
            "funcion sumar_racional(x: Racional, b: Racional) -> Racional:\n",
            "    retornar x + b\n",
            "funcion sumar_intervalos(x: Intervalo32, b: Intervalo64) -> Intervalo64:\n",
            "    retornar x + b\n",
            "funcion sumar_complejos(x: Complejo64, b: Complejo128) -> Complejo128:\n",
            "    retornar x + b\n",
            "funcion sumar_decimal(x: Decimal32, b: Entero16) -> Decimal32:\n",
            "    retornar x + b\n",
            "funcion sumar_enteros(x: Entero8, b: Entero16) -> Entero16:\n",
            "    retornar x + b\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(program.verify().is_ok());
        for function in &program.functions {
            for instruction in function.blocks.iter().flat_map(|block| &block.instructions) {
                if let MirOperation::Binary { contract, .. } = &instruction.operation
                    && let Some(result_type) = instruction.ty.numeric_type()
                {
                    let contract = contract.expect("numeric MIR operation must carry a contract");
                    assert_eq!(contract.value_type, result_type);
                    assert_eq!(contract.result_type, result_type);
                    assert!(contract.validate().is_ok());
                }
            }
        }

        let result_type = |name: &str| {
            let function = program
                .functions
                .iter()
                .find(|function| function.name == name)
                .expect("numeric function must be lowered");
            function
                .blocks
                .iter()
                .flat_map(|block| &block.instructions)
                .find(|instruction| matches!(&instruction.operation, MirOperation::Binary { .. }))
                .map(|instruction| instruction.ty)
                .expect("binary operation must be present")
        };

        assert_eq!(
            result_type("sumar_real"),
            MirType::Numeric(crate::numeric::NumericType::F64)
        );
        assert_eq!(
            result_type("sumar_arbitrario"),
            MirType::Numeric(crate::numeric::NumericType::BigInt)
        );
        assert_eq!(
            result_type("sumar_racional"),
            MirType::Numeric(crate::numeric::NumericType::Rational)
        );
        assert_eq!(
            result_type("sumar_intervalos"),
            MirType::Numeric(crate::numeric::NumericType::Interval64)
        );
        assert_eq!(
            result_type("sumar_complejos"),
            MirType::Numeric(crate::numeric::NumericType::C128)
        );
        assert_eq!(
            result_type("sumar_decimal"),
            MirType::Numeric(crate::numeric::NumericType::Decimal32)
        );
        assert_eq!(
            result_type("sumar_enteros"),
            MirType::Integer {
                bits: 16,
                signed: true,
            }
        );
    }

    #[test]
    fn source_numeric_policy_reaches_verified_mir() {
        let program = lower_source(concat!(
            "funcion sumar(x: Entero8, z: Entero8) -> Entero8 numerico overflow=wrapping division=truncating rango=-128..=127:\n",
            "    retornar x + z\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(program.verify().is_ok());
        let instruction = program
            .functions
            .iter()
            .find(|function| function.name == "sumar")
            .expect("function must be lowered")
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .find(|instruction| matches!(&instruction.operation, MirOperation::Binary { .. }))
            .expect("numeric operation must be lowered");
        let MirOperation::Binary {
            contract: Some(contract),
            ..
        } = &instruction.operation
        else {
            panic!("numeric operation must carry its source contract");
        };
        assert_eq!(contract.overflow, crate::numeric::OverflowMode::Wrapping);
        assert_eq!(
            contract.integer_range,
            Some(crate::numeric::IntegerRange {
                minimum: crate::numeric::IntegerBound::Signed(-128),
                maximum: crate::numeric::IntegerBound::Unsigned(127),
            })
        );
        assert!(contract.validate().is_ok());

        let result = crate::mir::execute::execute(
            &program,
            "sumar",
            vec![
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::integer(
                        crate::numeric::NumericType::I8,
                        num_bigint::BigInt::from(127),
                    )
                    .unwrap(),
                ),
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::integer(
                        crate::numeric::NumericType::I8,
                        num_bigint::BigInt::from(1),
                    )
                    .unwrap(),
                ),
            ],
            crate::mir::execute::ExecutionLimits::default(),
        )
        .expect("wrapping arithmetic should execute");
        assert_eq!(
            result,
            crate::mir::execute::RuntimeValue::Numeric(
                crate::numeric_runtime::NumericValue::integer(
                    crate::numeric::NumericType::I8,
                    num_bigint::BigInt::from(-128),
                )
                .unwrap(),
            )
        );

        let real_program = lower_source(concat!(
            "funcion sumar_real(x: Real32, z: Real32) -> Real32 numerico rounding=toward_positive acumulacion=Real64 finito=verdadero trampa_fp=falso:\n",
            "    retornar x / z\n",
            "funcion raiz_segura(x: Real32) -> Real32 numerico trampa_fp=verdadero:\n",
            "    retornar sqrt(x)\n",
            "funcion raiz_dirigida(x: Real32) -> Real32 numerico rounding=toward_positive:\n",
            "    retornar sqrt(x)\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        let real_instruction = real_program
            .functions
            .iter()
            .find(|function| function.name == "sumar_real")
            .expect("real function must be lowered")
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .find(|instruction| matches!(&instruction.operation, MirOperation::Binary { .. }))
            .expect("real operation must be lowered");
        let MirOperation::Binary {
            contract: Some(contract),
            ..
        } = &real_instruction.operation
        else {
            panic!("real operation must carry its source contract");
        };
        assert_eq!(
            contract.rounding,
            crate::numeric::RoundingMode::TowardPositive
        );
        assert_eq!(contract.result_type, crate::numeric::NumericType::F32);
        assert_eq!(contract.accumulation_type, crate::numeric::NumericType::F64);
        assert!(contract.require_finite && !contract.trap_fp_exceptions);

        let real_result = crate::mir::execute::execute(
            &real_program,
            "sumar_real",
            vec![
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::Float(
                        crate::numeric_runtime::float::BinaryFloat::from_f64(
                            1.0,
                            crate::numeric_runtime::float::FloatFormat::F32,
                        ),
                    ),
                ),
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::Float(
                        crate::numeric_runtime::float::BinaryFloat::from_f64(
                            25.0,
                            crate::numeric_runtime::float::FloatFormat::F32,
                        ),
                    ),
                ),
            ],
            crate::mir::execute::ExecutionLimits::default(),
        )
        .expect("directed floating-point division should execute");
        let crate::mir::execute::RuntimeValue::Numeric(
            crate::numeric_runtime::NumericValue::Float(real_result),
        ) = real_result
        else {
            panic!("real function must return a float");
        };
        assert!(real_result.to_f64() > f64::from(1.0_f32 / 25.0_f32));

        let range_program = lower_source(concat!(
            "funcion sumar_en_rango(x: Entero8, z: Entero8) -> Entero8 numerico rango=-10..=10:\n",
            "    retornar x + z\n",
            "funcion sumar_en_rango_negativo(x: Entero8, z: Entero8) -> Entero8 numerico rango=-10..=-1:\n",
            "    retornar x + z\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        let range_result = crate::mir::execute::execute(
            &range_program,
            "sumar_en_rango",
            vec![
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::integer(
                        crate::numeric::NumericType::I8,
                        num_bigint::BigInt::from(11),
                    )
                    .unwrap(),
                ),
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::integer(
                        crate::numeric::NumericType::I8,
                        num_bigint::BigInt::from(0),
                    )
                    .unwrap(),
                ),
            ],
            crate::mir::execute::ExecutionLimits::default(),
        );
        assert!(
            range_result.is_err(),
            "integer range must be enforced at runtime"
        );

        let negative_range_result = crate::mir::execute::execute(
            &range_program,
            "sumar_en_rango_negativo",
            vec![
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::integer(
                        crate::numeric::NumericType::I8,
                        num_bigint::BigInt::from(-5),
                    )
                    .unwrap(),
                ),
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::integer(
                        crate::numeric::NumericType::I8,
                        num_bigint::BigInt::from(-2),
                    )
                    .unwrap(),
                ),
            ],
            crate::mir::execute::ExecutionLimits::default(),
        )
        .expect("negative upper range should execute");
        assert!(matches!(
            negative_range_result,
            crate::mir::execute::RuntimeValue::Numeric(
                crate::numeric_runtime::NumericValue::Integer { ref value, .. }
            ) if value.to_string() == "-7"
        ));
        let negative_range_violation = crate::mir::execute::execute(
            &range_program,
            "sumar_en_rango_negativo",
            vec![
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::integer(
                        crate::numeric::NumericType::I8,
                        num_bigint::BigInt::from(0),
                    )
                    .unwrap(),
                ),
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::integer(
                        crate::numeric::NumericType::I8,
                        num_bigint::BigInt::from(0),
                    )
                    .unwrap(),
                ),
            ],
            crate::mir::execute::ExecutionLimits::default(),
        );
        assert!(negative_range_violation.is_err());

        let tolerance_program = lower_source(concat!(
            "funcion sumar_con_tolerancia(x: Entero8, z: Entero8) -> Entero8 numerico error_abs=1/100 error_rel=1/200:\n",
            "    retornar x + z\n",
            "funcion dividir_con_error_cero(x: Real32, z: Real32) -> Real32 numerico error_abs=0/1 error_rel=0/1:\n",
            "    retornar x / z\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        let tolerance_contract = tolerance_program
            .functions
            .iter()
            .find(|function| function.name == "sumar_con_tolerancia")
            .expect("tolerance function must be lowered")
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .find_map(|instruction| match &instruction.operation {
                MirOperation::Binary {
                    contract: Some(contract),
                    ..
                } => Some(contract),
                _ => None,
            })
            .expect("tolerance operation must carry its source contract");
        assert_eq!(
            tolerance_contract
                .absolute_error
                .map(|error| (error.numerator(), error.denominator())),
            Some((1, 100))
        );
        assert_eq!(
            tolerance_contract
                .relative_error
                .map(|error| (error.numerator(), error.denominator())),
            Some((1, 200))
        );
        let tolerance_result = crate::mir::execute::execute(
            &tolerance_program,
            "sumar_con_tolerancia",
            vec![
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::integer(
                        crate::numeric::NumericType::I8,
                        num_bigint::BigInt::from(10),
                    )
                    .unwrap(),
                ),
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::integer(
                        crate::numeric::NumericType::I8,
                        num_bigint::BigInt::from(5),
                    )
                    .unwrap(),
                ),
            ],
            crate::mir::execute::ExecutionLimits::default(),
        )
        .expect("exact integer arithmetic should satisfy error bounds");
        assert!(matches!(
            tolerance_result,
            crate::mir::execute::RuntimeValue::Numeric(
                crate::numeric_runtime::NumericValue::Integer { .. }
            )
        ));

        let strict_tolerance_result = crate::mir::execute::execute(
            &tolerance_program,
            "dividir_con_error_cero",
            vec![
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::Float(
                        crate::numeric_runtime::float::BinaryFloat::from_f64(
                            1.0,
                            crate::numeric_runtime::float::FloatFormat::F32,
                        ),
                    ),
                ),
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::Float(
                        crate::numeric_runtime::float::BinaryFloat::from_f64(
                            3.0,
                            crate::numeric_runtime::float::FloatFormat::F32,
                        ),
                    ),
                ),
            ],
            crate::mir::execute::ExecutionLimits::default(),
        );
        assert!(
            strict_tolerance_result.is_err(),
            "nonzero floating-point error must violate zero tolerance"
        );

        let precision_program = lower_source(concat!(
            "funcion tercio_decimal(x: Decimal32, z: Decimal32) -> Decimal32 numerico precision=3:\n",
            "    retornar x / z\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        let precision_contract = precision_program
            .functions
            .iter()
            .find(|function| function.name == "tercio_decimal")
            .expect("decimal precision function must be lowered")
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .find_map(|instruction| match &instruction.operation {
                MirOperation::Binary {
                    contract: Some(contract),
                    ..
                } => Some(contract),
                _ => None,
            })
            .expect("decimal operation must carry its precision contract");
        assert_eq!(precision_contract.decimal_precision, Some(3));
        let decimal_one = crate::numeric_runtime::decimal::DecimalValue::parse(
            "1",
            crate::numeric_runtime::decimal::DecimalContext::decimal32(),
        )
        .unwrap()
        .value;
        let decimal_three = crate::numeric_runtime::decimal::DecimalValue::parse(
            "3",
            crate::numeric_runtime::decimal::DecimalContext::decimal32(),
        )
        .unwrap()
        .value;
        let precision_result = crate::mir::execute::execute(
            &precision_program,
            "tercio_decimal",
            vec![
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::Decimal {
                        format: crate::numeric_runtime::decimal::DecimalFormat::Decimal32,
                        value: decimal_one,
                    },
                ),
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::Decimal {
                        format: crate::numeric_runtime::decimal::DecimalFormat::Decimal32,
                        value: decimal_three,
                    },
                ),
            ],
            crate::mir::execute::ExecutionLimits::default(),
        )
        .expect("decimal precision contract should execute");
        assert!(matches!(
            precision_result,
            crate::mir::execute::RuntimeValue::Numeric(
                crate::numeric_runtime::NumericValue::Decimal { value, .. }
            ) if value.to_string() == "0.333"
        ));

        let decimal_trap_program = lower_source(concat!(
            "funcion tercio_decimal_trap(x: Decimal32, z: Decimal32) -> Decimal32 numerico precision=3 trampa_fp=verdadero:\n",
            "    retornar x / z\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        let decimal_trap_result = crate::mir::execute::execute(
            &decimal_trap_program,
            "tercio_decimal_trap",
            vec![
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::Decimal {
                        format: crate::numeric_runtime::decimal::DecimalFormat::Decimal32,
                        value: crate::numeric_runtime::decimal::DecimalValue::parse(
                            "1",
                            crate::numeric_runtime::decimal::DecimalContext::decimal32(),
                        )
                        .unwrap()
                        .value,
                    },
                ),
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::Decimal {
                        format: crate::numeric_runtime::decimal::DecimalFormat::Decimal32,
                        value: crate::numeric_runtime::decimal::DecimalValue::parse(
                            "3",
                            crate::numeric_runtime::decimal::DecimalContext::decimal32(),
                        )
                        .unwrap()
                        .value,
                    },
                ),
            ],
            crate::mir::execute::ExecutionLimits::default(),
        );
        assert!(
            decimal_trap_result.is_err(),
            "decimal inexact result must trigger trampa_fp"
        );

        let quantized_program = lower_source(concat!(
            "funcion sumar_cuantizado(a: CuantizadoInt8, b: CuantizadoInt8) -> CuantizadoInt8 numerico escala_salida=0.25 punto_cero=0:\n",
            "    retornar a + b\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        let quantized_contract = quantized_program
            .functions
            .iter()
            .find(|function| function.name == "sumar_cuantizado")
            .expect("quantized function must be lowered")
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .find_map(|instruction| match &instruction.operation {
                MirOperation::Binary {
                    contract: Some(contract),
                    ..
                } => Some(contract),
                _ => None,
            })
            .expect("quantized operation must carry its source contract");
        assert_eq!(
            quantized_contract
                .quantized_output_scale
                .map(|scale| scale.value()),
            Some(0.25)
        );
        assert_eq!(quantized_contract.quantized_output_zero_point, Some(0));
        assert!(quantized_contract.validate().is_ok());
        let quantized_result = crate::mir::execute::execute(
            &quantized_program,
            "sumar_cuantizado",
            vec![
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::Quantized(
                        crate::numeric_runtime::quantized::Quantized::new(
                            crate::numeric_runtime::quantized::QuantizedDType::QInt8,
                            2,
                            0.5,
                            0,
                        )
                        .unwrap(),
                    ),
                ),
                crate::mir::execute::RuntimeValue::Numeric(
                    crate::numeric_runtime::NumericValue::Quantized(
                        crate::numeric_runtime::quantized::Quantized::new(
                            crate::numeric_runtime::quantized::QuantizedDType::QInt8,
                            2,
                            0.5,
                            0,
                        )
                        .unwrap(),
                    ),
                ),
            ],
            crate::mir::execute::ExecutionLimits::default(),
        )
        .expect("quantized output contract should execute");
        let crate::mir::execute::RuntimeValue::Numeric(
            crate::numeric_runtime::NumericValue::Quantized(quantized_result),
        ) = quantized_result
        else {
            panic!("quantized function must return a quantized value");
        };
        assert_eq!(quantized_result.raw(), 8);
        assert_eq!(quantized_result.scale(), 0.25);
        assert_eq!(quantized_result.zero_point(), 0);

        let trapped = crate::mir::execute::execute(
            &real_program,
            "raiz_segura",
            vec![crate::mir::execute::RuntimeValue::Numeric(
                crate::numeric_runtime::NumericValue::Float(
                    crate::numeric_runtime::float::BinaryFloat::from_f64(
                        -1.0,
                        crate::numeric_runtime::float::FloatFormat::F32,
                    ),
                ),
            )],
            crate::mir::execute::ExecutionLimits::default(),
        );
        assert!(trapped.is_err(), "invalid sqrt must honor trampa_fp");
        let directed_sqrt = crate::mir::execute::execute(
            &real_program,
            "raiz_dirigida",
            vec![crate::mir::execute::RuntimeValue::Numeric(
                crate::numeric_runtime::NumericValue::Float(
                    crate::numeric_runtime::float::BinaryFloat::from_f64(
                        4.0,
                        crate::numeric_runtime::float::FloatFormat::F32,
                    ),
                ),
            )],
            crate::mir::execute::ExecutionLimits::default(),
        );
        assert!(
            directed_sqrt.is_err(),
            "unsupported directed rounding for sqrt must not be silently ignored"
        );

        let (invalid, diagnostics) = parse_program(concat!(
            "funcion invalida(x: Real32, z: Real32) -> Real32 numerico overflow=wrapping:\n",
            "    retornar x + z\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let resolution = resolve(&invalid);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
        let hir = lower_program(&invalid, &resolution).expect("syntax should lower to HIR");
        let errors = lower(&hir).expect_err("wrapping is invalid for floating-point results");
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("política numérica incompatible"))
        );
    }

    #[test]
    fn lowers_real_unary_negation_to_verified_mir() {
        let program = lower_source(concat!(
            "funcion negar(x: Real64) -> Real64:\n",
            "    retornar -x\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(program.verify().is_ok());
    }
    #[test]
    fn lowers_explicit_numeric_conversions_to_verified_mir() {
        let program = lower_source(concat!(
            "funcion a_real(x: Entero64) -> Real64:\n",
            "    retornar Real64(x)\n",
            "funcion a_entero(x: Real64) -> Entero32:\n",
            "    retornar Entero32(x)\n",
            "funcion a_racional(x: Entero64) -> Racional:\n",
            "    retornar Racional(x)\n",
            "funcion a_decimal(x: Entero16) -> Decimal32:\n",
            "    retornar Decimal32(x)\n",
            "funcion a_decimal_real(x: Real64) -> Decimal32:\n",
            "    retornar Decimal32(x)\n",
            "funcion literal_decimal() -> Decimal32:\n",
            "    retornar Decimal32(1.25)\n",
            "funcion a_complejo(x: Real64) -> Complejo128:\n",
            "    retornar Complejo128(x)\n",
            "funcion a_intervalo(x: Real64) -> Intervalo64:\n",
            "    retornar Intervalo64(x)\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(program.verify().is_ok());

        let cast_result = |name: &str| {
            let function = program
                .functions
                .iter()
                .find(|function| function.name == name)
                .expect("conversion function must be lowered");
            function
                .blocks
                .iter()
                .flat_map(|block| &block.instructions)
                .find(|instruction| {
                    matches!(
                        &instruction.operation,
                        MirOperation::Unary { operator, .. } if operator == "cast"
                    )
                })
                .map(|instruction| instruction.ty)
                .expect("numeric cast must be present")
        };

        assert_eq!(
            cast_result("a_real"),
            MirType::Numeric(crate::numeric::NumericType::F64)
        );
        assert_eq!(
            cast_result("a_entero"),
            MirType::Integer {
                bits: 32,
                signed: true,
            }
        );
        assert_eq!(
            cast_result("a_racional"),
            MirType::Numeric(crate::numeric::NumericType::Rational)
        );
        assert_eq!(
            cast_result("a_decimal"),
            MirType::Numeric(crate::numeric::NumericType::Decimal32)
        );
        assert_eq!(
            cast_result("a_decimal_real"),
            MirType::Numeric(crate::numeric::NumericType::Decimal32)
        );
        assert_eq!(
            cast_result("literal_decimal"),
            MirType::Numeric(crate::numeric::NumericType::Decimal32)
        );
        assert_eq!(
            cast_result("a_complejo"),
            MirType::Numeric(crate::numeric::NumericType::C128)
        );
        assert_eq!(
            cast_result("a_intervalo"),
            MirType::Numeric(crate::numeric::NumericType::Interval64)
        );
    }

    #[test]
    fn lowers_ieee_real_literals_and_arithmetic_to_mir() {
        let program = lower_source(concat!(
            "funcion sumar_literal() -> Real64:\n",
            "    retornar 1.5 + 2.25\n",
            "funcion sumar_real32(x: Real32) -> Real32:\n",
            "    retornar x + 1.5\n",
            "funcion negativo() -> Real64:\n",
            "    retornar -2.25\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(program.verify().is_ok());

        let has_float32 = program
            .functions
            .iter()
            .flat_map(|function| function.blocks.iter())
            .flat_map(|block| block.instructions.iter())
            .any(|instruction| matches!(&instruction.operation, MirOperation::Float32(_)));
        let has_float64 = program
            .functions
            .iter()
            .flat_map(|function| function.blocks.iter())
            .flat_map(|block| block.instructions.iter())
            .any(|instruction| matches!(&instruction.operation, MirOperation::Float64(_)));
        let has_negation = program
            .functions
            .iter()
            .flat_map(|function| function.blocks.iter())
            .flat_map(|block| block.instructions.iter())
            .any(|instruction| {
                matches!(
                    &instruction.operation,
                    MirOperation::Unary { operator, .. } if operator == "-"
                )
            });
        assert!(has_float32);
        assert!(has_float64);
        assert!(has_negation);
    }

    #[test]
    fn lowers_arbitrary_integer_literals_and_negation_to_mir() {
        let program = lower_source(concat!(
            "funcion positivo() -> EnteroArbitrario:\n",
            "    retornar 340282366920938463463374607431768211456\n",
            "funcion negativo() -> EnteroArbitrario:\n",
            "    retornar -340282366920938463463374607431768211456\n",
            "funcion inferido() -> EnteroArbitrario:\n",
            "    let valor: EnteroArbitrario = 340282366920938463463374607431768211456\n",
            "    retornar valor\n",
            "funcion construido() -> EnteroArbitrario:\n",
            "    retornar EnteroArbitrario(340282366920938463463374607431768211456)\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(program.verify().is_ok());

        let has_big_integer = program
            .functions
            .iter()
            .flat_map(|function| function.blocks.iter())
            .flat_map(|block| block.instructions.iter())
            .any(|instruction| matches!(&instruction.operation, MirOperation::BigInteger(_)));
        let has_negation = program
            .functions
            .iter()
            .flat_map(|function| function.blocks.iter())
            .flat_map(|block| block.instructions.iter())
            .any(|instruction| {
                matches!(
                    &instruction.operation,
                    MirOperation::Unary { operator, .. } if operator == "-"
                )
            });
        assert!(has_big_integer);
        assert!(has_negation);
    }

    #[test]
    fn lowers_exact_rational_constructors_to_verified_mir() {
        let program = lower_source(concat!(
            "funcion mitad() -> Racional:\n",
            "    retornar Racional(1, 2)\n",
            "funcion negativa() -> Racional:\n",
            "    retornar Racional(-3, 4)\n",
            "funcion sumar() -> Racional:\n",
            "    retornar Racional(1, 2) + Racional(1, 3)\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(program.verify().is_ok());

        let has_rational_constructor = program
            .functions
            .iter()
            .flat_map(|function| function.blocks.iter())
            .flat_map(|block| block.instructions.iter())
            .any(|instruction| {
                matches!(
                    &instruction.operation,
                    MirOperation::Binary { operator, .. } if operator == "rational"
                )
            });
        assert!(has_rational_constructor);
    }
    #[test]
    fn lowers_decimal_suffix_literals_to_verified_mir() {
        let program = lower_source(concat!(
            "funcion decimal32() -> Decimal32:\n",
            "    retornar 1.25d32\n",
            "funcion decimal64() -> Decimal64:\n",
            "    retornar 6.02e23d64\n",
            "funcion negativo() -> Decimal32:\n",
            "    retornar -0.125d32\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(program.verify().is_ok());

        let decimals = program
            .functions
            .iter()
            .flat_map(|function| function.blocks.iter())
            .flat_map(|block| block.instructions.iter())
            .filter_map(|instruction| match &instruction.operation {
                MirOperation::Decimal { ty, value } => Some((*ty, value.as_str())),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(decimals.contains(&(crate::numeric::NumericType::Decimal32, "1.25d32")));
        assert!(decimals.contains(&(crate::numeric::NumericType::Decimal64, "6.02e23d64")));
        assert!(decimals.contains(&(crate::numeric::NumericType::Decimal32, "0.125d32")));
    }

    #[test]
    fn lowers_complex_and_interval_endpoint_constructors_to_verified_mir() {
        let program = lower_source(concat!(
            "funcion complejo() -> Complejo128:\n",
            "    retornar Complejo128(1.0, -2.0)\n",
            "funcion intervalo() -> Intervalo64:\n",
            "    retornar Intervalo64(-1.0, 2.0)\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        let verification = program.verify();
        assert!(verification.is_ok(), "{verification:#?}");

        let operators = program
            .functions
            .iter()
            .flat_map(|function| function.blocks.iter())
            .flat_map(|block| block.instructions.iter())
            .filter_map(|instruction| match &instruction.operation {
                MirOperation::Binary { operator, .. } => Some(operator.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(operators.contains(&"complex"));
        assert!(operators.contains(&"interval"));
    }

    #[test]
    fn lowers_quantized_literal_constructors_to_verified_mir() {
        let program = lower_source(concat!(
            "funcion int4() -> CuantizadoInt4:\n",
            "    retornar CuantizadoInt4(-7, 0.125, 0)\n",
            "funcion int8() -> CuantizadoInt8:\n",
            "    retornar CuantizadoInt8(-128, 0.5, 127)\n",
            "funcion natural8() -> CuantizadoNatural8:\n",
            "    retornar CuantizadoNatural8(255, 0.25, 128)\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(program.verify().is_ok());

        let quantized = program
            .functions
            .iter()
            .flat_map(|function| function.blocks.iter())
            .flat_map(|block| block.instructions.iter())
            .filter(|instruction| matches!(&instruction.operation, MirOperation::Quantized { .. }))
            .count();
        assert_eq!(quantized, 3);
    }

    #[test]
    fn lowers_source_numeric_finiteness_and_range_contracts_to_verified_mir() {
        let program = lower_source(concat!(
            "funcion acotada(valor: Real64) -> Real64:\n",
            "    requiere finito(valor)\n",
            "    requiere abs(valor) <= 100.0\n",
            "    garantiza finito(resultado)\n",
            "    retornar valor\n",
            "principal:\n",
            "    let dummy = 0\n",
        ));
        assert!(program.verify().is_ok());
    }
}
