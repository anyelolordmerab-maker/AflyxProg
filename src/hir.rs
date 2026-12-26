//! Backend-independent, symbol-resolved high-level IR for Aflyx.
//!
//! HIR removes source-name lookup from later compiler stages, keeps source spans,
//! and assigns an explicit type to every expression. It is intentionally not MIR:
//! control-flow blocks, SSA values and machine/runtime operations come later.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::parser::Expr;
use crate::program::{Block, Function, Item, Program, Statement};
use crate::symbols::{Resolution, Symbol, SymbolId, SymbolKind};
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HirType {
    Unit,
    Bool,
    Integer { bits: u16, signed: bool },
    Numeric(crate::numeric::NumericType),
    Text,
    Unknown,
}

impl HirType {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Unidad" => Self::Unit,
            "Booleano" => Self::Bool,
            "Cadena" | "Texto" => Self::Text,
            "Entero8" => Self::Integer {
                bits: 8,
                signed: true,
            },
            "Entero16" => Self::Integer {
                bits: 16,
                signed: true,
            },
            "Entero32" => Self::Integer {
                bits: 32,
                signed: true,
            },
            "Entero64" => Self::Integer {
                bits: 64,
                signed: true,
            },
            "Entero128" => Self::Integer {
                bits: 128,
                signed: true,
            },
            "Natural" | "U128" => Self::Integer {
                bits: 128,
                signed: false,
            },
            "U8" | "Natural8" => Self::Integer {
                bits: 8,
                signed: false,
            },
            "U16" | "Natural16" => Self::Integer {
                bits: 16,
                signed: false,
            },
            "U32" | "Natural32" => Self::Integer {
                bits: 32,
                signed: false,
            },
            "U64" | "Natural64" => Self::Integer {
                bits: 64,
                signed: false,
            },
            _ => Self::Numeric(crate::numeric::NumericType::from_source_name(name)?),
        })
    }

    fn name(self) -> String {
        match self {
            Self::Unit => "Unidad".into(),
            Self::Bool => "Booleano".into(),
            Self::Integer {
                bits: 128,
                signed: false,
            } => "Natural".into(),
            Self::Integer { bits, signed: true } => format!("Entero{bits}"),
            Self::Integer {
                bits,
                signed: false,
            } => format!("Natural{bits}"),
            Self::Numeric(ty) => ty.source_name().into(),
            Self::Text => "Cadena".into(),
            Self::Unknown => "desconocido".into(),
        }
    }

    pub fn is_integer(self) -> bool {
        self.numeric_type()
            .is_some_and(crate::numeric::NumericType::is_integer)
    }

    pub fn is_signed_integer(self) -> bool {
        self.numeric_type()
            .is_some_and(crate::numeric::NumericType::is_signed_integer)
    }

    pub fn numeric_type(self) -> Option<crate::numeric::NumericType> {
        use crate::numeric::NumericType as N;
        match self {
            Self::Numeric(ty) => Some(ty),
            Self::Integer {
                bits: 8,
                signed: true,
            } => Some(N::I8),
            Self::Integer {
                bits: 16,
                signed: true,
            } => Some(N::I16),
            Self::Integer {
                bits: 32,
                signed: true,
            } => Some(N::I32),
            Self::Integer {
                bits: 64,
                signed: true,
            } => Some(N::I64),
            Self::Integer {
                bits: 128,
                signed: true,
            } => Some(N::I128),
            Self::Integer {
                bits: 8,
                signed: false,
            } => Some(N::U8),
            Self::Integer {
                bits: 16,
                signed: false,
            } => Some(N::U16),
            Self::Integer {
                bits: 32,
                signed: false,
            } => Some(N::U32),
            Self::Integer {
                bits: 64,
                signed: false,
            } => Some(N::U64),
            Self::Integer {
                bits: 128,
                signed: false,
            } => Some(N::U128),
            _ => None,
        }
    }

    pub fn numeric_contract(self) -> Option<crate::numeric::NumericContract> {
        self.numeric_type()
            .filter(|ty| *ty != crate::numeric::NumericType::Bool && !ty.is_quantized())
            .map(crate::numeric::NumericContract::checked)
    }

    pub fn from_numeric_type(ty: crate::numeric::NumericType) -> Self {
        use crate::numeric::NumericType as N;
        match ty {
            N::I8 => Self::Integer {
                bits: 8,
                signed: true,
            },
            N::I16 => Self::Integer {
                bits: 16,
                signed: true,
            },
            N::I32 => Self::Integer {
                bits: 32,
                signed: true,
            },
            N::I64 => Self::Integer {
                bits: 64,
                signed: true,
            },
            N::I128 => Self::Integer {
                bits: 128,
                signed: true,
            },
            N::U8 => Self::Integer {
                bits: 8,
                signed: false,
            },
            N::U16 => Self::Integer {
                bits: 16,
                signed: false,
            },
            N::U32 => Self::Integer {
                bits: 32,
                signed: false,
            },
            N::U64 => Self::Integer {
                bits: 64,
                signed: false,
            },
            N::U128 => Self::Integer {
                bits: 128,
                signed: false,
            },
            N::Bool => Self::Bool,
            _ => Self::Numeric(ty),
        }
    }

    fn accepts_integer(self, literal: &str) -> bool {
        let Some(ty) = self.numeric_type() else {
            return false;
        };
        let Some(bits) = ty.integer_bits() else {
            return false;
        };
        if !ty.is_integer() {
            return false;
        }
        let signed = ty.is_signed_integer();
        let Some(value) = crate::numeric::parse_integer_literal(literal) else {
            return false;
        };
        crate::numeric::integer_bounds(bits, signed).is_some_and(|(_, maximum)| value <= maximum)
    }

    fn accepts_negative_integer(self, magnitude: &str) -> bool {
        let Some(ty) = self.numeric_type() else {
            return false;
        };
        let Some(bits) = ty.integer_bits() else {
            return false;
        };
        if !ty.is_signed_integer() {
            return false;
        }
        let Some(value) = crate::numeric::parse_integer_literal(magnitude) else {
            return false;
        };
        crate::numeric::integer_bounds(bits, true)
            .is_some_and(|(minimum, _)| value <= minimum.unsigned_abs())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HirUnaryOp {
    Positive,
    Negate,
    Cast,
    LogicalNot,
    IsFinite,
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
}

impl HirUnaryOp {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Positive => "+",
            Self::Negate => "-",
            Self::Cast => "cast",
            Self::LogicalNot => "!",
            Self::IsFinite => "finito",
            Self::Absolute => "abs",
            Self::SquareRoot => "sqrt",
            Self::Exponential => "exp",
            Self::NaturalLog => "ln",
            Self::Sine => "sin",
            Self::Cosine => "cos",
            Self::Tangent => "tan",
            Self::HyperbolicSine => "sinh",
            Self::HyperbolicCosine => "cosh",
            Self::HyperbolicTangent => "tanh",
            Self::Conjugate => "conjugado",
        }
    }
}

impl TryFrom<&str> for HirUnaryOp {
    type Error = ();

    fn try_from(operator: &str) -> Result<Self, Self::Error> {
        match operator {
            "+" => Ok(Self::Positive),
            "-" => Ok(Self::Negate),
            "cast" => Ok(Self::Cast),
            "!" => Ok(Self::LogicalNot),
            "finito" => Ok(Self::IsFinite),
            "abs" | "valor_absoluto" => Ok(Self::Absolute),
            "sqrt" => Ok(Self::SquareRoot),
            "exp" => Ok(Self::Exponential),
            "ln" => Ok(Self::NaturalLog),
            "sin" => Ok(Self::Sine),
            "cos" => Ok(Self::Cosine),
            "tan" => Ok(Self::Tangent),
            "sinh" => Ok(Self::HyperbolicSine),
            "cosh" => Ok(Self::HyperbolicCosine),
            "tanh" => Ok(Self::HyperbolicTangent),
            "conjugado" | "conj" => Ok(Self::Conjugate),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HirBinaryOp {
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
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
    NotEqual,
    LogicalAnd,
    LogicalOr,
    MakeComplex,
    IntervalClosed,
    IntervalOpen,
    IntervalOpenLower,
    IntervalOpenUpper,
    MakeRational,
}

impl HirBinaryOp {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::FloorDivide => "//",
            Self::Remainder => "%",
            Self::Power => "**",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::ShiftLeft => "<<",
            Self::ShiftRight => ">>",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::LogicalAnd => "y",
            Self::LogicalOr => "o",
            Self::MakeComplex => "complex",
            Self::IntervalClosed => "interval",
            Self::IntervalOpen => "interval_open",
            Self::IntervalOpenLower => "interval_open_lower",
            Self::IntervalOpenUpper => "interval_open_upper",
            Self::MakeRational => "rational",
        }
    }
}

impl TryFrom<&str> for HirBinaryOp {
    type Error = ();

    fn try_from(operator: &str) -> Result<Self, Self::Error> {
        match operator {
            "+" => Ok(Self::Add),
            "-" => Ok(Self::Subtract),
            "*" => Ok(Self::Multiply),
            "/" => Ok(Self::Divide),
            "//" => Ok(Self::FloorDivide),
            "%" => Ok(Self::Remainder),
            "**" => Ok(Self::Power),
            "&" => Ok(Self::BitAnd),
            "|" => Ok(Self::BitOr),
            "^" => Ok(Self::BitXor),
            "<<" => Ok(Self::ShiftLeft),
            ">>" => Ok(Self::ShiftRight),
            "<" => Ok(Self::Less),
            "<=" => Ok(Self::LessEqual),
            ">" => Ok(Self::Greater),
            ">=" => Ok(Self::GreaterEqual),
            "==" => Ok(Self::Equal),
            "!=" => Ok(Self::NotEqual),
            "y" => Ok(Self::LogicalAnd),
            "o" => Ok(Self::LogicalOr),
            "complex" => Ok(Self::MakeComplex),
            "interval" => Ok(Self::IntervalClosed),
            "interval_open" => Ok(Self::IntervalOpen),
            "interval_open_lower" => Ok(Self::IntervalOpenLower),
            "interval_open_upper" => Ok(Self::IntervalOpenUpper),
            "rational" => Ok(Self::MakeRational),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HirProgram {
    pub module: Option<String>,
    pub symbols: Vec<Symbol>,
    pub functions: Vec<HirFunction>,
    pub principal: Option<HirBlock>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HirFunction {
    pub symbol: SymbolId,
    pub name: String,
    pub parameters: Vec<HirParameter>,
    pub return_type: Option<HirType>,
    pub required_capabilities: Vec<HirEffect>,
    pub possible_failures: Vec<HirEffect>,
    pub numeric_policy: crate::numeric::NumericPolicy,
    pub preconditions: Vec<HirExpr>,
    pub postconditions: Vec<HirExpr>,
    pub body: HirBlock,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirEffect {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HirParameter {
    pub symbol: SymbolId,
    pub name: String,
    pub ty: HirType,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HirBlock {
    pub statements: Vec<HirStatement>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HirStatement {
    Let {
        symbol: SymbolId,
        ty: HirType,
        mutable: bool,
        value: HirExpr,
        span: Span,
    },
    Declare {
        symbol: SymbolId,
        ty: HirType,
        span: Span,
    },
    Assign {
        target: SymbolId,
        value: HirExpr,
        span: Span,
    },
    Return {
        value: Option<HirExpr>,
        span: Span,
    },
    If {
        condition: HirExpr,
        then_branch: HirBlock,
        else_if_branches: Vec<(HirExpr, HirBlock)>,
        else_branch: Option<HirBlock>,
        span: Span,
    },
    While {
        condition: HirExpr,
        body: HirBlock,
        span: Span,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct HirExpr {
    pub kind: HirExprKind,
    pub ty: HirType,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HirExprKind {
    Integer(String),
    BigInteger(String),
    Decimal {
        ty: crate::numeric::NumericType,
        value: String,
    },
    Quantized {
        ty: crate::numeric::NumericType,
        raw: Box<HirExpr>,
        scale: Box<HirExpr>,
        zero_point: Box<HirExpr>,
    },
    Float32(u32),
    Float64(u64),
    Text(String),
    Bool(bool),
    Local(SymbolId),
    Call {
        function: SymbolId,
        arguments: Vec<HirExpr>,
    },
    Unary {
        operator: HirUnaryOp,
        operand: Box<HirExpr>,
    },
    Binary {
        left: Box<HirExpr>,
        operator: HirBinaryOp,
        right: Box<HirExpr>,
    },
    Result,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirValidationError {
    pub message: String,
    pub span: Span,
}

impl HirProgram {
    /// Verify the complete typed, symbol-resolved HIR invariants.
    pub fn validate(&self) -> Result<(), Vec<HirValidationError>> {
        let mut errors = Vec::new();
        if self
            .module
            .as_deref()
            .is_some_and(|module| !valid_module_path(module))
        {
            errors.push(HirValidationError {
                message: "Ruta de módulo HIR inválida".into(),
                span: Span::new(0, 0),
            });
        }
        let mut function_ids = HashSet::new();
        let mut function_names = HashSet::new();
        let mut signatures = HashMap::new();
        let mut effect_signatures = HashMap::new();
        let mut symbol_types = HashMap::new();

        for (index, symbol) in self.symbols.iter().enumerate() {
            if symbol.id.0 != index {
                errors.push(HirValidationError {
                    message: format!(
                        "SymbolId {} no coincide con su posición {}",
                        symbol.id.0, index
                    ),
                    span: symbol.declaration,
                });
            }
            if !valid_identifier(&symbol.name) {
                errors.push(HirValidationError {
                    message: format!("Nombre de símbolo HIR inválido '{}'", symbol.name),
                    span: symbol.declaration,
                });
            }
            if symbol
                .owner
                .as_deref()
                .is_some_and(|owner| !valid_identifier(owner))
            {
                errors.push(HirValidationError {
                    message: format!("Propietario de símbolo HIR inválido para '{}'", symbol.name),
                    span: symbol.declaration,
                });
            }
        }

        for function in &self.functions {
            if !function_names.insert(function.name.as_str()) {
                errors.push(HirValidationError {
                    message: "Nombre de función duplicado en HIR".into(),
                    span: function.span,
                });
            }
            if !function_ids.insert(function.symbol) {
                errors.push(HirValidationError {
                    message: "Identidad de función duplicada en HIR".into(),
                    span: function.span,
                });
            }
            check_symbol(
                &self.symbols,
                function.symbol,
                SymbolKind::Function,
                function.span,
                &mut errors,
            );
            if let Some(symbol) = self.symbols.get(function.symbol.0)
                && (symbol.name != function.name || symbol.owner.is_some() || symbol.mutable)
            {
                errors.push(HirValidationError {
                    message: "La identidad/nombre de función no coincide con la tabla de símbolos"
                        .into(),
                    span: function.span,
                });
            }

            let parameter_types = function.parameters.iter().map(|p| p.ty).collect::<Vec<_>>();
            signatures.insert(function.symbol, (parameter_types, function.return_type));
            effect_signatures.insert(
                function.symbol,
                (
                    function
                        .required_capabilities
                        .iter()
                        .map(|effect| effect.name.clone())
                        .collect::<BTreeSet<_>>(),
                    function
                        .possible_failures
                        .iter()
                        .map(|effect| effect.name.clone())
                        .collect::<BTreeSet<_>>(),
                ),
            );

            if function.return_type.is_none()
                || function.return_type.is_some_and(|ty| !valid_type(ty))
            {
                errors.push(HirValidationError {
                    message: "La función HIR requiere un tipo de retorno concreto y válido".into(),
                    span: function.span,
                });
            }

            let mut parameter_names = HashSet::new();
            for parameter in &function.parameters {
                if !parameter_names.insert(parameter.name.as_str()) {
                    errors.push(HirValidationError {
                        message: format!("Nombre de parámetro duplicado en '{}'", function.name),
                        span: parameter.span,
                    });
                }
                check_symbol(
                    &self.symbols,
                    parameter.symbol,
                    SymbolKind::Parameter,
                    parameter.span,
                    &mut errors,
                );
                if let Some(symbol) = self.symbols.get(parameter.symbol.0)
                    && (symbol.name != parameter.name
                        || symbol.owner.as_deref() != Some(function.name.as_str())
                        || symbol.mutable)
                {
                    errors.push(HirValidationError {
                        message: "Parámetro HIR asociado a una función o nombre incorrecto".into(),
                        span: parameter.span,
                    });
                }
                if !valid_type(parameter.ty) {
                    errors.push(HirValidationError {
                        message: "Tipo de parámetro HIR inválido".into(),
                        span: parameter.span,
                    });
                }
                if symbol_types
                    .insert(parameter.symbol, parameter.ty)
                    .is_some()
                {
                    errors.push(HirValidationError {
                        message: "SymbolId de parámetro/local duplicado en HIR".into(),
                        span: parameter.span,
                    });
                }
            }

            collect_block_types(&function.body, &mut symbol_types, &mut errors);
        }

        if let Some(principal) = &self.principal {
            collect_block_types(principal, &mut symbol_types, &mut errors);
        }

        for symbol in &self.symbols {
            match symbol.kind {
                SymbolKind::Function if !function_ids.contains(&symbol.id) => {
                    errors.push(HirValidationError {
                        message: format!(
                            "La función '{}' no está representada en HIR",
                            symbol.name
                        ),
                        span: symbol.declaration,
                    });
                }
                SymbolKind::Parameter | SymbolKind::Local
                    if !symbol_types.contains_key(&symbol.id) =>
                {
                    errors.push(HirValidationError {
                        message: format!(
                            "El símbolo local '{}' no está representado en HIR",
                            symbol.name
                        ),
                        span: symbol.declaration,
                    });
                }
                _ => {}
            }
        }

        for function in &self.functions {
            let mut visible = function
                .parameters
                .iter()
                .map(|parameter| parameter.symbol)
                .collect::<HashSet<_>>();
            let mut visible_names = function
                .parameters
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect::<HashSet<_>>();
            let contract_visible = visible.clone();
            let expected_result = function.return_type.unwrap_or(HirType::Unit);
            for condition in &function.preconditions {
                if condition.ty != HirType::Bool {
                    errors.push(HirValidationError {
                        message: "La precondición HIR debe ser Booleano".into(),
                        span: condition.span,
                    });
                }
                check_result_usage_expr(condition, expected_result, false, &mut errors);
                validate_expr(
                    &self.symbols,
                    &symbol_types,
                    &contract_visible,
                    &signatures,
                    Some(&function.name),
                    condition,
                    false,
                    &mut errors,
                );
            }
            for condition in &function.postconditions {
                if condition.ty != HirType::Bool {
                    errors.push(HirValidationError {
                        message: "La postcondición HIR debe ser Booleano".into(),
                        span: condition.span,
                    });
                }
                check_result_usage_expr(condition, expected_result, true, &mut errors);
                validate_expr(
                    &self.symbols,
                    &symbol_types,
                    &contract_visible,
                    &signatures,
                    Some(&function.name),
                    condition,
                    false,
                    &mut errors,
                );
            }
            check_result_usage_block(&function.body, expected_result, &mut errors);

            validate_block(
                &self.symbols,
                &symbol_types,
                &signatures,
                Some(&function.name),
                function.return_type,
                true,
                &mut visible,
                &mut visible_names,
                0,
                &function.body,
                &mut errors,
            );
            if function.return_type.is_some_and(|ty| ty != HirType::Unit)
                && block_flow(&function.body) & FLOW_FALLS != 0
            {
                errors.push(HirValidationError {
                    message: "La función HIR puede finalizar sin retornar un valor".into(),
                    span: function.span,
                });
            }
            let mut capabilities = HashSet::new();
            for effect in &function.required_capabilities {
                if !valid_identifier(&effect.name) {
                    errors.push(HirValidationError {
                        message: format!("Nombre de capacidad HIR inválido '{}'", effect.name),
                        span: effect.span,
                    });
                }
                if !capabilities.insert(effect.name.as_str()) {
                    errors.push(HirValidationError {
                        message: format!("Capacidad HIR duplicada '{}'", effect.name),
                        span: effect.span,
                    });
                }
            }
            let mut failures = HashSet::new();
            for effect in &function.possible_failures {
                if !valid_identifier(&effect.name) {
                    errors.push(HirValidationError {
                        message: format!("Nombre de error HIR inválido '{}'", effect.name),
                        span: effect.span,
                    });
                }
                if !failures.insert(effect.name.as_str()) {
                    errors.push(HirValidationError {
                        message: format!("Error HIR duplicado '{}'", effect.name),
                        span: effect.span,
                    });
                }
            }
        }

        for function in &self.functions {
            let Some((caller_capabilities, caller_failures)) =
                effect_signatures.get(&function.symbol)
            else {
                continue;
            };
            let mut calls = Vec::new();
            for condition in &function.preconditions {
                collect_hir_expr_calls(condition, &mut calls);
            }
            for condition in &function.postconditions {
                collect_hir_expr_calls(condition, &mut calls);
            }
            collect_hir_block_calls(&function.body, &mut calls);
            for (callee_id, call_span) in calls {
                let Some((callee_capabilities, callee_failures)) =
                    effect_signatures.get(&callee_id)
                else {
                    continue;
                };
                let callee_name = self
                    .symbols
                    .get(callee_id.0)
                    .map_or("<desconocida>", |symbol| symbol.name.as_str());
                for capability in callee_capabilities.difference(caller_capabilities) {
                    errors.push(HirValidationError {
                        message: format!(
                            "La función HIR '{}' llama a '{}': falta la capacidad '{}'",
                            function.name, callee_name, capability
                        ),
                        span: call_span,
                    });
                }
                for failure in callee_failures.difference(caller_failures) {
                    errors.push(HirValidationError {
                        message: format!(
                            "La función HIR '{}' llama a '{}': falta declarar el error '{}'",
                            function.name, callee_name, failure
                        ),
                        span: call_span,
                    });
                }
            }
        }

        if let Some(principal) = &self.principal {
            validate_block(
                &self.symbols,
                &symbol_types,
                &signatures,
                None,
                None,
                false,
                &mut HashSet::new(),
                &mut HashSet::new(),
                0,
                principal,
                &mut errors,
            );
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

const FLOW_FALLS: u8 = 1;
const FLOW_RETURNS: u8 = 2;
const FLOW_BREAKS: u8 = 4;
const FLOW_CONTINUES: u8 = 8;

fn checked_signed_left_shift(value: i128, shift: u32) -> Option<i128> {
    let shifted = value.checked_shl(shift)?;
    (shifted >> shift == value).then_some(shifted)
}

fn checked_unsigned_left_shift(value: u128, shift: u32) -> Option<u128> {
    let shifted = value.checked_shl(shift)?;
    (shifted >> shift == value).then_some(shifted)
}

fn constant_integer(expression: &HirExpr) -> Option<i128> {
    match &expression.kind {
        HirExprKind::Integer(value) => value.parse().ok(),
        HirExprKind::Unary { operator, operand } if operator.as_str() == "-" => {
            constant_integer(operand)?.checked_neg()
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } => {
            let left = constant_integer(left)?;
            let right = constant_integer(right)?;
            match operator.as_str() {
                "+" => left.checked_add(right),
                "-" => left.checked_sub(right),
                "*" => left.checked_mul(right),
                "/" => left.checked_div(right),
                "//" => left.checked_div_euclid(right),
                "%" => left.checked_rem(right),
                "**" => u32::try_from(right)
                    .ok()
                    .and_then(|power| left.checked_pow(power)),
                "&" => Some(left & right),
                "|" => Some(left | right),
                "^" => Some(left ^ right),
                "<<" => u32::try_from(right)
                    .ok()
                    .and_then(|shift| checked_signed_left_shift(left, shift)),
                ">>" => u32::try_from(right)
                    .ok()
                    .and_then(|shift| left.checked_shr(shift)),
                _ => None,
            }
        }
        _ => None,
    }
}

fn constant_unsigned(expression: &HirExpr) -> Option<u128> {
    match &expression.kind {
        HirExprKind::Integer(value) => value.parse().ok(),
        HirExprKind::Binary {
            left,
            operator,
            right,
        } => {
            let left = constant_unsigned(left)?;
            let right = constant_unsigned(right)?;
            match operator.as_str() {
                "+" => left.checked_add(right),
                "-" => left.checked_sub(right),
                "*" => left.checked_mul(right),
                "/" | "//" => left.checked_div(right),
                "%" => left.checked_rem(right),
                "**" => u32::try_from(right)
                    .ok()
                    .and_then(|power| left.checked_pow(power)),
                "&" => Some(left & right),
                "|" => Some(left | right),
                "^" => Some(left ^ right),
                "<<" => u32::try_from(right)
                    .ok()
                    .and_then(|shift| checked_unsigned_left_shift(left, shift)),
                ">>" => u32::try_from(right)
                    .ok()
                    .and_then(|shift| left.checked_shr(shift)),
                _ => None,
            }
        }
        _ => None,
    }
}

fn constant_text(expression: &HirExpr) -> Option<String> {
    match &expression.kind {
        HirExprKind::Text(value) => Some(value.clone()),
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if operator.as_str() == "+" && left.ty == HirType::Text && right.ty == HirType::Text => {
            let left = constant_text(left)?;
            let right = constant_text(right)?;
            let length = left.len().checked_add(right.len())?;
            if length > 1_048_576 {
                return None;
            }
            let mut value = String::with_capacity(length);
            value.push_str(&left);
            value.push_str(&right);
            Some(value)
        }
        _ => None,
    }
}

fn constant_boolean(expression: &HirExpr) -> Option<bool> {
    match &expression.kind {
        HirExprKind::Bool(value) => Some(*value),
        HirExprKind::Unary { operator, operand } if operator.as_str() == "!" => {
            constant_boolean(operand).map(|value| !value)
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } => {
            if let (HirExprKind::Local(left), HirExprKind::Local(right)) = (&left.kind, &right.kind)
                && left == right
            {
                return match operator.as_str() {
                    "==" | "<=" | ">=" => Some(true),
                    "!=" | "<" | ">" => Some(false),
                    _ => None,
                };
            }
            match operator.as_str() {
                "y" => match (constant_boolean(left), constant_boolean(right)) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (Some(true), Some(true)) => Some(true),
                    _ => None,
                },
                "o" => match (constant_boolean(left), constant_boolean(right)) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                },
                "==" | "!=" if left.ty == HirType::Bool && right.ty == HirType::Bool => {
                    let (Some(left), Some(right)) =
                        (constant_boolean(left), constant_boolean(right))
                    else {
                        return None;
                    };
                    Some(if operator.as_str() == "==" {
                        left == right
                    } else {
                        left != right
                    })
                }
                "==" | "!=" if left.ty == HirType::Text && right.ty == HirType::Text => {
                    let (Some(left), Some(right)) = (constant_text(left), constant_text(right))
                    else {
                        return None;
                    };
                    Some(if operator.as_str() == "==" {
                        left == right
                    } else {
                        left != right
                    })
                }
                "==" | "!=" | "<" | "<=" | ">" | ">=" => {
                    if matches!(
                        (left.ty, right.ty),
                        (
                            HirType::Integer { signed: false, .. },
                            HirType::Integer { signed: false, .. }
                        )
                    ) {
                        let (Some(left), Some(right)) =
                            (constant_unsigned(left), constant_unsigned(right))
                        else {
                            return None;
                        };
                        Some(match operator.as_str() {
                            "==" => left == right,
                            "!=" => left != right,
                            "<" => left < right,
                            "<=" => left <= right,
                            ">" => left > right,
                            ">=" => left >= right,
                            _ => return None,
                        })
                    } else {
                        let (Some(left), Some(right)) =
                            (constant_integer(left), constant_integer(right))
                        else {
                            return None;
                        };
                        Some(match operator.as_str() {
                            "==" => left == right,
                            "!=" => left != right,
                            "<" => left < right,
                            "<=" => left <= right,
                            ">" => left > right,
                            ">=" => left >= right,
                            _ => return None,
                        })
                    }
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn conditional_flow(condition: &HirExpr, branch: &HirBlock, remaining: u8) -> u8 {
    match constant_boolean(condition) {
        Some(true) => block_flow(branch),
        Some(false) => remaining,
        None => block_flow(branch) | remaining,
    }
}

fn block_flow(block: &HirBlock) -> u8 {
    let mut flow = FLOW_FALLS;
    for statement in &block.statements {
        if flow & FLOW_FALLS == 0 {
            break;
        }
        let next = match statement {
            HirStatement::Let { .. }
            | HirStatement::Declare { .. }
            | HirStatement::Assign { .. } => FLOW_FALLS,
            HirStatement::Return { .. } => FLOW_RETURNS,
            HirStatement::Break { .. } => FLOW_BREAKS,
            HirStatement::Continue { .. } => FLOW_CONTINUES,
            HirStatement::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                let mut remaining = else_branch.as_ref().map(block_flow).unwrap_or(FLOW_FALLS);
                for (branch_condition, branch) in else_if_branches.iter().rev() {
                    remaining = conditional_flow(branch_condition, branch, remaining);
                }
                conditional_flow(condition, then_branch, remaining)
            }
            HirStatement::While {
                condition, body, ..
            } => {
                let body_flow = block_flow(body);
                match constant_boolean(condition) {
                    Some(false) => FLOW_FALLS,
                    Some(true) => {
                        let mut loop_flow = body_flow & FLOW_RETURNS;
                        if body_flow & FLOW_BREAKS != 0 {
                            loop_flow |= FLOW_FALLS;
                        }
                        loop_flow
                    }
                    None => FLOW_FALLS | (body_flow & FLOW_RETURNS),
                }
            }
        };
        flow = (flow & !FLOW_FALLS) | next;
    }
    flow
}

fn collect_hir_expr_calls(expression: &HirExpr, calls: &mut Vec<(SymbolId, Span)>) {
    match &expression.kind {
        HirExprKind::Call {
            function,
            arguments,
        } => {
            calls.push((*function, expression.span));
            for argument in arguments {
                collect_hir_expr_calls(argument, calls);
            }
        }
        HirExprKind::Unary { operand, .. } => collect_hir_expr_calls(operand, calls),
        HirExprKind::Quantized {
            raw,
            scale,
            zero_point,
            ..
        } => {
            collect_hir_expr_calls(raw, calls);
            collect_hir_expr_calls(scale, calls);
            collect_hir_expr_calls(zero_point, calls);
        }
        HirExprKind::Binary { left, right, .. } => {
            collect_hir_expr_calls(left, calls);
            collect_hir_expr_calls(right, calls);
        }
        HirExprKind::Integer(_)
        | HirExprKind::BigInteger(_)
        | HirExprKind::Decimal { .. }
        | HirExprKind::Float32(_)
        | HirExprKind::Float64(_)
        | HirExprKind::Text(_)
        | HirExprKind::Bool(_)
        | HirExprKind::Local(_)
        | HirExprKind::Result
        | HirExprKind::Error => {}
    }
}

fn collect_hir_block_calls(block: &HirBlock, calls: &mut Vec<(SymbolId, Span)>) {
    for statement in &block.statements {
        match statement {
            HirStatement::Let { value, .. } | HirStatement::Assign { value, .. } => {
                collect_hir_expr_calls(value, calls);
            }
            HirStatement::Return {
                value: Some(value), ..
            } => {
                collect_hir_expr_calls(value, calls);
            }
            HirStatement::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                collect_hir_expr_calls(condition, calls);
                collect_hir_block_calls(then_branch, calls);
                for (condition, branch) in else_if_branches {
                    collect_hir_expr_calls(condition, calls);
                    collect_hir_block_calls(branch, calls);
                }
                if let Some(branch) = else_branch {
                    collect_hir_block_calls(branch, calls);
                }
            }
            HirStatement::While {
                condition, body, ..
            } => {
                collect_hir_expr_calls(condition, calls);
                collect_hir_block_calls(body, calls);
            }
            HirStatement::Declare { .. }
            | HirStatement::Return { value: None, .. }
            | HirStatement::Break { .. }
            | HirStatement::Continue { .. } => {}
        }
    }
}

fn valid_type(ty: HirType) -> bool {
    match ty {
        HirType::Integer { bits, .. } => {
            matches!(bits, 8 | 16 | 32 | 64 | 128)
                && ty
                    .numeric_contract()
                    .is_some_and(|contract| contract.validate().is_ok())
        }
        HirType::Numeric(numeric) => {
            numeric.is_quantized()
                || ty
                    .numeric_contract()
                    .is_some_and(|contract| contract.validate().is_ok())
        }
        HirType::Unit | HirType::Bool | HirType::Text => true,
        HirType::Unknown => false,
    }
}

fn valid_identifier(name: &str) -> bool {
    const RESERVED: &[&str] = &["verdadero", "falso", "y", "o"];
    let mut characters = name.chars();
    !name.is_empty()
        && !RESERVED.contains(&name)
        && characters
            .next()
            .is_some_and(|first| first == '_' || first.is_alphabetic())
        && characters.all(|character| character == '_' || character.is_alphanumeric())
}

fn valid_module_path(path: &str) -> bool {
    !path.is_empty() && path.split('.').all(valid_identifier)
}

fn collect_block_types(
    block: &HirBlock,
    types: &mut HashMap<SymbolId, HirType>,
    errors: &mut Vec<HirValidationError>,
) {
    for statement in &block.statements {
        match statement {
            HirStatement::Let {
                symbol, ty, span, ..
            }
            | HirStatement::Declare { symbol, ty, span } => {
                if !valid_type(*ty) {
                    errors.push(HirValidationError {
                        message: "Tipo local HIR inválido".into(),
                        span: *span,
                    });
                }
                if types.insert(*symbol, *ty).is_some() {
                    errors.push(HirValidationError {
                        message: format!(
                            "SymbolId local {} definido más de una vez en HIR",
                            symbol.0
                        ),
                        span: *span,
                    });
                }
            }
            HirStatement::If {
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                collect_block_types(then_branch, types, errors);
                for (_, branch) in else_if_branches {
                    collect_block_types(branch, types, errors);
                }
                if let Some(branch) = else_branch {
                    collect_block_types(branch, types, errors);
                }
            }
            HirStatement::While { body, .. } => collect_block_types(body, types, errors),
            HirStatement::Assign { .. }
            | HirStatement::Return { .. }
            | HirStatement::Break { .. }
            | HirStatement::Continue { .. } => {}
        }
    }
}

fn check_symbol(
    symbols: &[Symbol],
    id: SymbolId,
    expected: SymbolKind,
    span: Span,
    errors: &mut Vec<HirValidationError>,
) {
    match symbols.get(id.0) {
        Some(symbol) if symbol.id == id && symbol.kind == expected => {}
        Some(_) => errors.push(HirValidationError {
            message: format!("SymbolId {} tiene una clase incompatible", id.0),
            span,
        }),
        None => errors.push(HirValidationError {
            message: format!("SymbolId {} no existe", id.0),
            span,
        }),
    }
}

#[allow(clippy::too_many_arguments)] // explicit verifier context keeps validation pure
fn check_result_usage_expr(
    expression: &HirExpr,
    expected_result: HirType,
    allow_result: bool,
    errors: &mut Vec<HirValidationError>,
) {
    match &expression.kind {
        HirExprKind::Result => {
            if !allow_result || expression.ty != expected_result {
                errors.push(HirValidationError {
                    message: if allow_result {
                        "Tipo HIR de 'resultado' incompatible con el retorno de la función".into()
                    } else {
                        "'resultado' solo puede aparecer en postcondiciones".into()
                    },
                    span: expression.span,
                });
            }
        }
        HirExprKind::Call { arguments, .. } => {
            for argument in arguments {
                check_result_usage_expr(argument, expected_result, allow_result, errors);
            }
        }
        HirExprKind::Unary { operand, .. } => {
            check_result_usage_expr(operand, expected_result, allow_result, errors);
        }
        HirExprKind::Binary { left, right, .. } => {
            check_result_usage_expr(left, expected_result, allow_result, errors);
            check_result_usage_expr(right, expected_result, allow_result, errors);
        }
        HirExprKind::Quantized {
            raw,
            scale,
            zero_point,
            ..
        } => {
            check_result_usage_expr(raw, expected_result, allow_result, errors);
            check_result_usage_expr(scale, expected_result, allow_result, errors);
            check_result_usage_expr(zero_point, expected_result, allow_result, errors);
        }
        _ => {}
    }
}

fn check_result_usage_block(
    block: &HirBlock,
    expected_result: HirType,
    errors: &mut Vec<HirValidationError>,
) {
    for statement in &block.statements {
        match statement {
            HirStatement::Let { value, .. } | HirStatement::Assign { value, .. } => {
                check_result_usage_expr(value, expected_result, false, errors);
            }
            HirStatement::Return {
                value: Some(value), ..
            } => {
                check_result_usage_expr(value, expected_result, false, errors);
            }
            HirStatement::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                check_result_usage_expr(condition, expected_result, false, errors);
                check_result_usage_block(then_branch, expected_result, errors);
                for (condition, branch) in else_if_branches {
                    check_result_usage_expr(condition, expected_result, false, errors);
                    check_result_usage_block(branch, expected_result, errors);
                }
                if let Some(branch) = else_branch {
                    check_result_usage_block(branch, expected_result, errors);
                }
            }
            HirStatement::While {
                condition, body, ..
            } => {
                check_result_usage_expr(condition, expected_result, false, errors);
                check_result_usage_block(body, expected_result, errors);
            }
            HirStatement::Declare { .. }
            | HirStatement::Return { value: None, .. }
            | HirStatement::Break { .. }
            | HirStatement::Continue { .. } => {}
        }
    }
}

#[allow(clippy::too_many_arguments)] // explicit HIR verifier context
fn validate_expr(
    symbols: &[Symbol],
    symbol_types: &HashMap<SymbolId, HirType>,
    visible: &HashSet<SymbolId>,
    signatures: &HashMap<SymbolId, (Vec<HirType>, Option<HirType>)>,
    owner: Option<&str>,
    expression: &HirExpr,
    negative_literal: bool,
    errors: &mut Vec<HirValidationError>,
) {
    if !valid_type(expression.ty) {
        errors.push(HirValidationError {
            message: "Tipo de expresión HIR inválido".into(),
            span: expression.span,
        });
    }

    match &expression.kind {
        HirExprKind::Integer(value) => {
            let valid = if negative_literal {
                expression.ty.accepts_negative_integer(value)
            } else {
                expression.ty.accepts_integer(value)
            };
            if !valid {
                errors.push(HirValidationError {
                    message: "Literal entero HIR fuera del rango de su tipo".into(),
                    span: expression.span,
                });
            }
        }
        HirExprKind::BigInteger(value) => {
            if expression.ty != HirType::Numeric(crate::numeric::NumericType::BigInt)
                || !crate::numeric::is_valid_integer_literal(value)
            {
                errors.push(HirValidationError {
                    message: "Literal BigInt HIR inválido".into(),
                    span: expression.span,
                });
            }
        }
        HirExprKind::Decimal { ty, value } => {
            if expression.ty != HirType::Numeric(*ty)
                || crate::numeric::parse_decimal_literal(value) != Some(*ty)
            {
                errors.push(HirValidationError {
                    message: "Literal decimal HIR inválido".into(),
                    span: expression.span,
                });
            }
        }
        HirExprKind::Quantized {
            ty,
            raw,
            scale,
            zero_point,
        } => {
            let unsigned = *ty == crate::numeric::NumericType::QUInt8;
            let integer_type = HirType::Integer {
                bits: if unsigned { 128 } else { 8 },
                signed: !unsigned,
            };
            if !ty.is_quantized()
                || expression.ty != HirType::Numeric(*ty)
                || raw.ty != integer_type
                || scale.ty != HirType::Numeric(crate::numeric::NumericType::F32)
                || zero_point.ty != integer_type
            {
                errors.push(HirValidationError {
                    message: "Constructor cuantizado HIR inválido".into(),
                    span: expression.span,
                });
            }
            validate_expr(
                symbols,
                symbol_types,
                visible,
                signatures,
                owner,
                raw,
                false,
                errors,
            );
            validate_expr(
                symbols,
                symbol_types,
                visible,
                signatures,
                owner,
                scale,
                false,
                errors,
            );
            validate_expr(
                symbols,
                symbol_types,
                visible,
                signatures,
                owner,
                zero_point,
                false,
                errors,
            );
        }
        HirExprKind::Float32(bits) => {
            if expression.ty != HirType::Numeric(crate::numeric::NumericType::F32)
                || !f32::from_bits(*bits).is_finite()
            {
                errors.push(HirValidationError {
                    message: "Literal Real32 HIR inválido".into(),
                    span: expression.span,
                });
            }
        }
        HirExprKind::Float64(bits) => {
            if expression.ty != HirType::Numeric(crate::numeric::NumericType::F64)
                || !f64::from_bits(*bits).is_finite()
            {
                errors.push(HirValidationError {
                    message: "Literal Real64 HIR inválido".into(),
                    span: expression.span,
                });
            }
        }
        HirExprKind::Text(_) if expression.ty != HirType::Text => {
            errors.push(HirValidationError {
                message: "Literal de texto HIR con tipo incompatible".into(),
                span: expression.span,
            });
        }
        HirExprKind::Bool(_) if expression.ty != HirType::Bool => {
            errors.push(HirValidationError {
                message: "Literal booleano HIR con tipo incompatible".into(),
                span: expression.span,
            });
        }
        HirExprKind::Local(id) => {
            match symbols.get(id.0) {
                Some(symbol)
                    if symbol.id == *id
                        && matches!(symbol.kind, SymbolKind::Parameter | SymbolKind::Local)
                        && symbol.owner.as_deref() == owner
                        && visible.contains(id) => {}
                _ => errors.push(HirValidationError {
                    message: format!("Referencia local inválida a SymbolId {}", id.0),
                    span: expression.span,
                }),
            }
            if symbol_types.get(id) != Some(&expression.ty) {
                errors.push(HirValidationError {
                    message: format!("Tipo HIR incorrecto para SymbolId {}", id.0),
                    span: expression.span,
                });
            }
        }
        HirExprKind::Call {
            function,
            arguments,
        } => {
            check_symbol(
                symbols,
                *function,
                SymbolKind::Function,
                expression.span,
                errors,
            );
            for argument in arguments {
                validate_expr(
                    symbols,
                    symbol_types,
                    visible,
                    signatures,
                    owner,
                    argument,
                    false,
                    errors,
                );
            }
            match signatures.get(function) {
                Some((parameters, result)) => {
                    if arguments.len() != parameters.len() {
                        errors.push(HirValidationError {
                            message: format!(
                                "Aridad de llamada HIR incorrecta: se esperaban {} argumentos y llegaron {}",
                                parameters.len(),
                                arguments.len()
                            ),
                            span: expression.span,
                        });
                    }
                    for (argument, expected) in arguments.iter().zip(parameters) {
                        if argument.ty != *expected {
                            errors.push(HirValidationError {
                                message: "Tipo de argumento HIR incompatible con la firma".into(),
                                span: argument.span,
                            });
                        }
                    }
                    if expression.ty != result.unwrap_or(HirType::Unknown) {
                        errors.push(HirValidationError {
                            message: "Tipo de resultado HIR incompatible con la firma".into(),
                            span: expression.span,
                        });
                    }
                }
                None => errors.push(HirValidationError {
                    message: "Llamada HIR sin firma de función".into(),
                    span: expression.span,
                }),
            }
        }
        HirExprKind::Unary { operator, operand } => {
            validate_expr(
                symbols,
                symbol_types,
                visible,
                signatures,
                owner,
                operand,
                operator.as_str() == "-" && matches!(&operand.kind, HirExprKind::Integer(_)),
                errors,
            );
            let valid = match operator.as_str() {
                "+" => {
                    operand
                        .ty
                        .numeric_type()
                        .is_some_and(crate::numeric::NumericType::supports_arithmetic)
                        && expression.ty == operand.ty
                }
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
                        && expression.ty == HirType::Bool
                }
                "abs" | "valor_absoluto" => operand.ty.numeric_type().is_some_and(|numeric| {
                    let expected = match numeric {
                        crate::numeric::NumericType::C64 => {
                            HirType::from_numeric_type(crate::numeric::NumericType::F32)
                        }
                        crate::numeric::NumericType::C128 => {
                            HirType::from_numeric_type(crate::numeric::NumericType::F64)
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
                        (numeric.is_float() || numeric.is_complex()) && expression.ty == operand.ty
                    })
                }
                "cast" => operand
                    .ty
                    .numeric_type()
                    .zip(expression.ty.numeric_type())
                    .is_some_and(|(source, target)| {
                        source.conversion_to(target) != crate::numeric::ConversionKind::Unsupported
                    }),
                "!" => operand.ty == HirType::Bool && expression.ty == HirType::Bool,
                _ => false,
            };
            if !valid {
                errors.push(HirValidationError {
                    message: "Operación unaria HIR con tipos incompatibles".into(),
                    span: expression.span,
                });
            }
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } => {
            validate_expr(
                symbols,
                symbol_types,
                visible,
                signatures,
                owner,
                left,
                false,
                errors,
            );
            validate_expr(
                symbols,
                symbol_types,
                visible,
                signatures,
                owner,
                right,
                false,
                errors,
            );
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
                "interval" | "interval_open" | "interval_open_lower" | "interval_open_upper" => {
                    match expression.ty.numeric_type() {
                        Some(crate::numeric::NumericType::Interval32) => {
                            left.ty.numeric_type() == Some(crate::numeric::NumericType::F32)
                                && right.ty.numeric_type() == Some(crate::numeric::NumericType::F32)
                        }
                        Some(crate::numeric::NumericType::Interval64) => {
                            left.ty.numeric_type() == Some(crate::numeric::NumericType::F64)
                                && right.ty.numeric_type() == Some(crate::numeric::NumericType::F64)
                        }
                        _ => false,
                    }
                }
                "rational" => {
                    left.ty.is_integer()
                        && right.ty.is_integer()
                        && expression.ty == HirType::Numeric(crate::numeric::NumericType::Rational)
                }
                "+" if left.ty == HirType::Text && right.ty == HirType::Text => {
                    expression.ty == HirType::Text
                }
                "+" | "-" | "*" | "/" | "//" | "%" | "**" => left
                    .ty
                    .numeric_type()
                    .zip(right.ty.numeric_type())
                    .filter(|(left, right)| {
                        left.supports_arithmetic() && right.supports_arithmetic()
                    })
                    .and_then(|(left, right)| left.promote(right).ok())
                    .filter(|promoted| promoted.supports_binary_operator(operator.as_str()))
                    .is_some_and(|promoted| expression.ty == HirType::from_numeric_type(promoted)),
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
                            && expression.ty == HirType::Bool
                    }),
                "==" | "!=" => {
                    (left.ty == right.ty
                        || left
                            .ty
                            .numeric_type()
                            .zip(right.ty.numeric_type())
                            .is_some_and(|(left, right)| left.promote(right).is_ok()))
                        && left.ty != HirType::Unknown
                        && expression.ty == HirType::Bool
                }
                "y" | "o" => {
                    left.ty == HirType::Bool
                        && right.ty == HirType::Bool
                        && expression.ty == HirType::Bool
                }
                _ => false,
            };
            if !valid {
                errors.push(HirValidationError {
                    message: "Operación binaria HIR con tipos incompatibles".into(),
                    span: expression.span,
                });
            }
        }
        HirExprKind::Result => {}
        HirExprKind::Error => errors.push(HirValidationError {
            message: "La HIR contiene una expresión de error".into(),
            span: expression.span,
        }),
        HirExprKind::Text(_) | HirExprKind::Bool(_) => {}
    }
}

#[allow(clippy::too_many_arguments)] // explicit verifier context keeps validation pure
fn validate_block(
    symbols: &[Symbol],
    symbol_types: &HashMap<SymbolId, HirType>,
    signatures: &HashMap<SymbolId, (Vec<HirType>, Option<HirType>)>,
    owner: Option<&str>,
    return_type: Option<HirType>,
    allow_return: bool,
    visible: &mut HashSet<SymbolId>,
    scope_names: &mut HashSet<String>,
    loop_depth: usize,
    block: &HirBlock,
    errors: &mut Vec<HirValidationError>,
) {
    for statement in &block.statements {
        match statement {
            HirStatement::Let {
                symbol,
                ty,
                mutable,
                value,
                span,
            } => {
                check_symbol(symbols, *symbol, SymbolKind::Local, *span, errors);
                if let Some(declaration) = symbols.get(symbol.0)
                    && (declaration.owner.as_deref() != owner || declaration.mutable != *mutable)
                {
                    errors.push(HirValidationError {
                        message: "Metadatos de declaración HIR incompatibles con el símbolo".into(),
                        span: *span,
                    });
                }
                if symbol_types.get(symbol) != Some(ty) || value.ty != *ty {
                    errors.push(HirValidationError {
                        message: "Tipo de declaración HIR incompatible con su inicializador".into(),
                        span: *span,
                    });
                }
                validate_expr(
                    symbols,
                    symbol_types,
                    visible,
                    signatures,
                    owner,
                    value,
                    false,
                    errors,
                );
                if let Some(declaration) = symbols.get(symbol.0)
                    && !scope_names.insert(declaration.name.clone())
                {
                    errors.push(HirValidationError {
                        message: format!(
                            "Nombre local duplicado en el mismo ámbito HIR: '{}'",
                            declaration.name
                        ),
                        span: *span,
                    });
                }
                visible.insert(*symbol);
            }
            HirStatement::Declare { symbol, ty, span } => {
                check_symbol(symbols, *symbol, SymbolKind::Local, *span, errors);
                if let Some(declaration) = symbols.get(symbol.0)
                    && (declaration.owner.as_deref() != owner || !declaration.mutable)
                {
                    errors.push(HirValidationError {
                            message: "Una declaración sin inicializador debe ser mutable y pertenecer al ámbito correcto".into(),
                            span: *span,
                        });
                }
                if symbol_types.get(symbol) != Some(ty) {
                    errors.push(HirValidationError {
                        message: "Tipo de declaración HIR inconsistente".into(),
                        span: *span,
                    });
                }
                if let Some(declaration) = symbols.get(symbol.0)
                    && !scope_names.insert(declaration.name.clone())
                {
                    errors.push(HirValidationError {
                        message: format!(
                            "Nombre local duplicado en el mismo ámbito HIR: '{}'",
                            declaration.name
                        ),
                        span: *span,
                    });
                }
                visible.insert(*symbol);
            }
            HirStatement::Assign {
                target,
                value,
                span,
            } => {
                match symbols.get(target.0) {
                    Some(symbol)
                        if symbol.id == *target
                            && symbol.kind == SymbolKind::Local
                            && symbol.mutable
                            && symbol.owner.as_deref() == owner
                            && visible.contains(target) => {}
                    Some(_) => errors.push(HirValidationError {
                        message: "La asignación HIR requiere un local mutable del ámbito actual"
                            .into(),
                        span: *span,
                    }),
                    None => errors.push(HirValidationError {
                        message: format!("Destino HIR inexistente {}", target.0),
                        span: *span,
                    }),
                }
                if symbol_types.get(target) != Some(&value.ty) {
                    errors.push(HirValidationError {
                        message: "Tipo de asignación HIR incompatible".into(),
                        span: *span,
                    });
                }
                validate_expr(
                    symbols,
                    symbol_types,
                    visible,
                    signatures,
                    owner,
                    value,
                    false,
                    errors,
                );
            }
            HirStatement::Return { value, span } => {
                if !allow_return {
                    errors.push(HirValidationError {
                        message: "Retorno HIR fuera de una función".into(),
                        span: *span,
                    });
                }
                if let Some(value) = value {
                    validate_expr(
                        symbols,
                        symbol_types,
                        visible,
                        signatures,
                        owner,
                        value,
                        false,
                        errors,
                    );
                    if return_type.is_some_and(|expected| expected != value.ty) {
                        errors.push(HirValidationError {
                            message: "Tipo de retorno HIR incompatible con la firma".into(),
                            span: *span,
                        });
                    }
                } else if return_type.is_some_and(|expected| expected != HirType::Unit) {
                    errors.push(HirValidationError {
                        message: "Falta el valor de retorno requerido por la firma HIR".into(),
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
                validate_expr(
                    symbols,
                    symbol_types,
                    visible,
                    signatures,
                    owner,
                    condition,
                    false,
                    errors,
                );
                if condition.ty != HirType::Bool {
                    errors.push(HirValidationError {
                        message: "La condición HIR debe ser Booleano".into(),
                        span: condition.span,
                    });
                }
                let mut then_visible = (*visible).clone();
                let mut then_names = HashSet::new();
                validate_block(
                    symbols,
                    symbol_types,
                    signatures,
                    owner,
                    return_type,
                    allow_return,
                    &mut then_visible,
                    &mut then_names,
                    loop_depth,
                    then_branch,
                    errors,
                );
                for (condition, branch) in else_if_branches {
                    validate_expr(
                        symbols,
                        symbol_types,
                        visible,
                        signatures,
                        owner,
                        condition,
                        false,
                        errors,
                    );
                    if condition.ty != HirType::Bool {
                        errors.push(HirValidationError {
                            message: "La condición sino-si HIR debe ser Booleano".into(),
                            span: condition.span,
                        });
                    }
                    let mut branch_visible = (*visible).clone();
                    let mut branch_names = HashSet::new();
                    validate_block(
                        symbols,
                        symbol_types,
                        signatures,
                        owner,
                        return_type,
                        allow_return,
                        &mut branch_visible,
                        &mut branch_names,
                        loop_depth,
                        branch,
                        errors,
                    );
                }
                if let Some(branch) = else_branch {
                    let mut branch_visible = (*visible).clone();
                    let mut branch_names = HashSet::new();
                    validate_block(
                        symbols,
                        symbol_types,
                        signatures,
                        owner,
                        return_type,
                        allow_return,
                        &mut branch_visible,
                        &mut branch_names,
                        loop_depth,
                        branch,
                        errors,
                    );
                }
            }
            HirStatement::While {
                condition, body, ..
            } => {
                validate_expr(
                    symbols,
                    symbol_types,
                    visible,
                    signatures,
                    owner,
                    condition,
                    false,
                    errors,
                );
                if condition.ty != HirType::Bool {
                    errors.push(HirValidationError {
                        message: "La condición de bucle HIR debe ser Booleano".into(),
                        span: condition.span,
                    });
                }
                let mut body_visible = (*visible).clone();
                let mut body_names = HashSet::new();
                validate_block(
                    symbols,
                    symbol_types,
                    signatures,
                    owner,
                    return_type,
                    allow_return,
                    &mut body_visible,
                    &mut body_names,
                    loop_depth + 1,
                    body,
                    errors,
                );
            }
            HirStatement::Break { span } | HirStatement::Continue { span } if loop_depth == 0 => {
                errors.push(HirValidationError {
                    message: "Control de bucle HIR fuera de un bucle".into(),
                    span: *span,
                });
            }
            HirStatement::Break { .. } | HirStatement::Continue { .. } => {}
        }
    }
}

fn is_contextual_integer_expr(expression: &Expr) -> bool {
    match expression {
        Expr::Number(..) => true,
        Expr::Unary {
            operator, operand, ..
        } if operator == "-" => is_contextual_integer_expr(operand),
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if matches!(operator.as_str(), "+" | "-" | "*" | "/" | "%") => {
            is_contextual_integer_expr(left) && is_contextual_integer_expr(right)
        }
        _ => false,
    }
}

#[derive(Debug, Clone)]
struct FunctionSignature {
    parameters: Vec<HirType>,
    result: Option<HirType>,
}

struct HirLowerer<'a> {
    resolution: &'a Resolution,
    signatures: HashMap<SymbolId, FunctionSignature>,
    diagnostics: Vec<Diagnostic>,
    lowering_postcondition: bool,
    current_result_type: Option<HirType>,
}

impl HirLowerer<'_> {
    fn error(&mut self, message: impl Into<String>, span: Span) {
        self.diagnostics.push(Diagnostic {
            message: message.into(),
            span,
        });
    }

    fn named_type(&mut self, name: &str, span: Span) -> HirType {
        match HirType::from_name(name) {
            Some(ty) => ty,
            None => {
                if name == "Decimal" {
                    self.error(
                        format!(
                            "El tipo decimal '{name}' requiere un ADR de representación y precisión"
                        ),
                        span,
                    );
                } else {
                    self.error(format!("Tipo HIR no reconocido '{name}'"), span);
                }
                HirType::Unknown
            }
        }
    }

    fn compatible(&mut self, actual: HirType, expected: HirType, span: Span, context: &str) {
        if actual != HirType::Unknown && expected != HirType::Unknown && actual != expected {
            self.error(
                format!(
                    "Tipo incompatible en {context}: se esperaba {expected:?}, se obtuvo {actual:?}"
                ),
                span,
            );
        }
    }

    fn lower_expr(
        &mut self,
        expression: &Expr,
        environment: &HashMap<SymbolId, HirType>,
        expected: Option<HirType>,
    ) -> HirExpr {
        let span = expression.span();
        match expression {
            Expr::Number(value, _) => {
                if let Some(decimal_type) = crate::numeric::parse_decimal_literal(value) {
                    let ty = HirType::Numeric(decimal_type);
                    if expected.is_some_and(|expected| expected != ty) {
                        self.error(
                            format!(
                                "El literal decimal '{value}' tiene tipo {}; use una conversión explícita",
                                ty.name()
                            ),
                            span,
                        );
                        return HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        };
                    }
                    return HirExpr {
                        kind: HirExprKind::Decimal {
                            ty: decimal_type,
                            value: value.clone(),
                        },
                        ty,
                        span,
                    };
                }
                if value.contains('.') || value.contains('e') || value.contains('E') {
                    let target = match expected {
                        None => crate::numeric::NumericType::F64,
                        Some(ty) => match ty.numeric_type() {
                            Some(crate::numeric::NumericType::F32) => {
                                crate::numeric::NumericType::F32
                            }
                            Some(crate::numeric::NumericType::F64) => {
                                crate::numeric::NumericType::F64
                            }
                            _ => {
                                self.error(
                                    format!(
                                        "El literal real '{value}' requiere un destino Real32 o Real64"
                                    ),
                                    span,
                                );
                                return HirExpr {
                                    kind: HirExprKind::Error,
                                    ty: HirType::Unknown,
                                    span,
                                };
                            }
                        },
                    };
                    let Some(parsed) = crate::numeric::parse_float_literal(value) else {
                        self.error(
                            format!("Literal real no finito o inválido: '{value}'"),
                            span,
                        );
                        return HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        };
                    };
                    if target == crate::numeric::NumericType::F32 {
                        let narrowed = parsed as f32;
                        if !narrowed.is_finite() {
                            self.error(
                                format!("Literal real fuera del rango de Real32: '{value}'"),
                                span,
                            );
                            return HirExpr {
                                kind: HirExprKind::Error,
                                ty: HirType::Unknown,
                                span,
                            };
                        }
                        return HirExpr {
                            kind: HirExprKind::Float32(narrowed.to_bits()),
                            ty: HirType::Numeric(crate::numeric::NumericType::F32),
                            span,
                        };
                    }
                    return HirExpr {
                        kind: HirExprKind::Float64(parsed.to_bits()),
                        ty: HirType::Numeric(crate::numeric::NumericType::F64),
                        span,
                    };
                }
                if !crate::numeric::is_valid_integer_literal(value) {
                    self.error(format!("Literal entero inválido: '{value}'"), span);
                    return HirExpr {
                        kind: HirExprKind::Error,
                        ty: HirType::Unknown,
                        span,
                    };
                }
                let magnitude = crate::numeric::parse_integer_literal(value);
                let wants_big_integer =
                    expected == Some(HirType::Numeric(crate::numeric::NumericType::BigInt));
                if wants_big_integer {
                    return HirExpr {
                        kind: HirExprKind::BigInteger(value.clone()),
                        ty: HirType::Numeric(crate::numeric::NumericType::BigInt),
                        span,
                    };
                }
                let inferred = match magnitude {
                    Some(magnitude) if magnitude <= i64::MAX as u128 => HirType::Integer {
                        bits: 64,
                        signed: true,
                    },
                    Some(magnitude) if magnitude <= i128::MAX as u128 => HirType::Integer {
                        bits: 128,
                        signed: true,
                    },
                    Some(_) => HirType::Integer {
                        bits: 128,
                        signed: false,
                    },
                    None => {
                        self.error("Literal entero fuera del rango soportado por HIR", span);
                        HirType::Unknown
                    }
                };
                let ty = expected
                    .filter(|ty| ty.accepts_integer(value))
                    .unwrap_or(inferred);
                if let Some(expected) = expected {
                    self.compatible(ty, expected, span, "literal entero");
                }
                HirExpr {
                    kind: HirExprKind::Integer(value.clone()),
                    ty,
                    span,
                }
            }
            Expr::String(value, _) => {
                self.compatible(
                    HirType::Text,
                    expected.unwrap_or(HirType::Text),
                    span,
                    "texto",
                );
                HirExpr {
                    kind: HirExprKind::Text(value.clone()),
                    ty: HirType::Text,
                    span,
                }
            }
            Expr::Bool(value, _) => {
                self.compatible(
                    HirType::Bool,
                    expected.unwrap_or(HirType::Bool),
                    span,
                    "booleano",
                );
                HirExpr {
                    kind: HirExprKind::Bool(*value),
                    ty: HirType::Bool,
                    span,
                }
            }
            Expr::Name(name, _) if self.lowering_postcondition && name == "resultado" => {
                let ty = self.current_result_type.unwrap_or(HirType::Unit);
                if let Some(expected) = expected {
                    self.compatible(ty, expected, span, "resultado");
                }
                HirExpr {
                    kind: HirExprKind::Result,
                    ty,
                    span,
                }
            }
            Expr::Name(_, _) => match self.resolution.reference_at(span.start) {
                Some(id) => match environment.get(&id).copied() {
                    Some(ty) => HirExpr {
                        kind: HirExprKind::Local(id),
                        ty,
                        span,
                    },
                    None => {
                        self.error("El nombre resuelto no es un local visible en HIR", span);
                        HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        }
                    }
                },
                None => {
                    self.error("La expresión no tiene SymbolId resuelto", span);
                    HirExpr {
                        kind: HirExprKind::Error,
                        ty: HirType::Unknown,
                        span,
                    }
                }
            },
            Expr::Call {
                callee, arguments, ..
            } => {
                if let Expr::Name(name, _) = callee.as_ref()
                    && matches!(
                        name.as_str(),
                        "finito"
                            | "abs"
                            | "valor_absoluto"
                            | "sqrt"
                            | "exp"
                            | "ln"
                            | "sin"
                            | "cos"
                            | "tan"
                            | "sinh"
                            | "cosh"
                            | "tanh"
                            | "conjugado"
                            | "conj"
                    )
                {
                    if arguments.len() != 1 {
                        self.error(
                            format!("{name}(valor) requiere exactamente un argumento"),
                            span,
                        );
                        return HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        };
                    }
                    let value = self.lower_expr(&arguments[0], environment, None);
                    let Some(numeric) = value.ty.numeric_type() else {
                        self.error(
                            format!("{name}(valor) requiere un argumento numérico"),
                            span,
                        );
                        return HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        };
                    };
                    let is_abs = matches!(name.as_str(), "abs" | "valor_absoluto");
                    let supported = if is_abs {
                        numeric.supports_arithmetic()
                    } else {
                        match name.as_str() {
                            "sqrt" | "exp" | "ln" | "sin" | "cos" => {
                                numeric.is_float() || numeric.is_complex() || numeric.is_interval()
                            }
                            "tan" | "sinh" | "cosh" | "tanh" | "conjugado" | "conj" => {
                                numeric.is_float() || numeric.is_complex()
                            }
                            _ => false,
                        }
                    };
                    let result_type = if name == "finito" {
                        HirType::Bool
                    } else if supported && is_abs && numeric == crate::numeric::NumericType::C64 {
                        HirType::from_numeric_type(crate::numeric::NumericType::F32)
                    } else if supported && is_abs && numeric == crate::numeric::NumericType::C128 {
                        HirType::from_numeric_type(crate::numeric::NumericType::F64)
                    } else if supported {
                        value.ty
                    } else {
                        self.error(
                            format!("{name}(valor) no está definido para este dominio numérico"),
                            span,
                        );
                        return HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        };
                    };
                    let operator = if name == "finito" {
                        HirUnaryOp::IsFinite
                    } else if is_abs {
                        HirUnaryOp::Absolute
                    } else {
                        match HirUnaryOp::try_from(name.as_str()) {
                            Ok(operator) => operator,
                            Err(()) => {
                                self.error(
                                    format!("Operación unaria '{name}' sin opcode HIR"),
                                    span,
                                );
                                return HirExpr {
                                    kind: HirExprKind::Error,
                                    ty: HirType::Unknown,
                                    span,
                                };
                            }
                        }
                    };
                    return HirExpr {
                        kind: HirExprKind::Unary {
                            operator,
                            operand: Box::new(value),
                        },
                        ty: result_type,
                        span,
                    };
                }
                if let Expr::Name(name, _) = callee.as_ref()
                    && let Some(target) =
                        HirType::from_name(name).filter(|ty| ty.numeric_type().is_some())
                {
                    if arguments.len() == 3
                        && target.numeric_type().is_some_and(|ty| ty.is_quantized())
                    {
                        let target_numeric = target.numeric_type().unwrap();
                        let unsigned = target_numeric == crate::numeric::NumericType::QUInt8;
                        let integer_type = HirType::Integer {
                            bits: if unsigned { 128 } else { 8 },
                            signed: !unsigned,
                        };
                        let scale_type = HirType::Numeric(crate::numeric::NumericType::F32);
                        let raw = self.lower_expr(&arguments[0], environment, Some(integer_type));
                        let scale = self.lower_expr(&arguments[1], environment, Some(scale_type));
                        let zero_point =
                            self.lower_expr(&arguments[2], environment, Some(integer_type));
                        if raw.ty != integer_type
                            || scale.ty != scale_type
                            || zero_point.ty != integer_type
                        {
                            self.error(
                                format!("{} requiere raw/zero_point enteros y scale Real32", name),
                                span,
                            );
                            return HirExpr {
                                kind: HirExprKind::Error,
                                ty: HirType::Unknown,
                                span,
                            };
                        }
                        return HirExpr {
                            kind: HirExprKind::Quantized {
                                ty: target_numeric,
                                raw: Box::new(raw),
                                scale: Box::new(scale),
                                zero_point: Box::new(zero_point),
                            },
                            ty: target,
                            span,
                        };
                    }
                    if (arguments.len() == 2
                        || (arguments.len() == 4
                            && target
                                .numeric_type()
                                .is_some_and(|numeric| numeric.is_interval())))
                        && matches!(
                            target.numeric_type(),
                            Some(
                                crate::numeric::NumericType::C64
                                    | crate::numeric::NumericType::C128
                                    | crate::numeric::NumericType::Interval32
                                    | crate::numeric::NumericType::Interval64
                            )
                        )
                    {
                        let target_numeric = target.numeric_type().unwrap();
                        let component_numeric = match target_numeric {
                            crate::numeric::NumericType::C64
                            | crate::numeric::NumericType::Interval32 => {
                                crate::numeric::NumericType::F32
                            }
                            _ => crate::numeric::NumericType::F64,
                        };
                        let component_type = HirType::Numeric(component_numeric);
                        let first =
                            self.lower_expr(&arguments[0], environment, Some(component_type));
                        let second =
                            self.lower_expr(&arguments[1], environment, Some(component_type));
                        if first.ty != component_type || second.ty != component_type {
                            self.error(
                                format!(
                                    "{} requiere dos componentes de tipo {}",
                                    name,
                                    component_type.name()
                                ),
                                span,
                            );
                            return HirExpr {
                                kind: HirExprKind::Error,
                                ty: HirType::Unknown,
                                span,
                            };
                        }
                        let operator = if target_numeric.is_complex() {
                            "complex"
                        } else if arguments.len() == 2 {
                            "interval"
                        } else {
                            match (&arguments[2], &arguments[3]) {
                                (Expr::Bool(true, _), Expr::Bool(true, _)) => "interval_open",
                                (Expr::Bool(true, _), Expr::Bool(false, _)) => {
                                    "interval_open_lower"
                                }
                                (Expr::Bool(false, _), Expr::Bool(true, _)) => {
                                    "interval_open_upper"
                                }
                                (Expr::Bool(false, _), Expr::Bool(false, _)) => "interval",
                                _ => {
                                    self.error(
                                        "Los indicadores de apertura del intervalo deben ser booleanos literales",
                                        span,
                                    );
                                    return HirExpr {
                                        kind: HirExprKind::Error,
                                        ty: HirType::Unknown,
                                        span,
                                    };
                                }
                            }
                        };
                        let hir_operator = match HirBinaryOp::try_from(operator) {
                            Ok(operator) => operator,
                            Err(()) => {
                                self.error("Constructor numérico sin opcode HIR", span);
                                return HirExpr {
                                    kind: HirExprKind::Error,
                                    ty: HirType::Unknown,
                                    span,
                                };
                            }
                        };
                        return HirExpr {
                            kind: HirExprKind::Binary {
                                operator: hir_operator,
                                left: Box::new(first),
                                right: Box::new(second),
                            },
                            ty: target,
                            span,
                        };
                    }
                    if target == HirType::Numeric(crate::numeric::NumericType::Rational)
                        && arguments.len() == 2
                    {
                        let numerator = self.lower_expr(
                            &arguments[0],
                            environment,
                            Some(HirType::Integer {
                                bits: 128,
                                signed: true,
                            }),
                        );
                        let denominator = self.lower_expr(
                            &arguments[1],
                            environment,
                            Some(HirType::Integer {
                                bits: 128,
                                signed: false,
                            }),
                        );
                        if !numerator.ty.is_integer() || !denominator.ty.is_integer() {
                            self.error(
                                "Racional(numerador, denominador) requiere operandos enteros",
                                span,
                            );
                            return HirExpr {
                                kind: HirExprKind::Error,
                                ty: HirType::Unknown,
                                span,
                            };
                        }
                        return HirExpr {
                            kind: HirExprKind::Binary {
                                operator: HirBinaryOp::MakeRational,
                                left: Box::new(numerator),
                                right: Box::new(denominator),
                            },
                            ty: target,
                            span,
                        };
                    }
                    if arguments.len() != 1 {
                        self.error(
                            format!(
                                "La conversión numérica a {name} requiere exactamente un argumento"
                            ),
                            span,
                        );
                        return HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        };
                    }
                    let integer_literal_argument = match &arguments[0] {
                        Expr::Number(value, _) => {
                            !(value.contains('.') || value.contains('e') || value.contains('E'))
                        }
                        Expr::Unary {
                            operator, operand, ..
                        } if operator == "-" => matches!(
                            operand.as_ref(),
                            Expr::Number(value, _)
                                if !(value.contains('.')
                                    || value.contains('e')
                                    || value.contains('E'))
                        ),
                        _ => false,
                    };
                    let cast_expected = (target
                        == HirType::Numeric(crate::numeric::NumericType::BigInt)
                        && integer_literal_argument)
                        .then_some(target);
                    let value = self.lower_expr(&arguments[0], environment, cast_expected);
                    let Some(source_numeric) = value.ty.numeric_type() else {
                        self.error("La conversión numérica requiere un origen numérico", span);
                        return HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        };
                    };
                    let Some(target_numeric) = target.numeric_type() else {
                        self.error("El destino de conversión no es numérico", span);
                        return HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        };
                    };
                    if source_numeric.conversion_to(target_numeric)
                        == crate::numeric::ConversionKind::Unsupported
                    {
                        self.error(
                            format!(
                                "Conversión numérica no soportada: {} a {name}",
                                value.ty.name()
                            ),
                            span,
                        );
                        return HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        };
                    }
                    return HirExpr {
                        kind: HirExprKind::Unary {
                            operator: HirUnaryOp::Cast,
                            operand: Box::new(value),
                        },
                        ty: target,
                        span,
                    };
                }

                let function = self.resolution.reference_at(callee.span().start);
                let signature = function.and_then(|id| self.signatures.get(&id).cloned());
                let mut lowered = Vec::with_capacity(arguments.len());
                for (index, argument) in arguments.iter().enumerate() {
                    let argument_type = signature
                        .as_ref()
                        .and_then(|signature| signature.parameters.get(index).copied());
                    let value = self.lower_expr(argument, environment, argument_type);
                    if let Some(expected) = argument_type {
                        self.compatible(value.ty, expected, value.span, "argumento");
                    }
                    lowered.push(value);
                }
                match (function, signature) {
                    (Some(function), Some(signature)) => {
                        if lowered.len() != signature.parameters.len() {
                            self.error(
                                format!(
                                    "Aridad HIR incorrecta: se esperaban {} argumentos y llegaron {}",
                                    signature.parameters.len(),
                                    lowered.len()
                                ),
                                span,
                            );
                        }
                        HirExpr {
                            kind: HirExprKind::Call {
                                function,
                                arguments: lowered,
                            },
                            ty: signature.result.unwrap_or(HirType::Unknown),
                            span,
                        }
                    }
                    _ => {
                        self.error("Llamada HIR sin función resuelta o firma disponible", span);
                        HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        }
                    }
                }
            }
            Expr::Unary {
                operator, operand, ..
            } => {
                let (value, ty) = match operator.as_str() {
                    "+" => {
                        let value = self.lower_expr(operand, environment, expected);
                        let ty = value.ty;
                        (value, ty)
                    }
                    "-" => {
                        if let Expr::Number(magnitude, _) = operand.as_ref()
                            && let Some(decimal_type) =
                                crate::numeric::parse_decimal_literal(magnitude)
                        {
                            let ty = HirType::Numeric(decimal_type);
                            if expected.is_some_and(|expected| expected != ty) {
                                self.error(
                                    format!(
                                        "El literal decimal negativo '-{magnitude}' tiene tipo {}; use una conversión explícita",
                                        ty.name()
                                    ),
                                    span,
                                );
                                return HirExpr {
                                    kind: HirExprKind::Error,
                                    ty: HirType::Unknown,
                                    span,
                                };
                            }
                            let value = self.lower_expr(operand, environment, Some(ty));
                            return HirExpr {
                                kind: HirExprKind::Unary {
                                    operator: HirUnaryOp::Negate,
                                    operand: Box::new(value),
                                },
                                ty,
                                span,
                            };
                        }
                        if let Expr::Number(magnitude, _) = operand.as_ref()
                            && !(magnitude.contains('.')
                                || magnitude.contains('e')
                                || magnitude.contains('E'))
                        {
                            let wants_big_integer = expected
                                == Some(HirType::Numeric(crate::numeric::NumericType::BigInt));
                            if crate::numeric::is_valid_integer_literal(magnitude)
                                && wants_big_integer
                            {
                                let value = self.lower_expr(
                                    operand,
                                    environment,
                                    Some(HirType::Numeric(crate::numeric::NumericType::BigInt)),
                                );
                                return HirExpr {
                                    kind: HirExprKind::Unary {
                                        operator: HirUnaryOp::Negate,
                                        operand: Box::new(value),
                                    },
                                    ty: HirType::Numeric(crate::numeric::NumericType::BigInt),
                                    span,
                                };
                            }
                        }
                        if let Expr::Number(magnitude, _) = operand.as_ref()
                            && !(magnitude.contains('.')
                                || magnitude.contains('e')
                                || magnitude.contains('E'))
                        {
                            let required = expected.filter(|ty| ty.is_signed_integer()).unwrap_or(
                                HirType::Integer {
                                    bits: 64,
                                    signed: true,
                                },
                            );
                            if required.accepts_negative_integer(magnitude) {
                                (
                                    HirExpr {
                                        kind: HirExprKind::Integer(magnitude.clone()),
                                        ty: required,
                                        span: operand.span(),
                                    },
                                    required,
                                )
                            } else {
                                self.error(
                                    format!("Literal negativo fuera del rango de {required:?}"),
                                    span,
                                );
                                (
                                    HirExpr {
                                        kind: HirExprKind::Error,
                                        ty: HirType::Unknown,
                                        span: operand.span(),
                                    },
                                    HirType::Unknown,
                                )
                            }
                        } else {
                            let expected_numeric = expected.filter(|ty| {
                                ty.numeric_type()
                                    .is_some_and(crate::numeric::NumericType::supports_negation)
                            });
                            let value = self.lower_expr(operand, environment, expected_numeric);
                            let supports_negation = value
                                .ty
                                .numeric_type()
                                .is_some_and(crate::numeric::NumericType::supports_negation);
                            if supports_negation
                                && expected_numeric.is_none_or(|required| value.ty == required)
                            {
                                let ty = value.ty;
                                (value, ty)
                            } else {
                                self.error(
                                    "El operador '-' requiere un tipo numérico con negación definida",
                                    span,
                                );
                                (value, HirType::Unknown)
                            }
                        }
                    }
                    "!" => {
                        let value = self.lower_expr(operand, environment, Some(HirType::Bool));
                        if value.ty == HirType::Bool {
                            (value, HirType::Bool)
                        } else {
                            self.error("El operador '!' requiere Booleano", span);
                            (value, HirType::Unknown)
                        }
                    }
                    _ => {
                        self.error(
                            format!("Operador unario HIR no soportado '{operator}'"),
                            span,
                        );
                        (
                            HirExpr {
                                kind: HirExprKind::Error,
                                ty: HirType::Unknown,
                                span: operand.span(),
                            },
                            HirType::Unknown,
                        )
                    }
                };
                let hir_operator = match HirUnaryOp::try_from(operator.as_str()) {
                    Ok(operator) => operator,
                    Err(()) => {
                        return HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        };
                    }
                };
                if let Some(expected) = expected {
                    self.compatible(ty, expected, span, "expresión unaria");
                }
                HirExpr {
                    kind: HirExprKind::Unary {
                        operator: hir_operator,
                        operand: Box::new(value),
                    },
                    ty,
                    span,
                }
            }
            Expr::Binary {
                left,
                operator,
                right,
                ..
            } => {
                let contextual_integer = expected.filter(|ty| {
                    ty.is_integer()
                        && matches!(
                            operator.as_str(),
                            "+" | "-"
                                | "*"
                                | "/"
                                | "//"
                                | "%"
                                | "**"
                                | "&"
                                | "|"
                                | "^"
                                | "<<"
                                | ">>"
                        )
                });
                let (lhs, rhs) = if contextual_integer.is_none()
                    && is_contextual_integer_expr(left)
                    && !is_contextual_integer_expr(right)
                {
                    let rhs = self.lower_expr(right, environment, None);
                    let lhs_expected = rhs.ty.is_integer().then_some(rhs.ty);
                    let lhs = self.lower_expr(left, environment, lhs_expected);
                    (lhs, rhs)
                } else {
                    let lhs = self.lower_expr(left, environment, contextual_integer);
                    let rhs_expected = (lhs.ty != HirType::Unknown)
                        .then_some(lhs.ty)
                        .or(contextual_integer);
                    let rhs = self.lower_expr(right, environment, rhs_expected);
                    (lhs, rhs)
                };
                let ty = match operator.as_str() {
                    "+" if lhs.ty == HirType::Text && rhs.ty == HirType::Text => HirType::Text,
                    "+" | "-" | "*" | "/" | "//" | "%" | "**" => {
                        let promoted = lhs
                            .ty
                            .numeric_type()
                            .zip(rhs.ty.numeric_type())
                            .filter(|(left, right)| {
                                left.supports_arithmetic() && right.supports_arithmetic()
                            })
                            .and_then(|(left, right)| left.promote(right).ok())
                            .filter(|promoted| {
                                promoted.supports_binary_operator(operator.as_str())
                            });
                        if let Some(promoted) = promoted {
                            HirType::from_numeric_type(promoted)
                        } else {
                            self.error(
                                format!(
                                    "El operador '{operator}' no está soportado para {} y {}",
                                    lhs.ty.name(),
                                    rhs.ty.name()
                                ),
                                span,
                            );
                            HirType::Unknown
                        }
                    }
                    "&" | "|" | "^" | "<<" | ">>" => {
                        if lhs.ty.is_integer() && lhs.ty == rhs.ty {
                            lhs.ty
                        } else {
                            self.error(
                                format!("El operador '{operator}' requiere enteros del mismo tipo"),
                                span,
                            );
                            HirType::Unknown
                        }
                    }
                    "y" | "o" => {
                        if lhs.ty == HirType::Bool && rhs.ty == HirType::Bool {
                            HirType::Bool
                        } else {
                            self.error(format!("El operador '{operator}' requiere Booleano"), span);
                            HirType::Unknown
                        }
                    }
                    "==" | "!=" => {
                        let compatible = lhs.ty == rhs.ty
                            || lhs
                                .ty
                                .numeric_type()
                                .zip(rhs.ty.numeric_type())
                                .is_some_and(|(left, right)| left.promote(right).is_ok());
                        if compatible && lhs.ty != HirType::Unknown {
                            HirType::Bool
                        } else {
                            self.error("La igualdad requiere operandos compatibles", span);
                            HirType::Unknown
                        }
                    }
                    "<" | "<=" | ">" | ">=" => {
                        let compatible = lhs
                            .ty
                            .numeric_type()
                            .zip(rhs.ty.numeric_type())
                            .is_some_and(|(left, right)| {
                                left.supports_ordering()
                                    && right.supports_ordering()
                                    && left.promote(right).is_ok()
                            });
                        if compatible {
                            HirType::Bool
                        } else {
                            self.error(
                                "La comparación de orden requiere tipos numéricos ordenables",
                                span,
                            );
                            HirType::Unknown
                        }
                    }
                    _ => {
                        self.error(
                            format!("Operador binario HIR no soportado '{operator}'"),
                            span,
                        );
                        HirType::Unknown
                    }
                };
                let hir_operator = match HirBinaryOp::try_from(operator.as_str()) {
                    Ok(operator) => operator,
                    Err(()) => {
                        return HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        };
                    }
                };
                if let Some(expected) = expected {
                    self.compatible(ty, expected, span, "expresión");
                }
                HirExpr {
                    kind: HirExprKind::Binary {
                        left: Box::new(lhs),
                        operator: hir_operator,
                        right: Box::new(rhs),
                    },
                    ty,
                    span,
                }
            }
        }
    }

    fn lower_block(
        &mut self,
        block: &Block,
        environment: &mut HashMap<SymbolId, HirType>,
        return_type: Option<HirType>,
    ) -> HirBlock {
        let mut statements = Vec::with_capacity(block.statements.len());
        for statement in &block.statements {
            match statement {
                Statement::Let {
                    name,
                    value,
                    type_name,
                    mutable,
                    span,
                } => {
                    let declared = type_name
                        .as_deref()
                        .map(|name| self.named_type(name, *span));
                    let value = self.lower_expr(value, environment, declared);
                    let ty = declared.unwrap_or(value.ty);
                    self.compatible(value.ty, ty, value.span, "inicializador");
                    let symbol = self
                        .resolution
                        .declaration_at(span.start)
                        .unwrap_or(SymbolId(usize::MAX));
                    if symbol.0 == usize::MAX {
                        self.error(format!("Declaración '{name}' sin SymbolId"), *span);
                    }
                    environment.insert(symbol, ty);
                    statements.push(HirStatement::Let {
                        symbol,
                        ty,
                        mutable: *mutable,
                        value,
                        span: *span,
                    });
                }
                Statement::Declare {
                    name,
                    type_name,
                    span,
                } => {
                    let ty = self.named_type(type_name, *span);
                    let symbol = self
                        .resolution
                        .declaration_at(span.start)
                        .unwrap_or(SymbolId(usize::MAX));
                    if symbol.0 == usize::MAX {
                        self.error(format!("Declaración '{name}' sin SymbolId"), *span);
                    }
                    environment.insert(symbol, ty);
                    statements.push(HirStatement::Declare {
                        symbol,
                        ty,
                        span: *span,
                    });
                }
                Statement::Assign { name, value, span } => {
                    let target = self
                        .resolution
                        .reference_at(span.start)
                        .unwrap_or(SymbolId(usize::MAX));
                    let expected = environment.get(&target).copied();
                    if target.0 == usize::MAX {
                        self.error(format!("Asignación a '{name}' sin SymbolId"), *span);
                    }
                    let value = self.lower_expr(value, environment, expected);
                    if let Some(expected) = expected {
                        self.compatible(value.ty, expected, value.span, "asignación");
                    }
                    statements.push(HirStatement::Assign {
                        target,
                        value,
                        span: *span,
                    });
                }
                Statement::Return { value, span } => {
                    let value = value
                        .as_ref()
                        .map(|value| self.lower_expr(value, environment, return_type));
                    match (return_type, value.as_ref()) {
                        (Some(expected), Some(value)) => {
                            self.compatible(value.ty, expected, value.span, "retorno");
                        }
                        (Some(HirType::Unit), None) | (None, _) => {}
                        (Some(_), None) => {
                            self.error("La función requiere un valor de retorno", *span);
                        }
                    }
                    statements.push(HirStatement::Return { value, span: *span });
                }
                Statement::If {
                    condition,
                    then_branch,
                    else_if_branches,
                    else_branch,
                    span,
                } => {
                    let condition = self.lower_expr(condition, environment, Some(HirType::Bool));
                    self.compatible(condition.ty, HirType::Bool, condition.span, "condición");
                    let mut then_env = environment.clone();
                    let then_branch = self.lower_block(then_branch, &mut then_env, return_type);
                    let mut lowered_else_if = Vec::with_capacity(else_if_branches.len());
                    for (condition, branch) in else_if_branches {
                        let condition =
                            self.lower_expr(condition, environment, Some(HirType::Bool));
                        self.compatible(
                            condition.ty,
                            HirType::Bool,
                            condition.span,
                            "condición sino si",
                        );
                        let mut branch_env = environment.clone();
                        let branch = self.lower_block(branch, &mut branch_env, return_type);
                        lowered_else_if.push((condition, branch));
                    }
                    let else_branch = else_branch.as_ref().map(|branch| {
                        let mut branch_env = environment.clone();
                        self.lower_block(branch, &mut branch_env, return_type)
                    });
                    statements.push(HirStatement::If {
                        condition,
                        then_branch,
                        else_if_branches: lowered_else_if,
                        else_branch,
                        span: *span,
                    });
                }
                Statement::While {
                    condition,
                    body,
                    span,
                } => {
                    let condition = self.lower_expr(condition, environment, Some(HirType::Bool));
                    self.compatible(
                        condition.ty,
                        HirType::Bool,
                        condition.span,
                        "condición de bucle",
                    );
                    let mut body_env = environment.clone();
                    let body = self.lower_block(body, &mut body_env, return_type);
                    statements.push(HirStatement::While {
                        condition,
                        body,
                        span: *span,
                    });
                }
                Statement::Break { span } => {
                    statements.push(HirStatement::Break { span: *span });
                }
                Statement::Continue { span } => {
                    statements.push(HirStatement::Continue { span: *span });
                }
            }
        }
        HirBlock {
            statements,
            span: block.span,
        }
    }

    fn lower_function(&mut self, function: &Function) -> Option<HirFunction> {
        let symbol = self.resolution.declaration_at(function.span.start)?;
        let return_type = self
            .signatures
            .get(&symbol)
            .and_then(|signature| signature.result);
        let mut environment = HashMap::new();
        let mut parameters = Vec::with_capacity(function.parameters.len());

        for parameter in &function.parameters {
            let id = self
                .resolution
                .declaration_at(parameter.span.start)
                .unwrap_or(SymbolId(usize::MAX));
            let ty = self.named_type(&parameter.type_name, parameter.span);
            if id.0 == usize::MAX {
                self.error(
                    format!("Parámetro '{}' sin SymbolId", parameter.name),
                    parameter.span,
                );
            }
            environment.insert(id, ty);
            parameters.push(HirParameter {
                symbol: id,
                name: parameter.name.clone(),
                ty,
                span: parameter.span,
            });
        }

        let preconditions = function
            .preconditions
            .iter()
            .map(|condition| self.lower_expr(condition, &environment, Some(HirType::Bool)))
            .collect();
        self.current_result_type = Some(return_type.unwrap_or(HirType::Unit));
        self.lowering_postcondition = true;
        let postconditions = function
            .postconditions
            .iter()
            .map(|condition| self.lower_expr(condition, &environment, Some(HirType::Bool)))
            .collect();
        self.lowering_postcondition = false;
        self.current_result_type = None;

        let body = self.lower_block(&function.body, &mut environment, return_type);
        Some(HirFunction {
            symbol,
            name: function.name.clone(),
            parameters,
            return_type,
            required_capabilities: function
                .required_capabilities
                .iter()
                .map(|effect| HirEffect {
                    name: effect.name.clone(),
                    span: effect.span,
                })
                .collect(),
            possible_failures: function
                .possible_failures
                .iter()
                .map(|effect| HirEffect {
                    name: effect.name.clone(),
                    span: effect.span,
                })
                .collect(),
            numeric_policy: *function.numeric_policy,
            preconditions,
            postconditions,
            body,
            span: function.span,
        })
    }
}

/// Lower a parsed program after lexical resolution. Unknown types remain explicit.
pub fn lower_program(
    program: &Program,
    resolution: &Resolution,
) -> Result<HirProgram, Vec<Diagnostic>> {
    if !resolution.is_valid() {
        return Err(resolution.diagnostics.clone());
    }

    let inferred_return_types = crate::semantic::inferred_return_type_names(program);
    let mut lowerer = HirLowerer {
        resolution,
        signatures: HashMap::new(),
        diagnostics: Vec::new(),
        lowering_postcondition: false,
        current_result_type: None,
    };

    for item in &program.items {
        if let Item::Function(function) = item {
            let Some(id) = resolution.declaration_at(function.span.start) else {
                lowerer.error("Función sin SymbolId", function.span);
                continue;
            };
            let parameters = function
                .parameters
                .iter()
                .map(|parameter| {
                    HirType::from_name(&parameter.type_name).unwrap_or(HirType::Unknown)
                })
                .collect();
            let result = if let Some(name) = function.return_type.as_deref() {
                Some(lowerer.named_type(name, function.span))
            } else {
                match inferred_return_types
                    .get(&function.name)
                    .and_then(|name| name.as_deref())
                    .and_then(HirType::from_name)
                {
                    Some(ty) => Some(ty),
                    None => {
                        lowerer.error(
                            format!(
                                "No se pudo inferir el tipo de retorno de '{}'; declara un tipo explícito",
                                function.name
                            ),
                            function.span,
                        );
                        Some(HirType::Unknown)
                    }
                }
            };
            lowerer
                .signatures
                .insert(id, FunctionSignature { parameters, result });
        }
    }

    let mut functions = Vec::new();
    let mut principal = None;
    for item in &program.items {
        match item {
            Item::Function(function) => {
                if let Some(function) = lowerer.lower_function(function) {
                    functions.push(function);
                }
            }
            Item::Principal(block) => {
                if principal.is_some() {
                    lowerer.error("Bloque principal duplicado", block.span);
                } else {
                    let mut environment = HashMap::new();
                    principal = Some(lowerer.lower_block(block, &mut environment, None));
                }
            }
        }
    }

    if !lowerer.diagnostics.is_empty() {
        return Err(lowerer.diagnostics);
    }

    let hir = HirProgram {
        module: program.module.clone(),
        symbols: resolution.symbols.clone(),
        functions,
        principal,
    };
    hir.validate().map_err(|errors| {
        errors
            .into_iter()
            .map(|error| Diagnostic {
                message: error.message,
                span: error.span,
            })
            .collect::<Vec<_>>()
    })?;
    Ok(hir)
}

#[cfg(test)]
mod shared_numeric_type_tests {
    use super::HirType;
    use crate::numeric::NumericType;

    #[test]
    fn integer_hir_types_use_the_shared_numeric_catalog() {
        assert_eq!(
            HirType::Integer {
                bits: 32,
                signed: true,
            }
            .numeric_type(),
            Some(NumericType::I32)
        );
        assert_eq!(
            HirType::Integer {
                bits: 128,
                signed: false,
            }
            .numeric_type(),
            Some(NumericType::U128)
        );
    }

    #[test]
    fn source_numeric_descriptors_resolve_in_hir() {
        assert_eq!(
            HirType::from_name("Decimal64"),
            Some(HirType::Numeric(NumericType::Decimal64))
        );
        assert_eq!(
            HirType::from_name("Real64"),
            Some(HirType::Numeric(NumericType::F64))
        );
        assert_eq!(
            HirType::from_name("Complejo128"),
            Some(HirType::Numeric(NumericType::C128))
        );
    }

    #[test]
    fn integer_literal_range_checks_share_radix_parser() {
        let ty = HirType::Integer {
            bits: 16,
            signed: false,
        };
        assert!(ty.accepts_integer("0xff_ff"));
        assert!(!ty.accepts_integer("0x1_0000"));
        assert!(!ty.accepts_integer("0x_ff"));
    }
    #[test]
    fn numeric_hir_types_expose_valid_default_contracts() {
        let interval = HirType::Numeric(crate::numeric::NumericType::Interval32)
            .numeric_contract()
            .expect("interval type has a default contract");
        assert_eq!(interval.rounding, crate::numeric::RoundingMode::Outward);
        assert_eq!(interval.division, crate::numeric::DivisionMode::Directed);
        assert!(interval.validate().is_ok());

        let quantized = HirType::Numeric(crate::numeric::NumericType::QInt8);
        assert!(quantized.numeric_contract().is_none());
    }

    #[test]
    fn constant_left_shifts_reject_lost_significant_bits() {
        assert_eq!(super::checked_signed_left_shift(i128::MAX, 1), None);
        assert_eq!(super::checked_signed_left_shift(-1, 127), Some(i128::MIN));
        assert_eq!(super::checked_unsigned_left_shift(u128::MAX, 1), None);
        assert_eq!(
            super::checked_unsigned_left_shift(1, 127),
            Some(1_u128 << 127)
        );
    }

    #[test]
    fn result_usage_validation_visits_quantized_constructor_operands() {
        let expected = HirType::Numeric(NumericType::QInt8);
        let result_expression = || super::HirExpr {
            kind: super::HirExprKind::Result,
            ty: expected,
            span: super::Span::new(0, 0),
        };
        let expression = super::HirExpr {
            kind: super::HirExprKind::Quantized {
                ty: NumericType::QInt8,
                raw: Box::new(result_expression()),
                scale: Box::new(result_expression()),
                zero_point: Box::new(result_expression()),
            },
            ty: expected,
            span: super::Span::new(0, 0),
        };
        let mut errors = Vec::new();
        super::check_result_usage_expr(&expression, expected, false, &mut errors);
        assert_eq!(errors.len(), 3);
    }
}
