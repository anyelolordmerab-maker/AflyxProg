//! Target-specific instruction selection from MIR-verified LIR.
//! Produces typed target operations, not encoded machine-code bytes.
//! Unsupported operations fail closed; NumericContract is retained verbatim.

use std::collections::HashMap;

use super::lir::{
    LirBlockId, LirContract, LirInstruction, LirLoweringError, LirOperation, LirProgram,
    LirSignature, LirTerminator, LirType, LirValueId, lower_verified,
};
use super::target::{Architecture, TargetError, TargetSpec};
use crate::Span;
use crate::mir::MirProgram;
use crate::numeric::NumericContract;
use crate::typeck::{BinaryOperator, OperatorResolution, UnaryOperator};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum X86Opcode {
    LoadSigned,
    LoadUnsigned,
    LoadBool,
    Move,
    SignExtend8,
    SignExtend16,
    SignExtend32,
    ZeroExtend8,
    ZeroExtend16,
    ZeroExtend32,
    Neg,
    LogicalNot,
    Add,
    Sub,
    Multiply,
    SignedDivide,
    UnsignedDivide,
    SignedRemainder,
    UnsignedRemainder,
    And,
    Or,
    Xor,
    ShiftLeft,
    ShiftRightArithmetic,
    ShiftRightLogical,
    CompareEq,
    CompareNe,
    CompareLtSigned,
    CompareLtUnsigned,
    CompareLeSigned,
    CompareLeUnsigned,
    CompareGtSigned,
    CompareGtUnsigned,
    CompareGeSigned,
    CompareGeUnsigned,
    Call,
    Jump,
    BranchNonZero,
    Return,
    Trap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Aarch64Opcode {
    LoadSigned,
    LoadUnsigned,
    LoadBool,
    Move,
    SignExtend8,
    SignExtend16,
    SignExtend32,
    ZeroExtend8,
    ZeroExtend16,
    ZeroExtend32,
    Neg,
    LogicalNot,
    Add,
    Sub,
    Multiply,
    SignedDivide,
    UnsignedDivide,
    SignedRemainder,
    UnsignedRemainder,
    And,
    Or,
    Xor,
    ShiftLeft,
    ShiftRightArithmetic,
    ShiftRightLogical,
    CompareEq,
    CompareNe,
    CompareLtSigned,
    CompareLtUnsigned,
    CompareLeSigned,
    CompareLeUnsigned,
    CompareGtSigned,
    CompareGtUnsigned,
    CompareGeSigned,
    CompareGeUnsigned,
    Call,
    Jump,
    BranchNonZero,
    Return,
    Trap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetOpcode {
    X86_64(X86Opcode),
    Aarch64(Aarch64Opcode),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectedOperand {
    Value(LirValueId),
    SignedImmediate(i128),
    UnsignedImmediate(u128),
    Boolean(bool),
    Symbol(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedInstruction {
    pub result: LirValueId,
    pub ty: LirType,
    pub opcode: TargetOpcode,
    pub operands: Vec<SelectedOperand>,
    pub numeric_contract: Option<NumericContract>,
    pub source: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectedTerminator {
    Jump {
        opcode: TargetOpcode,
        target: LirBlockId,
        arguments: Vec<LirValueId>,
    },
    Branch {
        opcode: TargetOpcode,
        condition: LirValueId,
        then_target: LirBlockId,
        then_arguments: Vec<LirValueId>,
        else_target: LirBlockId,
        else_arguments: Vec<LirValueId>,
    },
    Return {
        opcode: TargetOpcode,
        value: Option<LirValueId>,
    },
    Unreachable {
        opcode: TargetOpcode,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedBlock {
    pub id: LirBlockId,
    pub parameters: Vec<(LirValueId, LirType)>,
    pub instructions: Vec<SelectedInstruction>,
    pub terminator: SelectedTerminator,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedFunction {
    pub name: String,
    pub signature: LirSignature,
    pub entry: LirBlockId,
    pub blocks: Vec<SelectedBlock>,
    pub contracts: Vec<LirContract>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedProgram {
    pub target_triple: String,
    pub architecture: Architecture,
    pub functions: Vec<SelectedFunction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionError {
    InvalidTarget(TargetError),
    Lowering(LirLoweringError),
    InvalidLir(Vec<super::lir::LirValidationError>),
    UnsupportedType { function: String, ty: LirType },
    UnsupportedOperation { function: String, operation: String },
    MissingValue { function: String, value: LirValueId },
    MissingNumericContract { function: String, operator: String },
}

pub(super) fn integer_info(ty: LirType) -> Option<(u16, bool)> {
    match ty {
        LirType::Integer { bits, signed } if matches!(bits, 8 | 16 | 32 | 64) => {
            Some((bits, signed))
        }
        LirType::Numeric(crate::numeric::NumericType::I8) => Some((8, true)),
        LirType::Numeric(crate::numeric::NumericType::I16) => Some((16, true)),
        LirType::Numeric(crate::numeric::NumericType::I32) => Some((32, true)),
        LirType::Numeric(crate::numeric::NumericType::I64) => Some((64, true)),
        LirType::Numeric(crate::numeric::NumericType::U8) => Some((8, false)),
        LirType::Numeric(crate::numeric::NumericType::U16) => Some((16, false)),
        LirType::Numeric(crate::numeric::NumericType::U32) => Some((32, false)),
        LirType::Numeric(crate::numeric::NumericType::U64) => Some((64, false)),
        _ => None,
    }
}

fn typeck_type_to_lir(ty: crate::types::Type) -> Option<LirType> {
    Some(match ty {
        crate::types::Type::Unit => LirType::Unit,
        crate::types::Type::Bool => LirType::Bool,
        crate::types::Type::Integer { bits, signed } => LirType::Integer { bits, signed },
        crate::types::Type::Numeric(ty) => {
            LirType::from(crate::mir::MirType::from_numeric_type(ty))
        }
        crate::types::Type::Text => LirType::Text,
        crate::types::Type::Unknown => return None,
    })
}

fn numeric_integer_type(ty: LirType) -> Option<crate::numeric::NumericType> {
    let (bits, signed) = integer_info(ty)?;
    Some(match (bits, signed) {
        (8, true) => crate::numeric::NumericType::I8,
        (16, true) => crate::numeric::NumericType::I16,
        (32, true) => crate::numeric::NumericType::I32,
        (64, true) => crate::numeric::NumericType::I64,
        (8, false) => crate::numeric::NumericType::U8,
        (16, false) => crate::numeric::NumericType::U16,
        (32, false) => crate::numeric::NumericType::U32,
        (64, false) => crate::numeric::NumericType::U64,
        _ => return None,
    })
}

fn integer_extension_opcode(
    architecture: Architecture,
    bits: u16,
    signed: bool,
) -> Option<TargetOpcode> {
    let (x86, arm) = match (bits, signed) {
        (8, true) => (X86Opcode::SignExtend8, Aarch64Opcode::SignExtend8),
        (16, true) => (X86Opcode::SignExtend16, Aarch64Opcode::SignExtend16),
        (32, true) => (X86Opcode::SignExtend32, Aarch64Opcode::SignExtend32),
        (8, false) => (X86Opcode::ZeroExtend8, Aarch64Opcode::ZeroExtend8),
        (16, false) => (X86Opcode::ZeroExtend16, Aarch64Opcode::ZeroExtend16),
        (32, false) => (X86Opcode::ZeroExtend32, Aarch64Opcode::ZeroExtend32),
        _ => return None,
    };
    Some(opcode(architecture, x86, arm))
}

fn supported_type(ty: LirType) -> bool {
    matches!(ty, LirType::Unit | LirType::Bool) || integer_info(ty).is_some()
}

fn opcode(architecture: Architecture, x86: X86Opcode, arm: Aarch64Opcode) -> TargetOpcode {
    match architecture {
        Architecture::X86_64 => TargetOpcode::X86_64(x86),
        Architecture::Aarch64 => TargetOpcode::Aarch64(arm),
    }
}

fn value_type(
    function: &str,
    types: &HashMap<LirValueId, LirType>,
    value: LirValueId,
) -> Result<LirType, SelectionError> {
    types
        .get(&value)
        .copied()
        .ok_or_else(|| SelectionError::MissingValue {
            function: function.to_owned(),
            value,
        })
}

fn binary_opcode(architecture: Architecture, operator: &str, signed: bool) -> Option<TargetOpcode> {
    let (x86, arm) = match operator {
        "+" => (X86Opcode::Add, Aarch64Opcode::Add),
        "-" => (X86Opcode::Sub, Aarch64Opcode::Sub),
        "*" => (X86Opcode::Multiply, Aarch64Opcode::Multiply),
        "/" if signed => (X86Opcode::SignedDivide, Aarch64Opcode::SignedDivide),
        "/" => (X86Opcode::UnsignedDivide, Aarch64Opcode::UnsignedDivide),
        "%" if signed => (X86Opcode::SignedRemainder, Aarch64Opcode::SignedRemainder),
        "%" => (
            X86Opcode::UnsignedRemainder,
            Aarch64Opcode::UnsignedRemainder,
        ),
        "&" => (X86Opcode::And, Aarch64Opcode::And),
        "|" => (X86Opcode::Or, Aarch64Opcode::Or),
        "^" => (X86Opcode::Xor, Aarch64Opcode::Xor),
        "<<" => (X86Opcode::ShiftLeft, Aarch64Opcode::ShiftLeft),
        ">>" if signed => (
            X86Opcode::ShiftRightArithmetic,
            Aarch64Opcode::ShiftRightArithmetic,
        ),
        ">>" => (
            X86Opcode::ShiftRightLogical,
            Aarch64Opcode::ShiftRightLogical,
        ),
        "==" => (X86Opcode::CompareEq, Aarch64Opcode::CompareEq),
        "!=" => (X86Opcode::CompareNe, Aarch64Opcode::CompareNe),
        "<" if signed => (X86Opcode::CompareLtSigned, Aarch64Opcode::CompareLtSigned),
        "<" => (
            X86Opcode::CompareLtUnsigned,
            Aarch64Opcode::CompareLtUnsigned,
        ),
        "<=" if signed => (X86Opcode::CompareLeSigned, Aarch64Opcode::CompareLeSigned),
        "<=" => (
            X86Opcode::CompareLeUnsigned,
            Aarch64Opcode::CompareLeUnsigned,
        ),
        ">" if signed => (X86Opcode::CompareGtSigned, Aarch64Opcode::CompareGtSigned),
        ">" => (
            X86Opcode::CompareGtUnsigned,
            Aarch64Opcode::CompareGtUnsigned,
        ),
        ">=" if signed => (X86Opcode::CompareGeSigned, Aarch64Opcode::CompareGeSigned),
        ">=" => (
            X86Opcode::CompareGeUnsigned,
            Aarch64Opcode::CompareGeUnsigned,
        ),
        _ => return None,
    };
    Some(opcode(architecture, x86, arm))
}

fn resolved_binary_symbol(operator: BinaryOperator) -> Option<&'static str> {
    Some(match operator {
        BinaryOperator::Add => "+",
        BinaryOperator::Subtract => "-",
        BinaryOperator::Multiply => "*",
        BinaryOperator::Divide => "/",
        BinaryOperator::Remainder => "%",
        BinaryOperator::BitAnd => "&",
        BinaryOperator::BitOr => "|",
        BinaryOperator::BitXor => "^",
        BinaryOperator::ShiftLeft => "<<",
        BinaryOperator::ShiftRight => ">>",
        BinaryOperator::LessThan => "<",
        BinaryOperator::LessEqual => "<=",
        BinaryOperator::GreaterThan => ">",
        BinaryOperator::GreaterEqual => ">=",
        BinaryOperator::Equal => "==",
        BinaryOperator::NotEqual => "!=",
        BinaryOperator::ComplexConstructor
        | BinaryOperator::IntervalConstructor
        | BinaryOperator::OpenIntervalConstructor
        | BinaryOperator::OpenLowerIntervalConstructor
        | BinaryOperator::OpenUpperIntervalConstructor
        | BinaryOperator::RationalConstructor
        | BinaryOperator::TextConcat
        | BinaryOperator::IntegerDivide
        | BinaryOperator::Power
        | BinaryOperator::LogicalAnd
        | BinaryOperator::LogicalOr => return None,
    })
}

fn select_instruction(
    architecture: Architecture,
    function: &str,
    instruction: &LirInstruction,
    types: &HashMap<LirValueId, LirType>,
) -> Result<SelectedInstruction, SelectionError> {
    if !supported_type(instruction.ty) {
        return Err(SelectionError::UnsupportedType {
            function: function.into(),
            ty: instruction.ty,
        });
    }

    let mut numeric_contract = None;
    let (selected_opcode, operands) = match &instruction.operation {
        LirOperation::Integer(value) => {
            if !matches!(integer_info(instruction.ty), Some((_, true))) {
                return Err(SelectionError::UnsupportedOperation {
                    function: function.into(),
                    operation: "signed integer literal with non-signed type".into(),
                });
            }
            (
                opcode(
                    architecture,
                    X86Opcode::LoadSigned,
                    Aarch64Opcode::LoadSigned,
                ),
                vec![SelectedOperand::SignedImmediate(*value)],
            )
        }
        LirOperation::Natural(value) => {
            if !matches!(integer_info(instruction.ty), Some((_, false))) {
                return Err(SelectionError::UnsupportedOperation {
                    function: function.into(),
                    operation: "natural literal with non-unsigned type".into(),
                });
            }
            (
                opcode(
                    architecture,
                    X86Opcode::LoadUnsigned,
                    Aarch64Opcode::LoadUnsigned,
                ),
                vec![SelectedOperand::UnsignedImmediate(*value)],
            )
        }
        LirOperation::Boolean(value) if instruction.ty == LirType::Bool => (
            opcode(architecture, X86Opcode::LoadBool, Aarch64Opcode::LoadBool),
            vec![SelectedOperand::Boolean(*value)],
        ),
        LirOperation::NumericCast {
            operand,
            from,
            to,
            kind,
            contract,
            ..
        } => {
            let actual_source = value_type(function, types, *operand)?;
            let Some((source_bits, source_signed)) = integer_info(*from) else {
                return Err(SelectionError::UnsupportedType {
                    function: function.into(),
                    ty: *from,
                });
            };
            let Some((target_bits, _)) = integer_info(*to) else {
                return Err(SelectionError::UnsupportedType {
                    function: function.into(),
                    ty: *to,
                });
            };
            let exact_integer_widening = numeric_integer_type(*from)
                .zip(numeric_integer_type(*to))
                .is_some_and(|(source, target)| {
                    source.conversion_to(target) == crate::numeric::ConversionKind::Exact
                });
            if actual_source != *from
                || instruction.ty != *to
                || *kind != crate::numeric::ConversionKind::Exact
                || target_bits != 64
                || source_bits >= target_bits
                || !exact_integer_widening
            {
                return Err(SelectionError::UnsupportedOperation {
                    function: function.into(),
                    operation: format!(
                        "numeric cast {from:?} -> {to:?} is not an exact widening to 64 bits"
                    ),
                });
            }
            let selected = integer_extension_opcode(architecture, source_bits, source_signed)
                .ok_or_else(|| SelectionError::UnsupportedOperation {
                    function: function.into(),
                    operation: format!("integer extension from {source_bits} bits is unsupported"),
                })?;
            numeric_contract = Some(*contract);
            (selected, vec![SelectedOperand::Value(*operand)])
        }
        LirOperation::Copy(value) => {
            let source_ty = value_type(function, types, *value)?;
            if source_ty != instruction.ty || !supported_type(source_ty) {
                return Err(SelectionError::UnsupportedType {
                    function: function.into(),
                    ty: source_ty,
                });
            }
            (
                opcode(architecture, X86Opcode::Move, Aarch64Opcode::Move),
                vec![SelectedOperand::Value(*value)],
            )
        }
        LirOperation::Unary {
            operator,
            operand,
            contract,
            resolution,
            adjustments,
        } => {
            if !adjustments.is_empty() {
                return Err(SelectionError::UnsupportedOperation {
                    function: function.into(),
                    operation: "unary adjustments require explicit conversion lowering".into(),
                });
            }
            let resolved_operator = match resolution {
                Some(OperatorResolution::Unary { operator, .. }) => Some(*operator),
                Some(OperatorResolution::Binary { .. }) => {
                    return Err(SelectionError::UnsupportedOperation {
                        function: function.into(),
                        operation: "unary MIR operation carries binary resolution".into(),
                    });
                }
                None => None,
            };
            let operator_symbol = match resolved_operator {
                Some(UnaryOperator::Negate) => "-",
                Some(UnaryOperator::LogicalNot) => "!",
                Some(_) => {
                    return Err(SelectionError::UnsupportedOperation {
                        function: function.into(),
                        operation: "typed unary operator is not supported by this target backend"
                            .into(),
                    });
                }
                None => operator.as_str(),
            };
            let operand_ty = value_type(function, types, *operand)?;
            match (operator_symbol, operand_ty) {
                ("-", ty)
                    if integer_info(ty).is_some_and(|(_, signed)| signed)
                        && instruction.ty == ty =>
                {
                    if contract.is_none() {
                        return Err(SelectionError::MissingNumericContract {
                            function: function.into(),
                            operator: operator.clone(),
                        });
                    }
                    numeric_contract = *contract;
                    (
                        opcode(architecture, X86Opcode::Neg, Aarch64Opcode::Neg),
                        vec![SelectedOperand::Value(*operand)],
                    )
                }
                ("!", LirType::Bool) if instruction.ty == LirType::Bool => {
                    numeric_contract = *contract;
                    (
                        opcode(
                            architecture,
                            X86Opcode::LogicalNot,
                            Aarch64Opcode::LogicalNot,
                        ),
                        vec![SelectedOperand::Value(*operand)],
                    )
                }
                _ => {
                    return Err(SelectionError::UnsupportedOperation {
                        function: function.into(),
                        operation: format!("unary {operator} for {operand_ty:?}"),
                    });
                }
            }
        }
        LirOperation::Binary {
            operator,
            left,
            right,
            contract,
            resolution,
            adjustments,
        } => {
            if !adjustments.is_empty() {
                return Err(SelectionError::UnsupportedOperation {
                    function: function.into(),
                    operation: "binary adjustments require explicit conversion lowering".into(),
                });
            }
            let (resolved_operator, common_type, source_types) = match resolution {
                Some(OperatorResolution::Binary {
                    operator,
                    left_type,
                    right_type,
                    common_type,
                    ..
                }) => (
                    Some(*operator),
                    *common_type,
                    Some((*left_type, *right_type)),
                ),
                Some(OperatorResolution::Unary { .. }) => {
                    return Err(SelectionError::UnsupportedOperation {
                        function: function.into(),
                        operation: "binary MIR operation carries unary resolution".into(),
                    });
                }
                None => (None, None, None),
            };
            let operator_symbol = match resolved_operator {
                Some(operator) => resolved_binary_symbol(operator).ok_or_else(|| {
                    SelectionError::UnsupportedOperation {
                        function: function.into(),
                        operation: "typed binary operator is not supported by this target backend"
                            .into(),
                    }
                })?,
                None => operator.as_str(),
            };
            let left_ty = value_type(function, types, *left)?;
            let right_ty = value_type(function, types, *right)?;
            if left_ty != right_ty {
                return Err(SelectionError::UnsupportedOperation {
                    function: function.into(),
                    operation: format!("binary {operator} has mismatched operand types"),
                });
            }
            if let (Some(common_type), Some((source_left, source_right))) =
                (common_type, source_types)
            {
                let expected = typeck_type_to_lir(common_type).ok_or_else(|| {
                    SelectionError::UnsupportedOperation {
                        function: function.into(),
                        operation: "typed operator has an unresolved common type".into(),
                    }
                })?;
                let can_promote = |source: crate::types::Type| {
                    source == common_type
                        || source
                            .numeric_type()
                            .zip(common_type.numeric_type())
                            .is_some_and(|(source, target)| {
                                source.conversion_to(target)
                                    == crate::numeric::ConversionKind::Exact
                            })
                };
                if left_ty != expected
                    || right_ty != expected
                    || !can_promote(source_left)
                    || !can_promote(source_right)
                {
                    return Err(SelectionError::UnsupportedOperation {
                        function: function.into(),
                        operation: "binary operands do not match the verified common type".into(),
                    });
                }
            }
            let comparison = matches!(operator_symbol, "==" | "!=" | "<" | "<=" | ">" | ">=");
            let signed = match integer_info(left_ty) {
                Some((_, signed)) => signed,
                None if left_ty == LirType::Bool && matches!(operator.as_str(), "==" | "!=") => {
                    false
                }
                None => {
                    return Err(SelectionError::UnsupportedType {
                        function: function.into(),
                        ty: left_ty,
                    });
                }
            };
            if comparison {
                if instruction.ty != LirType::Bool {
                    return Err(SelectionError::UnsupportedOperation {
                        function: function.into(),
                        operation: format!("comparison {operator} must return Bool"),
                    });
                }
                numeric_contract = *contract;
            } else {
                if instruction.ty != left_ty {
                    return Err(SelectionError::UnsupportedOperation {
                        function: function.into(),
                        operation: format!("binary {operator} changes integer type"),
                    });
                }
                if contract.is_none() {
                    return Err(SelectionError::MissingNumericContract {
                        function: function.into(),
                        operator: operator.clone(),
                    });
                }
                numeric_contract = *contract;
            }
            let selected =
                binary_opcode(architecture, operator_symbol, signed).ok_or_else(|| {
                    SelectionError::UnsupportedOperation {
                        function: function.into(),
                        operation: format!("binary {operator_symbol}"),
                    }
                })?;
            (
                selected,
                vec![
                    SelectedOperand::Value(*left),
                    SelectedOperand::Value(*right),
                ],
            )
        }
        LirOperation::Call {
            function: callee,
            arguments,
            resolution,
            adjustments,
        } => {
            if !adjustments.is_empty() {
                return Err(SelectionError::UnsupportedOperation {
                    function: function.into(),
                    operation: "call adjustments require explicit conversion lowering".into(),
                });
            }
            if let Some(resolution) = resolution
                && (resolution.argument_types.len() != arguments.len()
                    || resolution.signature.parameters != resolution.argument_types)
            {
                return Err(SelectionError::UnsupportedOperation {
                    function: function.into(),
                    operation: "CallResolution does not match the call arguments/signature".into(),
                });
            }
            let mut selected = Vec::with_capacity(arguments.len() + 1);
            selected.push(SelectedOperand::Symbol(callee.clone()));
            for argument in arguments {
                let ty = value_type(function, types, *argument)?;
                if !supported_type(ty) {
                    return Err(SelectionError::UnsupportedType {
                        function: function.into(),
                        ty,
                    });
                }
                selected.push(SelectedOperand::Value(*argument));
            }
            (
                opcode(architecture, X86Opcode::Call, Aarch64Opcode::Call),
                selected,
            )
        }
        LirOperation::BigInteger(_)
        | LirOperation::Decimal { .. }
        | LirOperation::Quantized { .. }
        | LirOperation::Float32(_)
        | LirOperation::Float64(_)
        | LirOperation::Text(_) => {
            return Err(SelectionError::UnsupportedType {
                function: function.into(),
                ty: instruction.ty,
            });
        }
        LirOperation::Boolean(_) => {
            return Err(SelectionError::UnsupportedOperation {
                function: function.into(),
                operation: "Boolean literal with non-Bool type".into(),
            });
        }
    };

    Ok(SelectedInstruction {
        result: instruction.result,
        ty: instruction.ty,
        opcode: selected_opcode,
        operands,
        numeric_contract,
        source: instruction.source,
    })
}

fn select_terminator(
    architecture: Architecture,
    function: &str,
    terminator: &LirTerminator,
    types: &HashMap<LirValueId, LirType>,
) -> Result<SelectedTerminator, SelectionError> {
    Ok(match terminator {
        LirTerminator::Jump { target, arguments } => SelectedTerminator::Jump {
            opcode: opcode(architecture, X86Opcode::Jump, Aarch64Opcode::Jump),
            target: *target,
            arguments: arguments.clone(),
        },
        LirTerminator::Branch {
            condition,
            then_target,
            then_arguments,
            else_target,
            else_arguments,
        } => {
            if value_type(function, types, *condition)? != LirType::Bool {
                return Err(SelectionError::UnsupportedOperation {
                    function: function.into(),
                    operation: "branch condition is not Bool".into(),
                });
            }
            SelectedTerminator::Branch {
                opcode: opcode(
                    architecture,
                    X86Opcode::BranchNonZero,
                    Aarch64Opcode::BranchNonZero,
                ),
                condition: *condition,
                then_target: *then_target,
                then_arguments: then_arguments.clone(),
                else_target: *else_target,
                else_arguments: else_arguments.clone(),
            }
        }
        LirTerminator::Return(value) => SelectedTerminator::Return {
            opcode: opcode(architecture, X86Opcode::Return, Aarch64Opcode::Return),
            value: *value,
        },
        LirTerminator::Unreachable => SelectedTerminator::Unreachable {
            opcode: opcode(architecture, X86Opcode::Trap, Aarch64Opcode::Trap),
        },
    })
}

fn select_lir(lir: &LirProgram, target: &TargetSpec) -> Result<SelectedProgram, SelectionError> {
    target.validate().map_err(SelectionError::InvalidTarget)?;
    // select_lir is private and receives only the verified result of lower_verified.
    let mut functions = Vec::with_capacity(lir.functions.len());

    for function in &lir.functions {
        for ty in function
            .signature
            .parameters
            .iter()
            .copied()
            .chain([function.signature.result])
        {
            if !supported_type(ty) {
                return Err(SelectionError::UnsupportedType {
                    function: function.name.clone(),
                    ty,
                });
            }
        }
        let mut types = HashMap::new();
        for block in &function.blocks {
            for (value, ty) in &block.parameters {
                if !supported_type(*ty) {
                    return Err(SelectionError::UnsupportedType {
                        function: function.name.clone(),
                        ty: *ty,
                    });
                }
                types.insert(*value, *ty);
            }
            for instruction in &block.instructions {
                types.insert(instruction.result, instruction.ty);
            }
        }

        let mut blocks = Vec::with_capacity(function.blocks.len());
        for block in &function.blocks {
            let instructions = block
                .instructions
                .iter()
                .map(|instruction| {
                    select_instruction(target.architecture, &function.name, instruction, &types)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let terminator = select_terminator(
                target.architecture,
                &function.name,
                &block.terminator,
                &types,
            )?;
            blocks.push(SelectedBlock {
                id: block.id,
                parameters: block.parameters.clone(),
                instructions,
                terminator,
            });
        }
        functions.push(SelectedFunction {
            name: function.name.clone(),
            signature: function.signature.clone(),
            entry: function.entry,
            blocks,
            contracts: function.contracts.clone(),
        });
    }

    Ok(SelectedProgram {
        target_triple: target.triple.clone(),
        architecture: target.architecture,
        functions,
    })
}

/// Accepts MIR only; lower_verified performs MIR verification before selection.
pub fn select_verified(
    mir: &MirProgram,
    target: &TargetSpec,
) -> Result<SelectedProgram, SelectionError> {
    let lir = lower_verified(mir).map_err(SelectionError::Lowering)?;
    select_lir(&lir, target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{
        BlockId, MirBlock, MirFunction, MirInstruction, MirOperation, MirSignature, MirTerminator,
        MirType, ValueId,
    };
    use crate::numeric::NumericType;

    #[test]
    fn typed_operator_resolution_drives_instruction_selection() {
        let ty = LirType::Integer {
            bits: 64,
            signed: true,
        };
        let instruction = LirInstruction {
            result: LirValueId(2),
            ty,
            operation: LirOperation::Binary {
                operator: "deliberately-wrong-source-string".into(),
                left: LirValueId(0),
                right: LirValueId(1),
                contract: Some(NumericContract::checked(NumericType::I64)),
                resolution: Some(OperatorResolution::Binary {
                    operator: BinaryOperator::Add,
                    left_type: crate::types::Type::Integer {
                        bits: 64,
                        signed: true,
                    },
                    right_type: crate::types::Type::Integer {
                        bits: 64,
                        signed: true,
                    },
                    result_type: crate::types::Type::Integer {
                        bits: 64,
                        signed: true,
                    },
                    common_type: Some(crate::types::Type::Integer {
                        bits: 64,
                        signed: true,
                    }),
                }),
                adjustments: Vec::new(),
            },
            source: Span::new(0, 1),
        };
        let types = HashMap::from([(LirValueId(0), ty), (LirValueId(1), ty)]);
        let selected = select_instruction(Architecture::X86_64, "typed", &instruction, &types)
            .expect("typed resolution should select integer addition");

        assert_eq!(selected.opcode, TargetOpcode::X86_64(X86Opcode::Add));
    }

    #[test]
    fn selects_only_exact_integer_widening_casts_for_both_targets() {
        let from = LirType::Numeric(NumericType::U32);
        let to = LirType::Numeric(NumericType::I64);
        let instruction = LirInstruction {
            result: LirValueId(1),
            ty: to,
            operation: LirOperation::NumericCast {
                operand: LirValueId(0),
                from,
                to,
                kind: crate::numeric::ConversionKind::Exact,
                contract: NumericContract::checked(NumericType::I64),
                resolution: None,
            },
            source: Span::new(0, 1),
        };
        let types = HashMap::from([(LirValueId(0), from)]);
        let x86 = select_instruction(Architecture::X86_64, "cast", &instruction, &types)
            .expect("exact U32 -> I64");
        let arm = select_instruction(Architecture::Aarch64, "cast", &instruction, &types)
            .expect("exact U32 -> I64");
        assert_eq!(x86.opcode, TargetOpcode::X86_64(X86Opcode::ZeroExtend32));
        assert_eq!(
            arm.opcode,
            TargetOpcode::Aarch64(Aarch64Opcode::ZeroExtend32)
        );
        assert_eq!(
            x86.numeric_contract,
            Some(NumericContract::checked(NumericType::I64))
        );

        let lossy = LirInstruction {
            ty: LirType::Numeric(NumericType::I8),
            operation: LirOperation::NumericCast {
                operand: LirValueId(0),
                from: LirType::Numeric(NumericType::I64),
                to: LirType::Numeric(NumericType::I8),
                kind: crate::numeric::ConversionKind::Checked,
                contract: NumericContract::checked(NumericType::I8),
                resolution: None,
            },
            ..instruction
        };
        let types = HashMap::from([(LirValueId(0), LirType::Numeric(NumericType::I64))]);
        assert!(matches!(
            select_instruction(Architecture::X86_64, "cast", &lossy, &types),
            Err(SelectionError::UnsupportedOperation { .. })
        ));

        let narrow_target = LirInstruction {
            result: LirValueId(1),
            ty: LirType::Numeric(NumericType::I32),
            operation: LirOperation::NumericCast {
                operand: LirValueId(0),
                from: LirType::Numeric(NumericType::U8),
                to: LirType::Numeric(NumericType::I32),
                kind: crate::numeric::ConversionKind::Exact,
                contract: NumericContract::checked(NumericType::I32),
                resolution: None,
            },
            source: Span::new(2, 3),
        };
        let narrow_types =
            HashMap::from([(LirValueId(0), LirType::Numeric(NumericType::U8))]);
        assert!(matches!(
            select_instruction(Architecture::X86_64, "cast", &narrow_target, &narrow_types),
            Err(SelectionError::UnsupportedOperation { .. })
        ));
    }

    fn add_program(bits: u16) -> MirProgram {
        let ty = MirType::Integer { bits, signed: true };
        let numeric = match bits {
            8 => NumericType::I8,
            16 => NumericType::I16,
            32 => NumericType::I32,
            64 => NumericType::I64,
            128 => NumericType::I128,
            _ => unreachable!(),
        };
        MirProgram {
            functions: vec![MirFunction {
                name: "sum".into(),
                signature: MirSignature {
                    parameters: Vec::new(),
                    result: ty,
                },
                entry: BlockId(0),
                blocks: vec![MirBlock {
                    id: BlockId(0),
                    parameters: Vec::new(),
                    instructions: vec![
                        MirInstruction {
                            result: ValueId(0),
                            ty,
                            operation: MirOperation::Integer(20),
                            span: Span::new(0, 2),
                        },
                        MirInstruction {
                            result: ValueId(1),
                            ty,
                            operation: MirOperation::Integer(22),
                            span: Span::new(3, 5),
                        },
                        MirInstruction {
                            result: ValueId(2),
                            ty,
                            operation: MirOperation::Binary {
                                operator: "+".into(),
                                left: ValueId(0),
                                right: ValueId(1),
                                contract: Some(NumericContract::checked(numeric)),
                                resolution: None,
                                adjustments: Vec::new(),
                            },
                            span: Span::new(0, 5),
                        },
                    ],
                    terminator: MirTerminator::Return(Some(ValueId(2))),
                }],
                contracts: Vec::new(),
            }],
        }
    }

    #[test]
    fn integer_add_selects_each_isa_and_preserves_contract() {
        let mir = add_program(64);
        let x86 = select_verified(&mir, &TargetSpec::linux_x86_64()).expect("x86 selection");
        let arm = select_verified(
            &mir,
            &TargetSpec::android_aarch64(28).expect("Android target"),
        )
        .expect("AArch64 selection");
        let x86_add = &x86.functions[0].blocks[0].instructions[2];
        let arm_add = &arm.functions[0].blocks[0].instructions[2];
        assert_eq!(x86_add.opcode, TargetOpcode::X86_64(X86Opcode::Add));
        assert_eq!(arm_add.opcode, TargetOpcode::Aarch64(Aarch64Opcode::Add));
        assert_eq!(
            x86_add.numeric_contract,
            Some(NumericContract::checked(NumericType::I64))
        );
        assert_eq!(arm_add.numeric_contract, x86_add.numeric_contract);
    }

    #[test]
    fn selects_each_supported_signed_integer_width() {
        for bits in [8, 16, 32, 64] {
            let selected = select_verified(&add_program(bits), &TargetSpec::linux_x86_64())
                .unwrap_or_else(|error| panic!("I{bits} selection failed: {error:?}"));
            assert_eq!(
                selected.functions[0].blocks[0].instructions[2].opcode,
                TargetOpcode::X86_64(X86Opcode::Add)
            );
        }
    }

    #[test]
    fn unsupported_i128_is_rejected_without_truncation() {
        let error = select_verified(&add_program(128), &TargetSpec::linux_x86_64())
            .expect_err("i128 requires explicit multiword legalization");
        assert!(matches!(
            error,
            SelectionError::UnsupportedType {
                ty: LirType::Integer { bits: 128, .. },
                ..
            }
        ));
    }

    #[test]
    fn signed_and_unsigned_division_select_distinct_semantics() {
        assert_eq!(
            binary_opcode(Architecture::X86_64, "/", true),
            Some(TargetOpcode::X86_64(X86Opcode::SignedDivide))
        );
        assert_eq!(
            binary_opcode(Architecture::X86_64, "/", false),
            Some(TargetOpcode::X86_64(X86Opcode::UnsignedDivide))
        );
        assert_eq!(
            binary_opcode(Architecture::Aarch64, "%", true),
            Some(TargetOpcode::Aarch64(Aarch64Opcode::SignedRemainder))
        );
        assert_eq!(
            binary_opcode(Architecture::Aarch64, "%", false),
            Some(TargetOpcode::Aarch64(Aarch64Opcode::UnsignedRemainder))
        );
    }

    #[test]
    fn boolean_equality_selects_a_boolean_compare() {
        let mir = MirProgram {
            functions: vec![MirFunction {
                name: "same".into(),
                signature: MirSignature {
                    parameters: Vec::new(),
                    result: MirType::Bool,
                },
                entry: BlockId(0),
                blocks: vec![MirBlock {
                    id: BlockId(0),
                    parameters: Vec::new(),
                    instructions: vec![
                        MirInstruction {
                            result: ValueId(0),
                            ty: MirType::Bool,
                            operation: MirOperation::Boolean(true),
                            span: Span::new(0, 4),
                        },
                        MirInstruction {
                            result: ValueId(1),
                            ty: MirType::Bool,
                            operation: MirOperation::Boolean(false),
                            span: Span::new(5, 10),
                        },
                        MirInstruction {
                            result: ValueId(2),
                            ty: MirType::Bool,
                            operation: MirOperation::Binary {
                                operator: "==".into(),
                                left: ValueId(0),
                                right: ValueId(1),
                                contract: None,
                                resolution: None,
                                adjustments: Vec::new(),
                            },
                            span: Span::new(0, 10),
                        },
                    ],
                    terminator: MirTerminator::Return(Some(ValueId(2))),
                }],
                contracts: Vec::new(),
            }],
        };
        let selected =
            select_verified(&mir, &TargetSpec::linux_x86_64()).expect("boolean equality selection");
        assert_eq!(
            selected.functions[0].blocks[0].instructions[2].opcode,
            TargetOpcode::X86_64(X86Opcode::CompareEq)
        );
    }

    #[test]
    fn canonical_numeric_integer_descriptors_keep_signedness() {
        use crate::numeric::NumericType::{I8, I16, I32, I64, U8, U16, U32, U64};
        for (numeric, expected) in [
            (I8, (8, true)),
            (I16, (16, true)),
            (I32, (32, true)),
            (I64, (64, true)),
            (U8, (8, false)),
            (U16, (16, false)),
            (U32, (32, false)),
            (U64, (64, false)),
        ] {
            assert_eq!(integer_info(LirType::Numeric(numeric)), Some(expected));
        }
    }

    #[test]
    fn invalid_mir_never_reaches_selection() {
        let mut mir = add_program(64);
        mir.functions[0].entry = BlockId(9);
        assert!(matches!(
            select_verified(&mir, &TargetSpec::linux_x86_64()),
            Err(SelectionError::Lowering(LirLoweringError::InvalidMir(_)))
        ));
    }
}
