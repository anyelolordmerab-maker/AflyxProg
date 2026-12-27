//! Per-body type-checking results and an independent typed-HIR boundary verifier.
//!
//! Expression IDs are deterministic within one body for an unchanged HIR traversal.
//! They are compilation-local, not persistent identities across source edits.

use std::collections::BTreeMap;

use crate::hir::{
    HirBlock, HirExpr, HirExprId, HirExprKind, HirFunction, HirOwnerId, HirProgram,
    HirStatement,
};
use crate::semantic::{FunctionSignature, SemanticModel};
use crate::symbols::SymbolId;
use crate::types::Type;
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BodyId {
    Function(SymbolId),
    Principal(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExprId {
    pub body: BodyId,
    pub index: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedExpression {
    pub id: ExprId,
    pub span: Span,
    pub ty: Type,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BodyTypeckResults {
    expressions: Vec<TypedExpression>,
}

impl BodyTypeckResults {
    pub fn expressions(&self) -> &[TypedExpression] {
        &self.expressions
    }

    pub fn expression_count(&self) -> usize {
        self.expressions.len()
    }
}

#[derive(Debug, Clone)]
pub struct TypeckResults {
    bodies: BTreeMap<BodyId, BodyTypeckResults>,
    symbol_types: BTreeMap<SymbolId, Type>,
    function_signatures: BTreeMap<SymbolId, FunctionSignature>,
}

#[derive(Debug)]
pub(crate) struct TypeckResultsBuilder {
    bodies: BTreeMap<BodyId, Vec<Option<(Span, Option<TypedExpression>)>>>,
    symbol_types: BTreeMap<SymbolId, Type>,
    function_signatures: BTreeMap<SymbolId, FunctionSignature>,
    diagnostics: Vec<Diagnostic>,
}

impl TypeckResultsBuilder {
    pub(crate) fn new(semantic: &SemanticModel) -> Self {
        Self {
            bodies: BTreeMap::new(),
            symbol_types: semantic
                .symbol_types
                .iter()
                .map(|(symbol, ty)| (*symbol, *ty))
                .collect(),
            function_signatures: semantic
                .function_signatures
                .iter()
                .map(|(symbol, signature)| (*symbol, signature.clone()))
                .collect(),
            diagnostics: Vec::new(),
        }
    }

    fn body_id(owner: HirOwnerId) -> BodyId {
        match owner {
            HirOwnerId::Function(symbol) => BodyId::Function(symbol),
            HirOwnerId::Principal => BodyId::Principal(0),
        }
    }

    pub(crate) fn begin_body(&mut self, owner: HirOwnerId, span: Span) {
        let body_id = Self::body_id(owner);
        if self.bodies.contains_key(&body_id) {
            self.diagnostics.push(Diagnostic {
                message: format!("TypeckResultsBuilder: BodyId duplicado {body_id:?}"),
                span,
            });
            return;
        }
        self.bodies.insert(body_id, Vec::new());
    }

    pub(crate) fn reserve_expression(
        &mut self,
        owner: HirOwnerId,
        id: HirExprId,
        span: Span,
    ) {
        let body_id = Self::body_id(owner);
        if id.owner != owner {
            self.diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResultsBuilder: owner {:?} no coincide con {:?}",
                    id.owner, owner
                ),
                span,
            });
            return;
        }
        let Some(body) = self.bodies.get_mut(&body_id) else {
            self.diagnostics.push(Diagnostic {
                message: format!("TypeckResultsBuilder: body no iniciado {body_id:?}"),
                span,
            });
            return;
        };
        let Ok(index) = usize::try_from(id.local) else {
            self.diagnostics.push(Diagnostic {
                message: "TypeckResultsBuilder: índice local fuera de rango".to_owned(),
                span,
            });
            return;
        };
        let Some(required_len) = index.checked_add(1) else {
            self.diagnostics.push(Diagnostic {
                message: "TypeckResultsBuilder: índice local desbordado".to_owned(),
                span,
            });
            return;
        };
        body.resize_with(required_len, || None);
        if body[index].is_some() {
            self.diagnostics.push(Diagnostic {
                message: format!("TypeckResultsBuilder: slot ocupado para {:?}", id),
                span,
            });
            return;
        }
        body[index] = Some((span, None));
    }

    pub(crate) fn complete_expression(
        &mut self,
        owner: HirOwnerId,
        id: HirExprId,
        span: Span,
        ty: Type,
    ) {
        let body_id = Self::body_id(owner);
        if id.owner != owner {
            self.diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResultsBuilder: owner {:?} no coincide con {:?}",
                    id.owner, owner
                ),
                span,
            });
            return;
        }
        let Ok(index) = usize::try_from(id.local) else {
            self.diagnostics.push(Diagnostic {
                message: "TypeckResultsBuilder: índice local fuera de rango".to_owned(),
                span,
            });
            return;
        };
        let Some(body) = self.bodies.get_mut(&body_id) else {
            self.diagnostics.push(Diagnostic {
                message: format!("TypeckResultsBuilder: body no iniciado {body_id:?}"),
                span,
            });
            return;
        };
        let Some(Some((reserved_span, result))) = body.get_mut(index) else {
            self.diagnostics.push(Diagnostic {
                message: format!("TypeckResultsBuilder: ExprId no reservado {:?}", id),
                span,
            });
            return;
        };
        if result.is_some() {
            self.diagnostics.push(Diagnostic {
                message: format!("TypeckResultsBuilder: ExprId completado dos veces {:?}", id),
                span,
            });
            return;
        }
        *result = Some(TypedExpression {
            id: ExprId {
                body: body_id,
                index: id.local,
            },
            span: *reserved_span,
            ty,
        });
    }

    pub(crate) fn finish(self) -> Result<TypeckResults, Vec<Diagnostic>> {
        let mut diagnostics = self.diagnostics;
        let mut bodies = BTreeMap::new();
        for (body_id, slots) in self.bodies {
            let mut expressions = Vec::with_capacity(slots.len());
            for slot in slots {
                match slot {
                    Some((_, Some(expression))) => expressions.push(expression),
                    Some((span, None)) => diagnostics.push(Diagnostic {
                        message: "TypeckResultsBuilder: expresión reservada no completada".to_owned(),
                        span,
                    }),
                    None => diagnostics.push(Diagnostic {
                        message: format!(
                            "TypeckResultsBuilder: hueco en la secuencia de {body_id:?}"
                        ),
                        span: Span::new(0, 0),
                    }),
                }
            }
            bodies.insert(body_id, BodyTypeckResults { expressions });
        }
        if diagnostics.is_empty() {
            Ok(TypeckResults {
                bodies,
                symbol_types: self.symbol_types,
                function_signatures: self.function_signatures,
            })
        } else {
            Err(diagnostics)
        }
    }
}
impl TypeckResults {
    /// Verify builder-produced results against HIR and the semantic model without
    /// rebuilding the result tables.
    pub fn verify_hir(
        &self,
        hir: &HirProgram,
        semantic: &SemanticModel,
    ) -> Result<(), Vec<Diagnostic>> {
        let mut diagnostics = Vec::new();
        let mut expected_body_count = 0usize;

        let semantic_types = semantic
            .symbol_types
            .iter()
            .map(|(symbol, ty)| (*symbol, *ty))
            .collect::<BTreeMap<_, _>>();
        if self.symbol_types != semantic_types {
            diagnostics.push(Diagnostic {
                message: "TypeckResults: tabla de tipos de símbolos divergente".to_owned(),
                span: Span::new(0, 0),
            });
        }
        let semantic_signatures = semantic
            .function_signatures
            .iter()
            .map(|(symbol, signature)| (*symbol, signature.clone()))
            .collect::<BTreeMap<_, _>>();
        if self.function_signatures != semantic_signatures {
            diagnostics.push(Diagnostic {
                message: "TypeckResults: tabla de firmas divergente".to_owned(),
                span: Span::new(0, 0),
            });
        }

        for function in &hir.functions {
            expected_body_count += 1;
            let body_id = BodyId::Function(function.symbol);
            let Some(expected_body) = self.body(body_id) else {
                diagnostics.push(Diagnostic {
                    message: format!(
                        "TypeckResults: falta el body de resultados para '{}'",
                        function.name
                    ),
                    span: function.span,
                });
                continue;
            };
            Self::verify_function_signature(function, semantic, &mut diagnostics);
            let mut body = None;
            let mut next_index = 0usize;
            for contract in function
                .preconditions
                .iter()
                .chain(function.postconditions.iter())
            {
                Self::verify_boolean_expression(contract, "contrato", &mut diagnostics);
                Self::collect_expression(
                    body_id,
                    contract,
                    &mut body,
                    &mut next_index,
                    Some(self),
                    semantic,
                    &mut diagnostics,
                );
            }
            Self::collect_block(
                body_id,
                &function.body,
                function.return_type,
                &mut body,
                &mut next_index,
                Some(self),
                semantic,
                &mut diagnostics,
            );
            if next_index != expected_body.expression_count() {
                diagnostics.push(Diagnostic {
                    message: format!(
                        "TypeckResults: el body {:?} contiene {} expresión(es), pero HIR contiene {}",
                        body_id,
                        expected_body.expression_count(),
                        next_index
                    ),
                    span: function.span,
                });
            }
        }

        if let Some(principal) = &hir.principal {
            expected_body_count += 1;
            let body_id = BodyId::Principal(0);
            let Some(expected_body) = self.body(body_id) else {
                diagnostics.push(Diagnostic {
                    message: "TypeckResults: falta el body de resultados principal".to_owned(),
                    span: principal.span,
                });
                return Err(diagnostics);
            };
            let mut body = None;
            let mut next_index = 0usize;
            Self::collect_block(
                body_id,
                principal,
                None,
                &mut body,
                &mut next_index,
                Some(self),
                semantic,
                &mut diagnostics,
            );
            if next_index != expected_body.expression_count() {
                diagnostics.push(Diagnostic {
                    message: format!(
                        "TypeckResults: el principal contiene {} expresión(es), pero HIR contiene {}",
                        expected_body.expression_count(),
                        next_index
                    ),
                    span: principal.span,
                });
            }
        }

        if self.body_count() != expected_body_count {
            diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: hay {} body(s), HIR requiere {}",
                    self.body_count(),
                    expected_body_count
                ),
                span: Span::new(0, 0),
            });
        }

        if diagnostics.is_empty() {
            Ok(())
        } else {
            Err(diagnostics)
        }
    }

    /// Build the canonical typed-expression index and independently verify the
    /// semantic guarantees carried by HIR before MIR lowering.
    pub fn from_hir(hir: &HirProgram, semantic: &SemanticModel) -> Result<Self, Vec<Diagnostic>> {
        let mut results = Self {
            bodies: BTreeMap::new(),
            symbol_types: semantic
                .symbol_types
                .iter()
                .map(|(symbol, ty)| (*symbol, *ty))
                .collect(),
            function_signatures: semantic
                .function_signatures
                .iter()
                .map(|(symbol, signature)| (*symbol, signature.clone()))
                .collect(),
        };
        let mut diagnostics = Vec::new();

        for function in &hir.functions {
            let body_id = BodyId::Function(function.symbol);
            if results.bodies.contains_key(&body_id) {
                diagnostics.push(Diagnostic {
                    message: format!("BodyId duplicado para la función '{}'", function.name),
                    span: function.span,
                });
                continue;
            }
            let mut body = Some(BodyTypeckResults::default());
            let mut next_index = 0usize;
            Self::verify_function_signature(function, semantic, &mut diagnostics);
            for contract in function
                .preconditions
                .iter()
                .chain(function.postconditions.iter())
            {
                Self::verify_boolean_expression(contract, "contrato", &mut diagnostics);
                Self::collect_expression(
                    body_id,
                    contract,
                    &mut body,
                    &mut next_index,
                    None,
                    semantic,
                    &mut diagnostics,
                );
            }
            Self::collect_block(
                body_id,
                &function.body,
                function.return_type,
                &mut body,
                &mut next_index,
                None,
                semantic,
                &mut diagnostics,
            );
            if let Some(body) = body {
                results.bodies.insert(body_id, body);
            }
        }

        if let Some(principal) = &hir.principal {
            let body_id = BodyId::Principal(0);
            let mut body = Some(BodyTypeckResults::default());
            let mut next_index = 0usize;
            Self::collect_block(
                body_id,
                principal,
                None,
                &mut body,
                &mut next_index,
                None,
                semantic,
                &mut diagnostics,
            );
            if let Some(body) = body {
                results.bodies.insert(body_id, body);
            }
        }

        if diagnostics.is_empty() {
            Ok(results)
        } else {
            Err(diagnostics)
        }
    }

    fn verify_function_signature(
        function: &HirFunction,
        semantic: &SemanticModel,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let Some(signature) = semantic.function_signature(function.symbol) else {
            diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: falta la firma semántica de '{}'",
                    function.name
                ),
                span: function.span,
            });
            return;
        };

        if signature.parameters.len() != function.parameters.len() {
            diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: cantidad de parámetros divergente en '{}'",
                    function.name
                ),
                span: function.span,
            });
        }

        for (parameter, expected) in function.parameters.iter().zip(&signature.parameters) {
            if parameter.ty != *expected {
                diagnostics.push(Diagnostic {
                    message: format!(
                        "TypeckResults: parámetro '{}' tiene tipo HIR {}, pero la firma declara {}",
                        parameter.name,
                        parameter.ty.name(),
                        expected.name()
                    ),
                    span: parameter.span,
                });
            }
            Self::verify_symbol_type(
                semantic,
                parameter.symbol,
                parameter.ty,
                parameter.span,
                "parámetro",
                diagnostics,
            );
        }

        if function.return_type != signature.return_type {
            diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: retorno HIR {:?} y retorno semántico {:?} no coinciden",
                    function.return_type, signature.return_type
                ),
                span: function.span,
            });
        }
    }

    fn verify_symbol_type(
        semantic: &SemanticModel,
        symbol: SymbolId,
        hir_type: Type,
        span: Span,
        context: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        match semantic.type_of_symbol(symbol) {
            Some(semantic_type) if semantic_type == hir_type => {}
            Some(semantic_type) => diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: tipo de {context} inconsistente para {symbol:?}: semantic {}, HIR {}",
                    semantic_type.name(),
                    hir_type.name()
                ),
                span,
            }),
            None => diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: falta el tipo semántico de {context} {symbol:?}"
                ),
                span,
            }),
        }
    }

    fn verify_boolean_expression(
        expression: &HirExpr,
        context: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        if expression.ty != Type::Bool && expression.ty != Type::Unknown {
            diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: {context} debe ser Booleano, no {}",
                    expression.ty.name()
                ),
                span: expression.span,
            });
        }
    }

    fn verify_operator_expression(expression: &HirExpr, diagnostics: &mut Vec<Diagnostic>) {
        match &expression.kind {
            HirExprKind::Unary { operator, operand } => {
                if expression.ty == Type::Unknown || operand.ty == Type::Unknown {
                    return;
                }
                let valid = match operator.as_str() {
                    "-" => {
                        operand
                            .ty
                            .numeric_type()
                            .is_some_and(crate::numeric::NumericType::supports_negation)
                            && expression.ty == operand.ty
                    }
                    "finito" => {
                        operand
                            .ty
                            .numeric_type()
                            .is_some_and(|numeric| numeric != crate::numeric::NumericType::Bool)
                            && expression.ty == Type::Bool
                    }
                    "abs" | "valor_absoluto" => operand.ty.numeric_type().is_some_and(|numeric| {
                        let expected = match numeric {
                            crate::numeric::NumericType::C64 => {
                                Type::from_numeric_type(crate::numeric::NumericType::F32)
                            }
                            crate::numeric::NumericType::C128 => {
                                Type::from_numeric_type(crate::numeric::NumericType::F64)
                            }
                            _ => operand.ty,
                        };
                        numeric.supports_arithmetic() && expression.ty == expected
                    }),
                    "sqrt" | "exp" | "ln" | "sin" | "cos" => {
                        operand.ty.numeric_type().is_some_and(|numeric| {
                            (numeric.is_float() || numeric.is_complex() || numeric.is_interval())
                                && expression.ty == operand.ty
                        })
                    }
                    "tan" | "sinh" | "cosh" | "tanh" | "conjugado" | "conj" => {
                        operand.ty.numeric_type().is_some_and(|numeric| {
                            (numeric.is_float() || numeric.is_complex())
                                && expression.ty == operand.ty
                        })
                    }
                    "cast" => operand
                        .ty
                        .numeric_type()
                        .zip(expression.ty.numeric_type())
                        .is_some_and(|(source, target)| {
                            source.conversion_to(target)
                                != crate::numeric::ConversionKind::Unsupported
                        }),
                    "!" => operand.ty == Type::Bool && expression.ty == Type::Bool,
                    _ => false,
                };
                if !valid {
                    diagnostics.push(Diagnostic {
                        message: "Typeck: operación unaria con tipos incompatibles".to_owned(),
                        span: expression.span,
                    });
                }
            }
            HirExprKind::Binary {
                left,
                operator,
                right,
            } => {
                if expression.ty == Type::Unknown
                    || left.ty == Type::Unknown
                    || right.ty == Type::Unknown
                {
                    return;
                }
                let valid = match operator.as_str() {
                    "complex" => match expression.ty.numeric_type() {
                        Some(crate::numeric::NumericType::C64) => {
                            left.ty.numeric_type() == Some(crate::numeric::NumericType::F32)
                                && right.ty.numeric_type() == Some(crate::numeric::NumericType::F32)
                        }
                        Some(crate::numeric::NumericType::C128) => {
                            left.ty.numeric_type() == Some(crate::numeric::NumericType::F64)
                                && right.ty.numeric_type() == Some(crate::numeric::NumericType::F64)
                        }
                        _ => false,
                    },
                    "interval"
                    | "interval_open"
                    | "interval_open_lower"
                    | "interval_open_upper" => match expression.ty.numeric_type() {
                        Some(crate::numeric::NumericType::Interval32) => {
                            left.ty.numeric_type() == Some(crate::numeric::NumericType::F32)
                                && right.ty.numeric_type() == Some(crate::numeric::NumericType::F32)
                        }
                        Some(crate::numeric::NumericType::Interval64) => {
                            left.ty.numeric_type() == Some(crate::numeric::NumericType::F64)
                                && right.ty.numeric_type() == Some(crate::numeric::NumericType::F64)
                        }
                        _ => false,
                    },
                    "rational" => {
                        left.ty.is_integer()
                            && right.ty.is_integer()
                            && expression.ty == Type::Numeric(crate::numeric::NumericType::Rational)
                    }
                    "+" if left.ty == Type::Text && right.ty == Type::Text => {
                        expression.ty == Type::Text
                    }
                    "+" | "-" | "*" | "/" | "//" | "%" | "**" => left
                        .ty
                        .numeric_type()
                        .zip(right.ty.numeric_type())
                        .filter(|(left, right)| {
                            left.supports_arithmetic() && right.supports_arithmetic()
                        })
                        .and_then(|(left, right)| left.promote(right).ok())
                        .filter(|promoted| promoted.supports_binary_operator(operator))
                        .is_some_and(|promoted| expression.ty == Type::from_numeric_type(promoted)),
                    "&" | "|" | "^" | "<<" | ">>" => {
                        left.ty.is_integer() && left.ty == right.ty && expression.ty == left.ty
                    }
                    "<" | "<=" | ">" | ">=" => left
                        .ty
                        .numeric_type()
                        .zip(right.ty.numeric_type())
                        .is_some_and(|(left, right)| {
                            left.supports_ordering()
                                && right.supports_ordering()
                                && left.promote(right).is_ok()
                                && expression.ty == Type::Bool
                        }),
                    "==" | "!=" => {
                        (left.ty == right.ty
                            || left
                                .ty
                                .numeric_type()
                                .zip(right.ty.numeric_type())
                                .is_some_and(|(left, right)| left.promote(right).is_ok()))
                            && left.ty != Type::Unknown
                            && expression.ty == Type::Bool
                    }
                    "y" | "o" => {
                        left.ty == Type::Bool
                            && right.ty == Type::Bool
                            && expression.ty == Type::Bool
                    }
                    _ => false,
                };
                if !valid {
                    diagnostics.push(Diagnostic {
                        message: "Typeck: operación binaria con tipos incompatibles".to_owned(),
                        span: expression.span,
                    });
                }
            }
            _ => {}
        }
    }

    fn collect_expression(
        body_id: BodyId,
        expression: &HirExpr,
        body: &mut Option<BodyTypeckResults>,
        next_index: &mut usize,
        expected_results: Option<&TypeckResults>,
        semantic: &SemanticModel,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let owner_matches = match (body_id, expression.id.owner) {
            (BodyId::Function(expected), HirOwnerId::Function(actual)) => expected == actual,
            (BodyId::Principal(0), HirOwnerId::Principal) => true,
            _ => false,
        };
        if !owner_matches {
            diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: ExprId {:?} pertenece a otro owner; esperado {body_id:?}",
                    expression.id
                ),
                span: expression.span,
            });
        }
        let index = expression.id.local;
        if usize::try_from(index).ok() != Some(*next_index) {
            diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: ExprId local {} no coincide con la posición esperada {}",
                    index, next_index
                ),
                span: expression.span,
            });
        }
        if let Some(results) = expected_results {
            let id = ExprId {
                body: body_id,
                index,
            };
            match results.expression(id) {
                Some(typed) if typed.span == expression.span && typed.ty == expression.ty => {}
                Some(_) => diagnostics.push(Diagnostic {
                    message: format!(
                        "TypeckResults: resultado divergente para expresión {:?}",
                        id
                    ),
                    span: expression.span,
                }),
                None => diagnostics.push(Diagnostic {
                    message: format!("TypeckResults: falta resultado para expresión {:?}", id),
                    span: expression.span,
                }),
            }
        }
        if let Some(next) = next_index.checked_add(1) {
            *next_index = next;
        } else {
            diagnostics.push(Diagnostic {
                message: "TypeckResults: contador de expresiones desbordado".to_owned(),
                span: expression.span,
            });
        }

        if expression.span.start > expression.span.end {
            diagnostics.push(Diagnostic {
                message: "TypeckResults: span de expresión invertido".to_owned(),
                span: expression.span,
            });
        }
        if expression.ty == Type::Unknown {
            diagnostics.push(Diagnostic {
                message: "TypeckResults: una expresión HIR conserva el tipo Unknown".to_owned(),
                span: expression.span,
            });
        }
        Self::verify_operator_expression(expression, diagnostics);

        match &expression.kind {
            HirExprKind::Local(symbol) => {
                Self::verify_symbol_type(
                    semantic,
                    *symbol,
                    expression.ty,
                    expression.span,
                    "referencia local",
                    diagnostics,
                );
            }
            HirExprKind::Call {
                function,
                arguments,
            } => match semantic.function_signature(*function) {
                Some(signature) => {
                    if signature.parameters.len() != arguments.len() {
                        diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: llamada a {function:?} con {} argumentos; la firma requiere {}",
                                arguments.len(),
                                signature.parameters.len()
                            ),
                            span: expression.span,
                        });
                    }
                    for (argument, expected) in arguments.iter().zip(&signature.parameters) {
                        if argument.ty != *expected && argument.ty != Type::Unknown {
                            diagnostics.push(Diagnostic {
                                message: format!(
                                    "TypeckResults: argumento de llamada tiene {}, se esperaba {}",
                                    argument.ty.name(),
                                    expected.name()
                                ),
                                span: argument.span,
                            });
                        }
                    }
                    if let Some(expected_return) = signature.return_type
                        && expression.ty != expected_return
                    {
                        diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: llamada produce {}, pero la firma devuelve {}",
                                expression.ty.name(),
                                expected_return.name()
                            ),
                            span: expression.span,
                        });
                    }
                }
                None => diagnostics.push(Diagnostic {
                    message: format!(
                        "TypeckResults: llamada a función sin firma semántica {function:?}"
                    ),
                    span: expression.span,
                }),
            },
            _ => {}
        }

        if let Some(body) = body.as_mut() {
            body.expressions.push(TypedExpression {
                id: ExprId {
                    body: body_id,
                    index,
                },
                span: expression.span,
                ty: expression.ty,
            });
        }

        match &expression.kind {
            HirExprKind::Quantized {
                raw,
                scale,
                zero_point,
                ..
            } => {
                Self::collect_expression(
                    body_id, raw, body, next_index, expected_results, semantic, diagnostics,
                );
                Self::collect_expression(
                    body_id, scale, body, next_index, expected_results, semantic, diagnostics,
                );
                Self::collect_expression(
                    body_id, zero_point, body, next_index, expected_results, semantic, diagnostics,
                );
            }
            HirExprKind::Call { arguments, .. } => {
                for argument in arguments {
                    Self::collect_expression(
                        body_id,
                        argument,
                        body,
                        next_index,
                        expected_results,
                        semantic,
                        diagnostics,
                    );
                }
            }
            HirExprKind::Unary { operand, .. } => Self::collect_expression(
                body_id, operand, body, next_index, expected_results, semantic, diagnostics,
            ),
            HirExprKind::Binary { left, right, .. } => {
                Self::collect_expression(
                    body_id, left, body, next_index, expected_results, semantic, diagnostics,
                );
                Self::collect_expression(
                    body_id, right, body, next_index, expected_results, semantic, diagnostics,
                );
            }
            HirExprKind::Integer(..)
            | HirExprKind::BigInteger(..)
            | HirExprKind::Decimal { .. }
            | HirExprKind::Float32(..)
            | HirExprKind::Float64(..)
            | HirExprKind::Text(..)
            | HirExprKind::Bool(..)
            | HirExprKind::Local(..)
            | HirExprKind::Result
            | HirExprKind::Error => {}
        }
    }

    fn collect_block(
        body_id: BodyId,
        block: &HirBlock,
        expected_return: Option<Type>,
        body: &mut Option<BodyTypeckResults>,
        next_index: &mut usize,
        expected_results: Option<&TypeckResults>,
        semantic: &SemanticModel,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        for statement in &block.statements {
            match statement {
                HirStatement::Let {
                    symbol,
                    ty,
                    value,
                    span,
                    ..
                } => {
                    Self::verify_symbol_type(
                        semantic, *symbol, *ty, *span, "declaración local", diagnostics,
                    );
                    if value.ty != *ty && value.ty != Type::Unknown {
                        diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: inicializador {} incompatible con {}",
                                value.ty.name(),
                                ty.name()
                            ),
                            span: value.span,
                        });
                    }
                    Self::collect_expression(
                        body_id, value, body, next_index, expected_results, semantic, diagnostics,
                    );
                }
                HirStatement::Declare { symbol, ty, span } => {
                    Self::verify_symbol_type(
                        semantic, *symbol, *ty, *span, "declaración sin inicializar", diagnostics,
                    );
                }
                HirStatement::Assign {
                    target,
                    value,
                    span,
                } => {
                    match semantic.type_of_symbol(*target) {
                        Some(expected) if value.ty != expected && value.ty != Type::Unknown => {
                            diagnostics.push(Diagnostic {
                                message: format!(
                                    "TypeckResults: asignación de {} a símbolo {} de tipo {}",
                                    value.ty.name(),
                                    target.0,
                                    expected.name()
                                ),
                                span: *span,
                            });
                        }
                        Some(_) => {}
                        None => diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: falta el tipo semántico del destino de asignación {target:?}"
                            ),
                            span: *span,
                        }),
                    }
                    Self::collect_expression(
                        body_id, value, body, next_index, expected_results, semantic, diagnostics,
                    );
                }
                HirStatement::Return { value, span } => {
                    if let (Some(value), Some(expected)) = (value, expected_return)
                        && value.ty != expected
                        && value.ty != Type::Unknown
                    {
                        diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: retorno {} incompatible con {}",
                                value.ty.name(),
                                expected.name()
                            ),
                            span: value.span,
                        });
                    }
                    if let Some(value) = value {
                        Self::collect_expression(
                            body_id, value, body, next_index, expected_results, semantic, diagnostics,
                        );
                    } else if expected_return.is_some_and(|ty| ty != Type::Unit) {
                        diagnostics.push(Diagnostic {
                            message: "TypeckResults: falta el valor de retorno requerido".to_owned(),
                            span: *span,
                        });
                    }
                }
                HirStatement::If {
                    condition,
                    then_branch,
                    else_if_branches,
                    else_branch,
                    ..
                } => {
                    Self::verify_boolean_expression(condition, "condición si", diagnostics);
                    Self::collect_expression(
                        body_id, condition, body, next_index, expected_results, semantic, diagnostics,
                    );
                    Self::collect_block(
                        body_id,
                        then_branch,
                        expected_return,
                        body,
                        next_index,
                        expected_results,
                        semantic,
                        diagnostics,
                    );
                    for (condition, branch) in else_if_branches {
                        Self::verify_boolean_expression(
                            condition,
                            "condición sino si",
                            diagnostics,
                        );
                        Self::collect_expression(
                            body_id, condition, body, next_index, expected_results, semantic, diagnostics,
                        );
                        Self::collect_block(
                            body_id,
                            branch,
                            expected_return,
                            body,
                            next_index,
                            expected_results,
                            semantic,
                            diagnostics,
                        );
                    }
                    if let Some(branch) = else_branch {
                        Self::collect_block(
                            body_id,
                            branch,
                            expected_return,
                            body,
                            next_index,
                            expected_results,
                            semantic,
                            diagnostics,
                        );
                    }
                }
                HirStatement::While {
                    condition,
                    body: loop_body,
                    ..
                } => {
                    Self::verify_boolean_expression(condition, "condición mientras", diagnostics);
                    Self::collect_expression(
                        body_id, condition, body, next_index, expected_results, semantic, diagnostics,
                    );
                    Self::collect_block(
                        body_id,
                        loop_body,
                        expected_return,
                        body,
                        next_index,
                        expected_results,
                        semantic,
                        diagnostics,
                    );
                }
                HirStatement::Break { .. } | HirStatement::Continue { .. } => {}
            }
        }
    }

    pub fn body(&self, id: BodyId) -> Option<&BodyTypeckResults> {
        self.bodies.get(&id)
    }

    pub fn expression(&self, id: ExprId) -> Option<&TypedExpression> {
        self.bodies
            .get(&id.body)?
            .expressions
            .get(id.index as usize)
            .filter(|expression| expression.id == id)
    }

    pub fn expression_type(&self, id: ExprId) -> Option<Type> {
        self.expression(id).map(|expression| expression.ty)
    }

    pub fn type_of_symbol(&self, symbol: SymbolId) -> Option<Type> {
        self.symbol_types.get(&symbol).copied()
    }

    pub fn function_signature(&self, symbol: SymbolId) -> Option<&FunctionSignature> {
        self.function_signatures.get(&symbol)
    }

    pub fn body_count(&self) -> usize {
        self.bodies.len()
    }

    pub fn expression_count(&self) -> usize {
        self.bodies
            .values()
            .map(BodyTypeckResults::expression_count)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::{BodyId, TypeckResults};
    use crate::hir::{
        lower_program_with_semantic_model, lower_program_with_semantic_model_and_typeck,
    };
    use crate::program::parse_program;
    use crate::semantic::analyze_with_results;
    use crate::symbols::resolve;
    use crate::types::Type;

    fn analyzed() -> (crate::hir::HirProgram, crate::semantic::SemanticModel) {
        let source = "funcion doble(x: Entero64) -> Entero64:\n    let producto = x * 2\n    retornar producto\n\nprincipal:\n    let z = doble(3)\n";
        let (program, parse_errors) = parse_program(source);
        assert!(parse_errors.is_empty(), "{parse_errors:#?}");
        let resolution = resolve(&program);
        assert!(
            resolution.diagnostics.is_empty(),
            "{:#?}",
            resolution.diagnostics
        );
        let (semantic, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let hir = lower_program_with_semantic_model(&program, &semantic).expect("valid HIR");
        (hir, semantic)
    }

    #[test]
    fn lowering_emits_typeck_results_and_verifies_them_without_rebuilding() {
        let source = "funcion doble(x: Entero64) -> Entero64:\n    let producto = x * 2\n    retornar producto\n\nprincipal:\n    let z = doble(3)\n";
        let (program, parse_errors) = parse_program(source);
        assert!(parse_errors.is_empty(), "{parse_errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
        let (semantic, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");

        let (hir, produced) =
            lower_program_with_semantic_model_and_typeck(&program, &semantic)
                .expect("lowering should produce TypeckResults");
        produced
            .verify_hir(&hir, &semantic)
            .expect("builder results should satisfy the independent verifier");

        let compatibility = TypeckResults::from_hir(&hir, &semantic)
            .expect("legacy HIR index should agree");
        assert_eq!(produced.body_count(), compatibility.body_count());
        assert_eq!(produced.expression_count(), compatibility.expression_count());
        let function = &hir.functions[0];
        assert_eq!(
            produced
                .body(BodyId::Function(function.symbol))
                .expect("produced function results")
                .expressions(),
            compatibility
                .body(BodyId::Function(function.symbol))
                .expect("compatibility function results")
                .expressions()
        );
        assert_eq!(
            produced
                .body(BodyId::Principal(0))
                .expect("produced principal results")
                .expressions(),
            compatibility
                .body(BodyId::Principal(0))
                .expect("compatibility principal results")
                .expressions()
        );
    }

    #[test]
    fn negative_integer_literal_uses_distinct_ids_for_synthetic_operand() {
        let source = "funcion negativo() -> Entero64:\n    retornar -1\n";
        let (program, parse_errors) = parse_program(source);
        assert!(parse_errors.is_empty(), "{parse_errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
        let (semantic, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");

        let (hir, results) =
            lower_program_with_semantic_model_and_typeck(&program, &semantic)
                .expect("negative literal should produce typed results");
        let function = &hir.functions[0];
        let crate::hir::HirStatement::Return {
            value: Some(expression),
            ..
        } = &function.body.statements[0]
        else {
            panic!("expected return expression");
        };
        let crate::hir::HirExprKind::Unary { operand, .. } = &expression.kind else {
            panic!("expected unary negation");
        };
        assert_eq!(expression.id.local, 0);
        assert_eq!(operand.id.local, 1);
        assert_ne!(expression.id, operand.id);
        let body = results
            .body(BodyId::Function(function.symbol))
            .expect("function typeck body");
        assert_eq!(body.expression_count(), 2);
        assert_eq!(body.expressions()[0].id.index, 0);
        assert_eq!(body.expressions()[1].id.index, 1);
        results
            .verify_hir(&hir, &semantic)
            .expect("synthetic operand identity must verify");
    }

    #[test]
    fn indexes_typed_expressions_per_body_and_preserves_symbol_types() {
        let (hir, semantic) = analyzed();
        let results = TypeckResults::from_hir(&hir, &semantic).expect("valid TypeckResults");
        assert_eq!(results.body_count(), 2);
        assert_eq!(results.expression_count(), 6);

        let function = hir.functions.first().expect("function");
        let body = results
            .body(BodyId::Function(function.symbol))
            .expect("function body results");
        assert!(!body.expressions().is_empty());
        let first = body.expressions()[0];
        assert_eq!(first.id.index, 0);
        for (index, expression) in body.expressions().iter().enumerate() {
            assert_eq!(expression.id.body, BodyId::Function(function.symbol));
            assert_eq!(expression.id.index, index as u32);
        }
        let principal = results
            .body(BodyId::Principal(0))
            .expect("principal body results");
        for (index, expression) in principal.expressions().iter().enumerate() {
            assert_eq!(expression.id.body, BodyId::Principal(0));
            assert_eq!(expression.id.index, index as u32);
        }
        assert_eq!(results.expression_type(first.id), Some(first.ty));
        assert_eq!(
            results.type_of_symbol(function.parameters[0].symbol),
            Some(Type::Integer {
                bits: 64,
                signed: true,
            })
        );
        assert!(results.function_signature(function.symbol).is_some());
    }

    #[test]
    fn rejects_binary_operator_type_corruption_independently_of_hir_validation() {
        let (mut hir, semantic) = analyzed();
        let crate::hir::HirStatement::Let { value, .. } = hir.functions[0]
            .body
            .statements
            .first_mut()
            .expect("local declaration")
        else {
            panic!("expected local declaration");
        };
        value.ty = Type::Bool;

        let errors = TypeckResults::from_hir(&hir, &semantic).expect_err("invalid binary typing");
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("operación binaria")),
            "{errors:#?}"
        );
    }

    #[test]
    fn rejects_unary_operator_type_corruption_independently_of_hir_validation() {
        let source =
            "funcion negar(x: Entero64) -> Entero64:\n    let valor = -x\n    retornar valor\n";
        let (program, parse_errors) = parse_program(source);
        assert!(parse_errors.is_empty(), "{parse_errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
        let (semantic, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let mut hir = lower_program_with_semantic_model(&program, &semantic).expect("valid HIR");
        let crate::hir::HirStatement::Let { value, .. } = hir.functions[0]
            .body
            .statements
            .first_mut()
            .expect("local declaration")
        else {
            panic!("expected local declaration");
        };
        let crate::hir::HirExprKind::Unary { operator, .. } = &mut value.kind else {
            panic!("expected unary expression");
        };
        *operator = "!".to_owned();
        value.ty = Type::Bool;

        let errors = TypeckResults::from_hir(&hir, &semantic).expect_err("invalid unary typing");
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("operación unaria")),
            "{errors:#?}"
        );
    }

    #[test]
    fn rejects_missing_semantic_type_for_assignment_target() {
        let source = "principal:\n    var x: Entero64 = 1\n    x = 2\n";
        let (program, parse_errors) = parse_program(source);
        assert!(parse_errors.is_empty(), "{parse_errors:#?}");
        let resolution = resolve(&program);
        assert!(
            resolution.diagnostics.is_empty(),
            "{:#?}",
            resolution.diagnostics
        );
        let (mut semantic, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let hir = lower_program_with_semantic_model(&program, &semantic).expect("valid HIR");
        let crate::hir::HirStatement::Assign { target, .. } = hir
            .principal
            .as_ref()
            .expect("principal")
            .statements
            .last()
            .expect("assignment")
        else {
            panic!("expected assignment");
        };
        semantic.symbol_types.remove(target);

        let errors = TypeckResults::from_hir(&hir, &semantic).expect_err("missing target type");
        assert!(errors.iter().any(|error| {
            error
                .message
                .contains("falta el tipo semántico del destino de asignación")
        }));
    }

    #[test]
    fn rejects_missing_or_divergent_function_return_type_metadata() {
        let (mut hir, semantic) = analyzed();
        hir.functions[0].return_type = None;

        let errors = TypeckResults::from_hir(&hir, &semantic).expect_err("return mismatch");
        assert!(errors.iter().any(|error| {
            error
                .message
                .contains("retorno HIR None y retorno semántico")
        }));
    }

    #[test]
    fn rejects_hir_when_a_local_type_diverges_from_semantic_results() {
        let (mut hir, semantic) = analyzed();
        let statement = hir.functions[0].body.statements.first_mut().expect("local");
        let crate::hir::HirStatement::Let { ty, .. } = statement else {
            panic!("expected local declaration");
        };
        *ty = Type::Bool;

        let errors = TypeckResults::from_hir(&hir, &semantic).expect_err("type mismatch");
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("tipo de declaración local"))
        );
    }
}
