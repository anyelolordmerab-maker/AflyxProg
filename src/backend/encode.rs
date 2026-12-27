//! Aflyx-owned machine-code encoder for a deliberately narrow, verified native subset.
//! It emits target bytes, resolves local CFG edges and ABI transfers; unsupported cases fail closed.

use crate::numeric::OverflowMode;
use std::collections::{HashMap, HashSet};

use super::abi::classify_signature;
use super::frame::{FrameError, FrameSlotKind, StackFramePlan, plan_stack_frames};
use super::lir::{LirBlockId, LirType, LirValueId};
use super::parallel_copy::{ParallelCopy, resolve_parallel_copies};
use super::regalloc::{
    AllocatedProgram, AllocationError, FunctionAllocation, Location, allocate_registers,
};
use super::select::{
    Aarch64Opcode, SelectedBlock, SelectedFunction, SelectedInstruction, SelectedOperand,
    SelectedProgram, SelectedTerminator, SelectionError, TargetOpcode, X86Opcode, integer_info,
    select_verified,
};
use super::target::{Architecture, TargetError, TargetSpec};
use crate::mir::MirProgram;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedFunction {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedProgram {
    pub target_triple: String,
    pub architecture: Architecture,
    pub functions: Vec<EncodedFunction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodingError {
    InvalidTarget(TargetError),
    TargetMismatch,
    FunctionMismatch(String),
    UnsupportedFunctionShape {
        function: String,
        reason: String,
    },
    UnsupportedInstruction {
        function: String,
        opcode: TargetOpcode,
    },
    UnsupportedType {
        function: String,
        ty: LirType,
    },
    UnsupportedOverflow {
        function: String,
        mode: OverflowMode,
    },
    MissingRegister {
        function: String,
        value: LirValueId,
    },
    SpilledValue {
        function: String,
        value: LirValueId,
    },
    InvalidRegister {
        function: String,
        register: &'static str,
    },
    ImmediateOutOfRange {
        function: String,
    },
    MissingOperand {
        function: String,
    },
    MissingBlock {
        function: String,
        block: LirBlockId,
    },
    BranchOutOfRange {
        function: String,
    },
    InvalidBranchAlignment {
        function: String,
    },
    Frame(FrameError),
    FrameImmediateOutOfRange {
        function: String,
        bytes: u32,
    },
    FrameDisplacementOutOfRange {
        function: String,
        offset: i32,
    },
}

fn register_index(architecture: Architecture, register: &'static str) -> Option<u8> {
    match architecture {
        Architecture::X86_64 => match register {
            "rax" => Some(0),
            "rcx" => Some(1),
            "rdx" => Some(2),
            "rbx" => Some(3),
            "rsp" => Some(4),
            "rbp" => Some(5),
            "rsi" => Some(6),
            "rdi" => Some(7),
            "r8" => Some(8),
            "r9" => Some(9),
            "r10" => Some(10),
            "r11" => Some(11),
            "r12" => Some(12),
            "r13" => Some(13),
            "r14" => Some(14),
            "r15" => Some(15),
            _ => None,
        },
        Architecture::Aarch64 => register
            .strip_prefix('x')
            .and_then(|value| value.parse::<u8>().ok())
            .filter(|&number| number <= 30),
    }
}

fn value_register(
    function: &str,
    allocation: &FunctionAllocation,
    value: LirValueId,
) -> Result<&'static str, EncodingError> {
    match allocation.locations.get(&value) {
        Some(Location::Register(register)) => Ok(register),
        Some(Location::Spill { .. }) => Err(EncodingError::SpilledValue {
            function: function.into(),
            value,
        }),
        None => Err(EncodingError::MissingRegister {
            function: function.into(),
            value,
        }),
    }
}

fn is_supported_integer_lir_type(ty: LirType) -> bool {
    integer_info(ty).is_some()
}

fn is_i64_type(ty: LirType) -> bool {
    matches!(ty, LirType::Integer { bits: 64, .. })
        || matches!(
            ty,
            LirType::Numeric(crate::numeric::NumericType::I64 | crate::numeric::NumericType::U64)
        )
}

fn push_u32(bytes: &mut Vec<u8>, word: u32) {
    bytes.extend_from_slice(&word.to_le_bytes());
}

fn x86_rex(bytes: &mut Vec<u8>, wide: bool, reg: u8, rm: u8) {
    let rex = 0x40 | (u8::from(wide) << 3) | (((reg >> 3) & 1) << 2) | ((rm >> 3) & 1);
    if rex != 0x40 {
        bytes.push(rex);
    }
}

fn x86_modrm(reg: u8, rm: u8) -> u8 {
    0xC0 | ((reg & 7) << 3) | (rm & 7)
}

fn x86_mov_register(bytes: &mut Vec<u8>, destination: u8, source: u8) {
    x86_rex(bytes, true, source, destination);
    bytes.push(0x89);
    bytes.push(x86_modrm(source, destination));
}

fn x86_load_immediate(bytes: &mut Vec<u8>, destination: u8, value: u64) {
    x86_rex(bytes, true, 0, destination);
    bytes.push(0xB8 + (destination & 7));
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn x86_overflow_guard(bytes: &mut Vec<u8>, condition: u8) {
    bytes.extend_from_slice(&[condition, 0x02, 0x0F, 0x0B]);
}

fn x86_integer_extension(
    bytes: &mut Vec<u8>,
    destination: u8,
    source: u8,
    bits: u16,
    signed: bool,
) {
    match (bits, signed) {
        (8, true) => {
            x86_rex(bytes, true, destination, source);
            bytes.extend_from_slice(&[0x0F, 0xBE, x86_modrm(destination, source)]);
        }
        (16, true) => {
            x86_rex(bytes, true, destination, source);
            bytes.extend_from_slice(&[0x0F, 0xBF, x86_modrm(destination, source)]);
        }
        (32, true) => {
            x86_rex(bytes, true, destination, source);
            bytes.extend_from_slice(&[0x63, x86_modrm(destination, source)]);
        }
        (8, false) => {
            x86_rex(bytes, true, destination, source);
            bytes.extend_from_slice(&[0x0F, 0xB6, x86_modrm(destination, source)]);
        }
        (16, false) => {
            x86_rex(bytes, true, destination, source);
            bytes.extend_from_slice(&[0x0F, 0xB7, x86_modrm(destination, source)]);
        }
        (32, false) => {
            x86_rex(bytes, false, destination, source);
            bytes.extend_from_slice(&[0x8B, x86_modrm(destination, source)]);
        }
        _ => unreachable!("selector admits only 8/16/32-bit integer extensions"),
    }
}

fn encode_x86_instruction(
    function: &str,
    instruction: &SelectedInstruction,
    allocation: &FunctionAllocation,
) -> Result<Vec<u8>, EncodingError> {
    let destination_name = value_register(function, allocation, instruction.result)?;
    let destination = register_index(Architecture::X86_64, destination_name).ok_or(
        EncodingError::InvalidRegister {
            function: function.into(),
            register: destination_name,
        },
    )?;
    let mut bytes = Vec::new();

    match instruction.opcode {
        TargetOpcode::X86_64(X86Opcode::LoadSigned)
        | TargetOpcode::X86_64(X86Opcode::LoadUnsigned) => {
            let Some((bits, signed)) = integer_info(instruction.ty) else {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            };
            let signed_load = matches!(
                instruction.opcode,
                TargetOpcode::X86_64(X86Opcode::LoadSigned)
            );
            if signed != signed_load {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let value = if signed_load {
                let Some(SelectedOperand::SignedImmediate(value)) = instruction.operands.first()
                else {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                };
                let min = -(1_i128 << (bits - 1));
                let max = (1_i128 << (bits - 1)) - 1;
                if *value < min || *value > max {
                    return Err(EncodingError::ImmediateOutOfRange {
                        function: function.into(),
                    });
                }
                *value as u64
            } else {
                let Some(SelectedOperand::UnsignedImmediate(value)) = instruction.operands.first()
                else {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                };
                let max = (1_u128 << bits) - 1;
                if *value > max {
                    return Err(EncodingError::ImmediateOutOfRange {
                        function: function.into(),
                    });
                }
                u64::try_from(*value).map_err(|_| EncodingError::ImmediateOutOfRange {
                    function: function.into(),
                })?
            };
            x86_load_immediate(&mut bytes, destination, value);
        }
        TargetOpcode::X86_64(X86Opcode::LoadBool) => {
            let value = match instruction.operands.first() {
                Some(SelectedOperand::Boolean(value)) => {
                    if *value {
                        1
                    } else {
                        0
                    }
                }
                _ => {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                }
            };
            x86_load_immediate(&mut bytes, destination, value);
        }
        TargetOpcode::X86_64(
            X86Opcode::SignExtend8
            | X86Opcode::SignExtend16
            | X86Opcode::SignExtend32
            | X86Opcode::ZeroExtend8
            | X86Opcode::ZeroExtend16
            | X86Opcode::ZeroExtend32,
        ) => {
            if !is_i64_type(instruction.ty) || instruction.numeric_contract.is_none() {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let source_name = match instruction.operands.first() {
                Some(SelectedOperand::Value(value)) => {
                    value_register(function, allocation, *value)?
                }
                _ => {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                }
            };
            let source = register_index(Architecture::X86_64, source_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: source_name,
                },
            )?;
            let (bits, signed) = match instruction.opcode {
                TargetOpcode::X86_64(X86Opcode::SignExtend8) => (8, true),
                TargetOpcode::X86_64(X86Opcode::SignExtend16) => (16, true),
                TargetOpcode::X86_64(X86Opcode::SignExtend32) => (32, true),
                TargetOpcode::X86_64(X86Opcode::ZeroExtend8) => (8, false),
                TargetOpcode::X86_64(X86Opcode::ZeroExtend16) => (16, false),
                TargetOpcode::X86_64(X86Opcode::ZeroExtend32) => (32, false),
                _ => unreachable!(),
            };
            x86_integer_extension(&mut bytes, destination, source, bits, signed);
        }
        TargetOpcode::X86_64(X86Opcode::Move) => {
            if !is_supported_integer_lir_type(instruction.ty) && instruction.ty != LirType::Bool {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let source = match instruction.operands.first() {
                Some(SelectedOperand::Value(value)) => {
                    value_register(function, allocation, *value)?
                }
                _ => {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                }
            };
            let source = register_index(Architecture::X86_64, source).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: source,
                },
            )?;
            x86_mov_register(&mut bytes, destination, source);
        }
        TargetOpcode::X86_64(
            X86Opcode::CompareEq
            | X86Opcode::CompareNe
            | X86Opcode::CompareLtSigned
            | X86Opcode::CompareLtUnsigned
            | X86Opcode::CompareLeSigned
            | X86Opcode::CompareLeUnsigned
            | X86Opcode::CompareGtSigned
            | X86Opcode::CompareGtUnsigned
            | X86Opcode::CompareGeSigned
            | X86Opcode::CompareGeUnsigned,
        ) => {
            if instruction.ty != LirType::Bool {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let [SelectedOperand::Value(left), SelectedOperand::Value(right)] =
                instruction.operands.as_slice()
            else {
                return Err(EncodingError::MissingOperand {
                    function: function.into(),
                });
            };
            let left_name = value_register(function, allocation, *left)?;
            let right_name = value_register(function, allocation, *right)?;
            let left_register = register_index(Architecture::X86_64, left_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: left_name,
                },
            )?;
            let right_register = register_index(Architecture::X86_64, right_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: right_name,
                },
            )?;
            let condition = match instruction.opcode {
                TargetOpcode::X86_64(X86Opcode::CompareEq) => 0x94,
                TargetOpcode::X86_64(X86Opcode::CompareNe) => 0x95,
                TargetOpcode::X86_64(X86Opcode::CompareLtSigned) => 0x9C,
                TargetOpcode::X86_64(X86Opcode::CompareLtUnsigned) => 0x92,
                TargetOpcode::X86_64(X86Opcode::CompareLeSigned) => 0x9E,
                TargetOpcode::X86_64(X86Opcode::CompareLeUnsigned) => 0x96,
                TargetOpcode::X86_64(X86Opcode::CompareGtSigned) => 0x9F,
                TargetOpcode::X86_64(X86Opcode::CompareGtUnsigned) => 0x97,
                TargetOpcode::X86_64(X86Opcode::CompareGeSigned) => 0x9D,
                TargetOpcode::X86_64(X86Opcode::CompareGeUnsigned) => 0x93,
                _ => unreachable!(),
            };
            x86_rex(&mut bytes, true, right_register, left_register);
            bytes.extend_from_slice(&[0x39, x86_modrm(right_register, left_register)]); // cmp lhs, rhs
            // REX is mandatory for low-byte registers 4–7 (SPL/BPL/SIL/DIL).
            bytes.push(0x40 | ((destination >> 3) & 1));
            bytes.extend_from_slice(&[0x0F, condition, x86_modrm(0, destination)]);
            x86_rex(&mut bytes, true, destination, destination);
            bytes.extend_from_slice(&[0x0F, 0xB6, x86_modrm(destination, destination)]); // movzx r64, r/m8
        }
        TargetOpcode::X86_64(X86Opcode::LogicalNot) => {
            if instruction.ty != LirType::Bool {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let source_name = match instruction.operands.first() {
                Some(SelectedOperand::Value(value)) => {
                    value_register(function, allocation, *value)?
                }
                _ => {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                }
            };
            let source = register_index(Architecture::X86_64, source_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: source_name,
                },
            )?;
            x86_rex(&mut bytes, true, source, source);
            bytes.extend_from_slice(&[0x85, x86_modrm(source, source)]); // test source, source
            bytes.push(0x40 | ((destination >> 3) & 1));
            bytes.extend_from_slice(&[0x0F, 0x94, x86_modrm(0, destination)]); // sete
            x86_rex(&mut bytes, true, destination, destination);
            bytes.extend_from_slice(&[0x0F, 0xB6, x86_modrm(destination, destination)]);
        }
        TargetOpcode::X86_64(X86Opcode::And | X86Opcode::Or | X86Opcode::Xor) => {
            if !is_i64_type(instruction.ty) {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let [SelectedOperand::Value(left), SelectedOperand::Value(right)] =
                instruction.operands.as_slice()
            else {
                return Err(EncodingError::MissingOperand {
                    function: function.into(),
                });
            };
            let left_name = value_register(function, allocation, *left)?;
            let right_name = value_register(function, allocation, *right)?;
            let left_register = register_index(Architecture::X86_64, left_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: left_name,
                },
            )?;
            let right_register = register_index(Architecture::X86_64, right_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: right_name,
                },
            )?;
            if destination != left_register {
                x86_mov_register(&mut bytes, destination, left_register);
            }
            let opcode = match instruction.opcode {
                TargetOpcode::X86_64(X86Opcode::And) => 0x21,
                TargetOpcode::X86_64(X86Opcode::Or) => 0x09,
                TargetOpcode::X86_64(X86Opcode::Xor) => 0x31,
                _ => unreachable!(),
            };
            x86_rex(&mut bytes, true, right_register, destination);
            bytes.extend_from_slice(&[opcode, x86_modrm(right_register, destination)]);
        }
        TargetOpcode::X86_64(X86Opcode::Add)
        | TargetOpcode::X86_64(X86Opcode::Sub)
        | TargetOpcode::X86_64(X86Opcode::Multiply) => {
            if !is_i64_type(instruction.ty) {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let [SelectedOperand::Value(left), SelectedOperand::Value(right)] =
                instruction.operands.as_slice()
            else {
                return Err(EncodingError::MissingOperand {
                    function: function.into(),
                });
            };
            let left_name = value_register(function, allocation, *left)?;
            let right_name = value_register(function, allocation, *right)?;
            let left_register = register_index(Architecture::X86_64, left_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: left_name,
                },
            )?;
            let right_register = register_index(Architecture::X86_64, right_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: right_name,
                },
            )?;
            if destination != left_register {
                x86_mov_register(&mut bytes, destination, left_register);
            }

            let contract = instruction.numeric_contract.ok_or_else(|| {
                EncodingError::UnsupportedInstruction {
                    function: function.into(),
                    opcode: instruction.opcode,
                }
            })?;
            let signed = contract.value_type.is_signed_integer();
            let guard = match contract.overflow {
                OverflowMode::Wrapping => None,
                OverflowMode::Checked | OverflowMode::Trap => match instruction.opcode {
                    TargetOpcode::X86_64(X86Opcode::Add) if signed => Some(0x71),
                    TargetOpcode::X86_64(X86Opcode::Add) => Some(0x73),
                    TargetOpcode::X86_64(X86Opcode::Sub) => Some(0x71),
                    TargetOpcode::X86_64(X86Opcode::Multiply) if signed => Some(0x71),
                    _ => {
                        return Err(EncodingError::UnsupportedOverflow {
                            function: function.into(),
                            mode: contract.overflow,
                        });
                    }
                },
                OverflowMode::Saturating => {
                    return Err(EncodingError::UnsupportedOverflow {
                        function: function.into(),
                        mode: contract.overflow,
                    });
                }
            };
            match instruction.opcode {
                TargetOpcode::X86_64(X86Opcode::Add) => {
                    x86_rex(&mut bytes, true, right_register, destination);
                    bytes.push(0x01);
                    bytes.push(x86_modrm(right_register, destination));
                }
                TargetOpcode::X86_64(X86Opcode::Sub) => {
                    x86_rex(&mut bytes, true, right_register, destination);
                    bytes.push(0x29);
                    bytes.push(x86_modrm(right_register, destination));
                }
                TargetOpcode::X86_64(X86Opcode::Multiply) => {
                    x86_rex(&mut bytes, true, destination, right_register);
                    bytes.extend_from_slice(&[0x0F, 0xAF, x86_modrm(destination, right_register)]);
                }
                _ => unreachable!(),
            }
            if let Some(condition) = guard {
                x86_overflow_guard(&mut bytes, condition);
            }
        }
        TargetOpcode::X86_64(X86Opcode::Neg) => {
            if !is_i64_type(instruction.ty) {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let contract = instruction.numeric_contract.ok_or_else(|| {
                EncodingError::UnsupportedInstruction {
                    function: function.into(),
                    opcode: instruction.opcode,
                }
            })?;
            if !contract.value_type.is_signed_integer()
                && contract.overflow != OverflowMode::Wrapping
            {
                return Err(EncodingError::UnsupportedOverflow {
                    function: function.into(),
                    mode: contract.overflow,
                });
            }
            x86_rex(&mut bytes, true, 0, destination);
            bytes.extend_from_slice(&[0xF7, x86_modrm(3, destination)]);
            match contract.overflow {
                OverflowMode::Checked | OverflowMode::Trap => x86_overflow_guard(&mut bytes, 0x71),
                OverflowMode::Wrapping => {}
                OverflowMode::Saturating => {
                    return Err(EncodingError::UnsupportedOverflow {
                        function: function.into(),
                        mode: contract.overflow,
                    });
                }
            }
        }
        _ => {
            return Err(EncodingError::UnsupportedInstruction {
                function: function.into(),
                opcode: instruction.opcode,
            });
        }
    }
    Ok(bytes)
}

fn arm_word(bytes: &mut Vec<u8>, word: u32) {
    push_u32(bytes, word);
}

fn arm_load_immediate(bytes: &mut Vec<u8>, destination: u8, value: u64) {
    let chunks = [
        (value & 0xFFFF) as u16,
        ((value >> 16) & 0xFFFF) as u16,
        ((value >> 32) & 0xFFFF) as u16,
        ((value >> 48) & 0xFFFF) as u16,
    ];
    let first = chunks.iter().position(|chunk| *chunk != 0).unwrap_or(0);
    arm_word(
        bytes,
        0xD2800000
            | ((first as u32) << 21)
            | (u32::from(chunks[first]) << 5)
            | u32::from(destination),
    );
    for (shift, chunk) in chunks.iter().enumerate() {
        if shift != first && *chunk != 0 {
            arm_word(
                bytes,
                0xF2800000
                    | ((shift as u32) << 21)
                    | (u32::from(*chunk) << 5)
                    | u32::from(destination),
            );
        }
    }
}

fn arm_overflow_guard(bytes: &mut Vec<u8>, condition: u32) {
    // B.cond skips the following BRK when the selected no-overflow condition holds.
    arm_word(bytes, 0x54000000 | (2 << 5) | condition);
    arm_word(bytes, 0xD4200000);
}

fn arm_integer_extension(
    bytes: &mut Vec<u8>,
    destination: u8,
    source: u8,
    bits: u16,
    signed: bool,
) {
    let base = match (bits, signed) {
        (8, true) => 0x93401C00,
        (16, true) => 0x93403C00,
        (32, true) => 0x93407C00,
        (8, false) => 0xD3401C00,
        (16, false) => 0xD3403C00,
        (32, false) => 0xD3407C00,
        _ => unreachable!("selector admits only 8/16/32-bit integer extensions"),
    };
    arm_word(
        bytes,
        base | (u32::from(source) << 5) | u32::from(destination),
    );
}

fn encode_arm_instruction(
    function: &str,
    instruction: &SelectedInstruction,
    allocation: &FunctionAllocation,
) -> Result<Vec<u8>, EncodingError> {
    let destination_name = value_register(function, allocation, instruction.result)?;
    let destination = register_index(Architecture::Aarch64, destination_name).ok_or(
        EncodingError::InvalidRegister {
            function: function.into(),
            register: destination_name,
        },
    )?;
    let mut bytes = Vec::new();
    match instruction.opcode {
        TargetOpcode::Aarch64(Aarch64Opcode::LoadSigned)
        | TargetOpcode::Aarch64(Aarch64Opcode::LoadUnsigned) => {
            let Some((bits, signed)) = integer_info(instruction.ty) else {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            };
            let signed_load = matches!(
                instruction.opcode,
                TargetOpcode::Aarch64(Aarch64Opcode::LoadSigned)
            );
            if signed != signed_load {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let value = if signed_load {
                let Some(SelectedOperand::SignedImmediate(value)) = instruction.operands.first()
                else {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                };
                let min = -(1_i128 << (bits - 1));
                let max = (1_i128 << (bits - 1)) - 1;
                if *value < min || *value > max {
                    return Err(EncodingError::ImmediateOutOfRange {
                        function: function.into(),
                    });
                }
                *value as u64
            } else {
                let Some(SelectedOperand::UnsignedImmediate(value)) = instruction.operands.first()
                else {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                };
                let max = (1_u128 << bits) - 1;
                if *value > max {
                    return Err(EncodingError::ImmediateOutOfRange {
                        function: function.into(),
                    });
                }
                u64::try_from(*value).map_err(|_| EncodingError::ImmediateOutOfRange {
                    function: function.into(),
                })?
            };
            arm_load_immediate(&mut bytes, destination, value);
        }
        TargetOpcode::Aarch64(Aarch64Opcode::LoadBool) => {
            let value = match instruction.operands.first() {
                Some(SelectedOperand::Boolean(value)) => {
                    if *value {
                        1
                    } else {
                        0
                    }
                }
                _ => {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                }
            };
            arm_load_immediate(&mut bytes, destination, value);
        }
        TargetOpcode::Aarch64(
            Aarch64Opcode::SignExtend8
            | Aarch64Opcode::SignExtend16
            | Aarch64Opcode::SignExtend32
            | Aarch64Opcode::ZeroExtend8
            | Aarch64Opcode::ZeroExtend16
            | Aarch64Opcode::ZeroExtend32,
        ) => {
            if !is_i64_type(instruction.ty) || instruction.numeric_contract.is_none() {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let source_name = match instruction.operands.first() {
                Some(SelectedOperand::Value(value)) => {
                    value_register(function, allocation, *value)?
                }
                _ => {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                }
            };
            let source = register_index(Architecture::Aarch64, source_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: source_name,
                },
            )?;
            let (bits, signed) = match instruction.opcode {
                TargetOpcode::Aarch64(Aarch64Opcode::SignExtend8) => (8, true),
                TargetOpcode::Aarch64(Aarch64Opcode::SignExtend16) => (16, true),
                TargetOpcode::Aarch64(Aarch64Opcode::SignExtend32) => (32, true),
                TargetOpcode::Aarch64(Aarch64Opcode::ZeroExtend8) => (8, false),
                TargetOpcode::Aarch64(Aarch64Opcode::ZeroExtend16) => (16, false),
                TargetOpcode::Aarch64(Aarch64Opcode::ZeroExtend32) => (32, false),
                _ => unreachable!(),
            };
            arm_integer_extension(&mut bytes, destination, source, bits, signed);
        }
        TargetOpcode::Aarch64(Aarch64Opcode::Move) => {
            if !is_supported_integer_lir_type(instruction.ty) && instruction.ty != LirType::Bool {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let source_name = match instruction.operands.first() {
                Some(SelectedOperand::Value(value)) => {
                    value_register(function, allocation, *value)?
                }
                _ => {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                }
            };
            let source = register_index(Architecture::Aarch64, source_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: source_name,
                },
            )?;
            arm_word(
                &mut bytes,
                0xAA0003E0 | (u32::from(source) << 16) | u32::from(destination),
            );
        }
        TargetOpcode::Aarch64(
            Aarch64Opcode::CompareEq
            | Aarch64Opcode::CompareNe
            | Aarch64Opcode::CompareLtSigned
            | Aarch64Opcode::CompareLtUnsigned
            | Aarch64Opcode::CompareLeSigned
            | Aarch64Opcode::CompareLeUnsigned
            | Aarch64Opcode::CompareGtSigned
            | Aarch64Opcode::CompareGtUnsigned
            | Aarch64Opcode::CompareGeSigned
            | Aarch64Opcode::CompareGeUnsigned,
        ) => {
            if instruction.ty != LirType::Bool {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let [SelectedOperand::Value(left), SelectedOperand::Value(right)] =
                instruction.operands.as_slice()
            else {
                return Err(EncodingError::MissingOperand {
                    function: function.into(),
                });
            };
            let left_name = value_register(function, allocation, *left)?;
            let right_name = value_register(function, allocation, *right)?;
            let left_register = register_index(Architecture::Aarch64, left_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: left_name,
                },
            )?;
            let right_register = register_index(Architecture::Aarch64, right_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: right_name,
                },
            )?;
            let condition = match instruction.opcode {
                TargetOpcode::Aarch64(Aarch64Opcode::CompareEq) => 0,
                TargetOpcode::Aarch64(Aarch64Opcode::CompareNe) => 1,
                TargetOpcode::Aarch64(Aarch64Opcode::CompareLtUnsigned) => 3,
                TargetOpcode::Aarch64(Aarch64Opcode::CompareLeUnsigned) => 9,
                TargetOpcode::Aarch64(Aarch64Opcode::CompareGtUnsigned) => 8,
                TargetOpcode::Aarch64(Aarch64Opcode::CompareGeUnsigned) => 2,
                TargetOpcode::Aarch64(Aarch64Opcode::CompareLtSigned) => 11,
                TargetOpcode::Aarch64(Aarch64Opcode::CompareLeSigned) => 13,
                TargetOpcode::Aarch64(Aarch64Opcode::CompareGtSigned) => 12,
                TargetOpcode::Aarch64(Aarch64Opcode::CompareGeSigned) => 10,
                _ => unreachable!(),
            };
            arm_word(
                &mut bytes,
                0xEB00001F | (u32::from(right_register) << 16) | (u32::from(left_register) << 5),
            ); // cmp lhs, rhs
            let inverse_condition = condition ^ 1;
            arm_word(
                &mut bytes,
                0x9A9F07E0 | (inverse_condition << 12) | u32::from(destination),
            ); // cset
        }
        TargetOpcode::Aarch64(Aarch64Opcode::LogicalNot) => {
            if instruction.ty != LirType::Bool {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let source_name = match instruction.operands.first() {
                Some(SelectedOperand::Value(value)) => {
                    value_register(function, allocation, *value)?
                }
                _ => {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                }
            };
            let source = register_index(Architecture::Aarch64, source_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: source_name,
                },
            )?;
            arm_word(&mut bytes, 0xF100001F | (u32::from(source) << 5)); // cmp source, #0
            arm_word(&mut bytes, 0x9A9F17E0 | u32::from(destination)); // cset destination, eq
        }
        TargetOpcode::Aarch64(Aarch64Opcode::And | Aarch64Opcode::Or | Aarch64Opcode::Xor) => {
            if !is_i64_type(instruction.ty) {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let [SelectedOperand::Value(left), SelectedOperand::Value(right)] =
                instruction.operands.as_slice()
            else {
                return Err(EncodingError::MissingOperand {
                    function: function.into(),
                });
            };
            let left_name = value_register(function, allocation, *left)?;
            let right_name = value_register(function, allocation, *right)?;
            let left_register = register_index(Architecture::Aarch64, left_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: left_name,
                },
            )?;
            let right_register = register_index(Architecture::Aarch64, right_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: right_name,
                },
            )?;
            if destination != left_register {
                arm_word(
                    &mut bytes,
                    0xAA0003E0 | (u32::from(left_register) << 16) | u32::from(destination),
                );
            }
            let base = match instruction.opcode {
                TargetOpcode::Aarch64(Aarch64Opcode::And) => 0x8A000000,
                TargetOpcode::Aarch64(Aarch64Opcode::Or) => 0xAA000000,
                TargetOpcode::Aarch64(Aarch64Opcode::Xor) => 0xCA000000,
                _ => unreachable!(),
            };
            arm_word(
                &mut bytes,
                base | (u32::from(right_register) << 16)
                    | (u32::from(destination) << 5)
                    | u32::from(destination),
            );
        }
        TargetOpcode::Aarch64(Aarch64Opcode::Add)
        | TargetOpcode::Aarch64(Aarch64Opcode::Sub)
        | TargetOpcode::Aarch64(Aarch64Opcode::Multiply) => {
            if !is_i64_type(instruction.ty) {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let [SelectedOperand::Value(left), SelectedOperand::Value(right)] =
                instruction.operands.as_slice()
            else {
                return Err(EncodingError::MissingOperand {
                    function: function.into(),
                });
            };
            let left_name = value_register(function, allocation, *left)?;
            let right_name = value_register(function, allocation, *right)?;
            let left_register = register_index(Architecture::Aarch64, left_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: left_name,
                },
            )?;
            let right_register = register_index(Architecture::Aarch64, right_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: right_name,
                },
            )?;
            if destination != left_register {
                arm_word(
                    &mut bytes,
                    0xAA0003E0 | (u32::from(left_register) << 16) | u32::from(destination),
                );
            }
            let contract = instruction.numeric_contract.ok_or_else(|| {
                EncodingError::UnsupportedInstruction {
                    function: function.into(),
                    opcode: instruction.opcode,
                }
            })?;
            let signed = contract.value_type.is_signed_integer();
            let word = match instruction.opcode {
                TargetOpcode::Aarch64(Aarch64Opcode::Add) => match contract.overflow {
                    OverflowMode::Wrapping => 0x8B000000,
                    OverflowMode::Checked | OverflowMode::Trap => 0xAB000000,
                    OverflowMode::Saturating => {
                        return Err(EncodingError::UnsupportedOverflow {
                            function: function.into(),
                            mode: contract.overflow,
                        });
                    }
                },
                TargetOpcode::Aarch64(Aarch64Opcode::Sub) => match contract.overflow {
                    OverflowMode::Wrapping => 0xCB000000,
                    OverflowMode::Checked | OverflowMode::Trap => 0xEB000000,
                    OverflowMode::Saturating => {
                        return Err(EncodingError::UnsupportedOverflow {
                            function: function.into(),
                            mode: contract.overflow,
                        });
                    }
                },
                TargetOpcode::Aarch64(Aarch64Opcode::Multiply) => match contract.overflow {
                    OverflowMode::Wrapping => 0x9B007C00,
                    OverflowMode::Checked | OverflowMode::Trap => {
                        return Err(EncodingError::UnsupportedOverflow {
                            function: function.into(),
                            mode: contract.overflow,
                        });
                    }
                    OverflowMode::Saturating => {
                        return Err(EncodingError::UnsupportedOverflow {
                            function: function.into(),
                            mode: contract.overflow,
                        });
                    }
                },
                _ => unreachable!(),
            };
            arm_word(
                &mut bytes,
                word | (u32::from(right_register) << 16)
                    | (u32::from(left_register) << 5)
                    | u32::from(destination),
            );
            if matches!(
                contract.overflow,
                OverflowMode::Checked | OverflowMode::Trap
            ) {
                let condition = match instruction.opcode {
                    TargetOpcode::Aarch64(Aarch64Opcode::Add) if signed => 7, // VC
                    TargetOpcode::Aarch64(Aarch64Opcode::Add) => 3,           // CC: no carry
                    TargetOpcode::Aarch64(Aarch64Opcode::Sub) if signed => 7, // VC
                    TargetOpcode::Aarch64(Aarch64Opcode::Sub) => 2,           // CS: no borrow
                    _ => {
                        return Err(EncodingError::UnsupportedOverflow {
                            function: function.into(),
                            mode: contract.overflow,
                        });
                    }
                };
                arm_overflow_guard(&mut bytes, condition);
            }
        }
        TargetOpcode::Aarch64(Aarch64Opcode::Neg) => {
            if !is_i64_type(instruction.ty) {
                return Err(EncodingError::UnsupportedType {
                    function: function.into(),
                    ty: instruction.ty,
                });
            }
            let source_name = match instruction.operands.first() {
                Some(SelectedOperand::Value(value)) => {
                    value_register(function, allocation, *value)?
                }
                _ => {
                    return Err(EncodingError::MissingOperand {
                        function: function.into(),
                    });
                }
            };
            let source = register_index(Architecture::Aarch64, source_name).ok_or(
                EncodingError::InvalidRegister {
                    function: function.into(),
                    register: source_name,
                },
            )?;
            let contract = instruction.numeric_contract.ok_or_else(|| {
                EncodingError::UnsupportedInstruction {
                    function: function.into(),
                    opcode: instruction.opcode,
                }
            })?;
            let base = match contract.overflow {
                OverflowMode::Wrapping => 0xCB0003E0,
                OverflowMode::Checked | OverflowMode::Trap
                    if contract.value_type.is_signed_integer() =>
                {
                    0xEB0003E0
                }
                OverflowMode::Checked | OverflowMode::Trap => {
                    return Err(EncodingError::UnsupportedOverflow {
                        function: function.into(),
                        mode: contract.overflow,
                    });
                }
                OverflowMode::Saturating => {
                    return Err(EncodingError::UnsupportedOverflow {
                        function: function.into(),
                        mode: contract.overflow,
                    });
                }
            };
            arm_word(
                &mut bytes,
                base | (u32::from(source) << 16) | u32::from(destination),
            );
            if matches!(
                contract.overflow,
                OverflowMode::Checked | OverflowMode::Trap
            ) {
                arm_overflow_guard(&mut bytes, 7); // VC: no signed overflow
            }
        }
        _ => {
            return Err(EncodingError::UnsupportedInstruction {
                function: function.into(),
                opcode: instruction.opcode,
            });
        }
    }
    Ok(bytes)
}

#[derive(Debug, Clone, Copy)]
enum BranchPatchKind {
    X86Rel32 { displacement_offset: usize },
    Aarch64Imm26,
    Aarch64Imm19,
}

#[derive(Debug, Clone, Copy)]
struct BranchPatch {
    instruction_offset: usize,
    target: LirBlockId,
    kind: BranchPatchKind,
}

#[derive(Debug, Clone, Copy)]
enum CallPatchKind {
    X86Rel32,
    Aarch64Imm26,
}

#[derive(Debug, Clone)]
struct CallPatch {
    offset: usize,
    target: String,
    kind: CallPatchKind,
}

fn emit_x86_jump(bytes: &mut Vec<u8>, target: LirBlockId, patches: &mut Vec<BranchPatch>) {
    let instruction_offset = bytes.len();
    bytes.push(0xE9);
    let displacement_offset = bytes.len();
    bytes.extend_from_slice(&[0; 4]);
    patches.push(BranchPatch {
        instruction_offset,
        target,
        kind: BranchPatchKind::X86Rel32 {
            displacement_offset,
        },
    });
}

fn emit_x86_branch(
    function: &str,
    bytes: &mut Vec<u8>,
    condition: LirValueId,
    then_target: LirBlockId,
    else_target: LirBlockId,
    allocation: &FunctionAllocation,
    patches: &mut Vec<BranchPatch>,
) -> Result<(), EncodingError> {
    let register_name = value_register(function, allocation, condition)?;
    let register = register_index(Architecture::X86_64, register_name).ok_or(
        EncodingError::InvalidRegister {
            function: function.into(),
            register: register_name,
        },
    )?;
    x86_rex(bytes, true, register, register);
    bytes.extend_from_slice(&[0x85, x86_modrm(register, register)]); // test reg, reg
    let instruction_offset = bytes.len();
    bytes.extend_from_slice(&[0x0F, 0x85]);
    let displacement_offset = bytes.len();
    bytes.extend_from_slice(&[0; 4]);
    patches.push(BranchPatch {
        instruction_offset,
        target: then_target,
        kind: BranchPatchKind::X86Rel32 {
            displacement_offset,
        },
    });
    emit_x86_jump(bytes, else_target, patches);
    Ok(())
}

fn patch_branches(
    function: &str,
    bytes: &mut [u8],
    block_offsets: &HashMap<LirBlockId, usize>,
    patches: &[BranchPatch],
) -> Result<(), EncodingError> {
    for patch in patches {
        let target = *block_offsets
            .get(&patch.target)
            .ok_or(EncodingError::MissingBlock {
                function: function.into(),
                block: patch.target,
            })?;
        match patch.kind {
            BranchPatchKind::X86Rel32 {
                displacement_offset,
            } => {
                let target =
                    i64::try_from(target).map_err(|_| EncodingError::BranchOutOfRange {
                        function: function.into(),
                    })?;
                let next = displacement_offset
                    .checked_add(4)
                    .and_then(|offset| i64::try_from(offset).ok())
                    .ok_or(EncodingError::BranchOutOfRange {
                        function: function.into(),
                    })?;
                let displacement =
                    i32::try_from(target - next).map_err(|_| EncodingError::BranchOutOfRange {
                        function: function.into(),
                    })?;
                let end =
                    displacement_offset
                        .checked_add(4)
                        .ok_or(EncodingError::BranchOutOfRange {
                            function: function.into(),
                        })?;
                let slot = bytes.get_mut(displacement_offset..end).ok_or(
                    EncodingError::BranchOutOfRange {
                        function: function.into(),
                    },
                )?;
                slot.copy_from_slice(&displacement.to_le_bytes());
            }
            BranchPatchKind::Aarch64Imm26 | BranchPatchKind::Aarch64Imm19 => {
                let delta = i64::try_from(target)
                    .and_then(|target| {
                        i64::try_from(patch.instruction_offset).map(|from| target - from)
                    })
                    .map_err(|_| EncodingError::BranchOutOfRange {
                        function: function.into(),
                    })?;
                if delta % 4 != 0 {
                    return Err(EncodingError::InvalidBranchAlignment {
                        function: function.into(),
                    });
                }
                let immediate = delta / 4;
                let instruction_end = patch.instruction_offset.checked_add(4).ok_or(
                    EncodingError::BranchOutOfRange {
                        function: function.into(),
                    },
                )?;
                let slot = bytes
                    .get_mut(patch.instruction_offset..instruction_end)
                    .ok_or(EncodingError::BranchOutOfRange {
                        function: function.into(),
                    })?;
                let mut word = u32::from_le_bytes([slot[0], slot[1], slot[2], slot[3]]);
                match patch.kind {
                    BranchPatchKind::Aarch64Imm26 => {
                        if !(-(1_i64 << 25)..(1_i64 << 25)).contains(&immediate) {
                            return Err(EncodingError::BranchOutOfRange {
                                function: function.into(),
                            });
                        }
                        word |= (immediate as u32) & 0x03FF_FFFF;
                    }
                    BranchPatchKind::Aarch64Imm19 => {
                        if !(-(1_i64 << 18)..(1_i64 << 18)).contains(&immediate) {
                            return Err(EncodingError::BranchOutOfRange {
                                function: function.into(),
                            });
                        }
                        word |= ((immediate as u32) & 0x7_FFFF) << 5;
                    }
                    BranchPatchKind::X86Rel32 { .. } => unreachable!(),
                }
                slot.copy_from_slice(&word.to_le_bytes());
            }
        }
    }
    Ok(())
}

fn emit_x86_frame_store(bytes: &mut Vec<u8>, register: u8, offset: i32) {
    x86_rex(bytes, true, register, 5);
    bytes.push(0x89);
    bytes.push(0x80 | ((register & 7) << 3) | 5);
    bytes.extend_from_slice(&offset.to_le_bytes());
}

fn emit_x86_frame_load(bytes: &mut Vec<u8>, register: u8, offset: i32) {
    x86_rex(bytes, true, register, 5);
    bytes.push(0x8B);
    bytes.push(0x80 | ((register & 7) << 3) | 5);
    bytes.extend_from_slice(&offset.to_le_bytes());
}

fn emit_x86_frame_prologue(
    function: &str,
    bytes: &mut Vec<u8>,
    frame: &StackFramePlan,
    allocation: &FunctionAllocation,
    preserve_call_alignment: bool,
) -> Result<(), EncodingError> {
    if frame.frame_size > i32::MAX as u32 {
        return Err(EncodingError::FrameImmediateOutOfRange {
            function: function.into(),
            bytes: frame.frame_size,
        });
    }
    if frame.frame_size == 0 && allocation.callee_saved_used.is_empty() && !preserve_call_alignment
    {
        return Ok(());
    }
    bytes.push(0x55);
    bytes.extend_from_slice(&[0x48, 0x89, 0xE5]);
    if frame.frame_size != 0 {
        bytes.extend_from_slice(&[0x48, 0x81, 0xEC]);
        bytes.extend_from_slice(&frame.frame_size.to_le_bytes());
    }
    for register in &allocation.callee_saved_used {
        let offset = *frame.saved_register_offsets.get(register).ok_or_else(|| {
            EncodingError::UnsupportedFunctionShape {
                function: function.into(),
                reason: format!("missing frame slot for preserved register {register}"),
            }
        })?;
        let index = register_index(Architecture::X86_64, register).ok_or(
            EncodingError::InvalidRegister {
                function: function.into(),
                register,
            },
        )?;
        emit_x86_frame_store(bytes, index, offset);
    }
    Ok(())
}

fn emit_x86_frame_epilogue(
    function: &str,
    bytes: &mut Vec<u8>,
    frame: &StackFramePlan,
    allocation: &FunctionAllocation,
    preserve_call_alignment: bool,
) -> Result<(), EncodingError> {
    if frame.frame_size == 0 && allocation.callee_saved_used.is_empty() && !preserve_call_alignment
    {
        return Ok(());
    }
    for register in allocation.callee_saved_used.iter().rev() {
        let offset = *frame.saved_register_offsets.get(register).ok_or_else(|| {
            EncodingError::UnsupportedFunctionShape {
                function: function.into(),
                reason: format!("missing frame slot for preserved register {register}"),
            }
        })?;
        let index = register_index(Architecture::X86_64, register).ok_or(
            EncodingError::InvalidRegister {
                function: function.into(),
                register,
            },
        )?;
        emit_x86_frame_load(bytes, index, offset);
    }
    bytes.extend_from_slice(&[0x48, 0x89, 0xEC, 0x5D]);
    Ok(())
}

fn arm_frame_memory_word(load: bool, register: u8, offset: i32) -> Option<u32> {
    if !(-256..=255).contains(&offset) || register > 30 {
        return None;
    }
    let base = if load { 0xF8400000 } else { 0xF8000000 };
    Some(base | (((offset as u32) & 0x1FF) << 12) | (29 << 5) | u32::from(register))
}

fn emit_arm_frame_prologue(
    function: &str,
    bytes: &mut Vec<u8>,
    frame: &StackFramePlan,
    allocation: &FunctionAllocation,
    preserve_link_register: bool,
) -> Result<(), EncodingError> {
    if frame.frame_size == 0 && allocation.callee_saved_used.is_empty() && !preserve_link_register {
        return Ok(());
    }
    if frame.frame_size > 4095 {
        return Err(EncodingError::FrameImmediateOutOfRange {
            function: function.into(),
            bytes: frame.frame_size,
        });
    }
    arm_word(bytes, 0xA9BF7BFD);
    arm_word(bytes, 0x910003FD);
    if frame.frame_size != 0 {
        arm_word(bytes, 0xD10003FF | (frame.frame_size << 10));
    }
    for register in &allocation.callee_saved_used {
        let offset = *frame.saved_register_offsets.get(register).ok_or_else(|| {
            EncodingError::UnsupportedFunctionShape {
                function: function.into(),
                reason: format!("missing frame slot for preserved register {register}"),
            }
        })?;
        let index = register_index(Architecture::Aarch64, register).ok_or(
            EncodingError::InvalidRegister {
                function: function.into(),
                register,
            },
        )?;
        let word = arm_frame_memory_word(false, index, offset).ok_or(
            EncodingError::FrameDisplacementOutOfRange {
                function: function.into(),
                offset,
            },
        )?;
        arm_word(bytes, word);
    }
    Ok(())
}

fn emit_arm_frame_epilogue(
    function: &str,
    bytes: &mut Vec<u8>,
    frame: &StackFramePlan,
    allocation: &FunctionAllocation,
    preserve_link_register: bool,
) -> Result<(), EncodingError> {
    if frame.frame_size == 0 && allocation.callee_saved_used.is_empty() && !preserve_link_register {
        return Ok(());
    }
    for register in allocation.callee_saved_used.iter().rev() {
        let offset = *frame.saved_register_offsets.get(register).ok_or_else(|| {
            EncodingError::UnsupportedFunctionShape {
                function: function.into(),
                reason: format!("missing frame slot for preserved register {register}"),
            }
        })?;
        let index = register_index(Architecture::Aarch64, register).ok_or(
            EncodingError::InvalidRegister {
                function: function.into(),
                register,
            },
        )?;
        let word = arm_frame_memory_word(true, index, offset).ok_or(
            EncodingError::FrameDisplacementOutOfRange {
                function: function.into(),
                offset,
            },
        )?;
        arm_word(bytes, word);
    }
    if frame.frame_size != 0 {
        if frame.frame_size > 4095 {
            return Err(EncodingError::FrameImmediateOutOfRange {
                function: function.into(),
                bytes: frame.frame_size,
            });
        }
        arm_word(bytes, 0x910003FF | (frame.frame_size << 10));
    }
    arm_word(bytes, 0xA8C17BFD);
    Ok(())
}

struct SpillRemap {
    allocation: FunctionAllocation,
    loads: Vec<(&'static str, i32)>,
    store: Option<(&'static str, i32)>,
}

fn spill_scratch_registers(architecture: Architecture) -> &'static [&'static str] {
    match architecture {
        // Reserved by regalloc; these caller-saved registers are available to
        // the local spill expander without saving unrelated live values.
        Architecture::X86_64 => &["r10", "r11", "r8"],
        // x16/x17 are AAPCS64 intra-procedure-call temporaries; x15 is
        // caller-saved and reserved by the allocator for spill expansion.
        Architecture::Aarch64 => &["x15", "x16", "x17"],
    }
}

fn remap_spilled_values(
    function: &str,
    values: &[LirValueId],
    result: Option<LirValueId>,
    allocation: &FunctionAllocation,
    frame: &StackFramePlan,
    architecture: Architecture,
) -> Result<SpillRemap, EncodingError> {
    let mut spilled_values = Vec::new();
    let mut seen = HashSet::new();
    for value in values.iter().copied().chain(result) {
        if !seen.insert(value) {
            continue;
        }
        if let Some(Location::Spill { slot }) = allocation.locations.get(&value) {
            let frame_slot = frame
                .slots
                .iter()
                .find(|candidate| candidate.kind == FrameSlotKind::Spill(*slot))
                .ok_or_else(|| EncodingError::UnsupportedFunctionShape {
                    function: function.into(),
                    reason: format!("missing stack-frame location for spill slot {slot}"),
                })?;
            spilled_values.push((value, frame_slot.offset, result == Some(value)));
        }
    }

    if spilled_values.len() > spill_scratch_registers(architecture).len() {
        return Err(EncodingError::UnsupportedFunctionShape {
            function: function.into(),
            reason:
                "instruction needs more spilled operands/results than reserved scratch registers"
                    .into(),
        });
    }

    let mut remapped = allocation.clone();
    let mut loads = Vec::new();
    let mut store = None;
    for ((value, offset, is_result), register) in spilled_values
        .into_iter()
        .zip(spill_scratch_registers(architecture).iter().copied())
    {
        remapped
            .locations
            .insert(value, Location::Register(register));
        if is_result {
            store = Some((register, offset));
        } else {
            loads.push((register, offset));
        }
    }
    Ok(SpillRemap {
        allocation: remapped,
        loads,
        store,
    })
}

fn emit_spill_loads(
    function: &str,
    bytes: &mut Vec<u8>,
    loads: &[(&'static str, i32)],
    architecture: Architecture,
) -> Result<(), EncodingError> {
    for (register, offset) in loads {
        let index =
            register_index(architecture, register).ok_or(EncodingError::InvalidRegister {
                function: function.into(),
                register,
            })?;
        match architecture {
            Architecture::X86_64 => emit_x86_frame_load(bytes, index, *offset),
            Architecture::Aarch64 => {
                let word = arm_frame_memory_word(true, index, *offset).ok_or(
                    EncodingError::FrameDisplacementOutOfRange {
                        function: function.into(),
                        offset: *offset,
                    },
                )?;
                arm_word(bytes, word);
            }
        }
    }
    Ok(())
}

fn emit_spill_store(
    function: &str,
    bytes: &mut Vec<u8>,
    store: Option<(&'static str, i32)>,
    architecture: Architecture,
) -> Result<(), EncodingError> {
    let Some((register, offset)) = store else {
        return Ok(());
    };
    let index = register_index(architecture, register).ok_or(EncodingError::InvalidRegister {
        function: function.into(),
        register,
    })?;
    match architecture {
        Architecture::X86_64 => emit_x86_frame_store(bytes, index, offset),
        Architecture::Aarch64 => {
            let word = arm_frame_memory_word(false, index, offset).ok_or(
                EncodingError::FrameDisplacementOutOfRange {
                    function: function.into(),
                    offset,
                },
            )?;
            arm_word(bytes, word);
        }
    }
    Ok(())
}

fn encode_instruction_with_spills(
    function: &str,
    instruction: &SelectedInstruction,
    allocation: &FunctionAllocation,
    frame: &StackFramePlan,
    architecture: Architecture,
) -> Result<Vec<u8>, EncodingError> {
    let has_spilled_value = allocation
        .locations
        .get(&instruction.result)
        .is_some_and(|location| matches!(location, Location::Spill { .. }))
        || instruction.operands.iter().any(|operand| match operand {
            SelectedOperand::Value(value) => allocation
                .locations
                .get(value)
                .is_some_and(|location| matches!(location, Location::Spill { .. })),
            _ => false,
        });
    if !has_spilled_value {
        return match architecture {
            Architecture::X86_64 => encode_x86_instruction(function, instruction, allocation),
            Architecture::Aarch64 => encode_arm_instruction(function, instruction, allocation),
        };
    }

    let values = instruction
        .operands
        .iter()
        .filter_map(|operand| match operand {
            SelectedOperand::Value(value) => Some(*value),
            _ => None,
        })
        .collect::<Vec<_>>();
    let remap = remap_spilled_values(
        function,
        &values,
        Some(instruction.result),
        allocation,
        frame,
        architecture,
    )?;
    let mut bytes = Vec::new();
    emit_spill_loads(function, &mut bytes, &remap.loads, architecture)?;
    let encoded = match architecture {
        Architecture::X86_64 => encode_x86_instruction(function, instruction, &remap.allocation)?,
        Architecture::Aarch64 => encode_arm_instruction(function, instruction, &remap.allocation)?,
    };
    bytes.extend(encoded);
    emit_spill_store(function, &mut bytes, remap.store, architecture)?;
    Ok(bytes)
}

fn spill_offset(function: &str, frame: &StackFramePlan, slot: u32) -> Result<i32, EncodingError> {
    frame
        .slots
        .iter()
        .find_map(|frame_slot| match frame_slot.kind {
            FrameSlotKind::Spill(candidate) if candidate == slot => Some(frame_slot.offset),
            _ => None,
        })
        .ok_or_else(|| EncodingError::UnsupportedFunctionShape {
            function: function.into(),
            reason: format!("missing stack slot for spill {slot}"),
        })
}

fn emit_register_transfer(
    function: &str,
    bytes: &mut Vec<u8>,
    architecture: Architecture,
    source: &'static str,
    destination: &'static str,
    ty: LirType,
) -> Result<(), EncodingError> {
    let source_index =
        register_index(architecture, source).ok_or(EncodingError::InvalidRegister {
            function: function.into(),
            register: source,
        })?;
    let destination_index =
        register_index(architecture, destination).ok_or(EncodingError::InvalidRegister {
            function: function.into(),
            register: destination,
        })?;
    if let Some((bits, signed)) = integer_info(ty)
        && bits < 64
    {
        match architecture {
            Architecture::X86_64 => {
                x86_integer_extension(bytes, destination_index, source_index, bits, signed)
            }
            Architecture::Aarch64 => {
                arm_integer_extension(bytes, destination_index, source_index, bits, signed)
            }
        }
    } else if source_index != destination_index {
        match architecture {
            Architecture::X86_64 => x86_mov_register(bytes, destination_index, source_index),
            Architecture::Aarch64 => arm_word(
                bytes,
                0xAA0003E0 | (u32::from(source_index) << 16) | u32::from(destination_index),
            ),
        }
    }
    Ok(())
}

fn emit_spill_load_to_register(
    function: &str,
    bytes: &mut Vec<u8>,
    frame: &StackFramePlan,
    architecture: Architecture,
    slot: u32,
    destination: &'static str,
) -> Result<(), EncodingError> {
    let offset = spill_offset(function, frame, slot)?;
    let register =
        register_index(architecture, destination).ok_or(EncodingError::InvalidRegister {
            function: function.into(),
            register: destination,
        })?;
    match architecture {
        Architecture::X86_64 => emit_x86_frame_load(bytes, register, offset),
        Architecture::Aarch64 => {
            let word = arm_frame_memory_word(true, register, offset).ok_or(
                EncodingError::FrameDisplacementOutOfRange {
                    function: function.into(),
                    offset,
                },
            )?;
            arm_word(bytes, word);
        }
    }
    Ok(())
}

fn emit_register_to_spill(
    function: &str,
    bytes: &mut Vec<u8>,
    frame: &StackFramePlan,
    architecture: Architecture,
    source: &'static str,
    slot: u32,
) -> Result<(), EncodingError> {
    let offset = spill_offset(function, frame, slot)?;
    let register = register_index(architecture, source).ok_or(EncodingError::InvalidRegister {
        function: function.into(),
        register: source,
    })?;
    match architecture {
        Architecture::X86_64 => emit_x86_frame_store(bytes, register, offset),
        Architecture::Aarch64 => {
            let word = arm_frame_memory_word(false, register, offset).ok_or(
                EncodingError::FrameDisplacementOutOfRange {
                    function: function.into(),
                    offset,
                },
            )?;
            arm_word(bytes, word);
        }
    }
    Ok(())
}

fn emit_stack_pointer_adjust(
    function: &str,
    bytes: &mut Vec<u8>,
    architecture: Architecture,
    amount: u32,
    subtract: bool,
) -> Result<(), EncodingError> {
    if amount == 0 {
        return Ok(());
    }
    match architecture {
        Architecture::X86_64 => {
            if amount > i32::MAX as u32 {
                return Err(EncodingError::FrameImmediateOutOfRange {
                    function: function.into(),
                    bytes: amount,
                });
            }
            bytes.extend_from_slice(if subtract {
                &[0x48, 0x81, 0xEC]
            } else {
                &[0x48, 0x81, 0xC4]
            });
            bytes.extend_from_slice(&amount.to_le_bytes());
        }
        Architecture::Aarch64 => {
            if amount > 4095 {
                return Err(EncodingError::FrameImmediateOutOfRange {
                    function: function.into(),
                    bytes: amount,
                });
            }
            let base = if subtract { 0xD10003FF } else { 0x910003FF };
            arm_word(bytes, base | (amount << 10));
        }
    }
    Ok(())
}

fn emit_outgoing_stack_store(
    function: &str,
    bytes: &mut Vec<u8>,
    architecture: Architecture,
    source: &'static str,
    offset: u32,
) -> Result<(), EncodingError> {
    let register = register_index(architecture, source).ok_or(EncodingError::InvalidRegister {
        function: function.into(),
        register: source,
    })?;
    match architecture {
        Architecture::X86_64 => {
            x86_rex(bytes, true, register, 4);
            bytes.push(0x89);
            bytes.push(0x84 | ((register & 7) << 3));
            bytes.push(0x24);
            bytes.extend_from_slice(&(offset as i32).to_le_bytes());
        }
        Architecture::Aarch64 => {
            if !offset.is_multiple_of(8) || offset / 8 > 4095 {
                return Err(EncodingError::FrameDisplacementOutOfRange {
                    function: function.into(),
                    offset: offset as i32,
                });
            }
            arm_word(
                bytes,
                0xF90003E0 | ((offset / 8) << 10) | u32::from(register),
            );
        }
    }
    Ok(())
}

fn emit_incoming_stack_load(
    function: &str,
    bytes: &mut Vec<u8>,
    architecture: Architecture,
    destination: &'static str,
    offset: i32,
) -> Result<(), EncodingError> {
    let register =
        register_index(architecture, destination).ok_or(EncodingError::InvalidRegister {
            function: function.into(),
            register: destination,
        })?;
    match architecture {
        Architecture::X86_64 => emit_x86_frame_load(bytes, register, offset),
        Architecture::Aarch64 => {
            let word = arm_frame_memory_word(true, register, offset).ok_or(
                EncodingError::FrameDisplacementOutOfRange {
                    function: function.into(),
                    offset,
                },
            )?;
            arm_word(bytes, word);
        }
    }
    Ok(())
}

fn encode_entry_parameter_moves(
    function: &SelectedFunction,
    allocation: &FunctionAllocation,
    frame: &StackFramePlan,
    architecture: Architecture,
    abi: &super::abi::AbiSignature,
    entry: &SelectedBlock,
    bytes: &mut Vec<u8>,
) -> Result<(), EncodingError> {
    let scratch = match architecture {
        Architecture::X86_64 => "r10",
        Architecture::Aarch64 => "x15",
    };
    for (index, ((value, actual_ty), expected_ty)) in entry
        .parameters
        .iter()
        .zip(function.signature.parameters.iter().copied())
        .enumerate()
    {
        if *actual_ty != expected_ty {
            return Err(EncodingError::UnsupportedFunctionShape {
                function: function.name.clone(),
                reason: "entry parameter type disagrees with function signature".into(),
            });
        }
        let stack_index = index.saturating_sub(abi.argument_registers.len());
        let incoming_offset = i32::try_from(16_usize + stack_index * 8).map_err(|_| {
            EncodingError::FrameDisplacementOutOfRange {
                function: function.name.clone(),
                offset: i32::MAX,
            }
        })?;
        let stack_passed = index >= abi.argument_registers.len();
        let source = if stack_passed {
            scratch
        } else {
            abi.argument_registers[index]
        };
        match allocation.locations.get(value) {
            Some(Location::Register(destination)) => {
                if stack_passed {
                    emit_incoming_stack_load(
                        &function.name,
                        bytes,
                        architecture,
                        destination,
                        incoming_offset,
                    )?;
                    emit_register_transfer(
                        &function.name,
                        bytes,
                        architecture,
                        destination,
                        destination,
                        expected_ty,
                    )?;
                } else {
                    emit_register_transfer(
                        &function.name,
                        bytes,
                        architecture,
                        source,
                        destination,
                        expected_ty,
                    )?;
                }
            }
            Some(Location::Spill { slot }) => {
                if stack_passed {
                    emit_incoming_stack_load(
                        &function.name,
                        bytes,
                        architecture,
                        scratch,
                        incoming_offset,
                    )?;
                    emit_register_transfer(
                        &function.name,
                        bytes,
                        architecture,
                        scratch,
                        scratch,
                        expected_ty,
                    )?;
                } else {
                    emit_register_transfer(
                        &function.name,
                        bytes,
                        architecture,
                        source,
                        scratch,
                        expected_ty,
                    )?;
                }
                emit_register_to_spill(&function.name, bytes, frame, architecture, scratch, *slot)?;
            }
            None => {
                return Err(EncodingError::MissingRegister {
                    function: function.name.clone(),
                    value: *value,
                });
            }
        }
    }
    Ok(())
}

fn encode_call_instruction(
    function: &SelectedFunction,
    instruction: &SelectedInstruction,
    allocation: &FunctionAllocation,
    frame: &StackFramePlan,
    architecture: Architecture,
    signatures: &HashMap<String, super::lir::LirSignature>,
    value_types: &HashMap<LirValueId, LirType>,
) -> Result<(Vec<u8>, CallPatch), EncodingError> {
    let Some(SelectedOperand::Symbol(callee)) = instruction.operands.first() else {
        return Err(EncodingError::MissingOperand {
            function: function.name.clone(),
        });
    };
    let signature =
        signatures
            .get(callee)
            .ok_or_else(|| EncodingError::UnsupportedFunctionShape {
                function: function.name.clone(),
                reason: format!(
                    "call target '{callee}' is not a function in this compilation unit"
                ),
            })?;
    let abi = classify_signature(architecture, signature).map_err(|error| {
        EncodingError::UnsupportedFunctionShape {
            function: function.name.clone(),
            reason: format!("callee ABI signature is unsupported: {error:?}"),
        }
    })?;
    if instruction.ty != signature.result
        || instruction.operands.len() != signature.parameters.len() + 1
    {
        return Err(EncodingError::UnsupportedFunctionShape {
            function: function.name.clone(),
            reason: format!("call to '{callee}' does not match its verified signature"),
        });
    }
    let stack_bytes = u32::try_from(abi.stack_argument_count.checked_mul(8).ok_or_else(|| {
        EncodingError::UnsupportedFunctionShape {
            function: function.name.clone(),
            reason: "outgoing argument area overflow".into(),
        }
    })?)
    .ok()
    .and_then(|bytes| bytes.checked_add(15).map(|aligned| aligned & !15))
    .ok_or_else(|| EncodingError::UnsupportedFunctionShape {
        function: function.name.clone(),
        reason: "outgoing argument area overflow".into(),
    })?;
    let mut bytes = Vec::new();
    emit_stack_pointer_adjust(&function.name, &mut bytes, architecture, stack_bytes, true)?;
    let scratch = match architecture {
        Architecture::X86_64 => "r10",
        Architecture::Aarch64 => "x15",
    };
    for (index, (operand, expected_ty)) in instruction.operands[1..]
        .iter()
        .zip(signature.parameters.iter().copied())
        .enumerate()
    {
        let SelectedOperand::Value(value) = operand else {
            return Err(EncodingError::MissingOperand {
                function: function.name.clone(),
            });
        };
        if value_types.get(value).copied() != Some(expected_ty) {
            return Err(EncodingError::UnsupportedFunctionShape {
                function: function.name.clone(),
                reason: format!(
                    "argument {} of call to '{callee}' has a mismatched type",
                    index + 1
                ),
            });
        }
        if index < abi.argument_registers.len() {
            let destination = abi.argument_registers[index];
            match allocation.locations.get(value) {
                Some(Location::Register(source)) => emit_register_transfer(
                    &function.name,
                    &mut bytes,
                    architecture,
                    source,
                    destination,
                    expected_ty,
                )?,
                Some(Location::Spill { slot }) => {
                    emit_spill_load_to_register(
                        &function.name,
                        &mut bytes,
                        frame,
                        architecture,
                        *slot,
                        destination,
                    )?;
                    emit_register_transfer(
                        &function.name,
                        &mut bytes,
                        architecture,
                        destination,
                        destination,
                        expected_ty,
                    )?;
                }
                None => {
                    return Err(EncodingError::MissingRegister {
                        function: function.name.clone(),
                        value: *value,
                    });
                }
            }
        } else {
            match allocation.locations.get(value) {
                Some(Location::Register(source)) => emit_register_transfer(
                    &function.name,
                    &mut bytes,
                    architecture,
                    source,
                    scratch,
                    expected_ty,
                )?,
                Some(Location::Spill { slot }) => {
                    emit_spill_load_to_register(
                        &function.name,
                        &mut bytes,
                        frame,
                        architecture,
                        *slot,
                        scratch,
                    )?;
                    emit_register_transfer(
                        &function.name,
                        &mut bytes,
                        architecture,
                        scratch,
                        scratch,
                        expected_ty,
                    )?;
                }
                None => {
                    return Err(EncodingError::MissingRegister {
                        function: function.name.clone(),
                        value: *value,
                    });
                }
            }
            let stack_index = index - abi.argument_registers.len();
            let offset = u32::try_from(stack_index.checked_mul(8).ok_or_else(|| {
                EncodingError::UnsupportedFunctionShape {
                    function: function.name.clone(),
                    reason: "outgoing argument offset overflow".into(),
                }
            })?)
            .map_err(|_| EncodingError::UnsupportedFunctionShape {
                function: function.name.clone(),
                reason: "outgoing argument offset overflow".into(),
            })?;
            emit_outgoing_stack_store(&function.name, &mut bytes, architecture, scratch, offset)?;
        }
    }
    let patch = match architecture {
        Architecture::X86_64 => {
            bytes.push(0xE8);
            let offset = bytes.len();
            bytes.extend_from_slice(&[0; 4]);
            CallPatch {
                offset,
                target: callee.clone(),
                kind: CallPatchKind::X86Rel32,
            }
        }
        Architecture::Aarch64 => {
            let offset = bytes.len();
            arm_word(&mut bytes, 0x94000000);
            CallPatch {
                offset,
                target: callee.clone(),
                kind: CallPatchKind::Aarch64Imm26,
            }
        }
    };
    emit_stack_pointer_adjust(&function.name, &mut bytes, architecture, stack_bytes, false)?;
    if let Some(result_register) = abi.result_register {
        match allocation.locations.get(&instruction.result) {
            Some(Location::Register(destination)) => emit_register_transfer(
                &function.name,
                &mut bytes,
                architecture,
                result_register,
                destination,
                signature.result,
            )?,
            Some(Location::Spill { slot }) => emit_register_to_spill(
                &function.name,
                &mut bytes,
                frame,
                architecture,
                result_register,
                *slot,
            )?,
            None => {
                return Err(EncodingError::MissingRegister {
                    function: function.name.clone(),
                    value: instruction.result,
                });
            }
        }
    }
    Ok((bytes, patch))
}

#[derive(Debug, Clone)]
struct EdgeStub {
    id: LirBlockId,
    target: LirBlockId,
    copies: Vec<ParallelCopy>,
}

fn build_edge_stub(
    function: &SelectedFunction,
    id: LirBlockId,
    target: LirBlockId,
    arguments: &[LirValueId],
    value_types: &HashMap<LirValueId, LirType>,
    allocation: &FunctionAllocation,
) -> Result<EdgeStub, EncodingError> {
    let target_block = function
        .blocks
        .iter()
        .find(|block| block.id == target)
        .ok_or(EncodingError::MissingBlock {
            function: function.name.clone(),
            block: target,
        })?;
    if arguments.len() != target_block.parameters.len() {
        return Err(EncodingError::UnsupportedFunctionShape {
            function: function.name.clone(),
            reason: format!(
                "edge to block {} supplies {} arguments for {} block parameters",
                target.0,
                arguments.len(),
                target_block.parameters.len()
            ),
        });
    }

    let mut copies = Vec::with_capacity(arguments.len());
    for (source, (destination, ty)) in arguments.iter().zip(target_block.parameters.iter()) {
        if value_types.get(source).copied() != Some(*ty) {
            return Err(EncodingError::UnsupportedFunctionShape {
                function: function.name.clone(),
                reason: format!(
                    "edge argument {} does not match block {} parameter type",
                    source.0, target.0
                ),
            });
        }
        let source_location =
            allocation
                .locations
                .get(source)
                .cloned()
                .ok_or(EncodingError::MissingRegister {
                    function: function.name.clone(),
                    value: *source,
                })?;
        let destination_location = allocation.locations.get(destination).cloned().ok_or(
            EncodingError::MissingRegister {
                function: function.name.clone(),
                value: *destination,
            },
        )?;
        copies.push(ParallelCopy {
            source: source_location,
            destination: destination_location,
            ty: *ty,
        });
    }

    Ok(EdgeStub { id, target, copies })
}

fn emit_parallel_copy_sequence(
    function: &str,
    copies: &[ParallelCopy],
    frame: &StackFramePlan,
    architecture: Architecture,
    bytes: &mut Vec<u8>,
) -> Result<(), EncodingError> {
    let (cycle_scratch, spill_scratch) = match architecture {
        Architecture::X86_64 => ("r10", "r11"),
        Architecture::Aarch64 => ("x15", "x16"),
    };
    let resolved = resolve_parallel_copies(copies.to_vec(), cycle_scratch).map_err(|error| {
        EncodingError::UnsupportedFunctionShape {
            function: function.into(),
            reason: format!("parallel-copy resolution failed: {error:?}"),
        }
    })?;

    for copy in resolved {
        match (copy.source, copy.destination) {
            (Location::Register(source), Location::Register(destination)) => {
                emit_register_transfer(
                    function,
                    bytes,
                    architecture,
                    source,
                    destination,
                    copy.ty,
                )?;
            }
            (Location::Register(source), Location::Spill { slot }) => {
                emit_register_to_spill(function, bytes, frame, architecture, source, slot)?;
            }
            (Location::Spill { slot }, Location::Register(destination)) => {
                emit_spill_load_to_register(
                    function,
                    bytes,
                    frame,
                    architecture,
                    slot,
                    destination,
                )?;
                emit_register_transfer(
                    function,
                    bytes,
                    architecture,
                    destination,
                    destination,
                    copy.ty,
                )?;
            }
            (Location::Spill { slot: source }, Location::Spill { slot: destination }) => {
                emit_spill_load_to_register(
                    function,
                    bytes,
                    frame,
                    architecture,
                    source,
                    spill_scratch,
                )?;
                emit_register_transfer(
                    function,
                    bytes,
                    architecture,
                    spill_scratch,
                    spill_scratch,
                    copy.ty,
                )?;
                emit_register_to_spill(
                    function,
                    bytes,
                    frame,
                    architecture,
                    spill_scratch,
                    destination,
                )?;
            }
        }
    }
    Ok(())
}

fn encode_function(
    function: &SelectedFunction,
    allocation: &FunctionAllocation,
    frame: &StackFramePlan,
    architecture: Architecture,
    signatures: &HashMap<String, super::lir::LirSignature>,
) -> Result<(EncodedFunction, Vec<CallPatch>), EncodingError> {
    if function.name != allocation.function {
        return Err(EncodingError::FunctionMismatch(function.name.clone()));
    }
    let abi = classify_signature(architecture, &function.signature).map_err(|error| {
        EncodingError::UnsupportedFunctionShape {
            function: function.name.clone(),
            reason: format!("function ABI signature is unsupported: {error:?}"),
        }
    })?;
    if !function.contracts.is_empty() {
        return Err(EncodingError::UnsupportedFunctionShape {
            function: function.name.clone(),
            reason: "function contracts require proven elimination or runtime-check lowering"
                .into(),
        });
    }
    if function.blocks.is_empty() {
        return Err(EncodingError::UnsupportedFunctionShape {
            function: function.name.clone(),
            reason: "function has no basic blocks".into(),
        });
    }
    let entry_block = function
        .blocks
        .iter()
        .find(|block| block.id == function.entry)
        .ok_or(EncodingError::MissingBlock {
            function: function.name.clone(),
            block: function.entry,
        })?;
    if entry_block.parameters.len() != function.signature.parameters.len() {
        return Err(EncodingError::UnsupportedFunctionShape {
            function: function.name.clone(),
            reason: "entry-block parameters must match the function ABI signature".into(),
        });
    }
    let mut value_types = HashMap::new();
    for block in &function.blocks {
        for (value, ty) in &block.parameters {
            value_types.insert(*value, *ty);
        }
        for instruction in &block.instructions {
            value_types.insert(instruction.result, instruction.ty);
        }
    }
    let has_calls = function
        .blocks
        .iter()
        .flat_map(|block| block.instructions.iter())
        .any(|instruction| {
            matches!(
                instruction.opcode,
                TargetOpcode::X86_64(X86Opcode::Call) | TargetOpcode::Aarch64(Aarch64Opcode::Call)
            )
        });
    let needs_frame = has_calls || abi.stack_argument_count != 0;
    let entry_index = function
        .blocks
        .iter()
        .position(|block| block.id == function.entry)
        .ok_or(EncodingError::MissingBlock {
            function: function.name.clone(),
            block: function.entry,
        })?;
    let mut ordered_blocks: Vec<&SelectedBlock> = Vec::with_capacity(function.blocks.len());
    ordered_blocks.push(&function.blocks[entry_index]);
    ordered_blocks.extend(
        function
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(index, block)| (index != entry_index).then_some(block)),
    );

    let mut edge_stubs = Vec::new();
    let mut edge_stub_targets = HashMap::new();
    let mut next_stub_id = function
        .blocks
        .iter()
        .map(|block| block.id.0)
        .max()
        .unwrap_or(0);
    {
        let mut add_edge_stub = |source_block: LirBlockId,
                                 edge_index: u8,
                                 target: LirBlockId,
                                 arguments: &[LirValueId]|
         -> Result<(), EncodingError> {
            let target_block = function
                .blocks
                .iter()
                .find(|block| block.id == target)
                .ok_or(EncodingError::MissingBlock {
                    function: function.name.clone(),
                    block: target,
                })?;
            if arguments.len() != target_block.parameters.len() {
                return Err(EncodingError::UnsupportedFunctionShape {
                    function: function.name.clone(),
                    reason: format!(
                        "edge to block {} supplies {} arguments for {} block parameters",
                        target.0,
                        arguments.len(),
                        target_block.parameters.len()
                    ),
                });
            }
            if arguments.is_empty() {
                return Ok(());
            }
            next_stub_id = next_stub_id.checked_add(1).ok_or_else(|| {
                EncodingError::UnsupportedFunctionShape {
                    function: function.name.clone(),
                    reason: "synthetic edge-block ID space exhausted".into(),
                }
            })?;
            let id = LirBlockId(next_stub_id);
            let stub = build_edge_stub(function, id, target, arguments, &value_types, allocation)?;
            edge_stub_targets.insert((source_block, edge_index), id);
            edge_stubs.push(stub);
            Ok(())
        };

        for block in &ordered_blocks {
            match &block.terminator {
                SelectedTerminator::Jump {
                    target, arguments, ..
                } => add_edge_stub(block.id, 0, *target, arguments)?,
                SelectedTerminator::Branch {
                    then_target,
                    then_arguments,
                    else_target,
                    else_arguments,
                    ..
                } => {
                    add_edge_stub(block.id, 0, *then_target, then_arguments)?;
                    add_edge_stub(block.id, 1, *else_target, else_arguments)?;
                }
                SelectedTerminator::Return { .. } | SelectedTerminator::Unreachable { .. } => {}
            }
        }
    }

    let mut bytes = Vec::new();
    match architecture {
        Architecture::X86_64 => {
            emit_x86_frame_prologue(&function.name, &mut bytes, frame, allocation, needs_frame)?
        }
        Architecture::Aarch64 => {
            emit_arm_frame_prologue(&function.name, &mut bytes, frame, allocation, needs_frame)?
        }
    }
    encode_entry_parameter_moves(
        function,
        allocation,
        frame,
        architecture,
        &abi,
        entry_block,
        &mut bytes,
    )?;
    let mut call_patches = Vec::new();
    let mut block_offsets = HashMap::with_capacity(ordered_blocks.len() + edge_stubs.len());
    let mut patches = Vec::new();
    for block in ordered_blocks {
        block_offsets.insert(block.id, bytes.len());
        for instruction in &block.instructions {
            if matches!(
                instruction.opcode,
                TargetOpcode::X86_64(X86Opcode::Call) | TargetOpcode::Aarch64(Aarch64Opcode::Call)
            ) {
                let instruction_offset = bytes.len();
                let (encoded, mut patch) = encode_call_instruction(
                    function,
                    instruction,
                    allocation,
                    frame,
                    architecture,
                    signatures,
                    &value_types,
                )?;
                patch.offset = patch
                    .offset
                    .checked_add(instruction_offset)
                    .ok_or_else(|| EncodingError::UnsupportedFunctionShape {
                        function: function.name.clone(),
                        reason: "call patch offset overflow".into(),
                    })?;
                bytes.extend(encoded);
                call_patches.push(patch);
            } else {
                let encoded = encode_instruction_with_spills(
                    &function.name,
                    instruction,
                    allocation,
                    frame,
                    architecture,
                )?;
                bytes.extend(encoded);
            }
        }

        match &block.terminator {
            SelectedTerminator::Jump { target, .. } => {
                let edge_target = edge_stub_targets
                    .get(&(block.id, 0))
                    .copied()
                    .unwrap_or(*target);
                match architecture {
                    Architecture::X86_64 => emit_x86_jump(&mut bytes, edge_target, &mut patches),
                    Architecture::Aarch64 => {
                        let instruction_offset = bytes.len();
                        arm_word(&mut bytes, 0x14000000);
                        patches.push(BranchPatch {
                            instruction_offset,
                            target: edge_target,
                            kind: BranchPatchKind::Aarch64Imm26,
                        });
                    }
                }
            }
            SelectedTerminator::Branch {
                condition,
                then_target,
                else_target,
                ..
            } => {
                let then_edge_target = edge_stub_targets
                    .get(&(block.id, 0))
                    .copied()
                    .unwrap_or(*then_target);
                let else_edge_target = edge_stub_targets
                    .get(&(block.id, 1))
                    .copied()
                    .unwrap_or(*else_target);
                let branch_allocation = if matches!(
                    allocation.locations.get(condition),
                    Some(Location::Spill { .. })
                ) {
                    let remap = remap_spilled_values(
                        &function.name,
                        &[*condition],
                        None,
                        allocation,
                        frame,
                        architecture,
                    )?;
                    emit_spill_loads(&function.name, &mut bytes, &remap.loads, architecture)?;
                    Some(remap.allocation)
                } else {
                    None
                };
                let branch_allocation = branch_allocation.as_ref().unwrap_or(allocation);
                match architecture {
                    Architecture::X86_64 => emit_x86_branch(
                        &function.name,
                        &mut bytes,
                        *condition,
                        then_edge_target,
                        else_edge_target,
                        branch_allocation,
                        &mut patches,
                    )?,
                    Architecture::Aarch64 => {
                        let condition_name =
                            value_register(&function.name, branch_allocation, *condition)?;
                        let condition_register =
                            register_index(Architecture::Aarch64, condition_name).ok_or(
                                EncodingError::InvalidRegister {
                                    function: function.name.clone(),
                                    register: condition_name,
                                },
                            )?;
                        let instruction_offset = bytes.len();
                        arm_word(&mut bytes, 0xB5000000 | u32::from(condition_register)); // CBNZ
                        patches.push(BranchPatch {
                            instruction_offset,
                            target: then_edge_target,
                            kind: BranchPatchKind::Aarch64Imm19,
                        });
                        let instruction_offset = bytes.len();
                        arm_word(&mut bytes, 0x14000000); // B else
                        patches.push(BranchPatch {
                            instruction_offset,
                            target: else_edge_target,
                            kind: BranchPatchKind::Aarch64Imm26,
                        });
                    }
                }
            }
            SelectedTerminator::Return { value, .. } => {
                if let Some(value) = value {
                    let return_allocation = if matches!(
                        allocation.locations.get(value),
                        Some(Location::Spill { .. })
                    ) {
                        let remap = remap_spilled_values(
                            &function.name,
                            &[*value],
                            None,
                            allocation,
                            frame,
                            architecture,
                        )?;
                        emit_spill_loads(&function.name, &mut bytes, &remap.loads, architecture)?;
                        Some(remap.allocation)
                    } else {
                        None
                    };
                    let return_allocation = return_allocation.as_ref().unwrap_or(allocation);
                    let source_name = value_register(&function.name, return_allocation, *value)?;
                    let source = register_index(architecture, source_name).ok_or(
                        EncodingError::InvalidRegister {
                            function: function.name.clone(),
                            register: source_name,
                        },
                    )?;
                    let return_register = 0;
                    if source != return_register {
                        match architecture {
                            Architecture::X86_64 => {
                                x86_mov_register(&mut bytes, return_register, source)
                            }
                            Architecture::Aarch64 => arm_word(
                                &mut bytes,
                                0xAA0003E0 | (u32::from(source) << 16) | u32::from(return_register),
                            ),
                        }
                    }
                }
                match architecture {
                    Architecture::X86_64 => {
                        emit_x86_frame_epilogue(
                            &function.name,
                            &mut bytes,
                            frame,
                            allocation,
                            has_calls,
                        )?;
                        bytes.push(0xC3);
                    }
                    Architecture::Aarch64 => {
                        emit_arm_frame_epilogue(
                            &function.name,
                            &mut bytes,
                            frame,
                            allocation,
                            has_calls,
                        )?;
                        arm_word(&mut bytes, 0xD65F03C0);
                    }
                }
            }
            SelectedTerminator::Unreachable { .. } => match architecture {
                Architecture::X86_64 => bytes.extend_from_slice(&[0x0F, 0x0B]),
                Architecture::Aarch64 => arm_word(&mut bytes, 0xD4200000),
            },
        }
    }
    for stub in &edge_stubs {
        block_offsets.insert(stub.id, bytes.len());
        emit_parallel_copy_sequence(
            &function.name,
            &stub.copies,
            frame,
            architecture,
            &mut bytes,
        )?;
        match architecture {
            Architecture::X86_64 => emit_x86_jump(&mut bytes, stub.target, &mut patches),
            Architecture::Aarch64 => {
                let instruction_offset = bytes.len();
                arm_word(&mut bytes, 0x14000000);
                patches.push(BranchPatch {
                    instruction_offset,
                    target: stub.target,
                    kind: BranchPatchKind::Aarch64Imm26,
                });
            }
        }
    }
    patch_branches(&function.name, &mut bytes, &block_offsets, &patches)?;
    Ok((
        EncodedFunction {
            name: function.name.clone(),
            bytes,
        },
        call_patches,
    ))
}

fn patch_local_calls(
    functions: &mut [EncodedFunction],
    call_patches: &[Vec<CallPatch>],
    architecture: Architecture,
) -> Result<(), EncodingError> {
    let mut offsets = HashMap::new();
    let mut cursor = 0_usize;
    for function in functions.iter() {
        cursor = cursor
            .checked_add(15)
            .map(|value| value & !15)
            .ok_or_else(|| EncodingError::UnsupportedFunctionShape {
                function: function.name.clone(),
                reason: "module text layout overflow".into(),
            })?;
        if offsets.insert(function.name.clone(), cursor).is_some() {
            return Err(EncodingError::UnsupportedFunctionShape {
                function: function.name.clone(),
                reason: "duplicate function symbol in native module".into(),
            });
        }
        cursor = cursor.checked_add(function.bytes.len()).ok_or_else(|| {
            EncodingError::UnsupportedFunctionShape {
                function: function.name.clone(),
                reason: "module text layout overflow".into(),
            }
        })?;
    }
    for (caller_index, patches) in call_patches.iter().enumerate() {
        let caller_name = functions[caller_index].name.clone();
        let caller_base = offsets[&caller_name];
        for patch in patches {
            let target_base = *offsets.get(&patch.target).ok_or_else(|| {
                EncodingError::UnsupportedFunctionShape {
                    function: caller_name.clone(),
                    reason: format!("unresolved local call target '{}'", patch.target),
                }
            })?;
            match patch.kind {
                CallPatchKind::X86Rel32 => {
                    if architecture != Architecture::X86_64 {
                        return Err(EncodingError::TargetMismatch);
                    }
                    let place = caller_base.checked_add(patch.offset).ok_or_else(|| {
                        EncodingError::UnsupportedFunctionShape {
                            function: caller_name.clone(),
                            reason: "call relocation offset overflow".into(),
                        }
                    })?;
                    let next = place.checked_add(4).ok_or_else(|| {
                        EncodingError::UnsupportedFunctionShape {
                            function: caller_name.clone(),
                            reason: "call relocation offset overflow".into(),
                        }
                    })?;
                    let displacement = i64::try_from(target_base)
                        .ok()
                        .and_then(|target| {
                            i64::try_from(next)
                                .ok()
                                .and_then(|next| target.checked_sub(next))
                        })
                        .and_then(|value| i32::try_from(value).ok())
                        .ok_or_else(|| EncodingError::UnsupportedFunctionShape {
                            function: caller_name.clone(),
                            reason: "x86-64 direct call target is out of rel32 range".into(),
                        })?;
                    let end = patch.offset.checked_add(4).ok_or_else(|| {
                        EncodingError::UnsupportedFunctionShape {
                            function: caller_name.clone(),
                            reason: "call relocation field overflow".into(),
                        }
                    })?;
                    let bytes = functions[caller_index]
                        .bytes
                        .get_mut(patch.offset..end)
                        .ok_or_else(|| EncodingError::UnsupportedFunctionShape {
                            function: caller_name.clone(),
                            reason: "call relocation field is outside function bytes".into(),
                        })?;
                    bytes.copy_from_slice(&displacement.to_le_bytes());
                }
                CallPatchKind::Aarch64Imm26 => {
                    if architecture != Architecture::Aarch64 {
                        return Err(EncodingError::TargetMismatch);
                    }
                    let place = caller_base.checked_add(patch.offset).ok_or_else(|| {
                        EncodingError::UnsupportedFunctionShape {
                            function: caller_name.clone(),
                            reason: "call relocation offset overflow".into(),
                        }
                    })?;
                    let delta = i64::try_from(target_base)
                        .ok()
                        .and_then(|target| {
                            i64::try_from(place)
                                .ok()
                                .and_then(|place| target.checked_sub(place))
                        })
                        .ok_or_else(|| EncodingError::UnsupportedFunctionShape {
                            function: caller_name.clone(),
                            reason: "AArch64 call displacement overflow".into(),
                        })?;
                    if delta % 4 != 0 {
                        return Err(EncodingError::InvalidBranchAlignment {
                            function: caller_name.clone(),
                        });
                    }
                    let immediate = delta / 4;
                    if !(-(1_i64 << 25)..(1_i64 << 25)).contains(&immediate) {
                        return Err(EncodingError::UnsupportedFunctionShape {
                            function: caller_name.clone(),
                            reason: "AArch64 direct call target is out of imm26 range".into(),
                        });
                    }
                    let end = patch.offset.checked_add(4).ok_or_else(|| {
                        EncodingError::UnsupportedFunctionShape {
                            function: caller_name.clone(),
                            reason: "call relocation field overflow".into(),
                        }
                    })?;
                    let bytes = functions[caller_index]
                        .bytes
                        .get_mut(patch.offset..end)
                        .ok_or_else(|| EncodingError::UnsupportedFunctionShape {
                            function: caller_name.clone(),
                            reason: "call relocation field is outside function bytes".into(),
                        })?;
                    let word = u32::from_le_bytes(bytes.try_into().expect("four-byte instruction"));
                    bytes.copy_from_slice(
                        &((word & 0xFC00_0000) | ((immediate as i32 as u32) & 0x03FF_FFFF))
                            .to_le_bytes(),
                    );
                }
            }
        }
    }
    Ok(())
}

/// Encodes verified MIR into a deliberately bounded native subset: scalar integer/bool
/// calls using ABI registers and stack slots, entry parameters, intra-function CFG branches,
/// spill/reload expansion and callee-saved frames. Non-entry block arguments, external calls,
/// and unsupported numeric domains fail closed.
pub fn encode_leaf_program(
    selected: &SelectedProgram,
    allocated: &AllocatedProgram,
    target: &TargetSpec,
) -> Result<EncodedProgram, EncodingError> {
    target.validate().map_err(EncodingError::InvalidTarget)?;
    if selected.architecture != target.architecture
        || allocated.architecture != target.architecture
        || selected.target_triple != target.triple
        || allocated.target_triple != target.triple
        || selected.functions.len() != allocated.functions.len()
    {
        return Err(EncodingError::TargetMismatch);
    }
    let frames = plan_stack_frames(allocated, target).map_err(EncodingError::Frame)?;
    let signatures = selected
        .functions
        .iter()
        .map(|function| (function.name.clone(), function.signature.clone()))
        .collect::<HashMap<_, _>>();
    if signatures.len() != selected.functions.len() {
        return Err(EncodingError::UnsupportedFunctionShape {
            function: "<module>".into(),
            reason: "duplicate function symbols in selected program".into(),
        });
    }
    let mut functions = Vec::with_capacity(selected.functions.len());
    let mut call_patches = Vec::with_capacity(selected.functions.len());
    for ((function, allocation), frame) in selected
        .functions
        .iter()
        .zip(&allocated.functions)
        .zip(&frames)
    {
        let (encoded, patches) = encode_function(
            function,
            allocation,
            frame,
            target.architecture,
            &signatures,
        )?;
        functions.push(encoded);
        call_patches.push(patches);
    }
    patch_local_calls(&mut functions, &call_patches, target.architecture)?;
    Ok(EncodedProgram {
        target_triple: target.triple.clone(),
        architecture: target.architecture,
        functions,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendCompileError {
    Selection(SelectionError),
    Allocation(AllocationError),
    Encoding(EncodingError),
}

/// End-to-end experimental leaf compilation: verified MIR → Aflyx LIR/selection
/// → Aflyx register allocation → Aflyx machine bytes. No external code generator.
pub fn compile_mir_leaf(
    mir: &MirProgram,
    target: &TargetSpec,
) -> Result<EncodedProgram, BackendCompileError> {
    let selected = select_verified(mir, target).map_err(BackendCompileError::Selection)?;
    let allocated = allocate_registers(&selected).map_err(BackendCompileError::Allocation)?;
    encode_leaf_program(&selected, &allocated, target).map_err(BackendCompileError::Encoding)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::lir::{LirBlockId, LirSignature};
    use crate::backend::regalloc::FunctionAllocation;
    use crate::backend::select::{
        SelectedBlock, SelectedInstruction, SelectedOperand, SelectedTerminator,
    };
    use crate::numeric::{NumericContract, NumericType};
    use std::collections::HashMap;

    fn function(
        architecture: Architecture,
        overflow: OverflowMode,
    ) -> (SelectedProgram, AllocatedProgram) {
        let (load, add, ret) = match architecture {
            Architecture::X86_64 => (
                TargetOpcode::X86_64(X86Opcode::LoadSigned),
                TargetOpcode::X86_64(X86Opcode::Add),
                TargetOpcode::X86_64(X86Opcode::Return),
            ),
            Architecture::Aarch64 => (
                TargetOpcode::Aarch64(Aarch64Opcode::LoadSigned),
                TargetOpcode::Aarch64(Aarch64Opcode::Add),
                TargetOpcode::Aarch64(Aarch64Opcode::Return),
            ),
        };
        let ty = LirType::Integer {
            bits: 64,
            signed: true,
        };
        let instructions = vec![
            SelectedInstruction {
                result: LirValueId(0),
                ty,
                opcode: load,
                operands: vec![SelectedOperand::SignedImmediate(2)],
                numeric_contract: None,
                source: crate::Span::new(0, 1),
            },
            SelectedInstruction {
                result: LirValueId(1),
                ty,
                opcode: load,
                operands: vec![SelectedOperand::SignedImmediate(3)],
                numeric_contract: None,
                source: crate::Span::new(2, 3),
            },
            SelectedInstruction {
                result: LirValueId(2),
                ty,
                opcode: add,
                operands: vec![
                    SelectedOperand::Value(LirValueId(0)),
                    SelectedOperand::Value(LirValueId(1)),
                ],
                numeric_contract: Some(NumericContract {
                    overflow,
                    ..NumericContract::checked(NumericType::I64)
                }),
                source: crate::Span::new(0, 3),
            },
        ];
        let name = "sum".to_owned();
        let selected = SelectedProgram {
            target_triple: match architecture {
                Architecture::X86_64 => "x86_64-unknown-linux-gnu",
                Architecture::Aarch64 => "aarch64-linux-android",
            }
            .into(),
            architecture,
            functions: vec![SelectedFunction {
                name: name.clone(),
                signature: LirSignature {
                    parameters: Vec::new(),
                    result: LirType::Bool,
                },
                entry: LirBlockId(0),
                blocks: vec![SelectedBlock {
                    id: LirBlockId(0),
                    parameters: Vec::new(),
                    instructions,
                    terminator: SelectedTerminator::Return {
                        opcode: ret,
                        value: Some(LirValueId(2)),
                    },
                }],
                contracts: Vec::new(),
            }],
        };
        let locations = match architecture {
            Architecture::X86_64 => HashMap::from([
                (LirValueId(0), Location::Register("rax")),
                (LirValueId(1), Location::Register("rcx")),
                (LirValueId(2), Location::Register("rdx")),
            ]),
            Architecture::Aarch64 => HashMap::from([
                (LirValueId(0), Location::Register("x1")),
                (LirValueId(1), Location::Register("x2")),
                (LirValueId(2), Location::Register("x3")),
            ]),
        };
        let allocated = AllocatedProgram {
            target_triple: selected.target_triple.clone(),
            architecture,
            functions: vec![FunctionAllocation {
                function: name,
                locations,
                callee_saved_used: Vec::new(),
                spill_slots: 0,
                live_in: HashMap::new(),
                live_out: HashMap::new(),
            }],
        };
        (selected, allocated)
    }

    #[test]
    fn rejects_small_integer_immediates_outside_declared_width() {
        let x86_alloc = FunctionAllocation {
            function: "load".into(),
            locations: HashMap::from([(LirValueId(0), Location::Register("rax"))]),
            callee_saved_used: Vec::new(),
            spill_slots: 0,
            live_in: HashMap::new(),
            live_out: HashMap::new(),
        };
        let signed = SelectedInstruction {
            result: LirValueId(0),
            ty: LirType::Integer {
                bits: 8,
                signed: true,
            },
            opcode: TargetOpcode::X86_64(X86Opcode::LoadSigned),
            operands: vec![SelectedOperand::SignedImmediate(128)],
            numeric_contract: None,
            source: crate::Span::new(0, 1),
        };
        assert!(matches!(
            encode_x86_instruction("load", &signed, &x86_alloc),
            Err(EncodingError::ImmediateOutOfRange { .. })
        ));
        let unsigned = SelectedInstruction {
            ty: LirType::Integer {
                bits: 8,
                signed: false,
            },
            opcode: TargetOpcode::X86_64(X86Opcode::LoadUnsigned),
            operands: vec![SelectedOperand::UnsignedImmediate(256)],
            ..signed.clone()
        };
        assert!(matches!(
            encode_x86_instruction("load", &unsigned, &x86_alloc),
            Err(EncodingError::ImmediateOutOfRange { .. })
        ));

        let arm_alloc = FunctionAllocation {
            function: "load".into(),
            locations: HashMap::from([(LirValueId(0), Location::Register("x0"))]),
            callee_saved_used: Vec::new(),
            spill_slots: 0,
            live_in: HashMap::new(),
            live_out: HashMap::new(),
        };
        let arm_signed = SelectedInstruction {
            opcode: TargetOpcode::Aarch64(Aarch64Opcode::LoadSigned),
            ..signed
        };
        assert!(matches!(
            encode_arm_instruction("load", &arm_signed, &arm_alloc),
            Err(EncodingError::ImmediateOutOfRange { .. })
        ));
        let arm_unsigned = SelectedInstruction {
            opcode: TargetOpcode::Aarch64(Aarch64Opcode::LoadUnsigned),
            ..unsigned
        };
        assert!(matches!(
            encode_arm_instruction("load", &arm_unsigned, &arm_alloc),
            Err(EncodingError::ImmediateOutOfRange { .. })
        ));
    }

    #[test]
    fn integer_extension_encodes_correct_signedness_on_both_targets() {
        let x86_alloc = FunctionAllocation {
            function: "cast".into(),
            locations: HashMap::from([
                (LirValueId(0), Location::Register("rax")),
                (LirValueId(1), Location::Register("rcx")),
            ]),
            callee_saved_used: Vec::new(),
            spill_slots: 0,
            live_in: HashMap::new(),
            live_out: HashMap::new(),
        };
        let signed = SelectedInstruction {
            result: LirValueId(1),
            ty: LirType::Numeric(NumericType::I64),
            opcode: TargetOpcode::X86_64(X86Opcode::SignExtend32),
            operands: vec![SelectedOperand::Value(LirValueId(0))],
            numeric_contract: Some(NumericContract::checked(NumericType::I64)),
            source: crate::Span::new(0, 1),
        };
        let x86_signed_bytes =
            encode_x86_instruction("cast", &signed, &x86_alloc).expect("x86 sign extension");
        assert_eq!(x86_signed_bytes.as_slice(), &[0x48, 0x63, 0xC8]);

        let arm_alloc = FunctionAllocation {
            function: "cast".into(),
            locations: HashMap::from([
                (LirValueId(0), Location::Register("x1")),
                (LirValueId(1), Location::Register("x3")),
            ]),
            callee_saved_used: Vec::new(),
            spill_slots: 0,
            live_in: HashMap::new(),
            live_out: HashMap::new(),
        };
        let arm_signed = SelectedInstruction {
            opcode: TargetOpcode::Aarch64(Aarch64Opcode::SignExtend32),
            ..signed.clone()
        };
        let arm_signed_bytes =
            encode_arm_instruction("cast", &arm_signed, &arm_alloc).expect("arm sign extension");
        assert_eq!(arm_signed_bytes.as_slice(), &[0x23, 0x7C, 0x40, 0x93]);
        let unsigned = SelectedInstruction {
            opcode: TargetOpcode::X86_64(X86Opcode::ZeroExtend32),
            ..signed.clone()
        };
        let x86_unsigned_bytes =
            encode_x86_instruction("cast", &unsigned, &x86_alloc).expect("x86 zero extension");
        assert_eq!(x86_unsigned_bytes.as_slice(), &[0x8B, 0xC8]);
        let arm_unsigned = SelectedInstruction {
            opcode: TargetOpcode::Aarch64(Aarch64Opcode::ZeroExtend32),
            ..signed
        };
        let arm_unsigned_bytes =
            encode_arm_instruction("cast", &arm_unsigned, &arm_alloc).expect("arm zero extension");
        assert_eq!(arm_unsigned_bytes.as_slice(), &[0x23, 0x7C, 0x40, 0xD3]);
    }

    #[test]
    fn integer_extension_encodes_all_supported_source_widths() {
        let x86_alloc = FunctionAllocation {
            function: "cast".into(),
            locations: HashMap::from([
                (LirValueId(0), Location::Register("rax")),
                (LirValueId(1), Location::Register("rcx")),
            ]),
            callee_saved_used: Vec::new(),
            spill_slots: 0,
            live_in: HashMap::new(),
            live_out: HashMap::new(),
        };
        let base = SelectedInstruction {
            result: LirValueId(1),
            ty: LirType::Numeric(NumericType::I64),
            opcode: TargetOpcode::X86_64(X86Opcode::SignExtend32),
            operands: vec![SelectedOperand::Value(LirValueId(0))],
            numeric_contract: Some(NumericContract::checked(NumericType::I64)),
            source: crate::Span::new(0, 1),
        };
        for (opcode, expected) in [
            (X86Opcode::SignExtend8, vec![0x48, 0x0F, 0xBE, 0xC8]),
            (X86Opcode::SignExtend16, vec![0x48, 0x0F, 0xBF, 0xC8]),
            (X86Opcode::ZeroExtend8, vec![0x48, 0x0F, 0xB6, 0xC8]),
            (X86Opcode::ZeroExtend16, vec![0x48, 0x0F, 0xB7, 0xC8]),
        ] {
            let instruction = SelectedInstruction {
                opcode: TargetOpcode::X86_64(opcode),
                ..base.clone()
            };
            assert_eq!(
                encode_x86_instruction("cast", &instruction, &x86_alloc).expect("x86 extension"),
                expected
            );
        }

        let arm_alloc = FunctionAllocation {
            function: "cast".into(),
            locations: HashMap::from([
                (LirValueId(0), Location::Register("x1")),
                (LirValueId(1), Location::Register("x3")),
            ]),
            callee_saved_used: Vec::new(),
            spill_slots: 0,
            live_in: HashMap::new(),
            live_out: HashMap::new(),
        };
        for (opcode, expected) in [
            (Aarch64Opcode::SignExtend8, 0x93401C23_u32),
            (Aarch64Opcode::SignExtend16, 0x93403C23_u32),
            (Aarch64Opcode::ZeroExtend8, 0xD3401C23_u32),
            (Aarch64Opcode::ZeroExtend16, 0xD3403C23_u32),
        ] {
            let instruction = SelectedInstruction {
                opcode: TargetOpcode::Aarch64(opcode),
                ..base.clone()
            };
            assert_eq!(
                encode_arm_instruction("cast", &instruction, &arm_alloc).expect("AArch64 cast"),
                expected.to_le_bytes().to_vec()
            );
        }
    }

    #[test]
    fn exact_i32_and_u32_widening_compiles_for_both_leaf_targets() {
        use crate::mir::{
            BlockId, MirBlock, MirFunction, MirInstruction, MirOperation, MirProgram, MirSignature,
            MirTerminator, MirType, ValueId,
        };
        let i32 = MirType::Integer {
            bits: 32,
            signed: true,
        };
        let u32 = MirType::Integer {
            bits: 32,
            signed: false,
        };
        let i64 = MirType::Integer {
            bits: 64,
            signed: true,
        };
        let mir = MirProgram {
            functions: vec![MirFunction {
                name: "widen".into(),
                signature: MirSignature {
                    parameters: Vec::new(),
                    result: i64,
                },
                entry: BlockId(0),
                blocks: vec![MirBlock {
                    id: BlockId(0),
                    parameters: Vec::new(),
                    instructions: vec![
                        MirInstruction {
                            result: ValueId(0),
                            ty: i32,
                            operation: MirOperation::Integer(-7),
                            span: crate::Span::new(0, 1),
                        },
                        MirInstruction {
                            result: ValueId(1),
                            ty: i64,
                            operation: MirOperation::NumericCast {
                                operand: ValueId(0),
                                from: i32,
                                to: i64,
                                kind: crate::numeric::ConversionKind::Exact,
                                contract: NumericContract::checked(NumericType::I64),
                                resolution: None,
                            },
                            span: crate::Span::new(0, 2),
                        },
                        MirInstruction {
                            result: ValueId(2),
                            ty: u32,
                            operation: MirOperation::Natural(9),
                            span: crate::Span::new(3, 4),
                        },
                        MirInstruction {
                            result: ValueId(3),
                            ty: i64,
                            operation: MirOperation::NumericCast {
                                operand: ValueId(2),
                                from: u32,
                                to: i64,
                                kind: crate::numeric::ConversionKind::Exact,
                                contract: NumericContract::checked(NumericType::I64),
                                resolution: None,
                            },
                            span: crate::Span::new(3, 5),
                        },
                        MirInstruction {
                            result: ValueId(4),
                            ty: i64,
                            operation: MirOperation::Binary {
                                operator: "+".into(),
                                left: ValueId(1),
                                right: ValueId(3),
                                contract: Some(NumericContract::checked(NumericType::I64)),
                                resolution: None,
                                adjustments: Vec::new(),
                            },
                            span: crate::Span::new(0, 5),
                        },
                    ],
                    terminator: MirTerminator::Return(Some(ValueId(4))),
                }],
                contracts: Vec::new(),
            }],
        };
        let x86 = compile_mir_leaf(&mir, &TargetSpec::linux_x86_64()).expect("x86 leaf");
        let arm = compile_mir_leaf(
            &mir,
            &TargetSpec::android_aarch64(28).expect("Android target"),
        )
        .expect("AArch64 leaf");
        assert!(
            x86.functions[0]
                .bytes
                .windows(2)
                .any(|window| window == [0x48, 0x63]),
            "x86 output must contain MOVSXD"
        );
        assert!(
            x86.functions[0].bytes.contains(&0x8B),
            "x86 output must contain the 32-bit MOV zero-extension"
        );
        let arm_has = |base: u32| {
            arm.functions[0]
                .bytes
                .as_chunks::<4>()
                .0
                .iter()
                .any(|chunk| u32::from_le_bytes(*chunk) & 0xFFFF_FC00 == base)
        };
        assert!(arm_has(0x9340_7C00), "AArch64 output must contain SXTW");
        assert!(
            arm_has(0xD340_7C00),
            "AArch64 output must contain UBFM zero extension"
        );
    }

    #[test]
    fn x86_64_leaf_add_emits_machine_bytes_and_return_abi_move() {
        let (selected, allocated) = function(Architecture::X86_64, OverflowMode::Wrapping);
        let encoded = encode_leaf_program(&selected, &allocated, &TargetSpec::linux_x86_64())
            .expect("encode");
        assert_eq!(
            &encoded.functions[0].bytes[0..10],
            &[0x48, 0xB8, 2, 0, 0, 0, 0, 0, 0, 0]
        );
        assert!(
            encoded.functions[0]
                .bytes
                .ends_with(&[0x48, 0x89, 0xD0, 0xC3])
        );
    }

    #[test]
    fn aarch64_leaf_add_emits_machine_words() {
        let (selected, allocated) = function(Architecture::Aarch64, OverflowMode::Wrapping);
        let encoded = encode_leaf_program(
            &selected,
            &allocated,
            &TargetSpec::android_aarch64(28).expect("Android target"),
        )
        .expect("encode");
        assert_eq!(
            &encoded.functions[0].bytes[0..4],
            &0xD2800041_u32.to_le_bytes()
        );
        assert!(
            encoded.functions[0]
                .bytes
                .ends_with(&[0xE0, 0x03, 0x03, 0xAA, 0xC0, 0x03, 0x5F, 0xD6])
        );
    }

    #[test]
    fn checked_add_emits_overflow_trap_on_both_architectures() {
        let (x86, x86_alloc) = function(Architecture::X86_64, OverflowMode::Checked);
        let x86_bytes =
            encode_leaf_program(&x86, &x86_alloc, &TargetSpec::linux_x86_64()).expect("x86");
        assert!(
            x86_bytes.functions[0]
                .bytes
                .windows(4)
                .any(|window| window == [0x71, 0x02, 0x0F, 0x0B])
        );

        let (arm, arm_alloc) = function(Architecture::Aarch64, OverflowMode::Checked);
        let arm_bytes = encode_leaf_program(
            &arm,
            &arm_alloc,
            &TargetSpec::android_aarch64(28).expect("Android target"),
        )
        .expect("arm");
        let words: Vec<u32> = arm_bytes.functions[0]
            .bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|chunk| u32::from_le_bytes(*chunk))
            .collect();
        assert!(
            words
                .windows(2)
                .any(|pair| pair[0] == 0x54000047 && pair[1] == 0xD4200000)
        );
    }

    #[test]
    fn verified_mir_compiles_to_native_leaf_bytes_on_both_targets() {
        use crate::mir::{
            BlockId, MirBlock, MirFunction, MirInstruction, MirOperation, MirProgram, MirSignature,
            MirTerminator, MirType, ValueId,
        };
        let ty = MirType::Integer {
            bits: 64,
            signed: true,
        };
        let mir = MirProgram {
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
                            span: crate::Span::new(0, 2),
                        },
                        MirInstruction {
                            result: ValueId(1),
                            ty,
                            operation: MirOperation::Integer(22),
                            span: crate::Span::new(3, 5),
                        },
                        MirInstruction {
                            result: ValueId(2),
                            ty,
                            operation: MirOperation::Binary {
                                operator: "+".into(),
                                left: ValueId(0),
                                right: ValueId(1),
                                contract: Some(NumericContract::checked(NumericType::I64)),
                                resolution: None,
                                adjustments: Vec::new(),
                            },
                            span: crate::Span::new(0, 5),
                        },
                    ],
                    terminator: MirTerminator::Return(Some(ValueId(2))),
                }],
                contracts: Vec::new(),
            }],
        };
        let x86 =
            compile_mir_leaf(&mir, &TargetSpec::linux_x86_64()).expect("x86 leaf compilation");
        let arm = compile_mir_leaf(
            &mir,
            &TargetSpec::android_aarch64(28).expect("Android target"),
        )
        .expect("AArch64 leaf compilation");
        assert!(x86.functions[0].bytes.ends_with(&[0xC3]));
        assert!(arm.functions[0].bytes.ends_with(&[0xC0, 0x03, 0x5F, 0xD6]));
        assert!(
            x86.functions[0]
                .bytes
                .windows(4)
                .any(|window| window == [0x71, 0x02, 0x0F, 0x0B])
        );
    }

    fn branch_program(architecture: Architecture) -> (SelectedProgram, AllocatedProgram) {
        let (load_bool, branch, ret, condition_register) = match architecture {
            Architecture::X86_64 => (
                TargetOpcode::X86_64(X86Opcode::LoadBool),
                TargetOpcode::X86_64(X86Opcode::BranchNonZero),
                TargetOpcode::X86_64(X86Opcode::Return),
                "rax",
            ),
            Architecture::Aarch64 => (
                TargetOpcode::Aarch64(Aarch64Opcode::LoadBool),
                TargetOpcode::Aarch64(Aarch64Opcode::BranchNonZero),
                TargetOpcode::Aarch64(Aarch64Opcode::Return),
                "x1",
            ),
        };
        let name = "branch".to_owned();
        let selected = SelectedProgram {
            target_triple: match architecture {
                Architecture::X86_64 => "x86_64-unknown-linux-gnu",
                Architecture::Aarch64 => "aarch64-linux-android",
            }
            .into(),
            architecture,
            functions: vec![SelectedFunction {
                name: name.clone(),
                signature: LirSignature {
                    parameters: Vec::new(),
                    result: LirType::Unit,
                },
                entry: LirBlockId(0),
                blocks: vec![
                    SelectedBlock {
                        id: LirBlockId(0),
                        parameters: Vec::new(),
                        instructions: vec![SelectedInstruction {
                            result: LirValueId(0),
                            ty: LirType::Bool,
                            opcode: load_bool,
                            operands: vec![SelectedOperand::Boolean(true)],
                            numeric_contract: None,
                            source: crate::Span::new(0, 4),
                        }],
                        terminator: SelectedTerminator::Branch {
                            opcode: branch,
                            condition: LirValueId(0),
                            then_target: LirBlockId(1),
                            then_arguments: Vec::new(),
                            else_target: LirBlockId(2),
                            else_arguments: Vec::new(),
                        },
                    },
                    SelectedBlock {
                        id: LirBlockId(1),
                        parameters: Vec::new(),
                        instructions: Vec::new(),
                        terminator: SelectedTerminator::Return {
                            opcode: ret,
                            value: None,
                        },
                    },
                    SelectedBlock {
                        id: LirBlockId(2),
                        parameters: Vec::new(),
                        instructions: Vec::new(),
                        terminator: SelectedTerminator::Return {
                            opcode: ret,
                            value: None,
                        },
                    },
                ],
                contracts: Vec::new(),
            }],
        };
        let allocated = AllocatedProgram {
            target_triple: selected.target_triple.clone(),
            architecture,
            functions: vec![FunctionAllocation {
                function: name,
                locations: HashMap::from([(LirValueId(0), Location::Register(condition_register))]),
                callee_saved_used: Vec::new(),
                spill_slots: 0,
                live_in: HashMap::new(),
                live_out: HashMap::new(),
            }],
        };
        (selected, allocated)
    }

    #[test]
    fn branch_patching_resolves_x86_and_aarch64_targets() {
        let (x86, x86_alloc) = branch_program(Architecture::X86_64);
        let x86_bytes =
            encode_leaf_program(&x86, &x86_alloc, &TargetSpec::linux_x86_64()).expect("x86 branch");
        assert!(
            x86_bytes.functions[0]
                .bytes
                .windows(2)
                .any(|window| window == [0x0F, 0x85])
        );
        assert!(x86_bytes.functions[0].bytes.contains(&0xE9));
        assert!(x86_bytes.functions[0].bytes.ends_with(&[0xC3, 0xC3]));

        let (arm, arm_alloc) = branch_program(Architecture::Aarch64);
        let arm_bytes = encode_leaf_program(
            &arm,
            &arm_alloc,
            &TargetSpec::android_aarch64(28).expect("Android target"),
        )
        .expect("AArch64 branch");
        let words: Vec<u32> = arm_bytes.functions[0]
            .bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|chunk| u32::from_le_bytes(*chunk))
            .collect();
        assert_eq!(words[1], 0xB5000041); // CBNZ x1, then block
        assert_eq!(words[2], 0x14000002); // B else block
        assert_eq!(words[3], 0xD65F03C0);
        assert_eq!(words[4], 0xD65F03C0);
    }

    fn comparison_program(architecture: Architecture) -> (SelectedProgram, AllocatedProgram) {
        let (load, compare, ret, registers) = match architecture {
            Architecture::X86_64 => (
                TargetOpcode::X86_64(X86Opcode::LoadSigned),
                TargetOpcode::X86_64(X86Opcode::CompareLtSigned),
                TargetOpcode::X86_64(X86Opcode::Return),
                ["rax", "rcx", "rdx"],
            ),
            Architecture::Aarch64 => (
                TargetOpcode::Aarch64(Aarch64Opcode::LoadSigned),
                TargetOpcode::Aarch64(Aarch64Opcode::CompareLtSigned),
                TargetOpcode::Aarch64(Aarch64Opcode::Return),
                ["x1", "x2", "x3"],
            ),
        };
        let integer = LirType::Integer {
            bits: 64,
            signed: true,
        };
        let name = "less_than".to_owned();
        let selected = SelectedProgram {
            target_triple: match architecture {
                Architecture::X86_64 => "x86_64-unknown-linux-gnu",
                Architecture::Aarch64 => "aarch64-linux-android",
            }
            .into(),
            architecture,
            functions: vec![SelectedFunction {
                name: name.clone(),
                signature: LirSignature {
                    parameters: Vec::new(),
                    result: LirType::Bool,
                },
                entry: LirBlockId(0),
                blocks: vec![SelectedBlock {
                    id: LirBlockId(0),
                    parameters: Vec::new(),
                    instructions: vec![
                        SelectedInstruction {
                            result: LirValueId(0),
                            ty: integer,
                            opcode: load,
                            operands: vec![SelectedOperand::SignedImmediate(20)],
                            numeric_contract: None,
                            source: crate::Span::new(0, 2),
                        },
                        SelectedInstruction {
                            result: LirValueId(1),
                            ty: integer,
                            opcode: load,
                            operands: vec![SelectedOperand::SignedImmediate(22)],
                            numeric_contract: None,
                            source: crate::Span::new(3, 5),
                        },
                        SelectedInstruction {
                            result: LirValueId(2),
                            ty: LirType::Bool,
                            opcode: compare,
                            operands: vec![
                                SelectedOperand::Value(LirValueId(0)),
                                SelectedOperand::Value(LirValueId(1)),
                            ],
                            numeric_contract: None,
                            source: crate::Span::new(0, 5),
                        },
                    ],
                    terminator: SelectedTerminator::Return {
                        opcode: ret,
                        value: Some(LirValueId(2)),
                    },
                }],
                contracts: Vec::new(),
            }],
        };
        let allocated = AllocatedProgram {
            target_triple: selected.target_triple.clone(),
            architecture,
            functions: vec![FunctionAllocation {
                function: name,
                locations: HashMap::from([
                    (LirValueId(0), Location::Register(registers[0])),
                    (LirValueId(1), Location::Register(registers[1])),
                    (LirValueId(2), Location::Register(registers[2])),
                ]),
                callee_saved_used: Vec::new(),
                spill_slots: 0,
                live_in: HashMap::new(),
                live_out: HashMap::new(),
            }],
        };
        (selected, allocated)
    }

    #[test]
    fn integer_comparison_emits_boolean_on_both_architectures() {
        let (x86, x86_alloc) = comparison_program(Architecture::X86_64);
        let x86_bytes = encode_leaf_program(&x86, &x86_alloc, &TargetSpec::linux_x86_64())
            .expect("x86 compare");
        assert!(
            x86_bytes.functions[0]
                .bytes
                .windows(2)
                .any(|window| window == [0x0F, 0x9C])
        );
        assert!(
            x86_bytes.functions[0]
                .bytes
                .windows(3)
                .any(|window| window == [0x0F, 0xB6, 0xD2])
        );

        let (arm, arm_alloc) = comparison_program(Architecture::Aarch64);
        let arm_bytes = encode_leaf_program(
            &arm,
            &arm_alloc,
            &TargetSpec::android_aarch64(28).expect("Android target"),
        )
        .expect("AArch64 compare");
        let words: Vec<u32> = arm_bytes.functions[0]
            .bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|chunk| u32::from_le_bytes(*chunk))
            .collect();
        assert!(words.contains(&0xEB02003F));
        assert!(words.contains(&0x9A9FA7E3));
    }

    #[test]
    fn encoder_emits_spill_stores_and_reloads_on_both_targets() {
        for architecture in [Architecture::X86_64, Architecture::Aarch64] {
            let (selected, mut allocated) = function(architecture, OverflowMode::Wrapping);
            let allocation = &mut allocated.functions[0];
            allocation
                .locations
                .insert(LirValueId(0), Location::Spill { slot: 0 });
            allocation
                .locations
                .insert(LirValueId(1), Location::Spill { slot: 1 });
            allocation
                .locations
                .insert(LirValueId(2), Location::Spill { slot: 2 });
            allocation.spill_slots = 3;

            let target = match architecture {
                Architecture::X86_64 => TargetSpec::linux_x86_64(),
                Architecture::Aarch64 => TargetSpec::android_aarch64(28).expect("Android target"),
            };
            let encoded = encode_leaf_program(&selected, &allocated, &target)
                .expect("spilled leaf function must encode");
            let bytes = &encoded.functions[0].bytes;
            assert!(
                bytes.len() > 40,
                "spill frame and transfers must be emitted"
            );

            match architecture {
                Architecture::X86_64 => {
                    assert!(bytes.windows(2).any(|window| window == [0x4C, 0x8B]));
                    assert!(bytes.windows(2).any(|window| window == [0x4C, 0x89]));
                }
                Architecture::Aarch64 => {
                    let words = bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|chunk| u32::from_le_bytes(*chunk))
                        .collect::<Vec<_>>();
                    assert!(words.iter().any(|word| word & 0xFFC0_0000 == 0xF840_0000));
                    assert!(words.iter().any(|word| word & 0xFFC0_0000 == 0xF800_0000));
                }
            }
        }
    }

    #[test]
    fn x86_leaf_frame_saves_and_restores_callee_saved_registers() {
        let (selected, mut allocated) = function(Architecture::X86_64, OverflowMode::Wrapping);
        allocated.functions[0]
            .locations
            .insert(LirValueId(0), Location::Register("rbx"));
        allocated.functions[0].callee_saved_used = vec!["rbx"];
        let encoded = encode_leaf_program(&selected, &allocated, &TargetSpec::linux_x86_64())
            .expect("x86 frame encoding");
        let bytes = &encoded.functions[0].bytes;
        assert!(bytes.starts_with(&[0x55, 0x48, 0x89, 0xE5]));
        assert!(bytes.windows(3).any(|window| window == [0x48, 0x89, 0x9D]));
        assert!(bytes.windows(3).any(|window| window == [0x48, 0x8B, 0x9D]));
        assert!(bytes.ends_with(&[0x48, 0x89, 0xEC, 0x5D, 0xC3]));
    }

    #[test]
    fn aarch64_leaf_frame_saves_and_restores_callee_saved_registers() {
        let (selected, mut allocated) = function(Architecture::Aarch64, OverflowMode::Wrapping);
        allocated.functions[0]
            .locations
            .insert(LirValueId(0), Location::Register("x19"));
        allocated.functions[0].callee_saved_used = vec!["x19"];
        let encoded = encode_leaf_program(
            &selected,
            &allocated,
            &TargetSpec::android_aarch64(28).expect("Android target"),
        )
        .expect("AArch64 frame encoding");
        let words: Vec<u32> = encoded.functions[0]
            .bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|chunk| u32::from_le_bytes(*chunk))
            .collect();
        assert_eq!(words[0], 0xA9BF7BFD); // save FP/LR
        assert_eq!(words[1], 0x910003FD); // establish FP
        assert_eq!(words[2], 0xD10043FF); // allocate aligned 16-byte frame
        assert!(words.contains(&0xF81F83B3)); // stur x19, [x29, #-8]
        assert!(words.contains(&0xF85F83B3)); // ldur x19, [x29, #-8]
        assert_eq!(
            &words[words.len() - 3..],
            &[0x910043FF, 0xA8C17BFD, 0xD65F03C0]
        );
    }
    fn call_program(architecture: Architecture) -> SelectedProgram {
        let ty = LirType::Integer {
            bits: 64,
            signed: true,
        };
        let (load, call, ret) = match architecture {
            Architecture::X86_64 => (
                TargetOpcode::X86_64(X86Opcode::LoadSigned),
                TargetOpcode::X86_64(X86Opcode::Call),
                TargetOpcode::X86_64(X86Opcode::Return),
            ),
            Architecture::Aarch64 => (
                TargetOpcode::Aarch64(Aarch64Opcode::LoadSigned),
                TargetOpcode::Aarch64(Aarch64Opcode::Call),
                TargetOpcode::Aarch64(Aarch64Opcode::Return),
            ),
        };
        SelectedProgram {
            target_triple: match architecture {
                Architecture::X86_64 => "x86_64-unknown-linux-gnu",
                Architecture::Aarch64 => "aarch64-linux-android",
            }
            .into(),
            architecture,
            functions: vec![
                SelectedFunction {
                    name: "caller".into(),
                    signature: LirSignature {
                        parameters: Vec::new(),
                        result: ty,
                    },
                    entry: LirBlockId(0),
                    blocks: vec![SelectedBlock {
                        id: LirBlockId(0),
                        parameters: Vec::new(),
                        instructions: vec![
                            SelectedInstruction {
                                result: LirValueId(0),
                                ty,
                                opcode: load,
                                operands: vec![SelectedOperand::SignedImmediate(41)],
                                numeric_contract: None,
                                source: crate::Span::new(0, 1),
                            },
                            SelectedInstruction {
                                result: LirValueId(1),
                                ty,
                                opcode: call,
                                operands: vec![
                                    SelectedOperand::Symbol("callee".into()),
                                    SelectedOperand::Value(LirValueId(0)),
                                ],
                                numeric_contract: None,
                                source: crate::Span::new(1, 2),
                            },
                        ],
                        terminator: SelectedTerminator::Return {
                            opcode: ret,
                            value: Some(LirValueId(1)),
                        },
                    }],
                    contracts: Vec::new(),
                },
                SelectedFunction {
                    name: "callee".into(),
                    signature: LirSignature {
                        parameters: vec![ty],
                        result: ty,
                    },
                    entry: LirBlockId(0),
                    blocks: vec![SelectedBlock {
                        id: LirBlockId(0),
                        parameters: vec![(LirValueId(0), ty)],
                        instructions: Vec::new(),
                        terminator: SelectedTerminator::Return {
                            opcode: ret,
                            value: Some(LirValueId(0)),
                        },
                    }],
                    contracts: Vec::new(),
                },
            ],
        }
    }

    #[test]
    fn scalar_function_calls_and_entry_parameters_encode_for_both_abis() {
        for architecture in [Architecture::X86_64, Architecture::Aarch64] {
            let selected = call_program(architecture);
            let allocated = allocate_registers(&selected).expect("register allocation");
            let target = match architecture {
                Architecture::X86_64 => TargetSpec::linux_x86_64(),
                Architecture::Aarch64 => TargetSpec::android_aarch64(28).expect("Android target"),
            };
            let encoded =
                encode_leaf_program(&selected, &allocated, &target).expect("scalar call lowering");
            assert_eq!(encoded.functions.len(), 2);
            let caller = &encoded.functions[0].bytes;
            let callee = &encoded.functions[1].bytes;
            match architecture {
                Architecture::X86_64 => {
                    assert!(
                        caller.starts_with(&[0x55, 0x48, 0x89, 0xE5]),
                        "calls require an aligned frame"
                    );
                    let call = caller
                        .iter()
                        .position(|byte| *byte == 0xE8)
                        .expect("direct CALL rel32");
                    let displacement =
                        i32::from_le_bytes(caller[call + 1..call + 5].try_into().expect("rel32"));
                    let target_offset = (caller.len() + 15) & !15;
                    assert_eq!(
                        i64::from(displacement),
                        target_offset as i64 - (call + 5) as i64
                    );
                    assert!(
                        callee.windows(3).any(|window| window == [0x48, 0x89, 0xF8]),
                        "entry parameter rdi must be moved to its allocated register"
                    );
                }
                Architecture::Aarch64 => {
                    let prologue = u32::from_le_bytes(caller[0..4].try_into().expect("prologue"));
                    assert_eq!(
                        prologue, 0xA9BF7BFD,
                        "calls must preserve LR in the frame record"
                    );
                    let call = caller
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .position(|chunk| u32::from_le_bytes(*chunk) & 0xFC00_0000 == 0x9400_0000)
                        .expect("BL imm26");
                    let word = u32::from_le_bytes(
                        caller[call * 4..call * 4 + 4].try_into().expect("BL word"),
                    );
                    let target_offset = (caller.len() + 15) & !15;
                    let immediate = (word & 0x03FF_FFFF) as i32;
                    let signed = (immediate << 6) >> 6;
                    assert_eq!(
                        i64::from(signed) * 4,
                        target_offset as i64 - (call * 4) as i64
                    );
                    let first = u32::from_le_bytes(callee[0..4].try_into().expect("entry move"));
                    assert_eq!(
                        first, 0xAA0003E8,
                        "entry parameter x0 must be moved into allocated x8"
                    );
                }
            }
        }
    }

    #[test]
    fn critical_branch_edge_with_block_parameters_is_split_and_patched() {
        for architecture in [Architecture::X86_64, Architecture::Aarch64] {
            let (mut selected, mut allocated) = branch_program(architecture);
            let integer = LirType::Integer {
                bits: 64,
                signed: true,
            };
            let (load, compare, jump, first_register, second_register, result_register) =
                match architecture {
                    Architecture::X86_64 => (
                        TargetOpcode::X86_64(X86Opcode::LoadSigned),
                        TargetOpcode::X86_64(X86Opcode::CompareEq),
                        TargetOpcode::X86_64(X86Opcode::Jump),
                        "rbx",
                        "r12",
                        "rax",
                    ),
                    Architecture::Aarch64 => (
                        TargetOpcode::Aarch64(Aarch64Opcode::LoadSigned),
                        TargetOpcode::Aarch64(Aarch64Opcode::CompareEq),
                        TargetOpcode::Aarch64(Aarch64Opcode::Jump),
                        "x19",
                        "x20",
                        "x0",
                    ),
                };
            let function = &mut selected.functions[0];
            function.signature.result = LirType::Bool;
            function.blocks[0].instructions.extend([
                SelectedInstruction {
                    result: LirValueId(1),
                    ty: integer,
                    opcode: load,
                    operands: vec![SelectedOperand::SignedImmediate(11)],
                    numeric_contract: None,
                    source: crate::Span::new(5, 6),
                },
                SelectedInstruction {
                    result: LirValueId(2),
                    ty: integer,
                    opcode: load,
                    operands: vec![SelectedOperand::SignedImmediate(22)],
                    numeric_contract: None,
                    source: crate::Span::new(7, 8),
                },
            ]);
            if let SelectedTerminator::Branch {
                then_target,
                then_arguments,
                else_target,
                ..
            } = &mut function.blocks[0].terminator
            {
                *then_target = LirBlockId(2);
                *then_arguments = vec![LirValueId(2), LirValueId(1)];
                *else_target = LirBlockId(1);
            } else {
                panic!("branch_program must contain a branch terminator");
            }
            function.blocks[1].terminator = SelectedTerminator::Jump {
                opcode: jump,
                target: LirBlockId(2),
                arguments: vec![LirValueId(1), LirValueId(2)],
            };
            function.blocks[2].parameters =
                vec![(LirValueId(3), integer), (LirValueId(4), integer)];
            function.blocks[2].instructions = vec![SelectedInstruction {
                result: LirValueId(5),
                ty: LirType::Bool,
                opcode: compare,
                operands: vec![
                    SelectedOperand::Value(LirValueId(3)),
                    SelectedOperand::Value(LirValueId(4)),
                ],
                numeric_contract: None,
                source: crate::Span::new(9, 10),
            }];
            function.blocks[2].terminator = SelectedTerminator::Return {
                opcode: match architecture {
                    Architecture::X86_64 => TargetOpcode::X86_64(X86Opcode::Return),
                    Architecture::Aarch64 => TargetOpcode::Aarch64(Aarch64Opcode::Return),
                },
                value: Some(LirValueId(5)),
            };

            let allocation = &mut allocated.functions[0];
            allocation.locations.extend([
                (LirValueId(1), Location::Register(first_register)),
                (LirValueId(2), Location::Register(second_register)),
                (LirValueId(3), Location::Register(first_register)),
                (LirValueId(4), Location::Register(second_register)),
                (LirValueId(5), Location::Register(result_register)),
            ]);
            allocation.callee_saved_used = vec![first_register, second_register];

            let target = match architecture {
                Architecture::X86_64 => TargetSpec::linux_x86_64(),
                Architecture::Aarch64 => TargetSpec::android_aarch64(28).expect("Android target"),
            };
            let encoded = encode_leaf_program(&selected, &allocated, &target)
                .expect("critical edge must be split into a patched edge stub");
            let bytes = &encoded.functions[0].bytes;
            match architecture {
                Architecture::X86_64 => {
                    assert!(bytes.windows(2).any(|window| window == [0x0F, 0x85]));
                    assert!(
                        bytes.iter().filter(|byte| **byte == 0xE9).count() >= 4,
                        "branch, predecessor jump and both edge stubs must be patched"
                    );
                }
                Architecture::Aarch64 => {
                    let words = bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|word| u32::from_le_bytes(*word))
                        .collect::<Vec<_>>();
                    assert!(
                        words
                            .iter()
                            .filter(|word| **word & 0xFC00_0000 == 0x1400_0000)
                            .count()
                            >= 4,
                        "branch, predecessor jump and both edge stubs must be patched"
                    );
                }
            }
        }
    }

    fn block_parameter_swap_program(
        architecture: Architecture,
    ) -> (SelectedProgram, AllocatedProgram) {
        let ty = LirType::Integer {
            bits: 64,
            signed: true,
        };
        let (load, compare, ret, first_register, second_register, result_register) =
            match architecture {
                Architecture::X86_64 => (
                    TargetOpcode::X86_64(X86Opcode::LoadSigned),
                    TargetOpcode::X86_64(X86Opcode::CompareEq),
                    TargetOpcode::X86_64(X86Opcode::Return),
                    "rbx",
                    "r12",
                    "rax",
                ),
                Architecture::Aarch64 => (
                    TargetOpcode::Aarch64(Aarch64Opcode::LoadSigned),
                    TargetOpcode::Aarch64(Aarch64Opcode::CompareEq),
                    TargetOpcode::Aarch64(Aarch64Opcode::Return),
                    "x19",
                    "x20",
                    "x0",
                ),
            };
        let name = "block_parameter_swap".to_owned();
        let target_triple = match architecture {
            Architecture::X86_64 => "x86_64-unknown-linux-gnu",
            Architecture::Aarch64 => "aarch64-linux-android",
        }
        .to_owned();
        let selected = SelectedProgram {
            target_triple: target_triple.clone(),
            architecture,
            functions: vec![SelectedFunction {
                name: name.clone(),
                signature: LirSignature {
                    parameters: Vec::new(),
                    result: LirType::Bool,
                },
                entry: LirBlockId(0),
                blocks: vec![
                    SelectedBlock {
                        id: LirBlockId(0),
                        parameters: Vec::new(),
                        instructions: vec![
                            SelectedInstruction {
                                result: LirValueId(0),
                                ty,
                                opcode: load,
                                operands: vec![SelectedOperand::SignedImmediate(11)],
                                numeric_contract: None,
                                source: crate::Span::new(0, 1),
                            },
                            SelectedInstruction {
                                result: LirValueId(1),
                                ty,
                                opcode: load,
                                operands: vec![SelectedOperand::SignedImmediate(22)],
                                numeric_contract: None,
                                source: crate::Span::new(2, 3),
                            },
                        ],
                        terminator: SelectedTerminator::Jump {
                            opcode: match architecture {
                                Architecture::X86_64 => TargetOpcode::X86_64(X86Opcode::Jump),
                                Architecture::Aarch64 => TargetOpcode::Aarch64(Aarch64Opcode::Jump),
                            },
                            target: LirBlockId(1),
                            arguments: vec![LirValueId(1), LirValueId(0)],
                        },
                    },
                    SelectedBlock {
                        id: LirBlockId(1),
                        parameters: vec![(LirValueId(2), ty), (LirValueId(3), ty)],
                        instructions: vec![SelectedInstruction {
                            result: LirValueId(4),
                            ty: LirType::Bool,
                            opcode: compare,
                            operands: vec![
                                SelectedOperand::Value(LirValueId(2)),
                                SelectedOperand::Value(LirValueId(3)),
                            ],
                            numeric_contract: None,
                            source: crate::Span::new(4, 5),
                        }],
                        terminator: SelectedTerminator::Return {
                            opcode: ret,
                            value: Some(LirValueId(4)),
                        },
                    },
                ],
                contracts: Vec::new(),
            }],
        };
        let allocated = AllocatedProgram {
            target_triple,
            architecture,
            functions: vec![FunctionAllocation {
                function: name,
                locations: HashMap::from([
                    (LirValueId(0), Location::Register(first_register)),
                    (LirValueId(1), Location::Register(second_register)),
                    (LirValueId(2), Location::Register(first_register)),
                    (LirValueId(3), Location::Register(second_register)),
                    (LirValueId(4), Location::Register(result_register)),
                ]),
                callee_saved_used: vec![first_register, second_register],
                spill_slots: 0,
                live_in: HashMap::new(),
                live_out: HashMap::new(),
            }],
        };
        (selected, allocated)
    }

    #[test]
    fn non_entry_block_parameters_lower_through_cycle_safe_edge_stubs() {
        for architecture in [Architecture::X86_64, Architecture::Aarch64] {
            let (selected, allocated) = block_parameter_swap_program(architecture);
            let target = match architecture {
                Architecture::X86_64 => TargetSpec::linux_x86_64(),
                Architecture::Aarch64 => TargetSpec::android_aarch64(28).expect("Android target"),
            };
            let encoded = encode_leaf_program(&selected, &allocated, &target)
                .expect("block parameters must lower through a parallel-copy edge stub");
            let bytes = &encoded.functions[0].bytes;
            assert!(
                bytes.len() > 40,
                "frame, cycle resolution and edge stub are emitted"
            );
            match architecture {
                Architecture::X86_64 => {
                    assert!(
                        bytes.contains(&0xE9),
                        "edge stub must be reached by a patched JMP"
                    );
                    assert!(
                        bytes.windows(3).any(|window| window == [0x4D, 0x89, 0xE2]),
                        "the old r12 value must be saved in the reserved r10 scratch"
                    );
                    assert!(
                        bytes.windows(3).any(|window| window == [0x4C, 0x89, 0xD3]),
                        "the saved value must be copied back into rbx"
                    );
                }
                Architecture::Aarch64 => {
                    let words = bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|word| u32::from_le_bytes(*word))
                        .collect::<Vec<_>>();
                    assert!(
                        words.iter().any(|word| word & 0xFC00_0000 == 0x1400_0000),
                        "edge stub must contain a patched B"
                    );
                    assert!(
                        words.contains(&0xAA1403EF),
                        "the old x20 value must be saved in the reserved x15 scratch"
                    );
                    assert!(
                        words.contains(&0xAA0F03F3),
                        "the saved value must be copied back into x19"
                    );
                }
            }
        }
    }

    #[test]
    fn block_parameter_parallel_copy_cycles_support_spilled_locations() {
        for architecture in [Architecture::X86_64, Architecture::Aarch64] {
            let (selected, mut allocated) = block_parameter_swap_program(architecture);
            let allocation = &mut allocated.functions[0];
            allocation
                .locations
                .insert(LirValueId(0), Location::Spill { slot: 0 });
            allocation
                .locations
                .insert(LirValueId(1), Location::Spill { slot: 1 });
            allocation
                .locations
                .insert(LirValueId(2), Location::Spill { slot: 0 });
            allocation
                .locations
                .insert(LirValueId(3), Location::Spill { slot: 1 });
            allocation.callee_saved_used.clear();
            allocation.spill_slots = 2;

            let target = match architecture {
                Architecture::X86_64 => TargetSpec::linux_x86_64(),
                Architecture::Aarch64 => TargetSpec::android_aarch64(28).expect("Android target"),
            };
            let encoded = encode_leaf_program(&selected, &allocated, &target)
                .expect("spilled block parameters must lower through a parallel-copy cycle");
            let bytes = &encoded.functions[0].bytes;
            match architecture {
                Architecture::X86_64 => {
                    assert!(bytes.windows(2).any(|window| window == [0x4C, 0x8B]));
                    assert!(bytes.windows(2).any(|window| window == [0x4C, 0x89]));
                }
                Architecture::Aarch64 => {
                    let words = bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|word| u32::from_le_bytes(*word))
                        .collect::<Vec<_>>();
                    assert!(words.iter().any(|word| word & 0xFFC0_0000 == 0xF840_0000));
                    assert!(words.iter().any(|word| word & 0xFFC0_0000 == 0xF800_0000));
                }
            }
        }
    }

    #[test]
    fn branch_edges_with_block_parameters_use_distinct_parallel_copy_stubs() {
        for architecture in [Architecture::X86_64, Architecture::Aarch64] {
            let (mut selected, mut allocated) = branch_program(architecture);
            let integer = LirType::Integer {
                bits: 64,
                signed: true,
            };
            let (load, first_register, second_register) = match architecture {
                Architecture::X86_64 => (TargetOpcode::X86_64(X86Opcode::LoadSigned), "rbx", "r12"),
                Architecture::Aarch64 => (
                    TargetOpcode::Aarch64(Aarch64Opcode::LoadSigned),
                    "x19",
                    "x20",
                ),
            };
            let function = &mut selected.functions[0];
            function.blocks[0].instructions.extend([
                SelectedInstruction {
                    result: LirValueId(1),
                    ty: integer,
                    opcode: load,
                    operands: vec![SelectedOperand::SignedImmediate(11)],
                    numeric_contract: None,
                    source: crate::Span::new(5, 6),
                },
                SelectedInstruction {
                    result: LirValueId(2),
                    ty: integer,
                    opcode: load,
                    operands: vec![SelectedOperand::SignedImmediate(22)],
                    numeric_contract: None,
                    source: crate::Span::new(7, 8),
                },
            ]);
            if let SelectedTerminator::Branch {
                then_arguments,
                else_arguments,
                ..
            } = &mut function.blocks[0].terminator
            {
                *then_arguments = vec![LirValueId(2), LirValueId(1)];
                *else_arguments = vec![LirValueId(1), LirValueId(2)];
            } else {
                panic!("branch_program must contain a branch terminator");
            }
            function.blocks[1].parameters =
                vec![(LirValueId(3), integer), (LirValueId(4), integer)];
            function.blocks[2].parameters =
                vec![(LirValueId(5), integer), (LirValueId(6), integer)];

            let allocation = &mut allocated.functions[0];
            allocation.locations.extend([
                (LirValueId(1), Location::Register(first_register)),
                (LirValueId(2), Location::Register(second_register)),
                (LirValueId(3), Location::Register(first_register)),
                (LirValueId(4), Location::Register(second_register)),
                (LirValueId(5), Location::Register(first_register)),
                (LirValueId(6), Location::Register(second_register)),
            ]);
            allocation.callee_saved_used = vec![first_register, second_register];

            let target = match architecture {
                Architecture::X86_64 => TargetSpec::linux_x86_64(),
                Architecture::Aarch64 => TargetSpec::android_aarch64(28).expect("Android target"),
            };
            let encoded = encode_leaf_program(&selected, &allocated, &target)
                .expect("both branch edges must receive independent parallel-copy stubs");
            let bytes = &encoded.functions[0].bytes;
            match architecture {
                Architecture::X86_64 => {
                    assert!(bytes.windows(2).any(|window| window == [0x0F, 0x85]));
                    assert!(
                        bytes.iter().filter(|byte| **byte == 0xE9).count() >= 3,
                        "branch and both edge stubs must have patched jumps"
                    );
                }
                Architecture::Aarch64 => {
                    let words = bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|word| u32::from_le_bytes(*word))
                        .collect::<Vec<_>>();
                    assert!(words.iter().any(|word| word & 0xFC00_0000 == 0xB400_0000));
                    assert!(
                        words
                            .iter()
                            .filter(|word| **word & 0xFC00_0000 == 0x1400_0000)
                            .count()
                            >= 3,
                        "branch and both edge stubs must have patched B instructions"
                    );
                }
            }
        }
    }

    fn stack_argument_program(architecture: Architecture, count: usize) -> SelectedProgram {
        let mut program = call_program(architecture);
        let ty = LirType::Integer {
            bits: 64,
            signed: true,
        };
        let (load, call, ret) = match architecture {
            Architecture::X86_64 => (
                TargetOpcode::X86_64(X86Opcode::LoadSigned),
                TargetOpcode::X86_64(X86Opcode::Call),
                TargetOpcode::X86_64(X86Opcode::Return),
            ),
            Architecture::Aarch64 => (
                TargetOpcode::Aarch64(Aarch64Opcode::LoadSigned),
                TargetOpcode::Aarch64(Aarch64Opcode::Call),
                TargetOpcode::Aarch64(Aarch64Opcode::Return),
            ),
        };
        let mut instructions = (0..count)
            .map(|index| SelectedInstruction {
                result: LirValueId(index as u32),
                ty,
                opcode: load,
                operands: vec![SelectedOperand::SignedImmediate(index as i128 + 1)],
                numeric_contract: None,
                source: crate::Span::new(0, 1),
            })
            .collect::<Vec<_>>();
        let mut operands = vec![SelectedOperand::Symbol("callee".into())];
        operands.extend((0..count).map(|index| SelectedOperand::Value(LirValueId(index as u32))));
        instructions.push(SelectedInstruction {
            result: LirValueId(count as u32),
            ty,
            opcode: call,
            operands,
            numeric_contract: None,
            source: crate::Span::new(1, 2),
        });
        let caller = &mut program.functions[0];
        caller.blocks[0].instructions = instructions;
        caller.blocks[0].terminator = SelectedTerminator::Return {
            opcode: ret,
            value: Some(LirValueId(count as u32)),
        };
        let callee = &mut program.functions[1];
        callee.signature.parameters = vec![ty; count];
        callee.blocks[0].parameters = (0..count)
            .map(|index| (LirValueId(index as u32), ty))
            .collect();
        callee.blocks[0].terminator = SelectedTerminator::Return {
            opcode: ret,
            value: Some(LirValueId((count - 1) as u32)),
        };
        program
    }

    #[test]
    fn stack_arguments_and_incoming_stack_parameters_lower_for_both_abis() {
        for (architecture, argument_count) in
            [(Architecture::X86_64, 8), (Architecture::Aarch64, 10)]
        {
            let selected = stack_argument_program(architecture, argument_count);
            let allocated = allocate_registers(&selected).expect("register allocation");
            let target = match architecture {
                Architecture::X86_64 => TargetSpec::linux_x86_64(),
                Architecture::Aarch64 => TargetSpec::android_aarch64(28).expect("Android target"),
            };
            let encoded = encode_leaf_program(&selected, &allocated, &target)
                .expect("stack argument lowering");
            let caller = &encoded.functions[0].bytes;
            let callee = &encoded.functions[1].bytes;
            match architecture {
                Architecture::X86_64 => {
                    assert!(
                        caller
                            .windows(7)
                            .any(|window| window == [0x48, 0x81, 0xEC, 16, 0, 0, 0])
                    );
                    assert!(
                        caller
                            .windows(7)
                            .any(|window| window == [0x48, 0x81, 0xC4, 16, 0, 0, 0])
                    );
                    assert!(
                        caller
                            .windows(8)
                            .any(|window| window == [0x4C, 0x89, 0x94, 0x24, 0, 0, 0, 0]),
                        "first overflow argument must occupy the lowest outgoing stack slot"
                    );
                    assert!(
                        caller
                            .windows(8)
                            .any(|window| window == [0x4C, 0x89, 0x94, 0x24, 8, 0, 0, 0]),
                        "second overflow argument must occupy the next stack slot"
                    );
                    assert!(
                        callee.starts_with(&[0x55, 0x48, 0x89, 0xE5]),
                        "stack parameters require an FP frame"
                    );
                }
                Architecture::Aarch64 => {
                    let caller_words = caller
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|word| u32::from_le_bytes(*word))
                        .collect::<Vec<_>>();
                    assert!(caller_words.contains(&0xD10043FF), "SUB SP, SP, #16");
                    assert!(caller_words.contains(&0x910043FF), "ADD SP, SP, #16");
                    assert!(
                        caller_words.contains(&0xF90003EF),
                        "first overflow argument at outgoing SP + 0"
                    );
                    assert!(
                        caller_words.contains(&0xF90007EF),
                        "second overflow argument at outgoing SP + 8"
                    );
                    let callee_words = callee
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|word| u32::from_le_bytes(*word))
                        .collect::<Vec<_>>();
                    assert_eq!(
                        callee_words[0], 0xA9BF7BFD,
                        "stack parameters require an FP frame"
                    );
                    assert!(
                        callee_words
                            .iter()
                            .any(|word| word & 0xFFFF_F000 == 0xF841_0000),
                        "first incoming stack argument must load from FP + 16"
                    );
                    assert!(
                        callee_words
                            .iter()
                            .any(|word| word & 0xFFFF_F000 == 0xF841_8000),
                        "second incoming stack argument must load from FP + 24"
                    );
                }
            }
        }
    }

    #[test]
    fn maximum_supported_stack_argument_count_encodes_for_both_targets() {
        for (architecture, argument_count) in
            [(Architecture::X86_64, 36), (Architecture::Aarch64, 38)]
        {
            let selected = stack_argument_program(architecture, argument_count);
            let allocated = allocate_registers(&selected).expect("register allocation");
            let target = match architecture {
                Architecture::X86_64 => TargetSpec::linux_x86_64(),
                Architecture::Aarch64 => TargetSpec::android_aarch64(28).expect("Android target"),
            };
            let encoded = encode_leaf_program(&selected, &allocated, &target)
                .expect("maximum supported stack argument count");
            let caller = &encoded.functions[0].bytes;
            let callee = &encoded.functions[1].bytes;
            match architecture {
                Architecture::X86_64 => {
                    assert!(
                        caller
                            .windows(7)
                            .any(|window| window == [0x48, 0x81, 0xEC, 240, 0, 0, 0])
                    );
                    assert!(
                        caller
                            .windows(8)
                            .any(|window| { window == [0x4C, 0x89, 0x94, 0x24, 232, 0, 0, 0] })
                    );
                    assert!(
                        callee
                            .windows(7)
                            .any(|window| { window == [0x4C, 0x8B, 0x95, 248, 0, 0, 0] })
                    );
                }
                Architecture::Aarch64 => {
                    let caller_words = caller
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|word| u32::from_le_bytes(*word))
                        .collect::<Vec<_>>();
                    let callee_words = callee
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|word| u32::from_le_bytes(*word))
                        .collect::<Vec<_>>();
                    assert!(caller_words.contains(&0xD103C3FF), "SUB SP, SP, #240");
                    assert!(caller_words.contains(&0x9103C3FF), "ADD SP, SP, #240");
                    assert!(
                        caller_words.contains(&0xF90077EF),
                        "last outgoing stack arg at SP + 232"
                    );
                    assert!(
                        callee_words
                            .iter()
                            .any(|word| word & 0xFFFF_F000 == 0xF84F_8000),
                        "last incoming stack arg must load from FP + 248"
                    );
                }
            }
        }
    }

    #[test]
    fn direct_call_to_missing_function_fails_closed() {
        let mut selected = call_program(Architecture::X86_64);
        let SelectedOperand::Symbol(target) =
            &mut selected.functions[0].blocks[0].instructions[1].operands[0]
        else {
            panic!("symbol operand")
        };
        *target = "external_missing".into();
        let allocated = allocate_registers(&selected).expect("register allocation");
        let error = encode_leaf_program(&selected, &allocated, &TargetSpec::linux_x86_64())
            .expect_err("external calls are not yet supported");
        assert!(format!("{error:?}").contains("not a function in this compilation unit"));
    }
}
