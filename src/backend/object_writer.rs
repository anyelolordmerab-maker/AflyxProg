//! Minimal ELF64 relocatable object writer for Aflyx-owned machine bytes.
//! Local calls are resolved before emission; external symbols/relocations, unwind and
//! debug sections are deliberately rejected or not emitted.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

use super::encode::{BackendCompileError, EncodedFunction, EncodedProgram, compile_mir_leaf};
use super::target::Architecture;
use super::target::TargetSpec;
use crate::mir::{MirProgram, MirType};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelocatableObject {
    pub target_triple: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectWriteError {
    NoFunctions,
    TargetMismatch,
    DuplicateSymbol(String),
    EmptyFunction(String),
    InvalidSymbolName(String),
    InvalidAarch64InstructionAlignment(String),
    OffsetOverflow,
    MissingEntryPoint,
}

fn align(value: usize, alignment: usize) -> Option<usize> {
    if alignment == 0 || !alignment.is_power_of_two() {
        return None;
    }
    value
        .checked_add(alignment - 1)
        .map(|aligned| aligned & !(alignment - 1))
}

fn push_u16(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend_from_slice(&value.to_le_bytes());
}
fn push_u32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}
fn push_u64(bytes: &mut Vec<u8>, value: u64) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn put_u16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}
fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
fn put_u64(bytes: &mut [u8], offset: usize, value: u64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

fn append_aligned(
    bytes: &mut Vec<u8>,
    alignment: usize,
    fill: &[u8],
) -> Result<(), ObjectWriteError> {
    let aligned = align(bytes.len(), alignment).ok_or(ObjectWriteError::OffsetOverflow)?;
    while bytes.len() < aligned {
        let index = bytes.len() % fill.len();
        bytes.push(fill[index]);
    }
    Ok(())
}

fn add_string(table: &mut Vec<u8>, value: &str) -> Result<u32, ObjectWriteError> {
    let offset = u32::try_from(table.len()).map_err(|_| ObjectWriteError::OffsetOverflow)?;
    table.extend_from_slice(value.as_bytes());
    table.push(0);
    Ok(offset)
}

struct SectionHeader {
    name: u32,
    section_type: u32,
    flags: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    alignment: u64,
    entry_size: u64,
}

fn append_section_header(bytes: &mut Vec<u8>, header: SectionHeader) {
    push_u32(bytes, header.name);
    push_u32(bytes, header.section_type);
    push_u64(bytes, header.flags);
    push_u64(bytes, 0); // sh_addr
    push_u64(bytes, header.offset);
    push_u64(bytes, header.size);
    push_u32(bytes, header.link);
    push_u32(bytes, header.info);
    push_u64(bytes, header.alignment);
    push_u64(bytes, header.entry_size);
}

fn with_process_entry(program: &EncodedProgram) -> Result<EncodedProgram, ObjectWriteError> {
    let principal = program
        .functions
        .iter()
        .find(|function| function.name == "__aflyx_principal")
        .ok_or(ObjectWriteError::MissingEntryPoint)?;
    if program
        .functions
        .iter()
        .any(|function| function.name == "main")
    {
        return Err(ObjectWriteError::DuplicateSymbol("main".into()));
    }
    let mut functions = program.functions.clone();
    let (mut wrapper, call_offset) = match program.architecture {
        Architecture::X86_64 => (
            vec![
                0x55, 0x48, 0x89, 0xE5, // push rbp; mov rbp, rsp (align the call stack)
                0xE8, 0, 0, 0, 0, // call __aflyx_principal (rel32 patched below)
                0x31, 0xC0, // xor eax, eax: principal is Unit, process exit code is zero
                0x48, 0x89, 0xEC, 0x5D, 0xC3, // restore frame; return to libc
            ],
            5_usize,
        ),
        Architecture::Aarch64 => {
            let mut bytes = Vec::with_capacity(24);
            for word in [
                0xA9BF7BFD_u32, // stp x29, x30, [sp, #-16]!
                0x910003FD,     // mov x29, sp
                0x94000000,     // bl __aflyx_principal (imm26 patched below)
                0xD2800000,     // mov x0, #0
                0xA8C17BFD,     // ldp x29, x30, [sp], #16
                0xD65F03C0,     // ret
            ] {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            (bytes, 8_usize)
        }
    };
    let mut offsets = HashMap::new();
    let mut cursor = 0_usize;
    for function in &functions {
        cursor = align(cursor, 16).ok_or(ObjectWriteError::OffsetOverflow)?;
        offsets.insert(function.name.as_str(), cursor);
        cursor = cursor
            .checked_add(function.bytes.len())
            .ok_or(ObjectWriteError::OffsetOverflow)?;
    }
    let wrapper_offset = align(cursor, 16).ok_or(ObjectWriteError::OffsetOverflow)?;
    let principal_offset = *offsets
        .get(principal.name.as_str())
        .ok_or(ObjectWriteError::MissingEntryPoint)?;
    match program.architecture {
        Architecture::X86_64 => {
            let next = wrapper_offset
                .checked_add(call_offset + 4)
                .ok_or(ObjectWriteError::OffsetOverflow)?;
            let displacement = i64::try_from(principal_offset)
                .ok()
                .and_then(|target| {
                    i64::try_from(next)
                        .ok()
                        .and_then(|next| target.checked_sub(next))
                })
                .and_then(|value| i32::try_from(value).ok())
                .ok_or(ObjectWriteError::OffsetOverflow)?;
            wrapper[call_offset..call_offset + 4].copy_from_slice(&displacement.to_le_bytes());
        }
        Architecture::Aarch64 => {
            let place = wrapper_offset
                .checked_add(call_offset)
                .ok_or(ObjectWriteError::OffsetOverflow)?;
            let delta = i64::try_from(principal_offset)
                .ok()
                .and_then(|target| {
                    i64::try_from(place)
                        .ok()
                        .and_then(|place| target.checked_sub(place))
                })
                .ok_or(ObjectWriteError::OffsetOverflow)?;
            if delta % 4 != 0 || !(-(1_i64 << 25)..(1_i64 << 25)).contains(&(delta / 4)) {
                return Err(ObjectWriteError::OffsetOverflow);
            }
            let immediate = ((delta / 4) as i32 as u32) & 0x03FF_FFFF;
            let word = 0x94000000 | immediate;
            wrapper[call_offset..call_offset + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    functions.push(EncodedFunction {
        name: "main".into(),
        bytes: wrapper,
    });
    Ok(EncodedProgram {
        target_triple: program.target_triple.clone(),
        architecture: program.architecture,
        functions,
    })
}

/// Writes one ELF64 ET_REL object containing all functions in the encoded module.
/// Every function is a global STT_FUNC symbol aligned to 16 bytes. Local call sites
/// have already been patched; external relocations are not emitted by this format.
pub fn write_elf64_relocatable(
    program: &EncodedProgram,
) -> Result<RelocatableObject, ObjectWriteError> {
    if program.functions.is_empty() {
        return Err(ObjectWriteError::NoFunctions);
    }
    let expected_triple = match program.architecture {
        Architecture::X86_64 => "x86_64-unknown-linux-gnu",
        Architecture::Aarch64 => "aarch64-linux-android",
    };
    if program.target_triple != expected_triple {
        return Err(ObjectWriteError::TargetMismatch);
    }
    let mut seen_names = HashSet::new();

    let mut text = Vec::new();
    let mut symbol_values = Vec::with_capacity(program.functions.len());
    for function in &program.functions {
        if function.bytes.is_empty() {
            return Err(ObjectWriteError::EmptyFunction(function.name.clone()));
        }
        if function.name.is_empty() || function.name.as_bytes().contains(&0) {
            return Err(ObjectWriteError::InvalidSymbolName(function.name.clone()));
        }
        if !seen_names.insert(function.name.as_str()) {
            return Err(ObjectWriteError::DuplicateSymbol(function.name.clone()));
        }
        if program.architecture == Architecture::Aarch64 && function.bytes.len() & 3 != 0 {
            return Err(ObjectWriteError::InvalidAarch64InstructionAlignment(
                function.name.clone(),
            ));
        }
        let padding = match program.architecture {
            Architecture::X86_64 => &[0x90][..],
            Architecture::Aarch64 => &[0x1F, 0x20, 0x03, 0xD5][..], // NOP
        };
        append_aligned(&mut text, 16, padding)?;
        let value = u64::try_from(text.len()).map_err(|_| ObjectWriteError::OffsetOverflow)?;
        let size =
            u64::try_from(function.bytes.len()).map_err(|_| ObjectWriteError::OffsetOverflow)?;
        symbol_values.push((function.name.as_str(), value, size));
        text.extend_from_slice(&function.bytes);
    }

    let mut string_table = vec![0];
    let mut symbol_names = Vec::with_capacity(symbol_values.len());
    for (name, _, _) in &symbol_values {
        symbol_names.push(add_string(&mut string_table, name)?);
    }

    let mut section_names = vec![0];
    let text_name = add_string(&mut section_names, ".text")?;
    let symtab_name = add_string(&mut section_names, ".symtab")?;
    let strtab_name = add_string(&mut section_names, ".strtab")?;
    let shstrtab_name = add_string(&mut section_names, ".shstrtab")?;
    let stack_note_name = add_string(&mut section_names, ".note.GNU-stack")?;

    let mut bytes = vec![0_u8; 64]; // ELF64 header
    let text_offset = bytes.len();
    bytes.extend_from_slice(&text);

    append_aligned(&mut bytes, 8, &[0])?;
    let symtab_offset = bytes.len();
    // STN_UNDEF.
    bytes.extend_from_slice(&[0_u8; 24]);
    // Local STT_SECTION symbol for .text; global function symbols follow it.
    push_u32(&mut bytes, 0);
    bytes.push(0x03); // STT_SECTION, STB_LOCAL
    bytes.push(0);
    push_u16(&mut bytes, 1); // .text section index
    push_u64(&mut bytes, 0);
    push_u64(&mut bytes, 0);
    for ((_, value, size), name_offset) in symbol_values.iter().zip(symbol_names.iter()) {
        push_u32(&mut bytes, *name_offset);
        bytes.push(0x12); // STB_GLOBAL | STT_FUNC
        bytes.push(0);
        push_u16(&mut bytes, 1); // .text section index
        push_u64(&mut bytes, *value);
        push_u64(&mut bytes, *size);
    }
    let symtab_size = bytes.len() - symtab_offset;

    let strtab_offset = bytes.len();
    bytes.extend_from_slice(&string_table);
    let strtab_size = string_table.len();

    let shstrtab_offset = bytes.len();
    bytes.extend_from_slice(&section_names);
    let shstrtab_size = section_names.len();

    append_aligned(&mut bytes, 8, &[0])?;
    let section_headers_offset = bytes.len();

    // Null section.
    bytes.extend_from_slice(&[0_u8; 64]);
    append_section_header(
        &mut bytes,
        SectionHeader {
            name: text_name,
            section_type: 1,
            flags: 0x6,
            offset: u64::try_from(text_offset).map_err(|_| ObjectWriteError::OffsetOverflow)?,
            size: u64::try_from(text.len()).map_err(|_| ObjectWriteError::OffsetOverflow)?,
            link: 0,
            info: 0,
            alignment: 16,
            entry_size: 0,
        },
    );
    append_section_header(
        &mut bytes,
        SectionHeader {
            name: symtab_name,
            section_type: 2,
            flags: 0,
            offset: u64::try_from(symtab_offset).map_err(|_| ObjectWriteError::OffsetOverflow)?,
            size: u64::try_from(symtab_size).map_err(|_| ObjectWriteError::OffsetOverflow)?,
            link: 3,
            info: 2,
            alignment: 8,
            entry_size: 24,
        },
    );
    append_section_header(
        &mut bytes,
        SectionHeader {
            name: strtab_name,
            section_type: 3,
            flags: 0,
            offset: u64::try_from(strtab_offset).map_err(|_| ObjectWriteError::OffsetOverflow)?,
            size: u64::try_from(strtab_size).map_err(|_| ObjectWriteError::OffsetOverflow)?,
            link: 0,
            info: 0,
            alignment: 1,
            entry_size: 0,
        },
    );
    append_section_header(
        &mut bytes,
        SectionHeader {
            name: shstrtab_name,
            section_type: 3,
            flags: 0,
            offset: u64::try_from(shstrtab_offset).map_err(|_| ObjectWriteError::OffsetOverflow)?,
            size: u64::try_from(shstrtab_size).map_err(|_| ObjectWriteError::OffsetOverflow)?,
            link: 0,
            info: 0,
            alignment: 1,
            entry_size: 0,
        },
    );
    append_section_header(
        &mut bytes,
        SectionHeader {
            name: stack_note_name,
            section_type: 1,
            flags: 0,
            offset: 0,
            size: 0,
            link: 0,
            info: 0,
            alignment: 1,
            entry_size: 0,
        },
    );

    // ELF identification and header fields.
    bytes[0..4].copy_from_slice(b"\x7FELF");
    bytes[4] = 2; // ELFCLASS64
    bytes[5] = 1; // ELFDATA2LSB
    bytes[6] = 1; // EV_CURRENT
    bytes[7] = 0; // ELFOSABI_NONE / System V
    put_u16(&mut bytes, 16, 1); // ET_REL
    put_u16(
        &mut bytes,
        18,
        match program.architecture {
            Architecture::X86_64 => 62,   // EM_X86_64
            Architecture::Aarch64 => 183, // EM_AARCH64
        },
    );
    put_u32(&mut bytes, 20, 1);
    put_u64(
        &mut bytes,
        40,
        u64::try_from(section_headers_offset).map_err(|_| ObjectWriteError::OffsetOverflow)?,
    );
    put_u16(&mut bytes, 52, 64);
    put_u16(&mut bytes, 54, 56);
    put_u16(&mut bytes, 56, 0);
    put_u16(&mut bytes, 58, 64);
    put_u16(&mut bytes, 60, 6);
    put_u16(&mut bytes, 62, 4);

    Ok(RelocatableObject {
        target_triple: program.target_triple.clone(),
        bytes,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectCompileError {
    Backend(BackendCompileError),
    Object(ObjectWriteError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutableCompileError {
    MissingPrincipal,
    PrincipalMustReturnUnit,
    Object(ObjectCompileError),
    Io {
        stage: &'static str,
        message: String,
    },
    LinkerUnavailable,
    LinkFailed {
        status: Option<i32>,
        stderr: String,
    },
}

static NEXT_TEMP_OBJECT: AtomicU64 = AtomicU64::new(0);

/// Compiles and links a native executable through the target Clang toolchain.
/// The backend emits ELF directly; no C source or C ABI shim is generated.
pub fn compile_mir_executable(
    mir: &MirProgram,
    target: &TargetSpec,
    output: &Path,
) -> Result<(), ExecutableCompileError> {
    let principal = mir
        .functions
        .iter()
        .find(|function| function.name == "__aflyx_principal")
        .ok_or(ExecutableCompileError::MissingPrincipal)?;
    if principal.signature.result != MirType::Unit {
        return Err(ExecutableCompileError::PrincipalMustReturnUnit);
    }
    let encoded = compile_mir_leaf(mir, target)
        .map_err(|error| ExecutableCompileError::Object(ObjectCompileError::Backend(error)))?;
    let object = with_process_entry(&encoded)
        .and_then(|program| write_elf64_relocatable(&program))
        .map_err(|error| ExecutableCompileError::Object(ObjectCompileError::Object(error)))?;
    let serial = NEXT_TEMP_OBJECT.fetch_add(1, Ordering::Relaxed);
    let object_path: PathBuf =
        std::env::temp_dir().join(format!("aflyx-{}-{serial}.o", std::process::id()));
    fs::write(&object_path, object.bytes).map_err(|error| ExecutableCompileError::Io {
        stage: "write temporary object",
        message: error.to_string(),
    })?;
    let target_triple = match target.operating_system {
        super::target::OperatingSystem::Linux => target.triple.clone(),
        super::target::OperatingSystem::Android => format!(
            "{}{}",
            target.triple,
            target
                .android_api_level
                .ok_or_else(|| ExecutableCompileError::Io {
                    stage: "validate Android target",
                    message: "Android API level is missing".into(),
                })?
        ),
    };
    let clang = std::env::var_os("AFLYX_CLANG").unwrap_or_else(|| "clang".into());
    let result = Command::new(clang)
        .arg(format!("--target={target_triple}"))
        .arg("-pie")
        .arg("-Wl,-z,noexecstack")
        .arg("-Wl,-z,relro,-z,now")
        .arg(&object_path)
        .arg("-o")
        .arg(output)
        .output();
    let _ = fs::remove_file(&object_path);
    let result = result.map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            ExecutableCompileError::LinkerUnavailable
        } else {
            ExecutableCompileError::Io {
                stage: "invoke target linker",
                message: error.to_string(),
            }
        }
    })?;
    if !result.status.success() {
        return Err(ExecutableCompileError::LinkFailed {
            status: result.status.code(),
            stderr: String::from_utf8_lossy(&result.stderr).into_owned(),
        });
    }
    Ok(())
}

/// End-to-end verified MIR → native bytes → ELF64 relocatable object.
pub fn compile_mir_object(
    mir: &MirProgram,
    target: &TargetSpec,
) -> Result<RelocatableObject, ObjectCompileError> {
    let encoded = compile_mir_leaf(mir, target).map_err(ObjectCompileError::Backend)?;
    write_elf64_relocatable(&encoded).map_err(ObjectCompileError::Object)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::encode::{EncodedFunction, EncodedProgram};

    fn encoded(architecture: Architecture) -> EncodedProgram {
        EncodedProgram {
            target_triple: match architecture {
                Architecture::X86_64 => "x86_64-unknown-linux-gnu",
                Architecture::Aarch64 => "aarch64-linux-android",
            }
            .into(),
            architecture,
            functions: vec![EncodedFunction {
                name: "sum".into(),
                bytes: match architecture {
                    Architecture::X86_64 => vec![0x31, 0xC0, 0xC3],
                    Architecture::Aarch64 => vec![0x1F, 0x20, 0x03, 0xD5, 0xC0, 0x03, 0x5F, 0xD6],
                },
            }],
        }
    }

    #[test]
    fn writes_valid_elf64_relocatable_headers_for_both_architectures() {
        for (architecture, machine) in [
            (Architecture::X86_64, 62_u16),
            (Architecture::Aarch64, 183_u16),
        ] {
            let object = write_elf64_relocatable(&encoded(architecture)).expect("ELF object");
            assert_eq!(&object.bytes[0..4], b"\x7FELF");
            assert_eq!(object.bytes[4], 2);
            assert_eq!(object.bytes[5], 1);
            assert_eq!(u16::from_le_bytes([object.bytes[16], object.bytes[17]]), 1);
            assert_eq!(
                u16::from_le_bytes([object.bytes[18], object.bytes[19]]),
                machine
            );
            assert_eq!(u16::from_le_bytes([object.bytes[60], object.bytes[61]]), 6);
            let section_offset =
                u64::from_le_bytes(object.bytes[40..48].try_into().expect("e_shoff")) as usize;
            assert_eq!(section_offset % 8, 0);
            assert_eq!(object.bytes.len(), section_offset + 6 * 64);
        }
    }

    #[test]
    fn process_entry_wrapper_is_added_for_executable_objects_on_both_targets() {
        for architecture in [Architecture::X86_64, Architecture::Aarch64] {
            let mut program = encoded(architecture);
            program.functions[0].name = "__aflyx_principal".into();
            let executable = with_process_entry(&program).expect("entry wrapper");
            assert_eq!(executable.functions.last().expect("main").name, "main");
            let main = &executable.functions.last().expect("main").bytes;
            match architecture {
                Architecture::X86_64 => assert!(main.starts_with(&[0x55, 0x48, 0x89, 0xE5, 0xE8])),
                Architecture::Aarch64 => {
                    let words = main.as_chunks::<4>().0;
                    assert_eq!(u32::from_le_bytes(words[0]), 0xA9BF7BFD);
                    assert_eq!(u32::from_le_bytes(words[2]) & 0xFC00_0000, 0x9400_0000);
                    assert_eq!(u32::from_le_bytes(words[3]), 0xD2800000);
                }
            }
            let object = write_elf64_relocatable(&executable).expect("linked-entry ELF object");
            assert!(object.bytes.windows(5).any(|window| window == b"main\0"));
        }
    }

    #[test]
    fn executable_entry_requires_principal_and_rejects_main_collision() {
        let program = encoded(Architecture::X86_64);
        assert_eq!(
            with_process_entry(&program),
            Err(ObjectWriteError::MissingEntryPoint)
        );
        let mut collision = program.clone();
        collision.functions.push(EncodedFunction {
            name: "__aflyx_principal".into(),
            bytes: vec![0xC3],
        });
        collision.functions.push(EncodedFunction {
            name: "main".into(),
            bytes: vec![0xC3],
        });
        assert_eq!(
            with_process_entry(&collision),
            Err(ObjectWriteError::DuplicateSymbol("main".into()))
        );
    }

    #[test]
    fn verified_mir_compiles_into_an_elf64_object() {
        use crate::mir::{
            BlockId, MirBlock, MirFunction, MirInstruction, MirOperation, MirProgram, MirSignature,
            MirTerminator, MirType, ValueId,
        };
        use crate::numeric::{NumericContract, NumericType};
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
        let object =
            compile_mir_object(&mir, &TargetSpec::linux_x86_64()).expect("ELF compilation");
        assert_eq!(&object.bytes[0..4], b"\x7FELF");
        assert_eq!(u16::from_le_bytes([object.bytes[18], object.bytes[19]]), 62);
    }

    #[test]
    fn rejects_empty_functions_and_misaligned_aarch64_code() {
        let mut program = encoded(Architecture::X86_64);
        program.functions[0].bytes.clear();
        assert_eq!(
            write_elf64_relocatable(&program),
            Err(ObjectWriteError::EmptyFunction("sum".into()))
        );
        let mut arm = encoded(Architecture::Aarch64);
        arm.functions[0].bytes.pop();
        assert_eq!(
            write_elf64_relocatable(&arm),
            Err(ObjectWriteError::InvalidAarch64InstructionAlignment(
                "sum".into()
            ))
        );
    }

    #[test]
    fn rejects_symbol_names_that_cannot_be_encoded_safely() {
        let mut program = encoded(Architecture::X86_64);
        program.functions[0].name = "bad\0symbol".into();
        assert!(matches!(
            write_elf64_relocatable(&program),
            Err(ObjectWriteError::InvalidSymbolName(_))
        ));
    }
}
