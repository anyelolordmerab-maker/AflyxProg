//! Aflyx-owned scalar calling-convention classification.
//! Integer/bool scalars use target GPR argument registers followed by stack slots.
//! Classification is independent of the current encoder's finite addressing limits.
//! aggregates, vectors, floating-point registers and variadics remain unsupported.

use super::lir::{LirSignature, LirType};
use super::target::Architecture;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiSignature {
    pub argument_registers: Vec<&'static str>,
    pub result_register: Option<&'static str>,
    pub stack_argument_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbiError {
    UnsupportedParameter { index: usize, ty: LirType },
    UnsupportedResult { ty: LirType },
}

fn scalar_register_type(ty: LirType) -> bool {
    match ty {
        LirType::Bool => true,
        LirType::Integer { bits, .. } => matches!(bits, 8 | 16 | 32 | 64),
        LirType::Numeric(numeric) => numeric
            .integer_bits()
            .is_some_and(|bits| bits <= 64 && !numeric.is_quantized()),
        LirType::Unit | LirType::Text => false,
    }
}

/// Maps the supported Aflyx scalar signature to the platform's integer argument/result registers.
/// No implicit stack arguments or aggregate ABI lowering is performed.
pub fn classify_signature(
    architecture: Architecture,
    signature: &LirSignature,
) -> Result<AbiSignature, AbiError> {
    let registers: &'static [&'static str] = match architecture {
        Architecture::X86_64 => &["rdi", "rsi", "rdx", "rcx", "r8", "r9"],
        Architecture::Aarch64 => &["x0", "x1", "x2", "x3", "x4", "x5", "x6", "x7"],
    };
    for (index, ty) in signature.parameters.iter().copied().enumerate() {
        if !scalar_register_type(ty) {
            return Err(AbiError::UnsupportedParameter { index, ty });
        }
    }
    let result_register = if signature.result == LirType::Unit {
        None
    } else if scalar_register_type(signature.result) {
        Some(match architecture {
            Architecture::X86_64 => "rax",
            Architecture::Aarch64 => "x0",
        })
    } else {
        return Err(AbiError::UnsupportedResult {
            ty: signature.result,
        });
    };
    let register_count = signature.parameters.len().min(registers.len());
    Ok(AbiSignature {
        argument_registers: registers[..register_count].to_vec(),
        result_register,
        stack_argument_count: signature.parameters.len() - register_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signature(count: usize, result: LirType) -> LirSignature {
        LirSignature {
            parameters: vec![
                LirType::Integer {
                    bits: 64,
                    signed: true
                };
                count
            ],
            result,
        }
    }

    #[test]
    fn classifies_system_v_integer_register_arguments_and_return() {
        let abi = classify_signature(
            Architecture::X86_64,
            &signature(
                6,
                LirType::Integer {
                    bits: 64,
                    signed: true,
                },
            ),
        )
        .expect("six System V integer arguments fit in registers");
        assert_eq!(
            abi.argument_registers,
            ["rdi", "rsi", "rdx", "rcx", "r8", "r9"]
        );
        assert_eq!(abi.result_register, Some("rax"));
    }

    #[test]
    fn classifies_aapcs64_integer_register_arguments_and_return() {
        let abi = classify_signature(
            Architecture::Aarch64,
            &signature(
                8,
                LirType::Integer {
                    bits: 32,
                    signed: false,
                },
            ),
        )
        .expect("eight AAPCS64 integer arguments fit in registers");
        assert_eq!(
            abi.argument_registers,
            ["x0", "x1", "x2", "x3", "x4", "x5", "x6", "x7"]
        );
        assert_eq!(abi.result_register, Some("x0"));
    }

    #[test]
    fn classifies_register_and_stack_arguments_for_both_abis() {
        let x86 = classify_signature(Architecture::X86_64, &signature(7, LirType::Unit))
            .expect("seventh System V argument is stack-passed");
        assert_eq!(x86.argument_registers.len(), 6);
        assert_eq!(x86.stack_argument_count, 1);
        let arm = classify_signature(Architecture::Aarch64, &signature(9, LirType::Unit))
            .expect("ninth AAPCS64 argument is stack-passed");
        assert_eq!(arm.argument_registers.len(), 8);
        assert_eq!(arm.stack_argument_count, 1);
        let text = LirSignature {
            parameters: vec![LirType::Text],
            result: LirType::Unit,
        };
        assert_eq!(
            classify_signature(Architecture::X86_64, &text),
            Err(AbiError::UnsupportedParameter {
                index: 0,
                ty: LirType::Text
            })
        );
    }

    #[test]
    fn abi_classification_is_not_limited_by_current_encoder_capacity() {
        const ARGUMENT_COUNT: usize = 512;
        for (architecture, register_count) in
            [(Architecture::X86_64, 6), (Architecture::Aarch64, 8)]
        {
            let abi = classify_signature(
                architecture,
                &signature(ARGUMENT_COUNT, LirType::Unit),
            )
            .expect("ABI classification supports large scalar signatures");
            assert_eq!(abi.argument_registers.len(), register_count);
            assert_eq!(
                abi.stack_argument_count,
                ARGUMENT_COUNT - register_count
            );
        }
    }

    #[test]
    fn rejects_unsupported_result_types() {
        assert_eq!(
            classify_signature(
                Architecture::X86_64,
                &LirSignature {
                    parameters: Vec::new(),
                    result: LirType::Text,
                },
            ),
            Err(AbiError::UnsupportedResult { ty: LirType::Text })
        );
    }

    #[test]
    fn unit_functions_have_no_return_register() {
        let abi = classify_signature(Architecture::Aarch64, &signature(0, LirType::Unit))
            .expect("unit signature");
        assert!(abi.argument_registers.is_empty());
        assert_eq!(abi.result_register, None);
    }
}
