//! Typed control-flow MIR with block-parameter SSA and a structural verifier.
//!
//! Values are immutable. Control-flow joins pass values through block parameters
//! (the SSA equivalent of phi nodes), making predecessor/value correspondence
//! explicit and independently verifiable before backend lowering.

pub mod execute;
pub mod lower;
pub mod vc;

use std::collections::{HashMap, HashSet, VecDeque};

use crate::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ValueId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MirType {
    Unit,
    Bool,
    Integer { bits: u16, signed: bool },
    Numeric(crate::numeric::NumericType),
    Text,
}

impl MirType {
    pub fn is_integer(self) -> bool {
        self.numeric_type()
            .is_some_and(crate::numeric::NumericType::is_integer)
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

    fn valid(self) -> bool {
        match self {
            Self::Unit | Self::Bool | Self::Text => true,
            Self::Integer { bits, .. } => {
                matches!(bits, 8 | 16 | 32 | 64 | 128)
                    && self
                        .numeric_contract()
                        .is_some_and(|contract| contract.validate().is_ok())
            }
            Self::Numeric(ty) => {
                ty.is_quantized()
                    || self
                        .numeric_contract()
                        .is_some_and(|contract| contract.validate().is_ok())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirSignature {
    pub parameters: Vec<MirType>,
    pub result: MirType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirContractKind {
    Precondition,
    Postcondition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirContract {
    pub kind: MirContractKind,
    pub clause_index: usize,
    pub expression: MirContractExpr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirContractExpr {
    pub ty: MirType,
    pub kind: MirContractExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirContractExprKind {
    Integer(i128),
    Natural(u128),
    BigInteger(String),
    Decimal {
        ty: crate::numeric::NumericType,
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
        operand: Box<MirContractExpr>,
    },
    Binary {
        left: Box<MirContractExpr>,
        operator: String,
        right: Box<MirContractExpr>,
    },
    Call {
        function: String,
        arguments: Vec<MirContractExpr>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirProgram {
    pub functions: Vec<MirFunction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirFunction {
    pub name: String,
    pub signature: MirSignature,
    pub entry: BlockId,
    pub blocks: Vec<MirBlock>,
    /// Typed contract expressions, lowered independently from executable SSA.
    pub contracts: Vec<MirContract>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirBlock {
    pub id: BlockId,
    /// SSA values supplied by each incoming edge (phi/block arguments).
    pub parameters: Vec<(ValueId, MirType)>,
    pub instructions: Vec<MirInstruction>,
    pub terminator: MirTerminator,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirInstruction {
    pub result: ValueId,
    pub ty: MirType,
    pub operation: MirOperation,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MirUnaryOp {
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

impl MirUnaryOp {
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

impl TryFrom<crate::hir::HirUnaryOp> for MirUnaryOp {
    type Error = ();

    fn try_from(operator: crate::hir::HirUnaryOp) -> Result<Self, Self::Error> {
        match operator {
            crate::hir::HirUnaryOp::Positive => Err(()),
            crate::hir::HirUnaryOp::Negate => Ok(Self::Negate),
            crate::hir::HirUnaryOp::Cast => Ok(Self::Cast),
            crate::hir::HirUnaryOp::LogicalNot => Ok(Self::LogicalNot),
            crate::hir::HirUnaryOp::IsFinite => Ok(Self::IsFinite),
            crate::hir::HirUnaryOp::Absolute => Ok(Self::Absolute),
            crate::hir::HirUnaryOp::SquareRoot => Ok(Self::SquareRoot),
            crate::hir::HirUnaryOp::Exponential => Ok(Self::Exponential),
            crate::hir::HirUnaryOp::NaturalLog => Ok(Self::NaturalLog),
            crate::hir::HirUnaryOp::Sine => Ok(Self::Sine),
            crate::hir::HirUnaryOp::Cosine => Ok(Self::Cosine),
            crate::hir::HirUnaryOp::Tangent => Ok(Self::Tangent),
            crate::hir::HirUnaryOp::HyperbolicSine => Ok(Self::HyperbolicSine),
            crate::hir::HirUnaryOp::HyperbolicCosine => Ok(Self::HyperbolicCosine),
            crate::hir::HirUnaryOp::HyperbolicTangent => Ok(Self::HyperbolicTangent),
            crate::hir::HirUnaryOp::Conjugate => Ok(Self::Conjugate),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MirBinaryOp {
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

impl MirBinaryOp {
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

impl TryFrom<&str> for MirBinaryOp {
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

impl From<crate::hir::HirBinaryOp> for MirBinaryOp {
    fn from(operator: crate::hir::HirBinaryOp) -> Self {
        match operator {
            crate::hir::HirBinaryOp::Add => Self::Add,
            crate::hir::HirBinaryOp::Subtract => Self::Subtract,
            crate::hir::HirBinaryOp::Multiply => Self::Multiply,
            crate::hir::HirBinaryOp::Divide => Self::Divide,
            crate::hir::HirBinaryOp::FloorDivide => Self::FloorDivide,
            crate::hir::HirBinaryOp::Remainder => Self::Remainder,
            crate::hir::HirBinaryOp::Power => Self::Power,
            crate::hir::HirBinaryOp::BitAnd => Self::BitAnd,
            crate::hir::HirBinaryOp::BitOr => Self::BitOr,
            crate::hir::HirBinaryOp::BitXor => Self::BitXor,
            crate::hir::HirBinaryOp::ShiftLeft => Self::ShiftLeft,
            crate::hir::HirBinaryOp::ShiftRight => Self::ShiftRight,
            crate::hir::HirBinaryOp::Less => Self::Less,
            crate::hir::HirBinaryOp::LessEqual => Self::LessEqual,
            crate::hir::HirBinaryOp::Greater => Self::Greater,
            crate::hir::HirBinaryOp::GreaterEqual => Self::GreaterEqual,
            crate::hir::HirBinaryOp::Equal => Self::Equal,
            crate::hir::HirBinaryOp::NotEqual => Self::NotEqual,
            crate::hir::HirBinaryOp::LogicalAnd => Self::LogicalAnd,
            crate::hir::HirBinaryOp::LogicalOr => Self::LogicalOr,
            crate::hir::HirBinaryOp::MakeComplex => Self::MakeComplex,
            crate::hir::HirBinaryOp::IntervalClosed => Self::IntervalClosed,
            crate::hir::HirBinaryOp::IntervalOpen => Self::IntervalOpen,
            crate::hir::HirBinaryOp::IntervalOpenLower => Self::IntervalOpenLower,
            crate::hir::HirBinaryOp::IntervalOpenUpper => Self::IntervalOpenUpper,
            crate::hir::HirBinaryOp::MakeRational => Self::MakeRational,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirOperation {
    Integer(i128),
    Natural(u128),
    BigInteger(String),
    Decimal {
        ty: crate::numeric::NumericType,
        value: String,
    },
    Quantized {
        ty: crate::numeric::NumericType,
        raw: ValueId,
        scale: ValueId,
        zero_point: ValueId,
    },
    Float32(u32),
    Float64(u64),
    Boolean(bool),
    Text(String),
    Copy(ValueId),
    Unary {
        operator: MirUnaryOp,
        operand: ValueId,
        contract: Option<crate::numeric::NumericContract>,
    },
    Binary {
        operator: MirBinaryOp,
        left: ValueId,
        right: ValueId,
        /// Validated arithmetic policy selected by the source/HIR lowering.
        /// `None` is reserved for comparisons and non-numeric constructors.
        contract: Option<crate::numeric::NumericContract>,
    },
    Call {
        function: String,
        arguments: Vec<ValueId>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirTerminator {
    Jump {
        target: BlockId,
        arguments: Vec<ValueId>,
    },
    Branch {
        condition: ValueId,
        then_target: BlockId,
        then_arguments: Vec<ValueId>,
        else_target: BlockId,
        else_arguments: Vec<ValueId>,
    },
    Return(Option<ValueId>),
    Unreachable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirValidationError {
    pub function: String,
    pub block: Option<BlockId>,
    pub value: Option<ValueId>,
    pub message: String,
}

impl MirProgram {
    /// Validates signatures, SSA uniqueness, operand types, CFG edges, block
    /// arguments, return types and dominance of every SSA use.
    pub fn verify(&self) -> Result<(), Vec<MirValidationError>> {
        let signatures: HashMap<_, _> = self
            .functions
            .iter()
            .map(|f| (f.name.as_str(), &f.signature))
            .collect();
        let mut errors = Vec::new();
        let mut names = HashSet::new();
        for function in &self.functions {
            if !names.insert(function.name.as_str()) {
                errors.push(error(
                    function,
                    None,
                    None,
                    "nombre de función MIR duplicado",
                ));
            }
            verify_function(function, &signatures, &mut errors);
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

fn error(
    f: &MirFunction,
    block: Option<BlockId>,
    value: Option<ValueId>,
    message: impl Into<String>,
) -> MirValidationError {
    MirValidationError {
        function: f.name.clone(),
        block,
        value,
        message: message.into(),
    }
}

#[derive(Clone, Copy)]
struct Definition {
    ty: MirType,
    block: BlockId,
    position: usize,
}

fn verify_function(
    f: &MirFunction,
    signatures: &HashMap<&str, &MirSignature>,
    errors: &mut Vec<MirValidationError>,
) {
    let n = f.blocks.len();
    let Some(entry_index) = f.entry.0.checked_into_usize().filter(|i| *i < n) else {
        errors.push(error(f, None, None, "bloque de entrada inexistente"));
        return;
    };
    let mut by_id = HashMap::new();
    for (index, block) in f.blocks.iter().enumerate() {
        if block.id.0 as usize != index || by_id.insert(block.id, index).is_some() {
            errors.push(error(
                f,
                Some(block.id),
                None,
                "BlockId debe ser único y coincidir con su índice",
            ));
        }
    }
    if f.blocks.get(entry_index).is_some_and(|b| {
        b.parameters.iter().map(|(_, ty)| *ty).collect::<Vec<_>>() != f.signature.parameters
    }) {
        errors.push(error(
            f,
            Some(f.entry),
            None,
            "los parámetros del bloque de entrada no coinciden con la firma",
        ));
    }
    let mut definitions: HashMap<ValueId, Definition> = HashMap::new();
    for block in &f.blocks {
        for (id, ty) in &block.parameters {
            if !ty.valid() {
                errors.push(error(
                    f,
                    Some(block.id),
                    Some(*id),
                    "tipo inválido en parámetro de bloque",
                ));
            }
            insert_definition(
                f,
                &mut definitions,
                *id,
                Definition {
                    ty: *ty,
                    block: block.id,
                    position: 0,
                },
                errors,
            );
        }
        for (index, instruction) in block.instructions.iter().enumerate() {
            if !instruction.ty.valid() {
                errors.push(error(
                    f,
                    Some(block.id),
                    Some(instruction.result),
                    "tipo MIR inválido",
                ));
            }
            insert_definition(
                f,
                &mut definitions,
                instruction.result,
                Definition {
                    ty: instruction.ty,
                    block: block.id,
                    position: index + 1,
                },
                errors,
            );
        }
    }

    let mut predecessors = vec![Vec::<usize>::new(); n];
    for (from, block) in f.blocks.iter().enumerate() {
        for target in successors(&block.terminator) {
            match by_id.get(&target) {
                Some(&to) => predecessors[to].push(from),
                None => errors.push(error(
                    f,
                    Some(block.id),
                    None,
                    format!("destino de bloque inexistente: {}", target.0),
                )),
            }
        }
    }
    if !predecessors[entry_index].is_empty() {
        errors.push(error(
            f,
            Some(f.entry),
            None,
            "el bloque de entrada no puede tener predecesores",
        ));
    }

    let reachable = reachable_blocks(f, &by_id, entry_index);
    let dominators = compute_dominators(&predecessors, &reachable, entry_index);
    for block in &f.blocks {
        for (index, instruction) in block.instructions.iter().enumerate() {
            let position = index + 1;
            let uses = operation_uses(&instruction.operation);
            for used in uses {
                check_use(
                    f,
                    (block.id, position),
                    used,
                    &definitions,
                    &dominators,
                    &reachable,
                    errors,
                );
            }
            verify_operation(f, block, instruction, signatures, &definitions, errors);
        }
        let position = block.instructions.len() + 1;
        for used in terminator_uses(&block.terminator) {
            check_use(
                f,
                (block.id, position),
                used,
                &definitions,
                &dominators,
                &reachable,
                errors,
            );
        }
        verify_terminator(f, block, &by_id, &definitions, errors);
    }
    // Validate every CFG edge independently, including both arms when they
    // target the same block.
    for pred in &f.blocks {
        match &pred.terminator {
            MirTerminator::Jump { target, arguments } => {
                if let Some(&to) = by_id.get(target) {
                    verify_edge_arguments(f, pred, &f.blocks[to], arguments, &definitions, errors);
                }
            }
            MirTerminator::Branch {
                then_target,
                then_arguments,
                else_target,
                else_arguments,
                ..
            } => {
                if let Some(&to) = by_id.get(then_target) {
                    verify_edge_arguments(
                        f,
                        pred,
                        &f.blocks[to],
                        then_arguments,
                        &definitions,
                        errors,
                    );
                }
                if let Some(&to) = by_id.get(else_target) {
                    verify_edge_arguments(
                        f,
                        pred,
                        &f.blocks[to],
                        else_arguments,
                        &definitions,
                        errors,
                    );
                }
            }
            MirTerminator::Return(_) | MirTerminator::Unreachable => {}
        }
    }

    for contract in &f.contracts {
        if contract.expression.ty != MirType::Bool {
            errors.push(error(
                f,
                None,
                None,
                format!(
                    "la cláusula de contrato {} no tiene tipo Booleano ({}..{})",
                    contract.clause_index + 1,
                    contract.expression.span.start,
                    contract.expression.span.end
                ),
            ));
        }
        verify_contract_expression(f, contract.kind, &contract.expression, signatures, errors);
    }
}

fn signed_integer_fits(value: i128, bits: u16) -> bool {
    if bits == 128 {
        true
    } else {
        let bound = 1_i128 << (bits - 1);
        value >= -bound && value < bound
    }
}

fn unsigned_integer_fits(value: u128, bits: u16) -> bool {
    bits == 128 || value < (1_u128 << bits)
}

fn verify_contract_expression(
    function: &MirFunction,
    contract_kind: MirContractKind,
    expression: &MirContractExpr,
    signatures: &HashMap<&str, &MirSignature>,
    errors: &mut Vec<MirValidationError>,
) {
    let report = |errors: &mut Vec<MirValidationError>, message: String| {
        errors.push(error(
            function,
            None,
            None,
            format!(
                "{} ({}..{})",
                message, expression.span.start, expression.span.end
            ),
        ));
    };

    if !expression.ty.valid() {
        report(errors, "tipo inválido en expresión de contrato".into());
        return;
    }

    match &expression.kind {
        MirContractExprKind::Integer(value) => {
            let valid = match expression.ty {
                MirType::Integer { bits, signed: true } => signed_integer_fits(*value, bits),
                _ => false,
            };
            if !valid {
                report(errors, "literal entero fuera del tipo MIR declarado".into());
            }
        }
        MirContractExprKind::Natural(value) => {
            let valid = match expression.ty {
                MirType::Integer {
                    bits,
                    signed: false,
                } => unsigned_integer_fits(*value, bits),
                _ => false,
            };
            if !valid {
                report(
                    errors,
                    "literal Natural fuera del tipo MIR declarado".into(),
                );
            }
        }
        MirContractExprKind::BigInteger(value) => {
            if expression.ty != MirType::Numeric(crate::numeric::NumericType::BigInt)
                || !crate::numeric::is_valid_integer_literal(value)
            {
                report(errors, "literal BigInt con tipo o valor inválido".into());
            }
        }
        MirContractExprKind::Decimal { ty, value } => {
            if expression.ty != MirType::Numeric(*ty)
                || crate::numeric::parse_decimal_literal(value) != Some(*ty)
            {
                report(errors, "literal Decimal con tipo o valor inválido".into());
            }
        }
        MirContractExprKind::Float32(bits) => {
            if expression.ty != MirType::Numeric(crate::numeric::NumericType::F32)
                || !f32::from_bits(*bits).is_finite()
            {
                report(
                    errors,
                    "literal Real32 no finito o con tipo inválido".into(),
                );
            }
        }
        MirContractExprKind::Float64(bits) => {
            if expression.ty != MirType::Numeric(crate::numeric::NumericType::F64)
                || !f64::from_bits(*bits).is_finite()
            {
                report(
                    errors,
                    "literal Real64 no finito o con tipo inválido".into(),
                );
            }
        }
        MirContractExprKind::Boolean(_) => {
            if expression.ty != MirType::Bool {
                report(errors, "literal Booleano con tipo MIR incompatible".into());
            }
        }
        MirContractExprKind::Text(_) => {
            if expression.ty != MirType::Text {
                report(errors, "literal Texto con tipo MIR incompatible".into());
            }
        }
        MirContractExprKind::Parameter(index) => {
            if function.signature.parameters.get(*index).copied() != Some(expression.ty) {
                report(
                    errors,
                    "referencia de parámetro de contrato inválida".into(),
                );
            }
        }
        MirContractExprKind::Result => {
            if contract_kind != MirContractKind::Postcondition
                || expression.ty != function.signature.result
            {
                report(
                    errors,
                    "resultado solo es válido en postcondiciones con el tipo de retorno".into(),
                );
            }
        }
        MirContractExprKind::Unary { operator, operand } => {
            verify_contract_expression(function, contract_kind, operand, signatures, errors);
            let valid = match operator.as_str() {
                "!" => operand.ty == MirType::Bool && expression.ty == MirType::Bool,
                "finito" => operand.ty.numeric_type().is_some() && expression.ty == MirType::Bool,
                "abs" => {
                    operand.ty.numeric_type().is_some_and(|numeric| {
                        numeric.supports_arithmetic()
                            && !numeric.is_complex()
                            && !numeric.is_interval()
                            && !numeric.is_quantized()
                    }) && expression.ty == operand.ty
                }
                "-" => {
                    operand
                        .ty
                        .numeric_type()
                        .is_some_and(crate::numeric::NumericType::supports_negation)
                        && expression.ty == operand.ty
                }
                "cast" => operand
                    .ty
                    .numeric_type()
                    .zip(expression.ty.numeric_type())
                    .is_some_and(|(source, target)| {
                        source.conversion_to(target) == crate::numeric::ConversionKind::Exact
                    }),
                _ => false,
            };
            if !valid {
                report(errors, "operación unaria inválida en contrato".into());
            }
        }
        MirContractExprKind::Binary {
            left,
            operator,
            right,
        } => {
            verify_contract_expression(function, contract_kind, left, signatures, errors);
            verify_contract_expression(function, contract_kind, right, signatures, errors);
            let promoted = left
                .ty
                .numeric_type()
                .zip(right.ty.numeric_type())
                .and_then(|(left, right)| left.promote(right).ok());
            let valid = match operator.as_str() {
                "y" | "o" => {
                    left.ty == MirType::Bool
                        && right.ty == MirType::Bool
                        && expression.ty == MirType::Bool
                }
                "rational" => {
                    left.ty.is_integer()
                        && right.ty.is_integer()
                        && expression.ty == MirType::Numeric(crate::numeric::NumericType::Rational)
                }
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
                "+" => {
                    (left.ty == MirType::Text
                        && right.ty == MirType::Text
                        && expression.ty == MirType::Text)
                        || promoted.is_some_and(|ty| {
                            ty.supports_arithmetic()
                                && expression.ty == MirType::from_numeric_type(ty)
                        })
                }
                "-" | "*" | "/" | "//" | "%" | "**" => promoted
                    .filter(|ty| ty.supports_binary_operator(operator.as_str()))
                    .is_some_and(|ty| expression.ty == MirType::from_numeric_type(ty)),
                "&" | "|" | "^" | "<<" | ">>" => {
                    left.ty.is_integer() && left.ty == right.ty && expression.ty == left.ty
                }
                "==" | "!=" => {
                    (left.ty == right.ty || promoted.is_some()) && expression.ty == MirType::Bool
                }
                "<" | "<=" | ">" | ">=" => left
                    .ty
                    .numeric_type()
                    .zip(right.ty.numeric_type())
                    .is_some_and(|(left, right)| {
                        left.supports_ordering()
                            && right.supports_ordering()
                            && left.promote(right).is_ok()
                            && expression.ty == MirType::Bool
                    }),
                _ => false,
            };
            if !valid {
                report(errors, "operación binaria inválida en contrato".into());
            }
        }
        MirContractExprKind::Call {
            function: callee,
            arguments,
        } => {
            for argument in arguments {
                verify_contract_expression(function, contract_kind, argument, signatures, errors);
            }
            match signatures.get(callee.as_str()) {
                Some(signature) => {
                    let types_match = arguments.len() == signature.parameters.len()
                        && arguments
                            .iter()
                            .zip(&signature.parameters)
                            .all(|(argument, expected)| argument.ty == *expected);
                    if !types_match || expression.ty != signature.result {
                        report(errors, "llamada con firma incompatible en contrato".into());
                    }
                }
                None => report(errors, "llamada a función inexistente en contrato".into()),
            }
        }
    }
}

trait CheckedIndex {
    fn checked_into_usize(self) -> Option<usize>;
}
impl CheckedIndex for u32 {
    fn checked_into_usize(self) -> Option<usize> {
        usize::try_from(self).ok()
    }
}

fn insert_definition(
    f: &MirFunction,
    defs: &mut HashMap<ValueId, Definition>,
    id: ValueId,
    def: Definition,
    errors: &mut Vec<MirValidationError>,
) {
    if defs.insert(id, def).is_some() {
        errors.push(error(
            f,
            Some(def.block),
            Some(id),
            "ValueId SSA definido más de una vez",
        ));
    }
}

fn successors(t: &MirTerminator) -> Vec<BlockId> {
    match t {
        MirTerminator::Jump { target, .. } => vec![*target],
        MirTerminator::Branch {
            then_target,
            else_target,
            ..
        } => vec![*then_target, *else_target],
        MirTerminator::Return(_) | MirTerminator::Unreachable => Vec::new(),
    }
}

fn reachable_blocks(f: &MirFunction, ids: &HashMap<BlockId, usize>, entry: usize) -> Vec<bool> {
    let mut seen = vec![false; f.blocks.len()];
    let mut queue = VecDeque::from([entry]);
    while let Some(index) = queue.pop_front() {
        if seen[index] {
            continue;
        }
        seen[index] = true;
        for next in successors(&f.blocks[index].terminator) {
            if let Some(&next_index) = ids.get(&next) {
                queue.push_back(next_index);
            }
        }
    }
    seen
}

fn compute_dominators(
    preds: &[Vec<usize>],
    reachable: &[bool],
    entry: usize,
) -> Vec<HashSet<usize>> {
    let n = preds.len();
    let all: HashSet<_> = (0..n).filter(|i| reachable[*i]).collect();
    let mut dom = (0..n)
        .map(|i| {
            if !reachable[i] {
                HashSet::new()
            } else if i == entry {
                HashSet::from([entry])
            } else {
                all.clone()
            }
        })
        .collect::<Vec<_>>();
    loop {
        let mut changed = false;
        for node in 0..n {
            if !reachable[node] || node == entry {
                continue;
            }
            let mut incoming = preds[node]
                .iter()
                .filter(|p| reachable[**p])
                .map(|p| dom[*p].clone());
            let mut next = incoming.next().unwrap_or_default();
            for set in incoming {
                next.retain(|v| set.contains(v));
            }
            next.insert(node);
            if next != dom[node] {
                dom[node] = next;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    dom
}

fn check_use(
    f: &MirFunction,
    use_site: (BlockId, usize),
    id: ValueId,
    defs: &HashMap<ValueId, Definition>,
    dom: &[HashSet<usize>],
    reachable: &[bool],
    errors: &mut Vec<MirValidationError>,
) {
    let (use_block, use_pos) = use_site;
    let Some(def) = defs.get(&id) else {
        errors.push(error(
            f,
            Some(use_block),
            Some(id),
            "uso de ValueId no definido",
        ));
        return;
    };
    let u = use_block.0 as usize;
    let d = def.block.0 as usize;
    if d == u {
        if def.position >= use_pos {
            errors.push(error(
                f,
                Some(use_block),
                Some(id),
                "uso SSA antes de su definición",
            ));
        }
    } else if !reachable.get(u).copied().unwrap_or(false)
        || !reachable.get(d).copied().unwrap_or(false)
        || !dom.get(u).is_some_and(|set| set.contains(&d))
    {
        errors.push(error(
            f,
            Some(use_block),
            Some(id),
            "la definición SSA no domina su uso",
        ));
    }
}

fn operation_uses(op: &MirOperation) -> Vec<ValueId> {
    match op {
        MirOperation::Copy(v) => vec![*v],
        MirOperation::Unary { operand, .. } => vec![*operand],
        MirOperation::Binary { left, right, .. } => vec![*left, *right],
        MirOperation::Quantized {
            raw,
            scale,
            zero_point,
            ..
        } => vec![*raw, *scale, *zero_point],
        MirOperation::Call { arguments, .. } => arguments.clone(),
        MirOperation::Integer(_)
        | MirOperation::Natural(_)
        | MirOperation::BigInteger(_)
        | MirOperation::Decimal { .. }
        | MirOperation::Float32(_)
        | MirOperation::Float64(_)
        | MirOperation::Boolean(_)
        | MirOperation::Text(_) => vec![],
    }
}

fn terminator_uses(t: &MirTerminator) -> Vec<ValueId> {
    match t {
        MirTerminator::Jump { arguments, .. } => arguments.clone(),
        MirTerminator::Branch {
            condition,
            then_arguments,
            else_arguments,
            ..
        } => std::iter::once(*condition)
            .chain(then_arguments.iter().copied())
            .chain(else_arguments.iter().copied())
            .collect(),
        MirTerminator::Return(v) => v.iter().copied().collect(),
        MirTerminator::Unreachable => vec![],
    }
}

fn verify_operation(
    f: &MirFunction,
    block: &MirBlock,
    i: &MirInstruction,
    signatures: &HashMap<&str, &MirSignature>,
    defs: &HashMap<ValueId, Definition>,
    errors: &mut Vec<MirValidationError>,
) {
    let ty = |id: &ValueId| defs.get(id).map(|d| d.ty);
    let fail = |message: &str, errors: &mut Vec<MirValidationError>| {
        errors.push(error(f, Some(block.id), Some(i.result), message))
    };
    match &i.operation {
        MirOperation::Integer(v) => {
            if !matches!(i.ty, MirType::Integer { signed: true, .. }) || !fits_signed(*v, i.ty) {
                fail("literal entero no coincide con su tipo", errors);
            }
        }
        MirOperation::Natural(v) => {
            if !matches!(i.ty, MirType::Integer { signed: false, .. }) || !fits_unsigned(*v, i.ty) {
                fail("literal Natural no coincide con su tipo", errors);
            }
        }
        MirOperation::BigInteger(value) => {
            if i.ty != MirType::Numeric(crate::numeric::NumericType::BigInt)
                || !crate::numeric::is_valid_integer_literal(value)
            {
                fail("literal BigInt no coincide con su tipo", errors);
            }
        }
        MirOperation::Decimal { ty, value } => {
            if i.ty != MirType::Numeric(*ty)
                || crate::numeric::parse_decimal_literal(value) != Some(*ty)
            {
                fail("literal decimal no coincide con su tipo", errors);
            }
        }
        MirOperation::Quantized {
            ty: numeric_type,
            raw,
            scale,
            zero_point,
        } => {
            let unsigned = *numeric_type == crate::numeric::NumericType::QUInt8;
            let integer_type = MirType::Integer {
                bits: if unsigned { 128 } else { 8 },
                signed: !unsigned,
            };
            if !numeric_type.is_quantized()
                || i.ty != MirType::Numeric(*numeric_type)
                || ty(raw) != Some(integer_type)
                || ty(scale) != Some(MirType::Numeric(crate::numeric::NumericType::F32))
                || ty(zero_point) != Some(integer_type)
            {
                fail(
                    "constructor cuantizado con operandos o tipo incompatibles",
                    errors,
                );
            }
        }
        MirOperation::Float32(bits) => {
            if i.ty != MirType::Numeric(crate::numeric::NumericType::F32)
                || !f32::from_bits(*bits).is_finite()
            {
                fail("literal Real32 no coincide con su tipo", errors);
            }
        }
        MirOperation::Float64(bits) => {
            if i.ty != MirType::Numeric(crate::numeric::NumericType::F64)
                || !f64::from_bits(*bits).is_finite()
            {
                fail("literal Real64 no coincide con su tipo", errors);
            }
        }
        MirOperation::Boolean(_) if i.ty != MirType::Bool => {
            fail("literal booleano debe producir Booleano", errors)
        }
        MirOperation::Text(_) if i.ty != MirType::Text => {
            fail("literal de texto debe producir Texto", errors)
        }
        MirOperation::Copy(v) if ty(v) != Some(i.ty) => {
            fail("copia SSA con tipo incompatible", errors)
        }
        MirOperation::Unary {
            operator,
            operand,
            contract,
        } => {
            let valid = match (operator.as_str(), ty(operand)) {
                ("-", Some(operand_type)) => {
                    operand_type
                        .numeric_type()
                        .is_some_and(crate::numeric::NumericType::supports_negation)
                        && operand_type == i.ty
                }
                ("cast", Some(source_type)) => source_type
                    .numeric_type()
                    .zip(i.ty.numeric_type())
                    .is_some_and(|(source, target)| {
                        source.conversion_to(target) != crate::numeric::ConversionKind::Unsupported
                    }),
                ("!", Some(MirType::Bool)) => i.ty == MirType::Bool,
                ("finito", Some(operand_type)) => {
                    operand_type.numeric_type().is_some() && i.ty == MirType::Bool
                }
                ("abs", Some(operand_type)) => operand_type.numeric_type().is_some_and(|numeric| {
                    let expected = match numeric {
                        crate::numeric::NumericType::C64 => {
                            MirType::from_numeric_type(crate::numeric::NumericType::F32)
                        }
                        crate::numeric::NumericType::C128 => {
                            MirType::from_numeric_type(crate::numeric::NumericType::F64)
                        }
                        _ => operand_type,
                    };
                    numeric.supports_arithmetic() && i.ty == expected
                }),
                ("sqrt" | "exp" | "ln" | "sin" | "cos", Some(operand_type)) => {
                    operand_type.numeric_type().is_some_and(|numeric| {
                        (numeric.is_float() || numeric.is_complex() || numeric.is_interval())
                            && i.ty == operand_type
                    })
                }
                ("tan" | "sinh" | "cosh" | "tanh" | "conjugado" | "conj", Some(operand_type)) => {
                    operand_type.numeric_type().is_some_and(|numeric| {
                        (numeric.is_float() || numeric.is_complex()) && i.ty == operand_type
                    })
                }
                _ => false,
            };
            if !valid {
                fail("operación unaria o tipos incompatibles", errors);
            }
            if i.ty.numeric_type().is_some() && contract.is_none() {
                fail(
                    "operación unaria numérica MIR sin contrato explícito",
                    errors,
                );
            }
            if contract.is_some_and(|policy| {
                policy.validate().is_err()
                    || i.ty.numeric_type() != Some(policy.result_type)
                    || policy.value_type != policy.result_type
            }) {
                fail(
                    "contrato numérico unario MIR inválido o incompatible",
                    errors,
                );
            }
        }
        MirOperation::Binary {
            operator,
            left,
            right,
            contract,
        } => {
            let l = ty(left);
            let r = ty(right);
            let promoted = l
                .and_then(MirType::numeric_type)
                .zip(r.and_then(MirType::numeric_type))
                .and_then(|(left, right)| left.promote(right).ok());
            // Fixed-width integer operations may keep their declared result type:
            // overflow is checked by the numeric runtime contract at execution.
            let same_fixed_integer = l == r
                && l == Some(i.ty)
                && l.and_then(MirType::numeric_type).is_some_and(|numeric| {
                    numeric.is_fixed_integer()
                        && numeric.supports_binary_operator(operator.as_str())
                });
            let valid = match operator.as_str() {
                "complex" => match i.ty.numeric_type() {
                    Some(crate::numeric::NumericType::C64) => {
                        l.and_then(MirType::numeric_type) == Some(crate::numeric::NumericType::F32)
                            && r.and_then(MirType::numeric_type)
                                == Some(crate::numeric::NumericType::F32)
                    }
                    Some(crate::numeric::NumericType::C128) => {
                        l.and_then(MirType::numeric_type) == Some(crate::numeric::NumericType::F64)
                            && r.and_then(MirType::numeric_type)
                                == Some(crate::numeric::NumericType::F64)
                    }
                    _ => false,
                },
                "interval" | "interval_open" | "interval_open_lower" | "interval_open_upper" => {
                    match i.ty.numeric_type() {
                        Some(crate::numeric::NumericType::Interval32) => {
                            l.and_then(MirType::numeric_type)
                                == Some(crate::numeric::NumericType::F32)
                                && r.and_then(MirType::numeric_type)
                                    == Some(crate::numeric::NumericType::F32)
                        }
                        Some(crate::numeric::NumericType::Interval64) => {
                            l.and_then(MirType::numeric_type)
                                == Some(crate::numeric::NumericType::F64)
                                && r.and_then(MirType::numeric_type)
                                    == Some(crate::numeric::NumericType::F64)
                        }
                        _ => false,
                    }
                }
                "rational" => {
                    l.is_some_and(MirType::is_integer)
                        && r.is_some_and(MirType::is_integer)
                        && i.ty == MirType::Numeric(crate::numeric::NumericType::Rational)
                }
                "+" => {
                    (l == Some(MirType::Text) && r == l && i.ty == MirType::Text)
                        || same_fixed_integer
                        || promoted.is_some_and(|ty| {
                            ty.supports_binary_operator(operator.as_str())
                                && i.ty == MirType::from_numeric_type(ty)
                        })
                }
                "-" | "*" | "/" | "//" | "%" | "**" => {
                    same_fixed_integer
                        || promoted
                            .filter(|ty| ty.supports_binary_operator(operator.as_str()))
                            .is_some_and(|ty| i.ty == MirType::from_numeric_type(ty))
                }
                "&" | "|" | "^" | "<<" | ">>" => {
                    l.is_some_and(MirType::is_integer) && l == r && l == Some(i.ty)
                }
                "<" | "<=" | ">" | ">=" => l
                    .and_then(MirType::numeric_type)
                    .zip(r.and_then(MirType::numeric_type))
                    .is_some_and(|(left, right)| {
                        left.supports_ordering()
                            && right.supports_ordering()
                            && left.promote(right).is_ok()
                            && i.ty == MirType::Bool
                    }),
                "==" | "!=" => {
                    (l.is_some() && l == r || promoted.is_some()) && i.ty == MirType::Bool
                }
                "y" | "o" => l == Some(MirType::Bool) && r == l && i.ty == MirType::Bool,
                _ => false,
            };
            if !valid {
                fail("operación binaria o tipos incompatibles", errors);
            }
            let needs_contract = matches!(
                operator.as_str(),
                "complex"
                    | "interval"
                    | "interval_open"
                    | "interval_open_lower"
                    | "interval_open_upper"
                    | "rational"
                    | "+"
                    | "-"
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
            ) && i.ty.numeric_type().is_some();
            if needs_contract && contract.is_none() {
                fail("operación numérica MIR sin contrato explícito", errors);
            }
            if contract.is_some_and(|policy| {
                policy.validate().is_err()
                    || i.ty.numeric_type() != Some(policy.result_type)
                    || policy.value_type != policy.result_type
            }) {
                fail(
                    "contrato numérico MIR inválido o incompatible con el resultado",
                    errors,
                );
            }
        }
        MirOperation::Call {
            function,
            arguments,
        } => match signatures.get(function.as_str()) {
            Some(sig) => {
                if arguments.len() != sig.parameters.len()
                    || arguments
                        .iter()
                        .zip(&sig.parameters)
                        .any(|(id, expected)| ty(id) != Some(*expected))
                    || i.ty != sig.result
                {
                    fail("llamada MIR incompatible con la firma", errors);
                }
            }
            None => fail("llamada a función MIR inexistente", errors),
        },
        _ => {}
    }
}

fn fits_signed(v: i128, ty: MirType) -> bool {
    if !ty.valid() {
        return false;
    }
    match ty {
        MirType::Integer {
            bits: 128,
            signed: true,
        } => true,
        MirType::Integer { bits, signed: true } if bits < 128 => {
            let b = 1_i128 << (bits - 1);
            v >= -b && v < b
        }
        _ => false,
    }
}
fn fits_unsigned(v: u128, ty: MirType) -> bool {
    if !ty.valid() {
        return false;
    }
    match ty {
        MirType::Integer {
            bits: 128,
            signed: false,
        } => true,
        MirType::Integer {
            bits,
            signed: false,
        } if bits < 128 => v < (1_u128 << bits),
        _ => false,
    }
}

fn verify_terminator(
    f: &MirFunction,
    b: &MirBlock,
    ids: &HashMap<BlockId, usize>,
    defs: &HashMap<ValueId, Definition>,
    errors: &mut Vec<MirValidationError>,
) {
    match &b.terminator {
        MirTerminator::Branch {
            condition,
            then_target,
            else_target,
            ..
        } => {
            if defs.get(condition).map(|d| d.ty) != Some(MirType::Bool) {
                errors.push(error(
                    f,
                    Some(b.id),
                    Some(*condition),
                    "la condición de branch debe ser Booleano",
                ));
            }
            for target in [then_target, else_target] {
                if !ids.contains_key(target) {
                    errors.push(error(
                        f,
                        Some(b.id),
                        None,
                        "branch hacia bloque inexistente",
                    ));
                }
            }
        }
        MirTerminator::Jump { target, .. } if !ids.contains_key(target) => {
            errors.push(error(f, Some(b.id), None, "salto hacia bloque inexistente"))
        }
        MirTerminator::Return(value) => {
            let actual = value
                .map(|v| defs.get(&v).map(|d| d.ty))
                .unwrap_or(Some(MirType::Unit));
            if actual != Some(f.signature.result) {
                errors.push(error(
                    f,
                    Some(b.id),
                    *value,
                    "tipo de retorno MIR incompatible con la firma",
                ));
            }
        }
        _ => {}
    }
}

fn verify_edge_arguments(
    f: &MirFunction,
    pred: &MirBlock,
    target: &MirBlock,
    arguments: &[ValueId],
    definitions: &HashMap<ValueId, Definition>,
    errors: &mut Vec<MirValidationError>,
) {
    if arguments.len() != target.parameters.len() {
        errors.push(error(
            f,
            Some(pred.id),
            None,
            format!(
                "aridad de argumentos de bloque incorrecta hacia {}: se esperaban {}, llegaron {}",
                target.id.0,
                target.parameters.len(),
                arguments.len()
            ),
        ));
    }
    for (argument, (_, expected)) in arguments.iter().zip(&target.parameters) {
        if let Some(actual) = definitions.get(argument)
            && actual.ty != *expected
        {
            errors.push(error(
                f,
                Some(pred.id),
                Some(*argument),
                "tipo incompatible en argumento de bloque SSA",
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signature(result: MirType) -> MirSignature {
        MirSignature {
            parameters: vec![],
            result,
        }
    }
    fn function(blocks: Vec<MirBlock>, result: MirType) -> MirProgram {
        MirProgram {
            functions: vec![MirFunction {
                name: "main".into(),
                signature: signature(result),
                entry: BlockId(0),
                blocks,
                contracts: Vec::new(),
            }],
        }
    }

    #[test]
    fn verifies_typed_ssa_and_return() {
        let p = function(
            vec![MirBlock {
                id: BlockId(0),
                parameters: vec![],
                instructions: vec![MirInstruction {
                    span: Span::new(0, 0),
                    result: ValueId(0),
                    ty: MirType::Integer {
                        bits: 64,
                        signed: true,
                    },
                    operation: MirOperation::Integer(42),
                }],
                terminator: MirTerminator::Return(Some(ValueId(0))),
            }],
            MirType::Integer {
                bits: 64,
                signed: true,
            },
        );
        assert_eq!(p.verify(), Ok(()));
    }

    #[test]
    fn rejects_result_reference_in_precondition_metadata() {
        let mut program = function(
            vec![MirBlock {
                id: BlockId(0),
                parameters: vec![],
                instructions: vec![],
                terminator: MirTerminator::Return(None),
            }],
            MirType::Unit,
        );
        program.functions[0].contracts.push(MirContract {
            kind: MirContractKind::Precondition,
            clause_index: 0,
            expression: MirContractExpr {
                ty: MirType::Bool,
                kind: MirContractExprKind::Result,
                span: crate::Span::new(0, 1),
            },
        });
        assert!(program.verify().is_err());
    }

    #[test]
    fn rejects_out_of_range_integer_literals_in_contract_metadata() {
        let integer_type = MirType::Integer {
            bits: 8,
            signed: true,
        };
        let literal = || MirContractExpr {
            ty: integer_type,
            kind: MirContractExprKind::Integer(128),
            span: crate::Span::new(0, 3),
        };
        let mut program = function(
            vec![MirBlock {
                id: BlockId(0),
                parameters: vec![],
                instructions: vec![],
                terminator: MirTerminator::Return(None),
            }],
            MirType::Unit,
        );
        program.functions[0].contracts.push(MirContract {
            kind: MirContractKind::Precondition,
            clause_index: 0,
            expression: MirContractExpr {
                ty: MirType::Bool,
                kind: MirContractExprKind::Binary {
                    left: Box::new(literal()),
                    operator: "==".into(),
                    right: Box::new(literal()),
                },
                span: crate::Span::new(0, 3),
            },
        });
        assert!(program.verify().is_err());
    }

    #[test]
    fn rejects_use_before_definition_and_duplicate_ids() {
        let p = function(
            vec![MirBlock {
                id: BlockId(0),
                parameters: vec![],
                instructions: vec![
                    MirInstruction {
                        span: Span::new(0, 0),
                        result: ValueId(0),
                        ty: MirType::Bool,
                        operation: MirOperation::Copy(ValueId(1)),
                    },
                    MirInstruction {
                        span: Span::new(0, 0),
                        result: ValueId(1),
                        ty: MirType::Bool,
                        operation: MirOperation::Boolean(true),
                    },
                    MirInstruction {
                        span: Span::new(0, 0),
                        result: ValueId(1),
                        ty: MirType::Bool,
                        operation: MirOperation::Boolean(false),
                    },
                ],
                terminator: MirTerminator::Return(None),
            }],
            MirType::Unit,
        );
        assert!(p.verify().is_err());
    }

    #[test]
    fn verifies_block_arguments_at_join() {
        let b = MirType::Integer {
            bits: 32,
            signed: true,
        };
        let p = function(
            vec![
                MirBlock {
                    id: BlockId(0),
                    parameters: vec![],
                    instructions: vec![
                        MirInstruction {
                            span: Span::new(0, 0),
                            result: ValueId(0),
                            ty: MirType::Bool,
                            operation: MirOperation::Boolean(true),
                        },
                        MirInstruction {
                            span: Span::new(0, 0),
                            result: ValueId(1),
                            ty: b,
                            operation: MirOperation::Integer(1),
                        },
                        MirInstruction {
                            span: Span::new(0, 0),
                            result: ValueId(2),
                            ty: b,
                            operation: MirOperation::Integer(2),
                        },
                    ],
                    terminator: MirTerminator::Branch {
                        condition: ValueId(0),
                        then_target: BlockId(1),
                        then_arguments: vec![ValueId(1)],
                        else_target: BlockId(1),
                        else_arguments: vec![ValueId(2)],
                    },
                },
                MirBlock {
                    id: BlockId(1),
                    parameters: vec![(ValueId(3), b)],
                    instructions: vec![],
                    terminator: MirTerminator::Return(Some(ValueId(3))),
                },
            ],
            b,
        );
        assert_eq!(p.verify(), Ok(()));
    }

    #[test]
    fn rejects_non_dominating_value() {
        let b = MirType::Integer {
            bits: 32,
            signed: true,
        };
        let p = function(
            vec![
                MirBlock {
                    id: BlockId(0),
                    parameters: vec![],
                    instructions: vec![MirInstruction {
                        span: Span::new(0, 0),
                        result: ValueId(0),
                        ty: MirType::Bool,
                        operation: MirOperation::Boolean(true),
                    }],
                    terminator: MirTerminator::Branch {
                        condition: ValueId(0),
                        then_target: BlockId(1),
                        then_arguments: vec![],
                        else_target: BlockId(2),
                        else_arguments: vec![],
                    },
                },
                MirBlock {
                    id: BlockId(1),
                    parameters: vec![],
                    instructions: vec![MirInstruction {
                        span: Span::new(0, 0),
                        result: ValueId(1),
                        ty: b,
                        operation: MirOperation::Integer(7),
                    }],
                    terminator: MirTerminator::Jump {
                        target: BlockId(3),
                        arguments: vec![],
                    },
                },
                MirBlock {
                    id: BlockId(2),
                    parameters: vec![],
                    instructions: vec![],
                    terminator: MirTerminator::Jump {
                        target: BlockId(3),
                        arguments: vec![],
                    },
                },
                MirBlock {
                    id: BlockId(3),
                    parameters: vec![],
                    instructions: vec![MirInstruction {
                        span: Span::new(0, 0),
                        result: ValueId(2),
                        ty: b,
                        operation: MirOperation::Copy(ValueId(1)),
                    }],
                    terminator: MirTerminator::Return(Some(ValueId(2))),
                },
            ],
            b,
        );
        assert!(p.verify().is_err());
    }
    #[test]
    fn rejects_invalid_integer_width_without_panicking() {
        let p = function(
            vec![MirBlock {
                id: BlockId(0),
                parameters: vec![],
                instructions: vec![MirInstruction {
                    span: Span::new(0, 0),
                    result: ValueId(0),
                    ty: MirType::Integer {
                        bits: 0,
                        signed: true,
                    },
                    operation: MirOperation::Integer(1),
                }],
                terminator: MirTerminator::Return(Some(ValueId(0))),
            }],
            MirType::Integer {
                bits: 0,
                signed: true,
            },
        );
        assert!(p.verify().is_err());
    }

    #[test]
    fn checks_both_edges_when_branch_targets_are_identical() {
        let ty = MirType::Integer {
            bits: 32,
            signed: true,
        };
        let p = function(
            vec![
                MirBlock {
                    id: BlockId(0),
                    parameters: vec![],
                    instructions: vec![
                        MirInstruction {
                            span: Span::new(0, 0),
                            result: ValueId(0),
                            ty: MirType::Bool,
                            operation: MirOperation::Boolean(true),
                        },
                        MirInstruction {
                            span: Span::new(0, 0),
                            result: ValueId(1),
                            ty,
                            operation: MirOperation::Integer(1),
                        },
                    ],
                    terminator: MirTerminator::Branch {
                        condition: ValueId(0),
                        then_target: BlockId(1),
                        then_arguments: vec![ValueId(1)],
                        else_target: BlockId(1),
                        else_arguments: vec![],
                    },
                },
                MirBlock {
                    id: BlockId(1),
                    parameters: vec![(ValueId(2), ty)],
                    instructions: vec![],
                    terminator: MirTerminator::Return(Some(ValueId(2))),
                },
            ],
            ty,
        );
        assert!(p.verify().is_err());
    }

    #[test]
    fn rejects_cross_block_uses_in_unreachable_code() {
        let ty = MirType::Integer {
            bits: 32,
            signed: true,
        };
        let p = function(
            vec![
                MirBlock {
                    id: BlockId(0),
                    parameters: vec![],
                    instructions: vec![],
                    terminator: MirTerminator::Return(None),
                },
                MirBlock {
                    id: BlockId(1),
                    parameters: vec![],
                    instructions: vec![MirInstruction {
                        span: Span::new(0, 0),
                        result: ValueId(1),
                        ty,
                        operation: MirOperation::Integer(1),
                    }],
                    terminator: MirTerminator::Jump {
                        target: BlockId(2),
                        arguments: vec![],
                    },
                },
                MirBlock {
                    id: BlockId(2),
                    parameters: vec![],
                    instructions: vec![MirInstruction {
                        span: Span::new(0, 0),
                        result: ValueId(2),
                        ty,
                        operation: MirOperation::Copy(ValueId(1)),
                    }],
                    terminator: MirTerminator::Return(None),
                },
            ],
            MirType::Unit,
        );
        assert!(p.verify().is_err());
    }

    #[test]
    fn malformed_block_ids_are_reported_without_panicking() {
        let p = function(
            vec![MirBlock {
                id: BlockId(u32::MAX),
                parameters: vec![],
                instructions: vec![],
                terminator: MirTerminator::Return(None),
            }],
            MirType::Unit,
        );
        assert!(p.verify().is_err());
    }

    #[test]
    fn accepts_typed_text_concatenation() {
        let p = function(
            vec![MirBlock {
                id: BlockId(0),
                parameters: vec![],
                instructions: vec![
                    MirInstruction {
                        span: Span::new(0, 0),
                        result: ValueId(0),
                        ty: MirType::Text,
                        operation: MirOperation::Text("Af".into()),
                    },
                    MirInstruction {
                        span: Span::new(0, 0),
                        result: ValueId(1),
                        ty: MirType::Text,
                        operation: MirOperation::Text("lyx".into()),
                    },
                    MirInstruction {
                        span: Span::new(0, 0),
                        result: ValueId(2),
                        ty: MirType::Text,
                        operation: MirOperation::Binary {
                            operator: MirBinaryOp::Add,
                            left: ValueId(0),
                            right: ValueId(1),
                            contract: None,
                        },
                    },
                ],
                terminator: MirTerminator::Return(Some(ValueId(2))),
            }],
            MirType::Text,
        );
        assert_eq!(p.verify(), Ok(()));
    }
}

#[cfg(test)]
mod shared_numeric_type_tests {
    use super::MirType;
    use crate::numeric::NumericType;

    #[test]
    fn integer_mir_types_use_the_shared_numeric_catalog() {
        assert_eq!(
            MirType::Integer {
                bits: 64,
                signed: true,
            }
            .numeric_type(),
            Some(NumericType::I64)
        );
        assert_eq!(
            MirType::Integer {
                bits: 128,
                signed: false,
            }
            .numeric_type(),
            Some(NumericType::U128)
        );
    }

    #[test]
    fn source_numeric_descriptors_are_preserved_in_mir() {
        assert_eq!(
            MirType::Numeric(NumericType::Decimal64).numeric_type(),
            Some(NumericType::Decimal64)
        );
        assert_eq!(
            MirType::Numeric(NumericType::C128).numeric_type(),
            Some(NumericType::C128)
        );
    }
    #[test]
    fn numeric_mir_types_expose_valid_default_contracts() {
        let real = MirType::Numeric(crate::numeric::NumericType::F64)
            .numeric_contract()
            .expect("real type has a default contract");
        assert_eq!(real.division, crate::numeric::DivisionMode::Ieee754);
        assert!(real.validate().is_ok());

        let quantized = MirType::Numeric(crate::numeric::NumericType::QInt8);
        assert!(quantized.valid());
        assert!(quantized.numeric_contract().is_none());
    }
}
