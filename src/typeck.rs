//! Per-body type-checking results and an independent typed-HIR boundary verifier.
//!
//! Expression IDs are assigned during HIR lowering and are owner-local.
//! They are compilation-local, not persistent identities across source edits.

use std::collections::BTreeMap;

pub use crate::hir::{BodyId, ExprId};
use crate::hir::{HirBlock, HirExpr, HirExprKind, HirFunction, HirProgram, HirStatement};
use crate::semantic::{FunctionSignature, SemanticModel};
use crate::symbols::SymbolId;
use crate::types::Type;
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperatorKind {
    Add,
    Subtract,
    Multiply,
    Divide,
    FloorDivide,
    Remainder,
    Power,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
    LogicalAnd,
    LogicalOr,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Negate,
    LogicalNot,
    Cast,
    Rational,
    Finite,
    Absolute,
    SquareRoot,
    Exponential,
    NaturalLog,
    Sine,
    Cosine,
    Tangent,
    HyperbolicSine,
    HyperbolicCosine,
    HyperbolicTangent,
    Conjugate,
    ComplexConstructor,
    IntervalConstructor,
    IntervalOpenConstructor,
    IntervalOpenLowerConstructor,
    IntervalOpenUpperConstructor,
}

impl OperatorKind {
    fn from_unary_name(name: &str) -> Option<Self> {
        Some(match name {
            "-" => Self::Negate,
            "!" => Self::LogicalNot,
            "cast" => Self::Cast,
            "finito" => Self::Finite,
            "abs" => Self::Absolute,
            "sqrt" => Self::SquareRoot,
            "exp" => Self::Exponential,
            "ln" => Self::NaturalLog,
            "sin" => Self::Sine,
            "cos" => Self::Cosine,
            "tan" => Self::Tangent,
            "sinh" => Self::HyperbolicSine,
            "cosh" => Self::HyperbolicCosine,
            "tanh" => Self::HyperbolicTangent,
            "conjugado" | "conj" => Self::Conjugate,
            _ => return None,
        })
    }

    fn from_binary_name(name: &str) -> Option<Self> {
        Some(match name {
            "+" => Self::Add,
            "-" => Self::Subtract,
            "*" => Self::Multiply,
            "/" => Self::Divide,
            "//" => Self::FloorDivide,
            "%" => Self::Remainder,
            "**" => Self::Power,
            "&" => Self::BitAnd,
            "|" => Self::BitOr,
            "^" => Self::BitXor,
            "<<" => Self::ShiftLeft,
            ">>" => Self::ShiftRight,
            "y" => Self::LogicalAnd,
            "o" => Self::LogicalOr,
            "==" => Self::Equal,
            "!=" => Self::NotEqual,
            "<" => Self::Less,
            "<=" => Self::LessEqual,
            ">" => Self::Greater,
            ">=" => Self::GreaterEqual,
            "rational" => Self::Rational,
            "complex" => Self::ComplexConstructor,
            "interval" => Self::IntervalConstructor,
            "interval_open" => Self::IntervalOpenConstructor,
            "interval_open_lower" => Self::IntervalOpenLowerConstructor,
            "interval_open_upper" => Self::IntervalOpenUpperConstructor,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpressionResolution {
    Value,
    Call { function: SymbolId },
    Unary { operator: Option<OperatorKind>, operand_type: Type },
    Binary {
        operator: Option<OperatorKind>,
        left_type: Type,
        right_type: Type,
    },
}

impl ExpressionResolution {
    pub(crate) fn from_hir(expression: &HirExpr) -> Self {
        match &expression.kind {
            HirExprKind::Call { function, .. } => Self::Call {
                function: *function,
            },
            HirExprKind::Unary { operator, operand } => Self::Unary {
                operator: OperatorKind::from_unary_name(operator),
                operand_type: operand.ty,
            },
            HirExprKind::Binary {
                left,
                operator,
                right,
            } => Self::Binary {
                operator: OperatorKind::from_binary_name(operator),
                left_type: left.ty,
                right_type: right.ty,
            },
            _ => Self::Value,
        }
    }

    fn is_invalid_operator(self) -> bool {
        matches!(
            self,
            Self::Unary { operator: None, .. } | Self::Binary { operator: None, .. }
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedExpression {
    pub id: ExprId,
    pub span: Span,
    pub ty: Type,
    pub resolution: ExpressionResolution,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeckResults {
    bodies: BTreeMap<BodyId, BodyTypeckResults>,
    symbol_types: BTreeMap<SymbolId, Type>,
    function_signatures: BTreeMap<SymbolId, FunctionSignature>,
}

impl TypeckResults {
    pub(crate) fn from_lowering(
        hir: &HirProgram,
        semantic: &SemanticModel,
        typed_expressions: BTreeMap<BodyId, Vec<TypedExpression>>,
    ) -> Result<Self, Vec<Diagnostic>> {
        let emitted = Self {
            bodies: typed_expressions
                .into_iter()
                .map(|(id, expressions)| (id, BodyTypeckResults { expressions }))
                .collect(),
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
        let verified = Self::verify_hir(hir, semantic)?;
        if emitted.bodies != verified.bodies {
            return Err(vec![Diagnostic {
                message: "Typeck: los hechos emitidos durante HIR lowering no coinciden con la verificación independiente"
                    .to_owned(),
                span: Span::new(0, 0),
            }]);
        }
        Ok(emitted)
    }

    /// Independently verify HIR and construct the expected expression-fact table.
    pub fn verify_hir(hir: &HirProgram, semantic: &SemanticModel) -> Result<Self, Vec<Diagnostic>> {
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

            let mut body = BodyTypeckResults::default();
            Self::verify_function_signature(function, semantic, &mut diagnostics);
            for contract in function
                .preconditions
                .iter()
                .chain(function.postconditions.iter())
            {
                Self::verify_boolean_expression(contract, "contrato", &mut diagnostics);
                Self::collect_expression(body_id, contract, &mut body, semantic, &mut diagnostics);
            }
            Self::collect_block(
                body_id,
                &function.body,
                function.return_type,
                &mut body,
                semantic,
                &mut diagnostics,
            );
            results.bodies.insert(body_id, body);
        }

        if let Some(principal) = &hir.principal {
            let body_id = BodyId::Principal(0);
            let mut body = BodyTypeckResults::default();
            Self::collect_block(
                body_id,
                principal,
                None,
                &mut body,
                semantic,
                &mut diagnostics,
            );
            results.bodies.insert(body_id, body);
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
            if parameter.ty.is_recovery_or_unresolved() || matches!(parameter.ty, Type::Dynamic) {
                diagnostics.push(Diagnostic {
                    message: format!(
                        "TypeckResults: tipo no concreto en parámetro '{}'",
                        parameter.name
                    ),
                    span: parameter.span,
                });
            }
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

        if function.return_type.is_some_and(|return_type| {
            return_type.is_recovery_or_unresolved() || matches!(return_type, Type::Dynamic)
        }) {
            diagnostics.push(Diagnostic {
                message: "TypeckResults: tipo de retorno no concreto en HIR".to_owned(),
                span: function.span,
            });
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
        if hir_type.is_recovery_or_unresolved() || matches!(hir_type, Type::Dynamic) {
            diagnostics.push(Diagnostic {
                message: format!("TypeckResults: tipo no concreto para {context} {symbol:?}"),
                span,
            });
        }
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
        if expression.ty != Type::Bool && !expression.ty.is_recovery_or_unresolved() {
            diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: {context} debe ser Booleano, no {}",
                    expression.ty.name()
                ),
                span: expression.span,
            });
        }
    }

    fn collect_expression(
        body_id: BodyId,
        expression: &HirExpr,
        body: &mut BodyTypeckResults,
        semantic: &SemanticModel,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        if expression.id.body != body_id
            || expression.id.index as usize != body.expressions.len()
        {
            diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: ExprId {:?} fuera de secuencia para body {:?}; índice esperado {}",
                    expression.id,
                    body_id,
                    body.expressions.len()
                ),
                span: expression.span,
            });
        }
        if expression.span.start > expression.span.end {
            diagnostics.push(Diagnostic {
                message: "TypeckResults: span de expresión invertido".to_owned(),
                span: expression.span,
            });
        }
        match expression.ty {
            Type::Error => diagnostics.push(Diagnostic {
                message: "TypeckResults: una expresión HIR conserva ErrorType".to_owned(),
                span: expression.span,
            }),
            Type::InferVar(id) => diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: la variable de inferencia ?T{} no se resolvió antes de HIR",
                    id.0
                ),
                span: expression.span,
            }),
            Type::Dynamic => diagnostics.push(Diagnostic {
                message: "TypeckResults: DynamicType no está permitido en HIR verificada".to_owned(),
                span: expression.span,
            }),
            _ => {}
        }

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
                        if argument.ty != *expected && !argument.ty.is_recovery_or_unresolved() {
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
                        && !expression.ty.is_recovery_or_unresolved()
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

        let resolution = ExpressionResolution::from_hir(expression);
        if resolution.is_invalid_operator() {
            diagnostics.push(Diagnostic {
                message: "TypeckResults: operador HIR sin descriptor canónico".to_owned(),
                span: expression.span,
            });
        }
        body.expressions.push(TypedExpression {
            id: expression.id,
            span: expression.span,
            ty: expression.ty,
            resolution,
        });

        match &expression.kind {
            HirExprKind::Quantized {
                raw,
                scale,
                zero_point,
                ..
            } => {
                Self::collect_expression(body_id, raw, body, semantic, diagnostics);
                Self::collect_expression(body_id, scale, body, semantic, diagnostics);
                Self::collect_expression(body_id, zero_point, body, semantic, diagnostics);
            }
            HirExprKind::Call { arguments, .. } => {
                for argument in arguments {
                    Self::collect_expression(body_id, argument, body, semantic, diagnostics);
                }
            }
            HirExprKind::Unary { operand, .. } => {
                Self::collect_expression(body_id, operand, body, semantic, diagnostics);
            }
            HirExprKind::Binary { left, right, .. } => {
                Self::collect_expression(body_id, left, body, semantic, diagnostics);
                Self::collect_expression(body_id, right, body, semantic, diagnostics);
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
        body: &mut BodyTypeckResults,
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
                        semantic,
                        *symbol,
                        *ty,
                        *span,
                        "declaración local",
                        diagnostics,
                    );
                    if value.ty != *ty && !value.ty.is_recovery_or_unresolved() {
                        diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: inicializador {} incompatible con {}",
                                value.ty.name(),
                                ty.name()
                            ),
                            span: value.span,
                        });
                    }
                    Self::collect_expression(body_id, value, body, semantic, diagnostics);
                }
                HirStatement::Declare { symbol, ty, span } => {
                    Self::verify_symbol_type(
                        semantic,
                        *symbol,
                        *ty,
                        *span,
                        "declaración sin inicializar",
                        diagnostics,
                    );
                }
                HirStatement::Assign {
                    target,
                    value,
                    span,
                } => {
                    match semantic.type_of_symbol(*target) {
                        Some(expected)
                            if value.ty != expected && !value.ty.is_recovery_or_unresolved() =>
                        {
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
                    Self::collect_expression(body_id, value, body, semantic, diagnostics);
                }
                HirStatement::Return { value, span } => {
                    if let (Some(value), Some(expected)) = (value, expected_return)
                        && value.ty != expected
                        && !value.ty.is_recovery_or_unresolved()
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
                        Self::collect_expression(body_id, value, body, semantic, diagnostics);
                    } else if expected_return.is_some_and(|ty| ty != Type::Unit) {
                        diagnostics.push(Diagnostic {
                            message: "TypeckResults: falta el valor de retorno requerido"
                                .to_owned(),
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
                    Self::collect_expression(body_id, condition, body, semantic, diagnostics);
                    Self::collect_block(
                        body_id,
                        then_branch,
                        expected_return,
                        body,
                        semantic,
                        diagnostics,
                    );
                    for (condition, branch) in else_if_branches {
                        Self::verify_boolean_expression(
                            condition,
                            "condición sino si",
                            diagnostics,
                        );
                        Self::collect_expression(body_id, condition, body, semantic, diagnostics);
                        Self::collect_block(
                            body_id,
                            branch,
                            expected_return,
                            body,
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
                    Self::collect_expression(body_id, condition, body, semantic, diagnostics);
                    Self::collect_block(
                        body_id,
                        loop_body,
                        expected_return,
                        body,
                        semantic,
                        diagnostics,
                    );
                }
                HirStatement::Break { .. } | HirStatement::Continue { .. } => {}
            }
        }
    }

    /// Compatibility entry point; new compilation flows should use facts emitted by lowering.
    pub fn from_hir(hir: &HirProgram, semantic: &SemanticModel) -> Result<Self, Vec<Diagnostic>> {
        Self::verify_hir(hir, semantic)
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
    use super::{BodyId, ExprId, ExpressionResolution, OperatorKind, TypeckResults};
    use crate::hir::{lower_program_with_semantic_model, lower_program_with_typeck_results};
    use crate::program::parse_program;
    use crate::semantic::analyze_with_results;
    use crate::symbols::resolve;
    use crate::types::{InferVarId, Type};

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
        let first = &body.expressions()[0];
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
    fn lowering_emits_typeck_facts_and_verifier_confirms_them() {
        let source = "funcion doble(x: Entero64) -> Entero64:\n    retornar x * 2\n\nprincipal:\n    let y = doble(4)\n";
        let (program, parse_errors) = parse_program(source);
        assert!(parse_errors.is_empty(), "{parse_errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.diagnostics.is_empty(), "{:#?}", resolution.diagnostics);
        let (semantic, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");

        let (hir, emitted) =
            lower_program_with_typeck_results(&program, &semantic).expect("lowering emits Typeck");
        let verified = TypeckResults::verify_hir(&hir, &semantic).expect("independent verifier");
        assert_eq!(emitted.body_count(), verified.body_count());
        assert_eq!(emitted.expression_count(), verified.expression_count());
        let function = hir.functions.first().expect("function");
        let body_id = BodyId::Function(function.symbol);
        let emitted_body = emitted.body(body_id).expect("emitted function facts");
        let verified_body = verified.body(body_id).expect("verified function facts");
        assert_eq!(emitted_body.expressions(), verified_body.expressions());
        assert!(emitted_body.expressions().iter().any(|expression| {
            matches!(
                &expression.resolution,
                ExpressionResolution::Binary { operator: Some(OperatorKind::Multiply), .. }
            )
        }));
        let principal = emitted
            .body(BodyId::Principal(0))
            .expect("principal facts");
        assert!(principal.expressions().iter().any(|expression| {
            matches!(
                &expression.resolution,
                ExpressionResolution::Call { function: target } if *target == function.symbol
            )
        }));
    }

    #[test]
    fn negative_minimum_integer_literals_assign_ids_to_synthetic_nodes() {
        let source = "funcion minimo() -> Entero8:\n    retornar -128\n\nprincipal:\n    let valor = minimo()\n";
        let (program, parse_errors) = parse_program(source);
        assert!(parse_errors.is_empty(), "{parse_errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.diagnostics.is_empty(), "{:#?}", resolution.diagnostics);
        let (semantic, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let (hir, results) =
            lower_program_with_typeck_results(&program, &semantic).expect("negative minimum");

        let function = hir.functions.first().expect("function");
        let body = results
            .body(BodyId::Function(function.symbol))
            .expect("function Typeck body");
        assert_eq!(body.expressions().len(), 2);
        assert_eq!(body.expressions()[0].id.index, 0);
        assert_eq!(body.expressions()[1].id.index, 1);
        assert!(matches!(
            body.expressions()[0].resolution,
            ExpressionResolution::Unary {
                operator: Some(OperatorKind::Negate),
                ..
            }
        ));
        assert_eq!(
            body.expressions()[1].resolution,
            ExpressionResolution::Value
        );
    }

    #[test]
    fn canonical_operator_descriptors_cover_scientific_builtins() {
        let source = "funcion es_valido(x: Real64) -> Booleano:\n    let negado = -x\n    retornar finito(abs(negado))\n\nprincipal:\n    let rango = Intervalo64(0.0, 1.0)\n    let complejo = Complejo128(1.0, 2.0)\n    let valido = es_valido(3.0)\n";
        let (program, parse_errors) = parse_program(source);
        assert!(parse_errors.is_empty(), "{parse_errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.diagnostics.is_empty(), "{:#?}", resolution.diagnostics);
        let (semantic, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let (hir, results) =
            lower_program_with_typeck_results(&program, &semantic).expect("scientific Typeck");

        let function = hir.functions.first().expect("function");
        let all = results
            .body(BodyId::Function(function.symbol))
            .into_iter()
            .flat_map(|body| body.expressions().iter())
            .chain(
                results
                    .body(BodyId::Principal(0))
                    .into_iter()
                    .flat_map(|body| body.expressions().iter()),
            )
            .map(|expression| expression.resolution)
            .collect::<Vec<_>>();
        assert!(all.iter().any(|resolution| {
            matches!(
                resolution,
                ExpressionResolution::Unary {
                    operator: Some(OperatorKind::Negate),
                    ..
                }
            )
        }));
        assert!(all.iter().any(|resolution| {
            matches!(
                resolution,
                ExpressionResolution::Unary {
                    operator: Some(OperatorKind::Finite),
                    ..
                }
            )
        }));
        assert!(all.iter().any(|resolution| {
            matches!(
                resolution,
                ExpressionResolution::Unary {
                    operator: Some(OperatorKind::Absolute),
                    ..
                }
            )
        }));
        assert!(all.iter().any(|resolution| {
            matches!(
                resolution,
                ExpressionResolution::Binary {
                    operator: Some(OperatorKind::IntervalConstructor),
                    ..
                }
            )
        }));
        assert!(all.iter().any(|resolution| {
            matches!(
                resolution,
                ExpressionResolution::Binary {
                    operator: Some(OperatorKind::ComplexConstructor),
                    ..
                }
            )
        }));
    }

    #[test]
    fn expression_ids_are_owner_local_and_deterministic() {
        let (hir, semantic) = analyzed();
        let results = TypeckResults::from_hir(&hir, &semantic).expect("valid TypeckResults");
        let function = hir.functions.first().expect("function");
        let function_body = results
            .body(BodyId::Function(function.symbol))
            .expect("function body");
        for (index, expression) in function_body.expressions().iter().enumerate() {
            assert_eq!(expression.id.body, BodyId::Function(function.symbol));
            assert_eq!(expression.id.index as usize, index);
        }
        let principal = results
            .body(BodyId::Principal(0))
            .expect("principal body");
        for (index, expression) in principal.expressions().iter().enumerate() {
            assert_eq!(expression.id.body, BodyId::Principal(0));
            assert_eq!(expression.id.index as usize, index);
        }

        let (same_hir, same_semantic) = analyzed();
        let same_results =
            TypeckResults::from_hir(&same_hir, &same_semantic).expect("repeatable results");
        let repeated = same_results
            .body(BodyId::Function(function.symbol))
            .expect("repeated function body");
        assert_eq!(
            function_body
                .expressions()
                .iter()
                .map(|expression| expression.id)
                .collect::<Vec<_>>(),
            repeated
                .expressions()
                .iter()
                .map(|expression| expression.id)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn separate_functions_have_disjoint_owner_local_expression_ids() {
        let source = "funcion primero(x: Entero64) -> Entero64:\n    retornar x + 1\n\nfuncion segundo(y: Entero64) -> Entero64:\n    retornar y * 2\n\nprincipal:\n    let total = primero(segundo(3))\n";
        let (program, parse_errors) = parse_program(source);
        assert!(parse_errors.is_empty(), "{parse_errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.diagnostics.is_empty(), "{:#?}", resolution.diagnostics);
        let (semantic, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let (hir, results) =
            lower_program_with_typeck_results(&program, &semantic).expect("Typeck facts");
        assert_eq!(hir.functions.len(), 2);

        let first = results
            .body(BodyId::Function(hir.functions[0].symbol))
            .expect("first body");
        let second = results
            .body(BodyId::Function(hir.functions[1].symbol))
            .expect("second body");
        assert_eq!(first.expressions()[0].id.index, 0);
        assert_eq!(second.expressions()[0].id.index, 0);
        assert_ne!(first.expressions()[0].id.body, second.expressions()[0].id.body);
    }

    #[test]
    fn rejects_expression_ids_from_another_body_or_wrong_order() {
        let (mut hir, semantic) = analyzed();
        let function = hir.functions.first_mut().expect("function");
        let crate::hir::HirStatement::Let { value, .. } =
            function.body.statements.first_mut().expect("local")
        else {
            panic!("expected local declaration");
        };
        value.id = ExprId {
            body: BodyId::Principal(0),
            index: 0,
        };

        let errors = TypeckResults::from_hir(&hir, &semantic).expect_err("invalid ExprId");
        assert!(errors.iter().any(|error| {
            error.message.contains("ExprId") && error.message.contains("fuera de secuencia")
        }));
    }

    #[test]
    fn rejects_error_inference_and_dynamic_types_at_hir_boundary() {
        let (hir, semantic) = analyzed();
        let function_symbol = hir.functions.first().expect("function").symbol;
        for invalid_type in [
            Type::Error,
            Type::InferVar(InferVarId(19)),
            Type::Dynamic,
        ] {
            let mut invalid_hir = hir.clone();
            let function = invalid_hir.functions.first_mut().expect("function");
            let crate::hir::HirStatement::Let { value, .. } =
                function.body.statements.first_mut().expect("local")
            else {
                panic!("expected local declaration");
            };
            value.ty = invalid_type;
            let errors = TypeckResults::verify_hir(&invalid_hir, &semantic)
                .expect_err("non-concrete type must not enter HIR");
            assert!(!errors.is_empty(), "type state {invalid_type:?} was accepted");
        }
        assert!(semantic.function_signature(function_symbol).is_some());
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
