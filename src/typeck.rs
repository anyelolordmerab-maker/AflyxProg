//! Per-body type-checking results and an independent typed-HIR boundary verifier.
//!
//! Expression IDs are deterministic within one body for an unchanged HIR traversal.
//! They are compilation-local, not persistent identities across source edits.

use std::collections::BTreeMap;

use crate::hir::{
    HirBlock, HirExpr, HirExprId, HirExprKind, HirFunction, HirOwnerId, HirProgram, HirStatement,
};
use crate::semantic::{FunctionSignature, SemanticModel};
use crate::symbols::SymbolId;
use crate::type_engine::{TypeContext, TypeDefId, TypeDefinition, TypeId, TypeTerm};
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
pub enum UnaryOperator {
    Negate,
    IsFinite,
    AbsoluteValue,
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
    NumericCast,
    LogicalNot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOperator {
    ComplexConstructor,
    IntervalConstructor,
    OpenIntervalConstructor,
    OpenLowerIntervalConstructor,
    OpenUpperIntervalConstructor,
    RationalConstructor,
    Add,
    TextConcat,
    Subtract,
    Multiply,
    Divide,
    IntegerDivide,
    Remainder,
    Power,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
    LessThan,
    LessEqual,
    GreaterThan,
    GreaterEqual,
    Equal,
    NotEqual,
    LogicalAnd,
    LogicalOr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperandSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adjustment {
    NumericPromotion {
        operand: OperandSide,
        from: Type,
        to: Type,
        span: Span,
    },
    ExplicitNumericCast {
        from: Type,
        to: Type,
        kind: crate::numeric::ConversionKind,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallResolution {
    pub callee: SymbolId,
    pub signature: FunctionSignature,
    pub argument_types: Vec<Type>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperatorResolution {
    Unary {
        operator: UnaryOperator,
        operand_type: Type,
        result_type: Type,
    },
    Binary {
        operator: BinaryOperator,
        left_type: Type,
        right_type: Type,
        result_type: Type,
        common_type: Option<Type>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpressionResolution {
    Call(CallResolution),
    Operator(OperatorResolution),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedExpression {
    pub id: ExprId,
    pub span: Span,
    pub ty: Type,
    pub resolution: Option<ExpressionResolution>,
    pub adjustments: Vec<Adjustment>,
}

impl TypedExpression {
    fn from_hir(expression: &HirExpr, signature: Option<&FunctionSignature>) -> Self {
        let (resolution, adjustments) = resolve_expression(expression, signature);
        Self {
            id: ExprId {
                body: match expression.id.owner {
                    HirOwnerId::Function(symbol) => BodyId::Function(symbol),
                    HirOwnerId::Principal => BodyId::Principal(0),
                },
                index: expression.id.local,
            },
            span: expression.span,
            ty: expression.ty,
            resolution,
            adjustments,
        }
    }
}

fn unary_operator(operator: &str) -> Option<UnaryOperator> {
    Some(match operator {
        "-" => UnaryOperator::Negate,
        "finito" => UnaryOperator::IsFinite,
        "abs" | "valor_absoluto" => UnaryOperator::AbsoluteValue,
        "sqrt" => UnaryOperator::SquareRoot,
        "exp" => UnaryOperator::Exponential,
        "ln" => UnaryOperator::NaturalLog,
        "sin" => UnaryOperator::Sine,
        "cos" => UnaryOperator::Cosine,
        "tan" => UnaryOperator::Tangent,
        "sinh" => UnaryOperator::HyperbolicSine,
        "cosh" => UnaryOperator::HyperbolicCosine,
        "tanh" => UnaryOperator::HyperbolicTangent,
        "conjugado" | "conj" => UnaryOperator::Conjugate,
        "cast" => UnaryOperator::NumericCast,
        "!" => UnaryOperator::LogicalNot,
        _ => return None,
    })
}

fn binary_operator(operator: &str, left_type: Type, right_type: Type) -> Option<BinaryOperator> {
    Some(match operator {
        "complex" => BinaryOperator::ComplexConstructor,
        "interval" => BinaryOperator::IntervalConstructor,
        "interval_open" => BinaryOperator::OpenIntervalConstructor,
        "interval_open_lower" => BinaryOperator::OpenLowerIntervalConstructor,
        "interval_open_upper" => BinaryOperator::OpenUpperIntervalConstructor,
        "rational" => BinaryOperator::RationalConstructor,
        "+" if left_type == Type::Text && right_type == Type::Text => BinaryOperator::TextConcat,
        "+" => BinaryOperator::Add,
        "-" => BinaryOperator::Subtract,
        "*" => BinaryOperator::Multiply,
        "/" => BinaryOperator::Divide,
        "//" => BinaryOperator::IntegerDivide,
        "%" => BinaryOperator::Remainder,
        "**" => BinaryOperator::Power,
        "&" => BinaryOperator::BitAnd,
        "|" => BinaryOperator::BitOr,
        "^" => BinaryOperator::BitXor,
        "<<" => BinaryOperator::ShiftLeft,
        ">>" => BinaryOperator::ShiftRight,
        "<" => BinaryOperator::LessThan,
        "<=" => BinaryOperator::LessEqual,
        ">" => BinaryOperator::GreaterThan,
        ">=" => BinaryOperator::GreaterEqual,
        "==" => BinaryOperator::Equal,
        "!=" => BinaryOperator::NotEqual,
        "y" => BinaryOperator::LogicalAnd,
        "o" => BinaryOperator::LogicalOr,
        _ => return None,
    })
}

fn common_numeric_type(left: Type, right: Type) -> Option<Type> {
    left.numeric_type()
        .zip(right.numeric_type())
        .and_then(|(left, right)| left.promote(right).ok())
        .map(Type::from_numeric_type)
}

fn resolve_expression(
    expression: &HirExpr,
    signature: Option<&FunctionSignature>,
) -> (Option<ExpressionResolution>, Vec<Adjustment>) {
    match &expression.kind {
        HirExprKind::Call {
            function,
            arguments,
        } => {
            let resolution = signature.map(|signature| {
                ExpressionResolution::Call(CallResolution {
                    callee: *function,
                    signature: signature.clone(),
                    argument_types: arguments.iter().map(|argument| argument.ty).collect(),
                })
            });
            (resolution, Vec::new())
        }
        HirExprKind::Unary { operator, operand } => {
            let Some(operator_kind) = unary_operator(operator) else {
                return (None, Vec::new());
            };
            let mut adjustments = Vec::new();
            if operator_kind == UnaryOperator::NumericCast
                && let (Some(source), Some(target)) =
                    (operand.ty.numeric_type(), expression.ty.numeric_type())
            {
                let kind = source.conversion_to(target);
                if kind != crate::numeric::ConversionKind::Unsupported {
                    adjustments.push(Adjustment::ExplicitNumericCast {
                        from: operand.ty,
                        to: expression.ty,
                        kind,
                        span: operand.span,
                    });
                }
            }
            (
                Some(ExpressionResolution::Operator(OperatorResolution::Unary {
                    operator: operator_kind,
                    operand_type: operand.ty,
                    result_type: expression.ty,
                })),
                adjustments,
            )
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } => {
            let Some(operator_kind) = binary_operator(operator, left.ty, right.ty) else {
                return (None, Vec::new());
            };
            let common_type = match operator_kind {
                BinaryOperator::TextConcat => Some(Type::Text),
                BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr => Some(Type::Bool),
                BinaryOperator::BitAnd
                | BinaryOperator::BitOr
                | BinaryOperator::BitXor
                | BinaryOperator::ShiftLeft
                | BinaryOperator::ShiftRight => (left.ty == right.ty).then_some(left.ty),
                BinaryOperator::Equal | BinaryOperator::NotEqual if left.ty == right.ty => {
                    Some(left.ty)
                }
                BinaryOperator::RationalConstructor => None,
                _ => common_numeric_type(left.ty, right.ty),
            };
            let mut adjustments = Vec::new();
            if let Some(common_type) = common_type
                && common_type.numeric_type().is_some()
            {
                if left.ty != common_type {
                    adjustments.push(Adjustment::NumericPromotion {
                        operand: OperandSide::Left,
                        from: left.ty,
                        to: common_type,
                        span: left.span,
                    });
                }
                if right.ty != common_type {
                    adjustments.push(Adjustment::NumericPromotion {
                        operand: OperandSide::Right,
                        from: right.ty,
                        to: common_type,
                        span: right.span,
                    });
                }
            }
            (
                Some(ExpressionResolution::Operator(OperatorResolution::Binary {
                    operator: operator_kind,
                    left_type: left.ty,
                    right_type: right.ty,
                    result_type: expression.ty,
                    common_type,
                })),
                adjustments,
            )
        }
        _ => (None, Vec::new()),
    }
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
pub struct CanonicalFunctionTypeIds {
    pub parameters: Vec<TypeId>,
    pub return_type: Option<TypeId>,
    pub function_type: Option<TypeId>,
}

#[derive(Debug, Clone)]
pub struct TypeckResults {
    bodies: BTreeMap<BodyId, BodyTypeckResults>,
    symbol_types: BTreeMap<SymbolId, Type>,
    function_signatures: BTreeMap<SymbolId, FunctionSignature>,
    /// Canonical structural types used by later IR and backend phases.
    type_context: TypeContext,
    /// Canonical identities for resolved symbols.
    symbol_type_ids: BTreeMap<SymbolId, TypeId>,
    /// Canonical parameter/return identities for each function signature.
    function_type_ids: BTreeMap<SymbolId, CanonicalFunctionTypeIds>,
    /// Exact expression-to-type identity index, scoped by BodyId.
    expression_types: BTreeMap<ExprId, TypeId>,
}

#[derive(Debug, Clone)]
struct ExpressionSlot {
    span: Span,
    expression: Option<TypedExpression>,
}

#[derive(Debug)]
pub(crate) struct TypeckResultsBuilder {
    bodies: BTreeMap<BodyId, Vec<Option<ExpressionSlot>>>,
    symbol_types: BTreeMap<SymbolId, Type>,
    function_signatures: BTreeMap<SymbolId, FunctionSignature>,
    type_context: TypeContext,
    diagnostics: Vec<Diagnostic>,
}

impl TypeckResultsBuilder {
    pub(crate) fn new(semantic: &SemanticModel) -> Self {
        Self::with_type_context(semantic, TypeContext::new())
    }

    pub(crate) fn with_type_context(
        semantic: &SemanticModel,
        type_context: TypeContext,
    ) -> Self {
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
            type_context,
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

    pub(crate) fn reserve_expression(&mut self, owner: HirOwnerId, id: HirExprId, span: Span) {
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
        body[index] = Some(ExpressionSlot {
            span,
            expression: None,
        });
    }

    pub(crate) fn complete_expression(
        &mut self,
        owner: HirOwnerId,
        id: HirExprId,
        expression: &HirExpr,
    ) {
        let span = expression.span;
        let body_id = Self::body_id(owner);
        if expression.id != id {
            self.diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResultsBuilder: HirExprId {:?} no coincide con {:?}",
                    expression.id, id
                ),
                span,
            });
            return;
        }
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
        let Some(Some(slot)) = body.get_mut(index) else {
            self.diagnostics.push(Diagnostic {
                message: format!("TypeckResultsBuilder: ExprId no reservado {:?}", id),
                span,
            });
            return;
        };
        if slot.expression.is_some() {
            self.diagnostics.push(Diagnostic {
                message: format!("TypeckResultsBuilder: ExprId completado dos veces {:?}", id),
                span,
            });
            return;
        }
        if slot.span != span {
            self.diagnostics.push(Diagnostic {
                message: "TypeckResultsBuilder: el span cambió entre reserva y finalización"
                    .to_owned(),
                span,
            });
            return;
        }
        let signature = match &expression.kind {
            HirExprKind::Call { function, .. } => self.function_signatures.get(function),
            _ => None,
        };
        slot.expression = Some(TypedExpression::from_hir(expression, signature));
    }

    pub(crate) fn finish(self) -> Result<TypeckResults, Vec<Diagnostic>> {
        let mut diagnostics = self.diagnostics;
        let mut bodies = BTreeMap::new();
        for (body_id, slots) in self.bodies {
            let mut expressions = Vec::with_capacity(slots.len());
            for slot in slots {
                match slot {
                    Some(ExpressionSlot {
                        expression: Some(expression),
                        ..
                    }) => expressions.push(expression),
                    Some(ExpressionSlot {
                        span,
                        expression: None,
                    }) => diagnostics.push(Diagnostic {
                        message: "TypeckResultsBuilder: expresión reservada no completada"
                            .to_owned(),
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
            let mut results = TypeckResults {
                bodies,
                symbol_types: self.symbol_types,
                function_signatures: self.function_signatures,
                type_context: self.type_context,
                symbol_type_ids: BTreeMap::new(),
                function_type_ids: BTreeMap::new(),
                expression_types: BTreeMap::new(),
            };
            results.rebuild_type_index(&mut diagnostics);
            if diagnostics.is_empty() {
                Ok(results)
            } else {
                Err(diagnostics)
            }
        } else {
            Err(diagnostics)
        }
    }
}
struct TypeckWalk<'a> {
    body_id: BodyId,
    output: Option<BodyTypeckResults>,
    next_index: usize,
    expected_results: Option<&'a TypeckResults>,
    semantic: &'a SemanticModel,
    diagnostics: &'a mut Vec<Diagnostic>,
}

impl<'a> TypeckWalk<'a> {
    fn new(
        body_id: BodyId,
        expected_results: Option<&'a TypeckResults>,
        semantic: &'a SemanticModel,
        diagnostics: &'a mut Vec<Diagnostic>,
    ) -> Self {
        Self {
            body_id,
            output: expected_results.is_none().then(BodyTypeckResults::default),
            next_index: 0,
            expected_results,
            semantic,
            diagnostics,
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
        let mut canonical_index = self.clone();
        canonical_index.rebuild_type_index(&mut diagnostics);
        if canonical_index.type_context != self.type_context
            || canonical_index.symbol_type_ids != self.symbol_type_ids
            || canonical_index.function_type_ids != self.function_type_ids
            || canonical_index.expression_types != self.expression_types
        {
            diagnostics.push(Diagnostic {
                message: "TypeckResults: el índice canónico de tipos fue alterado o está incompleto"
                    .to_owned(),
                span: Span::new(0, 0),
            });
        }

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
            let actual_count = {
                let mut walk = TypeckWalk::new(body_id, Some(self), semantic, &mut diagnostics);
                for contract in function
                    .preconditions
                    .iter()
                    .chain(function.postconditions.iter())
                {
                    Self::verify_boolean_expression(contract, "contrato", walk.diagnostics);
                    Self::collect_expression(contract, &mut walk);
                }
                Self::collect_block(&function.body, function.return_type, &mut walk);
                walk.next_index
            };
            if actual_count != expected_body.expression_count() {
                diagnostics.push(Diagnostic {
                    message: format!(
                        "TypeckResults: el body {:?} contiene {} expresión(es), pero HIR contiene {}",
                        body_id,
                        expected_body.expression_count(),
                        actual_count
                    ),
                    span: function.span,
                });
            }
        }

        if let Some(principal) = &hir.principal {
            expected_body_count += 1;
            let body_id = BodyId::Principal(0);
            if let Some(expected_body) = self.body(body_id) {
                let actual_count = {
                    let mut walk = TypeckWalk::new(body_id, Some(self), semantic, &mut diagnostics);
                    Self::collect_block(principal, None, &mut walk);
                    walk.next_index
                };
                if actual_count != expected_body.expression_count() {
                    diagnostics.push(Diagnostic {
                        message: format!(
                            "TypeckResults: el principal contiene {} expresión(es), pero HIR contiene {}",
                            expected_body.expression_count(),
                            actual_count
                        ),
                        span: principal.span,
                    });
                }
            } else {
                diagnostics.push(Diagnostic {
                    message: "TypeckResults: falta el body de resultados principal".to_owned(),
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
        Self::from_hir_with_type_context(hir, semantic, TypeContext::new())
    }

    pub fn from_hir_with_type_context(
        hir: &HirProgram,
        semantic: &SemanticModel,
        type_context: TypeContext,
    ) -> Result<Self, Vec<Diagnostic>> {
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
            type_context,
            symbol_type_ids: BTreeMap::new(),
            function_type_ids: BTreeMap::new(),
            expression_types: BTreeMap::new(),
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
            Self::verify_function_signature(function, semantic, &mut diagnostics);
            let body = {
                let mut walk = TypeckWalk::new(body_id, None, semantic, &mut diagnostics);
                for contract in function
                    .preconditions
                    .iter()
                    .chain(function.postconditions.iter())
                {
                    Self::verify_boolean_expression(contract, "contrato", walk.diagnostics);
                    Self::collect_expression(contract, &mut walk);
                }
                Self::collect_block(&function.body, function.return_type, &mut walk);
                walk.output.unwrap_or_default()
            };
            results.bodies.insert(body_id, body);
        }

        if let Some(principal) = &hir.principal {
            let body_id = BodyId::Principal(0);
            let body = {
                let mut walk = TypeckWalk::new(body_id, None, semantic, &mut diagnostics);
                Self::collect_block(principal, None, &mut walk);
                walk.output.unwrap_or_default()
            };
            results.bodies.insert(body_id, body);
        }

        if diagnostics.is_empty() {
            results.rebuild_type_index(&mut diagnostics);
        }
        if diagnostics.is_empty() {
            Ok(results)
        } else {
            Err(diagnostics)
        }
    }

    fn rebuild_type_index(&mut self, diagnostics: &mut Vec<Diagnostic>) {
        self.type_context.clear_interned_types();
        self.expression_types.clear();

        self.symbol_type_ids.clear();
        for (symbol, ty) in &self.symbol_types {
            match self.type_context.intern(TypeTerm::Concrete(*ty)) {
                Ok(type_id) => {
                    self.symbol_type_ids.insert(*symbol, type_id);
                }
                Err(error) => diagnostics.push(Diagnostic {
                    message: format!("TypeckResults: tipo de símbolo no canonicalizable: {error}"),
                    span: Span::new(0, 0),
                }),
            }
        }
        self.function_type_ids.clear();
        for (symbol, signature) in &self.function_signatures {
            let mut parameter_ids = Vec::with_capacity(signature.parameters.len());
            let mut valid = true;
            for ty in &signature.parameters {
                match self.type_context.intern(TypeTerm::Concrete(*ty)) {
                    Ok(type_id) => parameter_ids.push(type_id),
                    Err(error) => {
                        valid = false;
                        diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: tipo de parámetro de firma no canonicalizable: {error}"
                            ),
                            span: Span::new(0, 0),
                        });
                    }
                }
            }
            let return_type = signature.return_type.and_then(|ty| {
                match self.type_context.intern(TypeTerm::Concrete(ty)) {
                    Ok(type_id) => Some(type_id),
                    Err(error) => {
                        valid = false;
                        diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: tipo de retorno de firma no canonicalizable: {error}"
                            ),
                            span: Span::new(0, 0),
                        });
                        None
                    }
                }
            });
            let function_type = return_type.and_then(|return_type_id| {
                let parameters = parameter_ids
                    .iter()
                    .map(|type_id| self.type_context.get(*type_id).cloned())
                    .collect::<Option<Vec<_>>>();
                let Some(parameters) = parameters else {
                    valid = false;
                    diagnostics.push(Diagnostic {
                        message: "TypeckResults: faltan tipos canónicos de parámetros de firma"
                            .to_owned(),
                        span: Span::new(0, 0),
                    });
                    return None;
                };
                let Some(result) = self.type_context.get(return_type_id).cloned() else {
                    valid = false;
                    diagnostics.push(Diagnostic {
                        message: "TypeckResults: falta el tipo canónico de retorno de firma"
                            .to_owned(),
                        span: Span::new(0, 0),
                    });
                    return None;
                };
                match self.type_context.intern(TypeTerm::Function {
                    parameters,
                    result: Box::new(result),
                }) {
                    Ok(type_id) => Some(type_id),
                    Err(error) => {
                        valid = false;
                        diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: tipo función no canonicalizable: {error}"
                            ),
                            span: Span::new(0, 0),
                        });
                        None
                    }
                }
            });
            if valid {
                self.function_type_ids.insert(
                    *symbol,
                    CanonicalFunctionTypeIds {
                        parameters: parameter_ids,
                        return_type,
                        function_type,
                    },
                );
            }
        }

        for (body_id, body) in &self.bodies {
            for expression in body.expressions() {
                if expression.id.body != *body_id {
                    diagnostics.push(Diagnostic {
                        message: format!(
                            "TypeckResults: expresión {:?} indexada bajo body incorrecto {:?}",
                            expression.id, body_id
                        ),
                        span: expression.span,
                    });
                    continue;
                }
                let term = TypeTerm::Concrete(expression.ty);
                match self.type_context.intern(term) {
                    Ok(type_id) => {
                        if self.expression_types.insert(expression.id, type_id).is_some() {
                            diagnostics.push(Diagnostic {
                                message: format!(
                                    "TypeckResults: identidad de expresión duplicada {:?}",
                                    expression.id
                                ),
                                span: expression.span,
                            });
                        }
                    }
                    Err(error) => diagnostics.push(Diagnostic {
                        message: format!(
                            "TypeckResults: no se pudo internar el tipo de la expresión: {error}"
                        ),
                        span: expression.span,
                    }),
                }
            }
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

    fn verify_adjustments(expression: &TypedExpression, diagnostics: &mut Vec<Diagnostic>) {
        for adjustment in &expression.adjustments {
            let (valid, span, message) = match *adjustment {
                Adjustment::NumericPromotion { from, to, span, .. } => {
                    let exact = from.numeric_type().zip(to.numeric_type()).is_some_and(
                        |(source, target)| {
                            source.conversion_to(target) == crate::numeric::ConversionKind::Exact
                        },
                    );
                    (
                        exact,
                        span,
                        "Typeck: promoción implícita no exacta; use un cast explícito",
                    )
                }
                Adjustment::ExplicitNumericCast {
                    from,
                    to,
                    kind,
                    span,
                } => {
                    let matches = from.numeric_type().zip(to.numeric_type()).is_some_and(
                        |(source, target)| {
                            source.conversion_to(target) == kind
                                && kind != crate::numeric::ConversionKind::Unsupported
                        },
                    );
                    (
                        matches,
                        span,
                        "Typeck: ExplicitNumericCast no coincide con la conversión declarada",
                    )
                }
            };
            if !valid {
                diagnostics.push(Diagnostic {
                    message: message.to_owned(),
                    span,
                });
            }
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

    fn collect_expression(expression: &HirExpr, walk: &mut TypeckWalk<'_>) {
        let owner_matches = match (walk.body_id, expression.id.owner) {
            (BodyId::Function(expected), HirOwnerId::Function(actual)) => expected == actual,
            (BodyId::Principal(0), HirOwnerId::Principal) => true,
            _ => false,
        };
        if !owner_matches {
            walk.diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: ExprId {:?} pertenece a otro owner; esperado {:?}",
                    expression.id, walk.body_id
                ),
                span: expression.span,
            });
        }
        let index = expression.id.local;
        if usize::try_from(index).ok() != Some(walk.next_index) {
            walk.diagnostics.push(Diagnostic {
                message: format!(
                    "TypeckResults: ExprId local {} no coincide con la posición esperada {}",
                    index, walk.next_index
                ),
                span: expression.span,
            });
        }
        let expected = TypedExpression::from_hir(
            expression,
            match &expression.kind {
                HirExprKind::Call { function, .. } => walk.semantic.function_signature(*function),
                _ => None,
            },
        );
        Self::verify_adjustments(&expected, walk.diagnostics);
        if let Some(results) = walk.expected_results {
            let id = ExprId {
                body: walk.body_id,
                index,
            };
            match results.expression(id) {
                Some(typed) if typed == &expected => {}
                Some(_) => walk.diagnostics.push(Diagnostic {
                    message: format!(
                        "TypeckResults: resultado divergente para expresión {:?}",
                        id
                    ),
                    span: expression.span,
                }),
                None => walk.diagnostics.push(Diagnostic {
                    message: format!("TypeckResults: falta resultado para expresión {:?}", id),
                    span: expression.span,
                }),
            }
        }
        if let Some(next) = walk.next_index.checked_add(1) {
            walk.next_index = next;
        } else {
            walk.diagnostics.push(Diagnostic {
                message: "TypeckResults: contador de expresiones desbordado".to_owned(),
                span: expression.span,
            });
        }

        if expression.span.start > expression.span.end {
            walk.diagnostics.push(Diagnostic {
                message: "TypeckResults: span de expresión invertido".to_owned(),
                span: expression.span,
            });
        }
        if expression.ty == Type::Unknown {
            walk.diagnostics.push(Diagnostic {
                message: "TypeckResults: una expresión HIR conserva el tipo Unknown".to_owned(),
                span: expression.span,
            });
        }
        Self::verify_operator_expression(expression, walk.diagnostics);

        match &expression.kind {
            HirExprKind::Local(symbol) => Self::verify_symbol_type(
                walk.semantic,
                *symbol,
                expression.ty,
                expression.span,
                "referencia local",
                walk.diagnostics,
            ),
            HirExprKind::Call {
                function,
                arguments,
            } => match walk.semantic.function_signature(*function) {
                Some(signature) => {
                    if signature.parameters.len() != arguments.len() {
                        walk.diagnostics.push(Diagnostic {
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
                            walk.diagnostics.push(Diagnostic {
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
                        walk.diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: llamada produce {}, pero la firma devuelve {}",
                                expression.ty.name(),
                                expected_return.name()
                            ),
                            span: expression.span,
                        });
                    }
                }
                None => walk.diagnostics.push(Diagnostic {
                    message: format!(
                        "TypeckResults: llamada a función sin firma semántica {function:?}"
                    ),
                    span: expression.span,
                }),
            },
            _ => {}
        }

        if let Some(body) = walk.output.as_mut() {
            body.expressions.push(TypedExpression::from_hir(
                expression,
                match &expression.kind {
                    HirExprKind::Call { function, .. } => {
                        walk.semantic.function_signature(*function)
                    }
                    _ => None,
                },
            ));
        }

        match &expression.kind {
            HirExprKind::Quantized {
                raw,
                scale,
                zero_point,
                ..
            } => {
                Self::collect_expression(raw, walk);
                Self::collect_expression(scale, walk);
                Self::collect_expression(zero_point, walk);
            }
            HirExprKind::Call { arguments, .. } => {
                for argument in arguments {
                    Self::collect_expression(argument, walk);
                }
            }
            HirExprKind::Unary { operand, .. } => Self::collect_expression(operand, walk),
            HirExprKind::Binary { left, right, .. } => {
                Self::collect_expression(left, walk);
                Self::collect_expression(right, walk);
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

    fn collect_block(block: &HirBlock, expected_return: Option<Type>, walk: &mut TypeckWalk<'_>) {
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
                        walk.semantic,
                        *symbol,
                        *ty,
                        *span,
                        "declaración local",
                        walk.diagnostics,
                    );
                    if value.ty != *ty && value.ty != Type::Unknown {
                        walk.diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: inicializador {} incompatible con {}",
                                value.ty.name(),
                                ty.name()
                            ),
                            span: value.span,
                        });
                    }
                    Self::collect_expression(value, walk);
                }
                HirStatement::Declare { symbol, ty, span } => Self::verify_symbol_type(
                    walk.semantic,
                    *symbol,
                    *ty,
                    *span,
                    "declaración sin inicializar",
                    walk.diagnostics,
                ),
                HirStatement::Assign {
                    target,
                    value,
                    span,
                } => {
                    match walk.semantic.type_of_symbol(*target) {
                        Some(expected) if value.ty != expected && value.ty != Type::Unknown => {
                            walk.diagnostics.push(Diagnostic {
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
                        None => walk.diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: falta el tipo semántico del destino de asignación {target:?}"
                            ),
                            span: *span,
                        }),
                    }
                    Self::collect_expression(value, walk);
                }
                HirStatement::Return { value, span } => {
                    if let (Some(value), Some(expected)) = (value, expected_return)
                        && value.ty != expected
                        && value.ty != Type::Unknown
                    {
                        walk.diagnostics.push(Diagnostic {
                            message: format!(
                                "TypeckResults: retorno {} incompatible con {}",
                                value.ty.name(),
                                expected.name()
                            ),
                            span: value.span,
                        });
                    }
                    if let Some(value) = value {
                        Self::collect_expression(value, walk);
                    } else if expected_return.is_some_and(|ty| ty != Type::Unit) {
                        walk.diagnostics.push(Diagnostic {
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
                    Self::verify_boolean_expression(condition, "condición si", walk.diagnostics);
                    Self::collect_expression(condition, walk);
                    Self::collect_block(then_branch, expected_return, walk);
                    for (condition, branch) in else_if_branches {
                        Self::verify_boolean_expression(
                            condition,
                            "condición sino si",
                            walk.diagnostics,
                        );
                        Self::collect_expression(condition, walk);
                        Self::collect_block(branch, expected_return, walk);
                    }
                    if let Some(branch) = else_branch {
                        Self::collect_block(branch, expected_return, walk);
                    }
                }
                HirStatement::While {
                    condition,
                    body: loop_body,
                    ..
                } => {
                    Self::verify_boolean_expression(
                        condition,
                        "condición mientras",
                        walk.diagnostics,
                    );
                    Self::collect_expression(condition, walk);
                    Self::collect_block(loop_body, expected_return, walk);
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

    pub fn expression_for_hir(&self, id: HirExprId) -> Option<&TypedExpression> {
        let body = match id.owner {
            HirOwnerId::Function(symbol) => BodyId::Function(symbol),
            HirOwnerId::Principal => BodyId::Principal(0),
        };
        self.expression(ExprId {
            body,
            index: id.local,
        })
    }

    pub fn expression_type(&self, id: ExprId) -> Option<Type> {
        self.expression(id).map(|expression| expression.ty)
    }

    /// Return the canonical compilation-local identity for an expression type.
    pub fn canonical_type_id(&self, id: ExprId) -> Option<TypeId> {
        self.expression_types.get(&id).copied()
    }

    /// Resolve a canonical type identity to its structural representation.
    pub fn canonical_type(&self, id: TypeId) -> Option<&TypeTerm> {
        self.type_context.get(id)
    }

    pub fn type_definition(&self, id: TypeDefId) -> Option<&TypeDefinition> {
        self.type_context.definition(id)
    }

    pub fn type_definition_by_name(&self, name: &str) -> Option<&TypeDefinition> {
        self.type_context.definition_by_name(name)
    }

    /// Resolve a generic struct field through the nominal type environment
    /// retained by type checking and canonical HIR results.
    pub fn nominal_field_type(
        &self,
        definition: TypeDefId,
        arguments: &[TypeTerm],
        field_name: &str,
    ) -> Result<Option<TypeTerm>, crate::type_engine::TypeContextError> {
        self.type_context
            .instantiate_field_type(definition, arguments, field_name)
    }

    /// Resolve the payload of a generic enum variant.
    pub fn nominal_variant_fields(
        &self,
        definition: TypeDefId,
        arguments: &[TypeTerm],
        variant_name: &str,
    ) -> Result<Option<Vec<crate::type_engine::TypeField>>, crate::type_engine::TypeContextError> {
        self.type_context
            .instantiate_variant_fields(definition, arguments, variant_name)
    }

    /// Number of unique structural types used by the typed semantic model.
    pub fn canonical_type_count(&self) -> usize {
        self.type_context.len()
    }

    pub fn canonical_symbol_type_id(&self, symbol: SymbolId) -> Option<TypeId> {
        self.symbol_type_ids.get(&symbol).copied()
    }

    pub fn canonical_function_type_ids(
        &self,
        symbol: SymbolId,
    ) -> Option<&CanonicalFunctionTypeIds> {
        self.function_type_ids.get(&symbol)
    }

    pub fn canonical_function_type_id(&self, symbol: SymbolId) -> Option<TypeId> {
        self.function_type_ids.get(&symbol)?.function_type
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
    use super::{
        Adjustment, BinaryOperator, BodyId, ExprId, ExpressionResolution, OperandSide,
        OperatorResolution, TypeckResults,
    };
    use crate::hir::{
        lower_program_with_semantic_model, lower_program_with_semantic_model_and_typeck,
        lower_program_with_semantic_model_and_typeck_context,
    };
    use crate::program::parse_program;
    use crate::semantic::analyze_with_results;
    use crate::symbols::resolve;
    use crate::type_engine::TypeTerm;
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
    fn rejects_lossy_implicit_numeric_promotion() {
        let span = crate::Span::new(0, 1);
        let expression = crate::typeck::TypedExpression {
            id: ExprId {
                body: BodyId::Principal(0),
                index: 0,
            },
            span,
            ty: Type::Numeric(crate::numeric::NumericType::F64),
            resolution: None,
            adjustments: vec![Adjustment::NumericPromotion {
                operand: OperandSide::Left,
                from: Type::Integer {
                    bits: 64,
                    signed: true,
                },
                to: Type::Numeric(crate::numeric::NumericType::F64),
                span,
            }],
        };
        let mut diagnostics = Vec::new();
        TypeckResults::verify_adjustments(&expression, &mut diagnostics);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("promoción implícita no exacta"))
        );
    }

    #[test]
    fn typeck_results_intern_repeated_expression_types_and_expose_stable_ids() {
        let (hir, semantic) = analyzed();
        let results = super::TypeckResults::from_hir(&hir, &semantic).unwrap();
        let typed = results
            .bodies
            .values()
            .flat_map(|body| body.expressions())
            .collect::<Vec<_>>();
        assert!(!typed.is_empty());
        assert!(results.canonical_type_count() > 0);
        for expression in typed.iter().take(3) {
            let type_id = results.canonical_type_id(expression.id).unwrap();
            assert_eq!(
                results.canonical_type(type_id),
                Some(&TypeTerm::Concrete(expression.ty))
            );
        }
        let mut repeated_type_found = false;
        for (index, left) in typed.iter().enumerate() {
            for right in typed.iter().skip(index + 1) {
                if left.ty == right.ty {
                    repeated_type_found = true;
                    assert_eq!(
                        results.canonical_type_id(left.id),
                        results.canonical_type_id(right.id)
                    );
                }
            }
        }
        assert!(repeated_type_found, "fixture should contain repeated expression types");
    }

    #[test]
    fn hir_lowering_accepts_a_registered_nominal_type_context() {
        use crate::type_engine::{
            TypeContext, TypeDefinition, TypeDefinitionKind, TypeDefId,
        };
        let source = "funcion doble(x: Entero64) -> Entero64:\n    retornar x * 2\n\nprincipal:\n    let resultado = doble(2)\n";
        let (program, parse_diagnostics) = parse_program(source);
        assert!(parse_diagnostics.is_empty(), "{parse_diagnostics:#?}");
        let resolution = resolve(&program);
        assert!(resolution.diagnostics.is_empty(), "{:#?}", resolution.diagnostics);
        let (semantic, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");

        let definition = TypeDefinition {
            id: TypeDefId(701),
            name: "Coordenada".into(),
            kind: TypeDefinitionKind::Struct,
            parameters: vec![],
        };
        let mut type_context = TypeContext::new();
        type_context.register_definition(definition.clone()).unwrap();
        let (_, results) = lower_program_with_semantic_model_and_typeck_context(
            &program,
            &semantic,
            type_context,
        )
        .unwrap();
        assert_eq!(results.type_definition(definition.id), Some(&definition));
    }

    #[test]
    fn typed_results_retain_the_injected_nominal_type_context() {
        use crate::type_engine::{TypeContext, TypeDefinition, TypeDefinitionKind, TypeDefId};
        let (hir, semantic) = analyzed();
        let definition = TypeDefinition {
            id: TypeDefId(700),
            name: "Punto".into(),
            kind: TypeDefinitionKind::Struct,
            parameters: vec![],
        };
        let mut context = TypeContext::new();
        context.register_definition(definition.clone()).unwrap();
        let results =
            TypeckResults::from_hir_with_type_context(&hir, &semantic, context).unwrap();
        assert_eq!(results.type_definition(definition.id), Some(&definition));
        assert_eq!(results.type_definition_by_name("Punto"), Some(&definition));
    }

    #[test]
    fn canonical_type_ids_are_reproducible_across_identical_builds() {
        let (hir, semantic) = analyzed();
        let first = TypeckResults::from_hir(&hir, &semantic).unwrap();
        let second = TypeckResults::from_hir(&hir, &semantic).unwrap();
        assert_eq!(first.canonical_type_count(), second.canonical_type_count());
        for body in first.bodies.values() {
            for expression in body.expressions() {
                assert_eq!(
                    first.canonical_type_id(expression.id),
                    second.canonical_type_id(expression.id)
                );
            }
        }
        for symbol in semantic.symbol_types.keys() {
            assert_eq!(
                first.canonical_symbol_type_id(*symbol),
                second.canonical_symbol_type_id(*symbol)
            );
        }
        for symbol in semantic.function_signatures.keys() {
            assert_eq!(
                first.canonical_function_type_id(*symbol),
                second.canonical_function_type_id(*symbol)
            );
        }
    }

    #[test]
    fn canonical_symbol_type_ids_resolve_to_the_semantic_type() {
        let (hir, semantic) = analyzed();
        let results = TypeckResults::from_hir(&hir, &semantic).unwrap();
        for (symbol, ty) in &semantic.symbol_types {
            let type_id = results.canonical_symbol_type_id(*symbol).unwrap();
            assert_eq!(
                results.canonical_type(type_id),
                Some(&TypeTerm::Concrete(*ty))
            );
        }
    }

    #[test]
    fn canonical_function_signature_ids_resolve_to_signature_types() {
        let (hir, semantic) = analyzed();
        let results = TypeckResults::from_hir(&hir, &semantic).unwrap();
        for (symbol, signature) in &semantic.function_signatures {
            let ids = results.canonical_function_type_ids(*symbol).unwrap();
            assert_eq!(ids.parameters.len(), signature.parameters.len());
            for (type_id, ty) in ids.parameters.iter().zip(&signature.parameters) {
                assert_eq!(
                    results.canonical_type(*type_id),
                    Some(&TypeTerm::Concrete(*ty))
                );
            }
            match (ids.function_type, signature.return_type) {
                (Some(function_type_id), Some(return_type)) => {
                    let Some(TypeTerm::Function { parameters, result }) =
                        results.canonical_type(function_type_id)
                    else {
                        panic!("canonical signature must be a function type");
                    };
                    assert_eq!(parameters.len(), signature.parameters.len());
                    for (parameter, ty) in parameters.iter().zip(&signature.parameters) {
                        assert_eq!(parameter, &TypeTerm::Concrete(*ty));
                    }
                    assert_eq!(result.as_ref(), &TypeTerm::Concrete(return_type));
                }
                (None, None) => {}
                _ => panic!("canonical function type disagrees with signature"),
            }
            match (ids.return_type, signature.return_type) {
                (Some(type_id), Some(ty)) => assert_eq!(
                    results.canonical_type(type_id),
                    Some(&TypeTerm::Concrete(ty))
                ),
                (None, None) => {}
                _ => panic!("canonical return type identity disagrees with signature"),
            }
        }
    }

    #[test]
    fn typed_hir_verifier_rejects_corrupted_function_signature_type_index() {
        let (hir, semantic) = analyzed();
        let mut results = TypeckResults::from_hir(&hir, &semantic).unwrap();
        results.function_type_ids.clear();
        assert!(results.verify_hir(&hir, &semantic).is_err());
    }

    #[test]
    fn typed_hir_verifier_rejects_corrupted_symbol_type_index() {
        let (hir, semantic) = analyzed();
        let mut results = TypeckResults::from_hir(&hir, &semantic).unwrap();
        results.symbol_type_ids.clear();
        assert!(results.verify_hir(&hir, &semantic).is_err());
    }

    #[test]
    fn rebuilding_typeck_indexes_preserves_registered_nominal_definitions() {
        use crate::type_engine::{
            TypeContext, TypeDefinition, TypeDefinitionKind, TypeDefId, TypeParameterId,
        };

        let (hir, semantic) = analyzed();
        let definition = TypeDefId(900);
        let mut context = TypeContext::new();
        context
            .register_definition(TypeDefinition {
                id: definition,
                name: "Contenedor".to_owned(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![TypeParameterId(900)],
            })
            .expect("nominal definition registration");

        let results = TypeckResults::from_hir_with_type_context(&hir, &semantic, context)
            .expect("typed results retain the compilation type environment");
        let retained = results
            .type_definition(definition)
            .expect("nominal definition must survive canonical index construction");
        assert_eq!(retained.name, "Contenedor");
        assert_eq!(retained.parameters, vec![TypeParameterId(900)]);
        results
            .verify_hir(&hir, &semantic)
            .expect("independent verification must preserve nominal definitions");
    }

    #[test]
    fn typeck_resolves_generic_struct_fields_and_enum_payloads() {
        use crate::type_engine::{
            TypeContext, TypeDefinition, TypeDefinitionKind, TypeDefId, TypeField,
            TypeLayout, TypeParameterId, TypeTerm, TypeVariant,
        };

        let (hir, semantic) = analyzed();
        let parameter = TypeParameterId(901);
        let structure = TypeDefId(901);
        let enumeration = TypeDefId(902);
        let mut context = TypeContext::new();
        context
            .register_definition(TypeDefinition {
                id: structure,
                name: "Caja".to_owned(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![parameter],
            })
            .unwrap();
        context
            .register_layout(TypeLayout {
                definition: structure,
                fields: vec![TypeField {
                    name: "valor".to_owned(),
                    ty: TypeTerm::Parameter(parameter),
                }],
                variants: vec![],
            })
            .unwrap();
        context
            .register_definition(TypeDefinition {
                id: enumeration,
                name: "Opcion".to_owned(),
                kind: TypeDefinitionKind::Enum,
                parameters: vec![parameter],
            })
            .unwrap();
        context
            .register_layout(TypeLayout {
                definition: enumeration,
                fields: vec![],
                variants: vec![
                    TypeVariant { name: "Ninguno".to_owned(), fields: vec![] },
                    TypeVariant {
                        name: "Alguno".to_owned(),
                        fields: vec![TypeField {
                            name: "contenido".to_owned(),
                            ty: TypeTerm::Parameter(parameter),
                        }],
                    },
                ],
            })
            .unwrap();

        let results = TypeckResults::from_hir_with_type_context(&hir, &semantic, context).unwrap();
        let boolean = TypeTerm::Concrete(Type::Bool);
        assert_eq!(
            results.nominal_field_type(structure, std::slice::from_ref(&boolean), "valor").unwrap(),
            Some(boolean.clone())
        );
        assert_eq!(
            results.nominal_variant_fields(enumeration, std::slice::from_ref(&boolean), "Alguno").unwrap(),
            Some(vec![TypeField { name: "contenido".to_owned(), ty: boolean }])
        );
        assert_eq!(
            results.nominal_variant_fields(enumeration, &[], "Alguno"),
            Err(crate::type_engine::TypeContextError::GenericArityMismatch {
                definition: enumeration,
                expected: 1,
                actual: 0,
            })
        );
        results.verify_hir(&hir, &semantic).unwrap();
    }

    #[test]
    fn typed_hir_verifier_rejects_corrupted_canonical_type_index() {
        let (hir, semantic) = analyzed();
        let mut results = TypeckResults::from_hir(&hir, &semantic).unwrap();
        results.expression_types.clear();
        assert!(results.verify_hir(&hir, &semantic).is_err());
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

        let (hir, produced) = lower_program_with_semantic_model_and_typeck(&program, &semantic)
            .expect("lowering should produce TypeckResults");
        produced
            .verify_hir(&hir, &semantic)
            .expect("builder results should satisfy the independent verifier");

        let function = &hir.functions[0];
        let multiplication = produced
            .expression(ExprId {
                body: BodyId::Function(function.symbol),
                index: 0,
            })
            .expect("typed multiplication expression");
        assert!(matches!(
            multiplication.resolution.as_ref(),
            Some(ExpressionResolution::Operator(OperatorResolution::Binary {
                operator: BinaryOperator::Multiply,
                ..
            }))
        ));

        let call = produced
            .expression(ExprId {
                body: BodyId::Principal(0),
                index: 0,
            })
            .expect("typed direct call expression");
        let Some(ExpressionResolution::Call(call_resolution)) = call.resolution.as_ref() else {
            panic!("expected direct call resolution");
        };
        assert_eq!(call_resolution.callee, function.symbol);
        assert_eq!(
            call_resolution.argument_types.as_slice(),
            &[Type::Integer {
                bits: 64,
                signed: true,
            }]
        );

        let compatibility =
            TypeckResults::from_hir(&hir, &semantic).expect("legacy HIR index should agree");
        assert_eq!(produced.body_count(), compatibility.body_count());
        assert_eq!(
            produced.expression_count(),
            compatibility.expression_count()
        );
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
    fn numeric_promotions_are_recorded_as_explicit_adjustments() {
        let source = "funcion suma(a: Real32, b: Real64) -> Real64:\n    retornar a + b\n";
        let (program, parse_errors) = parse_program(source);
        assert!(parse_errors.is_empty(), "{parse_errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
        let (semantic, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");

        let (hir, results) = lower_program_with_semantic_model_and_typeck(&program, &semantic)
            .expect("mixed-width numeric addition should type-check");
        let function = &hir.functions[0];
        let crate::hir::HirStatement::Return {
            value: Some(expression),
            ..
        } = &function.body.statements[0]
        else {
            panic!("expected return expression");
        };
        let crate::hir::HirExprKind::Binary { left, .. } = &expression.kind else {
            panic!("expected binary addition");
        };
        let typed = results
            .expression(ExprId {
                body: BodyId::Function(function.symbol),
                index: 0,
            })
            .expect("typed addition expression");
        assert!(matches!(
            typed.resolution.as_ref(),
            Some(ExpressionResolution::Operator(OperatorResolution::Binary {
                operator: BinaryOperator::Add,
                common_type: Some(Type::Numeric(crate::numeric::NumericType::F64)),
                ..
            }))
        ));
        assert_eq!(
            typed.adjustments,
            vec![Adjustment::NumericPromotion {
                operand: OperandSide::Left,
                from: left.ty,
                to: expression.ty,
                span: left.span,
            }]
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

        let (hir, results) = lower_program_with_semantic_model_and_typeck(&program, &semantic)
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
        let first = &body.expressions()[0];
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
    fn unresolved_unknown_types_are_rejected_at_the_typed_hir_boundary() {
        let (mut hir, semantic) = analyzed();
        let crate::hir::HirStatement::Let { value, .. } = hir.functions[0]
            .body
            .statements
            .first_mut()
            .expect("local declaration")
        else {
            panic!("expected local declaration");
        };
        value.ty = Type::Unknown;

        let errors = TypeckResults::from_hir(&hir, &semantic)
            .expect_err("Unknown must not cross the typed-HIR boundary");
        assert!(
            errors
                .iter()
                .any(|error| error.message.contains("conserva el tipo Unknown")),
            "{errors:#?}"
        );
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
