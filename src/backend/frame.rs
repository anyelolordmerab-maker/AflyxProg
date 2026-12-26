//! ABI-aligned stack-frame planning from register-allocation results.
//! This produces a checked frame plan, not machine instructions or unwind data.

use std::collections::HashMap;

use super::regalloc::{AllocatedProgram, FunctionAllocation};
use super::target::{Architecture, TargetError, TargetSpec};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameSlotKind {
    Spill(u32),
    SavedRegister(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameSlot {
    pub kind: FrameSlotKind,
    /// Signed offset from the established frame pointer.
    pub offset: i32,
    pub size: u8,
    pub alignment: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameAction {
    SaveFrameRecord,
    EstablishFramePointer,
    AllocateStack { bytes: u32 },
    SaveRegister { register: &'static str, offset: i32 },
    RestoreRegister { register: &'static str, offset: i32 },
    DeallocateStack { bytes: u32 },
    RestoreFrameRecord,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackFramePlan {
    pub function: String,
    pub architecture: Architecture,
    pub stack_alignment: u16,
    pub frame_size: u32,
    pub spill_slots: u32,
    pub slots: Vec<FrameSlot>,
    pub saved_register_offsets: HashMap<&'static str, i32>,
    pub prologue: Vec<FrameAction>,
    pub epilogue: Vec<FrameAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    InvalidTarget(TargetError),
    TargetMismatch,
    FrameTooLarge,
    InvalidAllocation {
        function: String,
        register: &'static str,
    },
}

fn align_up(value: u32, alignment: u32) -> Option<u32> {
    if alignment == 0 || !alignment.is_power_of_two() {
        return None;
    }
    value
        .checked_add(alignment - 1)
        .map(|aligned| aligned & !(alignment - 1))
}

fn callee_saved_registers(architecture: Architecture) -> &'static [&'static str] {
    match architecture {
        Architecture::X86_64 => &["rbx", "r12", "r13", "r14", "r15"],
        Architecture::Aarch64 => &[
            "x19", "x20", "x21", "x22", "x23", "x24", "x25", "x26", "x27", "x28",
        ],
    }
}

fn plan_function(
    allocation: &FunctionAllocation,
    architecture: Architecture,
    stack_alignment: u16,
) -> Result<StackFramePlan, FrameError> {
    let allowed = callee_saved_registers(architecture);
    for register in &allocation.callee_saved_used {
        if !allowed.contains(register) {
            return Err(FrameError::InvalidAllocation {
                function: allocation.function.clone(),
                register,
            });
        }
    }

    let mut slots = Vec::new();
    let mut cursor = 0_u32;
    for spill in 0..allocation.spill_slots {
        cursor = cursor.checked_add(8).ok_or(FrameError::FrameTooLarge)?;
        let offset = i32::try_from(cursor)
            .map_err(|_| FrameError::FrameTooLarge)?
            .checked_neg()
            .ok_or(FrameError::FrameTooLarge)?;
        slots.push(FrameSlot {
            kind: FrameSlotKind::Spill(spill),
            offset,
            size: 8,
            alignment: 8,
        });
    }

    let mut saved_register_offsets = HashMap::new();
    for register in &allocation.callee_saved_used {
        cursor = cursor.checked_add(8).ok_or(FrameError::FrameTooLarge)?;
        let offset = i32::try_from(cursor)
            .map_err(|_| FrameError::FrameTooLarge)?
            .checked_neg()
            .ok_or(FrameError::FrameTooLarge)?;
        saved_register_offsets.insert(*register, offset);
        slots.push(FrameSlot {
            kind: FrameSlotKind::SavedRegister(register),
            offset,
            size: 8,
            alignment: 8,
        });
    }

    let frame_size =
        align_up(cursor, u32::from(stack_alignment)).ok_or(FrameError::FrameTooLarge)?;
    let needs_frame = frame_size > 0 || !allocation.callee_saved_used.is_empty();
    let mut prologue = Vec::new();
    let mut epilogue = Vec::new();
    if needs_frame {
        prologue.push(FrameAction::SaveFrameRecord);
        prologue.push(FrameAction::EstablishFramePointer);
        if frame_size > 0 {
            prologue.push(FrameAction::AllocateStack { bytes: frame_size });
        }
        for register in &allocation.callee_saved_used {
            prologue.push(FrameAction::SaveRegister {
                register,
                offset: saved_register_offsets[register],
            });
        }

        for register in allocation.callee_saved_used.iter().rev() {
            epilogue.push(FrameAction::RestoreRegister {
                register,
                offset: saved_register_offsets[register],
            });
        }
        if frame_size > 0 {
            epilogue.push(FrameAction::DeallocateStack { bytes: frame_size });
        }
        epilogue.push(FrameAction::RestoreFrameRecord);
    }

    Ok(StackFramePlan {
        function: allocation.function.clone(),
        architecture,
        stack_alignment,
        frame_size,
        spill_slots: allocation.spill_slots,
        slots,
        saved_register_offsets,
        prologue,
        epilogue,
    })
}

/// Plans aligned frames for both declared backend targets. Argument classification,
/// local-variable layout, outgoing call areas, spill/reload insertion and unwind remain later work.
pub fn plan_stack_frames(
    program: &AllocatedProgram,
    target: &TargetSpec,
) -> Result<Vec<StackFramePlan>, FrameError> {
    target.validate().map_err(FrameError::InvalidTarget)?;
    if target.architecture != program.architecture || target.triple != program.target_triple {
        return Err(FrameError::TargetMismatch);
    }
    program
        .functions
        .iter()
        .map(|allocation| {
            plan_function(
                allocation,
                target.architecture,
                target.data_layout.stack_alignment_bytes,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::lir::{LirBlockId, LirValueId};
    use crate::backend::regalloc::{FunctionAllocation, Location};

    fn allocation() -> AllocatedProgram {
        AllocatedProgram {
            target_triple: "x86_64-unknown-linux-gnu".into(),
            architecture: Architecture::X86_64,
            functions: vec![FunctionAllocation {
                function: "f".into(),
                locations: HashMap::from([
                    (LirValueId(0), Location::Spill { slot: 0 }),
                    (LirValueId(1), Location::Register("rbx")),
                ]),
                callee_saved_used: vec!["rbx"],
                spill_slots: 1,
                live_in: HashMap::from([(LirBlockId(0), Vec::new())]),
                live_out: HashMap::from([(LirBlockId(0), Vec::new())]),
            }],
        }
    }

    #[test]
    fn frame_aligns_spills_and_saves_callee_registers() {
        let target = TargetSpec::linux_x86_64();
        let frames = plan_stack_frames(&allocation(), &target).expect("frame plan");
        let frame = &frames[0];
        assert_eq!(frame.frame_size % 16, 0);
        assert_eq!(frame.spill_slots, 1);
        assert_eq!(frame.slots.len(), 2);
        assert_eq!(frame.slots[0].offset, -8);
        assert_eq!(frame.saved_register_offsets["rbx"], -16);
        assert!(frame.prologue.contains(&FrameAction::SaveRegister {
            register: "rbx",
            offset: -16
        }));
        assert!(frame.epilogue.contains(&FrameAction::RestoreRegister {
            register: "rbx",
            offset: -16
        }));
    }

    #[test]
    fn frame_rejects_mismatched_target() {
        let android = TargetSpec::android_aarch64(28).expect("Android target");
        assert_eq!(
            plan_stack_frames(&allocation(), &android),
            Err(FrameError::TargetMismatch)
        );
    }

    #[test]
    fn frame_size_uses_declared_stack_alignment() {
        let mut program = allocation();
        program.functions[0].spill_slots = 3;
        let frame =
            plan_stack_frames(&program, &TargetSpec::linux_x86_64()).expect("frame")[0].clone();
        assert_eq!(frame.frame_size, 32);
        assert!(
            frame
                .slots
                .iter()
                .all(|slot| slot.offset % i32::from(slot.alignment) == 0)
        );
    }

    #[test]
    fn frameless_leaf_has_no_prologue_or_epilogue_actions() {
        let program = AllocatedProgram {
            target_triple: "x86_64-unknown-linux-gnu".into(),
            architecture: Architecture::X86_64,
            functions: vec![FunctionAllocation {
                function: "leaf".into(),
                locations: HashMap::new(),
                callee_saved_used: Vec::new(),
                spill_slots: 0,
                live_in: HashMap::new(),
                live_out: HashMap::new(),
            }],
        };
        let frame =
            &plan_stack_frames(&program, &TargetSpec::linux_x86_64()).expect("frame plan")[0];
        assert_eq!(frame.frame_size, 0);
        assert!(frame.prologue.is_empty());
        assert!(frame.epilogue.is_empty());
    }
}
