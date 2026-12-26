//! Target-neutral LIR lowered only from verified Aflyx MIR.
//! This layer is not machine code and does not provide instruction selection.

use std::collections::HashSet;

use crate::Span;
use crate::mir::{
    MirBlock, MirContract, MirContractExpr, MirContractExprKind, MirContractKind, MirFunction,
    MirBinaryOp, MirInstruction, MirOperation, MirProgram, MirSignature, MirTerminator, MirType,
    MirUnaryOp,
};
use crate::numeric::{NumericContract, NumericType};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LirValueId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LirBlockId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LirType {
    Unit,
    Bool,
    Integer { bits: u16, signed: bool },
    Numeric(NumericType),
    Text,
}
impl From<MirType> for LirType {
    fn from(ty: MirType) -> Self {
        match ty {
            MirType::Unit => Self::Unit,
            MirType::Bool => Self::Bool,
            MirType::Integer { bits, signed } => Self::Integer { bits, signed },
            MirType::Numeric(ty) => Self::Numeric(ty),
            MirType::Text => Self::Text,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LirUnaryOp {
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

impl LirUnaryOp {
    pub const fn as_str(self) -> &'static str {
        match self {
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

impl TryFrom<&str> for LirUnaryOp {
    type Error = ();

    fn try_from(operator: &str) -> Result<Self, Self::Error> {
        match operator {
            "-" => Ok(Self::Negate),
            "cast" => Ok(Self::Cast),
            "!" => Ok(Self::LogicalNot),
            "finito" => Ok(Self::IsFinite),
            "abs" => Ok(Self::Absolute),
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
pub enum LirBinaryOp {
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

impl From<MirUnaryOp> for LirUnaryOp {
    fn from(operator: MirUnaryOp) -> Self {
        match operator {
            MirUnaryOp::Negate => Self::Negate,
            MirUnaryOp::Cast => Self::Cast,
            MirUnaryOp::LogicalNot => Self::LogicalNot,
            MirUnaryOp::IsFinite => Self::IsFinite,
            MirUnaryOp::Absolute => Self::Absolute,
            MirUnaryOp::SquareRoot => Self::SquareRoot,
            MirUnaryOp::Exponential => Self::Exponential,
            MirUnaryOp::NaturalLog => Self::NaturalLog,
            MirUnaryOp::Sine => Self::Sine,
            MirUnaryOp::Cosine => Self::Cosine,
            MirUnaryOp::Tangent => Self::Tangent,
            MirUnaryOp::HyperbolicSine => Self::HyperbolicSine,
            MirUnaryOp::HyperbolicCosine => Self::HyperbolicCosine,
            MirUnaryOp::HyperbolicTangent => Self::HyperbolicTangent,
            MirUnaryOp::Conjugate => Self::Conjugate,
        }
    }
}

impl From<LirUnaryOp> for MirUnaryOp {
    fn from(operator: LirUnaryOp) -> Self {
        match operator {
            LirUnaryOp::Negate => Self::Negate,
            LirUnaryOp::Cast => Self::Cast,
            LirUnaryOp::LogicalNot => Self::LogicalNot,
            LirUnaryOp::IsFinite => Self::IsFinite,
            LirUnaryOp::Absolute => Self::Absolute,
            LirUnaryOp::SquareRoot => Self::SquareRoot,
            LirUnaryOp::Exponential => Self::Exponential,
            LirUnaryOp::NaturalLog => Self::NaturalLog,
            LirUnaryOp::Sine => Self::Sine,
            LirUnaryOp::Cosine => Self::Cosine,
            LirUnaryOp::Tangent => Self::Tangent,
            LirUnaryOp::HyperbolicSine => Self::HyperbolicSine,
            LirUnaryOp::HyperbolicCosine => Self::HyperbolicCosine,
            LirUnaryOp::HyperbolicTangent => Self::HyperbolicTangent,
            LirUnaryOp::Conjugate => Self::Conjugate,
        }
    }
}

impl LirBinaryOp {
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

    pub const fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Less
                | Self::LessEqual
                | Self::Greater
                | Self::GreaterEqual
                | Self::Equal
                | Self::NotEqual
        )
    }
}

impl From<MirBinaryOp> for LirBinaryOp {
    fn from(operator: MirBinaryOp) -> Self {
        match operator {
            MirBinaryOp::Add => Self::Add,
            MirBinaryOp::Subtract => Self::Subtract,
            MirBinaryOp::Multiply => Self::Multiply,
            MirBinaryOp::Divide => Self::Divide,
            MirBinaryOp::FloorDivide => Self::FloorDivide,
            MirBinaryOp::Remainder => Self::Remainder,
            MirBinaryOp::Power => Self::Power,
            MirBinaryOp::BitAnd => Self::BitAnd,
            MirBinaryOp::BitOr => Self::BitOr,
            MirBinaryOp::BitXor => Self::BitXor,
            MirBinaryOp::ShiftLeft => Self::ShiftLeft,
            MirBinaryOp::ShiftRight => Self::ShiftRight,
            MirBinaryOp::Less => Self::Less,
            MirBinaryOp::LessEqual => Self::LessEqual,
            MirBinaryOp::Greater => Self::Greater,
            MirBinaryOp::GreaterEqual => Self::GreaterEqual,
            MirBinaryOp::Equal => Self::Equal,
            MirBinaryOp::NotEqual => Self::NotEqual,
            MirBinaryOp::LogicalAnd => Self::LogicalAnd,
            MirBinaryOp::LogicalOr => Self::LogicalOr,
            MirBinaryOp::MakeComplex => Self::MakeComplex,
            MirBinaryOp::IntervalClosed => Self::IntervalClosed,
            MirBinaryOp::IntervalOpen => Self::IntervalOpen,
            MirBinaryOp::IntervalOpenLower => Self::IntervalOpenLower,
            MirBinaryOp::IntervalOpenUpper => Self::IntervalOpenUpper,
            MirBinaryOp::MakeRational => Self::MakeRational,
        }
    }
}

impl From<LirBinaryOp> for MirBinaryOp {
    fn from(operator: LirBinaryOp) -> Self {
        match operator {
            LirBinaryOp::Add => Self::Add,
            LirBinaryOp::Subtract => Self::Subtract,
            LirBinaryOp::Multiply => Self::Multiply,
            LirBinaryOp::Divide => Self::Divide,
            LirBinaryOp::FloorDivide => Self::FloorDivide,
            LirBinaryOp::Remainder => Self::Remainder,
            LirBinaryOp::Power => Self::Power,
            LirBinaryOp::BitAnd => Self::BitAnd,
            LirBinaryOp::BitOr => Self::BitOr,
            LirBinaryOp::BitXor => Self::BitXor,
            LirBinaryOp::ShiftLeft => Self::ShiftLeft,
            LirBinaryOp::ShiftRight => Self::ShiftRight,
            LirBinaryOp::Less => Self::Less,
            LirBinaryOp::LessEqual => Self::LessEqual,
            LirBinaryOp::Greater => Self::Greater,
            LirBinaryOp::GreaterEqual => Self::GreaterEqual,
            LirBinaryOp::Equal => Self::Equal,
            LirBinaryOp::NotEqual => Self::NotEqual,
            LirBinaryOp::LogicalAnd => Self::LogicalAnd,
            LirBinaryOp::LogicalOr => Self::LogicalOr,
            LirBinaryOp::MakeComplex => Self::MakeComplex,
            LirBinaryOp::IntervalClosed => Self::IntervalClosed,
            LirBinaryOp::IntervalOpen => Self::IntervalOpen,
            LirBinaryOp::IntervalOpenLower => Self::IntervalOpenLower,
            LirBinaryOp::IntervalOpenUpper => Self::IntervalOpenUpper,
            LirBinaryOp::MakeRational => Self::MakeRational,
        }
    }
}

impl TryFrom<&str> for LirBinaryOp {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LirSignature {
    pub parameters: Vec<LirType>,
    pub result: LirType,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LirContractKind {
    Precondition,
    Postcondition,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LirContract {
    pub kind: LirContractKind,
    pub clause_index: usize,
    pub expression: LirContractExpr,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LirContractExpr {
    pub ty: LirType,
    pub kind: LirContractExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LirContractExprKind {
    Integer(i128),
    Natural(u128),
    BigInteger(String),
    Decimal {
        ty: NumericType,
        value: String,
    },
    Float32(u32),
    Float64(u64),
    Boolean(bool),
    Text(String),
    Parameter(usize),
    Result,
    Unary {
        operator: String,
        operand: Box<LirContractExpr>,
    },
    Binary {
        left: Box<LirContractExpr>,
        operator: String,
        right: Box<LirContractExpr>,
    },
    Call {
        function: String,
        arguments: Vec<LirContractExpr>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LirProgram {
    pub functions: Vec<LirFunction>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LirFunction {
    pub name: String,
    pub signature: LirSignature,
    pub entry: LirBlockId,
    pub blocks: Vec<LirBlock>,
    pub contracts: Vec<LirContract>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LirBlock {
    pub id: LirBlockId,
    pub parameters: Vec<(LirValueId, LirType)>,
    pub instructions: Vec<LirInstruction>,
    pub terminator: LirTerminator,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LirInstruction {
    pub result: LirValueId,
    pub ty: LirType,
    pub operation: LirOperation,
    pub source: Span,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LirOperation {
    Integer(i128),
    Natural(u128),
    BigInteger(String),
    Decimal {
        ty: NumericType,
        value: String,
    },
    Quantized {
        ty: NumericType,
        raw: LirValueId,
        scale: LirValueId,
        zero_point: LirValueId,
    },
    Float32(u32),
    Float64(u64),
    Boolean(bool),
    Text(String),
    Copy(LirValueId),
    Unary {
        operator: LirUnaryOp,
        operand: LirValueId,
        contract: Option<NumericContract>,
    },
    Binary {
        operator: LirBinaryOp,
        left: LirValueId,
        right: LirValueId,
        contract: Option<NumericContract>,
    },
    Call {
        function: String,
        arguments: Vec<LirValueId>,
    },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LirTerminator {
    Jump {
        target: LirBlockId,
        arguments: Vec<LirValueId>,
    },
    Branch {
        condition: LirValueId,
        then_target: LirBlockId,
        then_arguments: Vec<LirValueId>,
        else_target: LirBlockId,
        else_arguments: Vec<LirValueId>,
    },
    Return(Option<LirValueId>),
    Unreachable,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LirValidationError {
    pub function: String,
    pub message: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LirLoweringError {
    InvalidMir(Vec<crate::mir::MirValidationError>),
    InvalidLir(Vec<LirValidationError>),
}

fn lower_contract_expression(expr: &MirContractExpr) -> LirContractExpr {
    let kind = match &expr.kind {
        MirContractExprKind::Integer(v) => LirContractExprKind::Integer(*v),
        MirContractExprKind::Natural(v) => LirContractExprKind::Natural(*v),
        MirContractExprKind::BigInteger(v) => LirContractExprKind::BigInteger(v.clone()),
        MirContractExprKind::Decimal { ty, value } => LirContractExprKind::Decimal {
            ty: *ty,
            value: value.clone(),
        },
        MirContractExprKind::Float32(v) => LirContractExprKind::Float32(*v),
        MirContractExprKind::Float64(v) => LirContractExprKind::Float64(*v),
        MirContractExprKind::Boolean(v) => LirContractExprKind::Boolean(*v),
        MirContractExprKind::Text(v) => LirContractExprKind::Text(v.clone()),
        MirContractExprKind::Parameter(v) => LirContractExprKind::Parameter(*v),
        MirContractExprKind::Result => LirContractExprKind::Result,
        MirContractExprKind::Unary { operator, operand } => LirContractExprKind::Unary {
            operator: operator.clone(),
            operand: Box::new(lower_contract_expression(operand)),
        },
        MirContractExprKind::Binary {
            left,
            operator,
            right,
        } => LirContractExprKind::Binary {
            left: Box::new(lower_contract_expression(left)),
            operator: operator.clone(),
            right: Box::new(lower_contract_expression(right)),
        },
        MirContractExprKind::Call {
            function,
            arguments,
        } => LirContractExprKind::Call {
            function: function.clone(),
            arguments: arguments.iter().map(lower_contract_expression).collect(),
        },
    };
    LirContractExpr {
        ty: expr.ty.into(),
        kind,
        span: expr.span,
    }
}
fn lower_contract(contract: &MirContract) -> LirContract {
    LirContract {
        kind: match contract.kind {
            MirContractKind::Precondition => LirContractKind::Precondition,
            MirContractKind::Postcondition => LirContractKind::Postcondition,
        },
        clause_index: contract.clause_index,
        expression: lower_contract_expression(&contract.expression),
    }
}
fn lower_operation(op: &MirOperation) -> LirOperation {
    match op {
        MirOperation::Integer(v) => LirOperation::Integer(*v),
        MirOperation::Natural(v) => LirOperation::Natural(*v),
        MirOperation::BigInteger(v) => LirOperation::BigInteger(v.clone()),
        MirOperation::Decimal { ty, value } => LirOperation::Decimal {
            ty: *ty,
            value: value.clone(),
        },
        MirOperation::Quantized {
            ty,
            raw,
            scale,
            zero_point,
        } => LirOperation::Quantized {
            ty: *ty,
            raw: LirValueId(raw.0),
            scale: LirValueId(scale.0),
            zero_point: LirValueId(zero_point.0),
        },
        MirOperation::Float32(v) => LirOperation::Float32(*v),
        MirOperation::Float64(v) => LirOperation::Float64(*v),
        MirOperation::Boolean(v) => LirOperation::Boolean(*v),
        MirOperation::Text(v) => LirOperation::Text(v.clone()),
        MirOperation::Copy(v) => LirOperation::Copy(LirValueId(v.0)),
        MirOperation::Unary {
            operator,
            operand,
            contract,
        } => LirOperation::Unary {
            operator: LirUnaryOp::from(*operator),
            operand: LirValueId(operand.0),
            contract: *contract,
        },
        MirOperation::Binary {
            operator,
            left,
            right,
            contract,
        } => LirOperation::Binary {
            operator: LirBinaryOp::from(*operator),
            left: LirValueId(left.0),
            right: LirValueId(right.0),
            contract: *contract,
        },
        MirOperation::Call {
            function,
            arguments,
        } => LirOperation::Call {
            function: function.clone(),
            arguments: arguments.iter().map(|v| LirValueId(v.0)).collect(),
        },
    }
}

fn lower_terminator(term: &MirTerminator) -> LirTerminator {
    match term {
        MirTerminator::Jump { target, arguments } => LirTerminator::Jump {
            target: LirBlockId(target.0),
            arguments: arguments.iter().map(|v| LirValueId(v.0)).collect(),
        },
        MirTerminator::Branch {
            condition,
            then_target,
            then_arguments,
            else_target,
            else_arguments,
        } => LirTerminator::Branch {
            condition: LirValueId(condition.0),
            then_target: LirBlockId(then_target.0),
            then_arguments: then_arguments.iter().map(|v| LirValueId(v.0)).collect(),
            else_target: LirBlockId(else_target.0),
            else_arguments: else_arguments.iter().map(|v| LirValueId(v.0)).collect(),
        },
        MirTerminator::Return(value) => LirTerminator::Return(value.map(|v| LirValueId(v.0))),
        MirTerminator::Unreachable => LirTerminator::Unreachable,
    }
}

fn to_mir_type(ty: LirType) -> MirType {
    match ty {
        LirType::Unit => MirType::Unit,
        LirType::Bool => MirType::Bool,
        LirType::Integer { bits, signed } => MirType::Integer { bits, signed },
        LirType::Numeric(ty) => MirType::Numeric(ty),
        LirType::Text => MirType::Text,
    }
}

fn to_mir_contract_expression(expression: &LirContractExpr) -> MirContractExpr {
    let kind = match &expression.kind {
        LirContractExprKind::Integer(value) => MirContractExprKind::Integer(*value),
        LirContractExprKind::Natural(value) => MirContractExprKind::Natural(*value),
        LirContractExprKind::BigInteger(value) => MirContractExprKind::BigInteger(value.clone()),
        LirContractExprKind::Decimal { ty, value } => MirContractExprKind::Decimal {
            ty: *ty,
            value: value.clone(),
        },
        LirContractExprKind::Float32(bits) => MirContractExprKind::Float32(*bits),
        LirContractExprKind::Float64(bits) => MirContractExprKind::Float64(*bits),
        LirContractExprKind::Boolean(value) => MirContractExprKind::Boolean(*value),
        LirContractExprKind::Text(value) => MirContractExprKind::Text(value.clone()),
        LirContractExprKind::Parameter(index) => MirContractExprKind::Parameter(*index),
        LirContractExprKind::Result => MirContractExprKind::Result,
        LirContractExprKind::Unary { operator, operand } => MirContractExprKind::Unary {
            operator: operator.clone(),
            operand: Box::new(to_mir_contract_expression(operand)),
        },
        LirContractExprKind::Binary {
            left,
            operator,
            right,
        } => MirContractExprKind::Binary {
            left: Box::new(to_mir_contract_expression(left)),
            operator: operator.clone(),
            right: Box::new(to_mir_contract_expression(right)),
        },
        LirContractExprKind::Call {
            function,
            arguments,
        } => MirContractExprKind::Call {
            function: function.clone(),
            arguments: arguments.iter().map(to_mir_contract_expression).collect(),
        },
    };
    MirContractExpr {
        ty: to_mir_type(expression.ty),
        kind,
        span: expression.span,
    }
}

fn to_mir_operation(operation: &LirOperation) -> MirOperation {
    match operation {
        LirOperation::Integer(value) => MirOperation::Integer(*value),
        LirOperation::Natural(value) => MirOperation::Natural(*value),
        LirOperation::BigInteger(value) => MirOperation::BigInteger(value.clone()),
        LirOperation::Decimal { ty, value } => MirOperation::Decimal {
            ty: *ty,
            value: value.clone(),
        },
        LirOperation::Quantized {
            ty,
            raw,
            scale,
            zero_point,
        } => MirOperation::Quantized {
            ty: *ty,
            raw: crate::mir::ValueId(raw.0),
            scale: crate::mir::ValueId(scale.0),
            zero_point: crate::mir::ValueId(zero_point.0),
        },
        LirOperation::Float32(bits) => MirOperation::Float32(*bits),
        LirOperation::Float64(bits) => MirOperation::Float64(*bits),
        LirOperation::Boolean(value) => MirOperation::Boolean(*value),
        LirOperation::Text(value) => MirOperation::Text(value.clone()),
        LirOperation::Copy(value) => MirOperation::Copy(crate::mir::ValueId(value.0)),
        LirOperation::Unary {
            operator,
            operand,
            contract,
        } => MirOperation::Unary {
            operator: MirUnaryOp::from(*operator),
            operand: crate::mir::ValueId(operand.0),
            contract: *contract,
        },
        LirOperation::Binary {
            operator,
            left,
            right,
            contract,
        } => MirOperation::Binary {
            operator: MirBinaryOp::from(*operator),
            left: crate::mir::ValueId(left.0),
            right: crate::mir::ValueId(right.0),
            contract: *contract,
        },
        LirOperation::Call {
            function,
            arguments,
        } => MirOperation::Call {
            function: function.clone(),
            arguments: arguments
                .iter()
                .map(|value| crate::mir::ValueId(value.0))
                .collect(),
        },
    }
}

fn to_mir_terminator(terminator: &LirTerminator) -> MirTerminator {
    match terminator {
        LirTerminator::Jump { target, arguments } => MirTerminator::Jump {
            target: crate::mir::BlockId(target.0),
            arguments: arguments
                .iter()
                .map(|value| crate::mir::ValueId(value.0))
                .collect(),
        },
        LirTerminator::Branch {
            condition,
            then_target,
            then_arguments,
            else_target,
            else_arguments,
        } => MirTerminator::Branch {
            condition: crate::mir::ValueId(condition.0),
            then_target: crate::mir::BlockId(then_target.0),
            then_arguments: then_arguments
                .iter()
                .map(|value| crate::mir::ValueId(value.0))
                .collect(),
            else_target: crate::mir::BlockId(else_target.0),
            else_arguments: else_arguments
                .iter()
                .map(|value| crate::mir::ValueId(value.0))
                .collect(),
        },
        LirTerminator::Return(value) => {
            MirTerminator::Return(value.map(|value| crate::mir::ValueId(value.0)))
        }
        LirTerminator::Unreachable => MirTerminator::Unreachable,
    }
}

fn to_mir_program(program: &LirProgram) -> MirProgram {
    MirProgram {
        functions: program
            .functions
            .iter()
            .map(|function| MirFunction {
                name: function.name.clone(),
                signature: MirSignature {
                    parameters: function
                        .signature
                        .parameters
                        .iter()
                        .copied()
                        .map(to_mir_type)
                        .collect(),
                    result: to_mir_type(function.signature.result),
                },
                entry: crate::mir::BlockId(function.entry.0),
                blocks: function
                    .blocks
                    .iter()
                    .map(|block| MirBlock {
                        id: crate::mir::BlockId(block.id.0),
                        parameters: block
                            .parameters
                            .iter()
                            .map(|(value, ty)| (crate::mir::ValueId(value.0), to_mir_type(*ty)))
                            .collect(),
                        instructions: block
                            .instructions
                            .iter()
                            .map(|instruction| MirInstruction {
                                result: crate::mir::ValueId(instruction.result.0),
                                ty: to_mir_type(instruction.ty),
                                operation: to_mir_operation(&instruction.operation),
                                span: instruction.source,
                            })
                            .collect(),
                        terminator: to_mir_terminator(&block.terminator),
                    })
                    .collect(),
                contracts: function
                    .contracts
                    .iter()
                    .map(|contract| MirContract {
                        kind: match contract.kind {
                            LirContractKind::Precondition => MirContractKind::Precondition,
                            LirContractKind::Postcondition => MirContractKind::Postcondition,
                        },
                        clause_index: contract.clause_index,
                        expression: to_mir_contract_expression(&contract.expression),
                    })
                    .collect(),
            })
            .collect(),
    }
}

impl LirProgram {
    /// Validates LIR structure and reuses the MIR semantic verifier through an
    /// exhaustive adapter. This prevents LIR from bypassing SSA/type/edge/contract
    /// invariants while both representations intentionally share the same semantics.
    pub fn verify(&self) -> Result<(), Vec<LirValidationError>> {
        to_mir_program(self).verify().map_err(|errors| {
            errors
                .into_iter()
                .map(|error| LirValidationError {
                    function: error.function,
                    message: error.message,
                })
                .collect()
        })
    }

    /// Fast structural-only validation. Code generation must call verify(),
    /// which also checks SSA uses, dominance, operand types, CFG edge arguments
    /// and contracts through the exhaustive MIR adapter above.
    pub fn validate_structure(&self) -> Result<(), Vec<LirValidationError>> {
        let mut errors = Vec::new();
        let mut names = HashSet::new();
        for function in &self.functions {
            let fail = |message: &str, errors: &mut Vec<LirValidationError>| {
                errors.push(LirValidationError {
                    function: function.name.clone(),
                    message: message.to_owned(),
                })
            };
            if !names.insert(function.name.as_str()) {
                fail("duplicate LIR function name", &mut errors);
            }
            if function.entry.0 as usize >= function.blocks.len() {
                fail("LIR entry block does not exist", &mut errors);
                continue;
            }
            let entry = &function.blocks[function.entry.0 as usize];
            if entry.id != function.entry
                || entry
                    .parameters
                    .iter()
                    .map(|(_, ty)| *ty)
                    .collect::<Vec<_>>()
                    != function.signature.parameters
            {
                fail(
                    "LIR entry parameters do not match function signature",
                    &mut errors,
                );
            }
            let mut values = HashSet::new();
            for (index, block) in function.blocks.iter().enumerate() {
                if block.id.0 as usize != index {
                    fail("LIR block IDs must match their indices", &mut errors);
                }
                for (value, _) in &block.parameters {
                    if !values.insert(*value) {
                        fail("duplicate LIR SSA value definition", &mut errors);
                    }
                }
                for instruction in &block.instructions {
                    if !values.insert(instruction.result) {
                        fail("duplicate LIR SSA value definition", &mut errors);
                    }
                }
            }
            for block in &function.blocks {
                let check_edge =
                    |target: LirBlockId,
                     args: &[LirValueId],
                     errors: &mut Vec<LirValidationError>| {
                        match function.blocks.get(target.0 as usize) {
                            Some(destination)
                                if destination.id == target
                                    && destination.parameters.len() == args.len() => {}
                            Some(_) => fail("LIR edge argument count mismatch", errors),
                            None => fail("LIR edge targets missing block", errors),
                        }
                    };
                match &block.terminator {
                    LirTerminator::Jump { target, arguments } => {
                        check_edge(*target, arguments, &mut errors)
                    }
                    LirTerminator::Branch {
                        then_target,
                        then_arguments,
                        else_target,
                        else_arguments,
                        ..
                    } => {
                        check_edge(*then_target, then_arguments, &mut errors);
                        check_edge(*else_target, else_arguments, &mut errors);
                    }
                    LirTerminator::Return(_) | LirTerminator::Unreachable => {}
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

/// Lowers only verified MIR. Numeric policies, contracts, CFG edges, SSA IDs
/// and source spans are preserved by exhaustive conversion.
pub fn lower_verified(mir: &MirProgram) -> Result<LirProgram, LirLoweringError> {
    mir.verify().map_err(LirLoweringError::InvalidMir)?;
    let functions = mir
        .functions
        .iter()
        .map(|function| LirFunction {
            name: function.name.clone(),
            signature: LirSignature {
                parameters: function
                    .signature
                    .parameters
                    .iter()
                    .copied()
                    .map(Into::into)
                    .collect(),
                result: function.signature.result.into(),
            },
            entry: LirBlockId(function.entry.0),
            blocks: function
                .blocks
                .iter()
                .map(|block| LirBlock {
                    id: LirBlockId(block.id.0),
                    parameters: block
                        .parameters
                        .iter()
                        .map(|(value, ty)| (LirValueId(value.0), (*ty).into()))
                        .collect(),
                    instructions: block
                        .instructions
                        .iter()
                        .map(|instruction| LirInstruction {
                            result: LirValueId(instruction.result.0),
                            ty: instruction.ty.into(),
                            operation: lower_operation(&instruction.operation),
                            source: instruction.span,
                        })
                        .collect(),
                    terminator: lower_terminator(&block.terminator),
                })
                .collect(),
            contracts: function.contracts.iter().map(lower_contract).collect(),
        })
        .collect();
    let lir = LirProgram { functions };
    lir.verify().map_err(LirLoweringError::InvalidLir)?;
    Ok(lir)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{
        BlockId, MirBlock, MirFunction, MirInstruction, MirOperation, MirProgram, MirSignature,
        MirTerminator, MirType, ValueId,
    };

    fn unit_function() -> MirProgram {
        MirProgram {
            functions: vec![MirFunction {
                name: "noop".into(),
                signature: MirSignature {
                    parameters: Vec::new(),
                    result: MirType::Unit,
                },
                entry: BlockId(0),
                blocks: vec![MirBlock {
                    id: BlockId(0),
                    parameters: Vec::new(),
                    instructions: Vec::new(),
                    terminator: MirTerminator::Return(None),
                }],
                contracts: Vec::new(),
            }],
        }
    }

    #[test]
    fn unary_and_binary_opcode_tables_cover_the_verified_mir_vocabulary() {
        let unary = [
            ("-", LirUnaryOp::Negate),
            ("cast", LirUnaryOp::Cast),
            ("!", LirUnaryOp::LogicalNot),
            ("finito", LirUnaryOp::IsFinite),
            ("abs", LirUnaryOp::Absolute),
            ("sqrt", LirUnaryOp::SquareRoot),
            ("exp", LirUnaryOp::Exponential),
            ("ln", LirUnaryOp::NaturalLog),
            ("sin", LirUnaryOp::Sine),
            ("cos", LirUnaryOp::Cosine),
            ("tan", LirUnaryOp::Tangent),
            ("sinh", LirUnaryOp::HyperbolicSine),
            ("cosh", LirUnaryOp::HyperbolicCosine),
            ("tanh", LirUnaryOp::HyperbolicTangent),
            ("conjugado", LirUnaryOp::Conjugate),
            ("conj", LirUnaryOp::Conjugate),
        ];
        for (spelling, expected) in unary {
            assert_eq!(LirUnaryOp::try_from(spelling), Ok(expected));
        }
        assert!(LirUnaryOp::try_from("unknown-unary").is_err());

        let binary = [
            ("+", LirBinaryOp::Add),
            ("-", LirBinaryOp::Subtract),
            ("*", LirBinaryOp::Multiply),
            ("/", LirBinaryOp::Divide),
            ("//", LirBinaryOp::FloorDivide),
            ("%", LirBinaryOp::Remainder),
            ("**", LirBinaryOp::Power),
            ("&", LirBinaryOp::BitAnd),
            ("|", LirBinaryOp::BitOr),
            ("^", LirBinaryOp::BitXor),
            ("<<", LirBinaryOp::ShiftLeft),
            (">>", LirBinaryOp::ShiftRight),
            ("<", LirBinaryOp::Less),
            ("<=", LirBinaryOp::LessEqual),
            (">", LirBinaryOp::Greater),
            (">=", LirBinaryOp::GreaterEqual),
            ("==", LirBinaryOp::Equal),
            ("!=", LirBinaryOp::NotEqual),
            ("y", LirBinaryOp::LogicalAnd),
            ("o", LirBinaryOp::LogicalOr),
            ("complex", LirBinaryOp::MakeComplex),
            ("interval", LirBinaryOp::IntervalClosed),
            ("interval_open", LirBinaryOp::IntervalOpen),
            ("interval_open_lower", LirBinaryOp::IntervalOpenLower),
            ("interval_open_upper", LirBinaryOp::IntervalOpenUpper),
            ("rational", LirBinaryOp::MakeRational),
        ];
        for (spelling, expected) in binary {
            assert_eq!(LirBinaryOp::try_from(spelling), Ok(expected));
        }
        assert!(LirBinaryOp::try_from("unknown-binary").is_err());
    }

    #[test]
    fn verified_mir_lowers_unary_operations_to_typed_lir_opcodes() {
        let mut mir = unit_function();
        mir.functions[0].signature.result = MirType::Bool;
        mir.functions[0].blocks[0].instructions = vec![
            MirInstruction {
                result: ValueId(0),
                ty: MirType::Bool,
                operation: MirOperation::Boolean(true),
                span: Span::new(0, 4),
            },
            MirInstruction {
                result: ValueId(1),
                ty: MirType::Bool,
                operation: MirOperation::Unary {
                    operator: MirUnaryOp::LogicalNot,
                    operand: ValueId(0),
                    contract: None,
                },
                span: Span::new(5, 7),
            },
        ];
        mir.functions[0].blocks[0].terminator = MirTerminator::Return(Some(ValueId(1)));

        let lir = lower_verified(&mir).expect("verified MIR should lower");
        assert!(matches!(
            &lir.functions[0].blocks[0].instructions[1].operation,
            LirOperation::Unary {
                operator: LirUnaryOp::LogicalNot,
                ..
            }
        ));
        assert_eq!(lir.verify(), Ok(()));
    }

    #[test]
    fn verified_mir_lowers_to_neutral_lir() {
        let lir = lower_verified(&unit_function()).expect("verified MIR should lower");
        assert_eq!(lir.functions[0].name, "noop");
        assert_eq!(lir.functions[0].entry, LirBlockId(0));
        assert_eq!(
            lir.functions[0].blocks[0].terminator,
            LirTerminator::Return(None)
        );
        assert_eq!(lir.validate_structure(), Ok(()));
    }

    #[test]
    fn invalid_mir_is_rejected_before_lowering() {
        let mut mir = unit_function();
        mir.functions[0].entry = BlockId(4);
        assert!(matches!(
            lower_verified(&mir),
            Err(LirLoweringError::InvalidMir(_))
        ));
    }

    #[test]
    fn malformed_lir_edges_are_rejected() {
        let mut lir = lower_verified(&unit_function()).expect("valid MIR");
        lir.functions[0].blocks[0].terminator = LirTerminator::Jump {
            target: LirBlockId(9),
            arguments: Vec::new(),
        };
        assert!(lir.validate_structure().is_err());
    }

    #[test]
    fn lir_verifier_rejects_undefined_ssa_uses() {
        let mut lir = lower_verified(&unit_function()).expect("valid MIR");
        lir.functions[0].blocks[0]
            .instructions
            .push(LirInstruction {
                result: LirValueId(0),
                ty: LirType::Bool,
                operation: LirOperation::Copy(LirValueId(99)),
                source: Span::new(0, 1),
            });
        lir.functions[0].blocks[0].terminator = LirTerminator::Return(Some(LirValueId(0)));
        assert!(lir.verify().is_err());
    }

    #[test]
    fn lir_verifier_rejects_edge_argument_type_mismatches() {
        let lir = LirProgram {
            functions: vec![LirFunction {
                name: "edge_types".into(),
                signature: LirSignature {
                    parameters: Vec::new(),
                    result: LirType::Unit,
                },
                entry: LirBlockId(0),
                blocks: vec![
                    LirBlock {
                        id: LirBlockId(0),
                        parameters: Vec::new(),
                        instructions: vec![LirInstruction {
                            result: LirValueId(0),
                            ty: LirType::Integer {
                                bits: 64,
                                signed: true,
                            },
                            operation: LirOperation::Integer(1),
                            source: Span::new(0, 1),
                        }],
                        terminator: LirTerminator::Jump {
                            target: LirBlockId(1),
                            arguments: vec![LirValueId(0)],
                        },
                    },
                    LirBlock {
                        id: LirBlockId(1),
                        parameters: vec![(LirValueId(1), LirType::Bool)],
                        instructions: Vec::new(),
                        terminator: LirTerminator::Return(None),
                    },
                ],
                contracts: Vec::new(),
            }],
        };
        assert!(lir.verify().is_err());
    }
}
