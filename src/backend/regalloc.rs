//! Deterministic linear-scan register allocation for selected Aflyx IR.
//! This pass computes CFG liveness, call-crossing values, live intervals and spills.
//! It assigns virtual values and logical spill slots; frame offsets and spill expansion
//! are consumed by the encoder's current scalar subset.

use std::collections::{HashMap, HashSet, VecDeque};

use super::lir::{LirBlockId, LirValueId};
use super::select::{SelectedFunction, SelectedInstruction, SelectedProgram, SelectedTerminator};
use super::target::Architecture;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Register(&'static str),
    Spill { slot: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionAllocation {
    pub function: String,
    pub locations: HashMap<LirValueId, Location>,
    pub callee_saved_used: Vec<&'static str>,
    pub spill_slots: u32,
    pub live_in: HashMap<LirBlockId, Vec<LirValueId>>,
    pub live_out: HashMap<LirBlockId, Vec<LirValueId>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocatedProgram {
    pub target_triple: String,
    pub architecture: Architecture,
    pub functions: Vec<FunctionAllocation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AllocationError {
    MissingEntry {
        function: String,
        block: LirBlockId,
    },
    MissingSuccessor {
        function: String,
        block: LirBlockId,
        successor: LirBlockId,
    },
    DuplicateBlock {
        function: String,
        block: LirBlockId,
    },
    PositionOverflow {
        function: String,
    },
    SpillCountOverflow {
        function: String,
    },
}

fn instruction_uses(instruction: &SelectedInstruction) -> impl Iterator<Item = LirValueId> + '_ {
    instruction
        .operands
        .iter()
        .filter_map(|operand| match operand {
            super::select::SelectedOperand::Value(value) => Some(*value),
            _ => None,
        })
}

fn terminator_uses(terminator: &SelectedTerminator) -> Vec<LirValueId> {
    match terminator {
        SelectedTerminator::Jump { arguments, .. } => arguments.clone(),
        SelectedTerminator::Branch {
            condition,
            then_arguments,
            else_arguments,
            ..
        } => {
            let mut values = Vec::with_capacity(1 + then_arguments.len() + else_arguments.len());
            values.push(*condition);
            values.extend(then_arguments.iter().copied());
            values.extend(else_arguments.iter().copied());
            values
        }
        SelectedTerminator::Return { value, .. } => value.iter().copied().collect(),
        SelectedTerminator::Unreachable { .. } => Vec::new(),
    }
}

fn successors(terminator: &SelectedTerminator) -> [Option<LirBlockId>; 2] {
    match terminator {
        SelectedTerminator::Jump { target, .. } => [Some(*target), None],
        SelectedTerminator::Branch {
            then_target,
            else_target,
            ..
        } => {
            if then_target == else_target {
                [Some(*then_target), None]
            } else {
                [Some(*then_target), Some(*else_target)]
            }
        }
        SelectedTerminator::Return { .. } | SelectedTerminator::Unreachable { .. } => [None, None],
    }
}

fn ordered(values: &HashSet<LirValueId>) -> Vec<LirValueId> {
    let mut result: Vec<_> = values.iter().copied().collect();
    result.sort_unstable();
    result
}

fn registers(architecture: Architecture) -> (&'static [&'static str], &'static [&'static str]) {
    match architecture {
        // ABI argument registers are reserved for entry-parameter and call lowering.
        // r10/r11/r8 and x15/x16/x17 are reserved by spill expansion.
        Architecture::X86_64 => (&["rax"], &["rbx", "r12", "r13", "r14", "r15"]),
        Architecture::Aarch64 => (
            &["x8", "x9", "x10", "x11", "x12", "x13", "x14"],
            &[
                "x19", "x20", "x21", "x22", "x23", "x24", "x25", "x26", "x27", "x28",
            ],
        ),
    }
}

fn allocate_function(
    function: &SelectedFunction,
    architecture: Architecture,
) -> Result<FunctionAllocation, AllocationError> {
    let mut block_indices = HashMap::new();
    for (index, block) in function.blocks.iter().enumerate() {
        if block_indices.insert(block.id, index).is_some() {
            return Err(AllocationError::DuplicateBlock {
                function: function.name.clone(),
                block: block.id,
            });
        }
    }
    if !block_indices.contains_key(&function.entry) {
        return Err(AllocationError::MissingEntry {
            function: function.name.clone(),
            block: function.entry,
        });
    }

    let mut uses_by_block = Vec::with_capacity(function.blocks.len());
    let mut defs_by_block = Vec::with_capacity(function.blocks.len());
    let mut all_values = HashSet::new();
    for block in &function.blocks {
        let mut uses = HashSet::new();
        let mut defs = HashSet::new();
        for (value, _) in &block.parameters {
            defs.insert(*value);
            all_values.insert(*value);
        }
        for instruction in &block.instructions {
            for value in instruction_uses(instruction) {
                if !defs.contains(&value) {
                    uses.insert(value);
                }
            }
            defs.insert(instruction.result);
            all_values.insert(instruction.result);
        }
        for value in terminator_uses(&block.terminator) {
            if !defs.contains(&value) {
                uses.insert(value);
            }
        }
        uses_by_block.push(uses);
        defs_by_block.push(defs);
    }

    // Backwards worklist dataflow: only revisit predecessors when a block's
    // live-in set changes. This converges faster than rescanning the entire CFG.
    let mut successor_indices = vec![Vec::new(); function.blocks.len()];
    let mut predecessors = vec![Vec::new(); function.blocks.len()];
    for (index, block) in function.blocks.iter().enumerate() {
        for successor in successors(&block.terminator).into_iter().flatten() {
            let Some(&successor_index) = block_indices.get(&successor) else {
                return Err(AllocationError::MissingSuccessor {
                    function: function.name.clone(),
                    block: block.id,
                    successor,
                });
            };
            successor_indices[index].push(successor_index);
            predecessors[successor_index].push(index);
        }
    }
    for predecessor_list in &mut predecessors {
        predecessor_list.sort_unstable();
        predecessor_list.dedup();
    }

    let mut live_in = vec![HashSet::new(); function.blocks.len()];
    let mut live_out = vec![HashSet::new(); function.blocks.len()];
    let mut worklist: VecDeque<usize> = (0..function.blocks.len()).rev().collect();
    let mut queued = vec![true; function.blocks.len()];
    while let Some(index) = worklist.pop_front() {
        queued[index] = false;
        let mut out = HashSet::new();
        for successor_index in &successor_indices[index] {
            out.extend(live_in[*successor_index].iter().copied());
        }
        let mut input = uses_by_block[index].clone();
        input.extend(out.difference(&defs_by_block[index]).copied());
        let input_changed = input != live_in[index];
        live_out[index] = out;
        if input_changed {
            live_in[index] = input;
            for predecessor in &predecessors[index] {
                if !queued[*predecessor] {
                    worklist.push_back(*predecessor);
                    queued[*predecessor] = true;
                }
            }
        }
    }

    // Give each block a stable linear position. Live-in/live-out sets extend
    // intervals to block boundaries, making backedges conservative but safe.
    let mut block_starts = Vec::with_capacity(function.blocks.len());
    let mut block_ends = Vec::with_capacity(function.blocks.len());
    let mut next_position = 0_usize;
    for block in &function.blocks {
        let start = next_position;
        let body_width = block
            .instructions
            .len()
            .checked_mul(2)
            .and_then(|width| width.checked_add(1))
            .ok_or_else(|| AllocationError::PositionOverflow {
                function: function.name.clone(),
            })?;
        let end =
            start
                .checked_add(body_width)
                .ok_or_else(|| AllocationError::PositionOverflow {
                    function: function.name.clone(),
                })?;
        next_position = end
            .checked_add(1)
            .ok_or_else(|| AllocationError::PositionOverflow {
                function: function.name.clone(),
            })?;
        block_starts.push(start);
        block_ends.push(end);
    }

    let mut intervals: HashMap<LirValueId, (usize, usize)> = all_values
        .iter()
        .copied()
        .map(|value| (value, (usize::MAX, 0)))
        .collect();
    let mut crosses_call = HashSet::new();
    let mut forbidden_registers: HashMap<LirValueId, HashSet<&'static str>> = HashMap::new();

    for (index, block) in function.blocks.iter().enumerate() {
        let block_start = block_starts[index];
        let block_end = block_ends[index];
        for value in &live_in[index] {
            intervals
                .entry(*value)
                .and_modify(|range| range.0 = range.0.min(block_start));
        }
        for value in &live_out[index] {
            intervals
                .entry(*value)
                .and_modify(|range| range.1 = range.1.max(block_end));
        }
        for (value, _) in &block.parameters {
            intervals
                .entry(*value)
                .and_modify(|range| range.0 = range.0.min(block_start));
        }
        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            let position = block_start + 1 + instruction_index * 2;
            intervals
                .entry(instruction.result)
                .and_modify(|range| range.0 = range.0.min(position));
            for value in instruction_uses(instruction) {
                intervals
                    .entry(value)
                    .and_modify(|range| range.1 = range.1.max(position));
            }
        }
        for value in terminator_uses(&block.terminator) {
            intervals
                .entry(value)
                .and_modify(|range| range.1 = range.1.max(block_end));
        }

        let mut live = live_out[index].clone();
        live.extend(terminator_uses(&block.terminator));
        for instruction in block.instructions.iter().rev() {
            let call_clobbers: &[&'static str] = match instruction.opcode {
                super::select::TargetOpcode::X86_64(super::select::X86Opcode::Call) => {
                    crosses_call.extend(
                        live.iter()
                            .filter(|value| **value != instruction.result)
                            .copied(),
                    );
                    &["rax", "rcx", "rdx", "rsi", "rdi", "r8", "r9", "r10", "r11"]
                }
                super::select::TargetOpcode::Aarch64(super::select::Aarch64Opcode::Call) => {
                    crosses_call.extend(
                        live.iter()
                            .filter(|value| **value != instruction.result)
                            .copied(),
                    );
                    &[
                        "x0", "x1", "x2", "x3", "x4", "x5", "x6", "x7", "x8", "x9", "x10", "x11",
                        "x12", "x13", "x14", "x15",
                    ]
                }
                super::select::TargetOpcode::X86_64(
                    super::select::X86Opcode::SignedDivide
                    | super::select::X86Opcode::UnsignedDivide
                    | super::select::X86Opcode::SignedRemainder
                    | super::select::X86Opcode::UnsignedRemainder,
                ) => &["rax", "rdx"],
                _ => &[],
            };
            for value in live.iter().filter(|value| **value != instruction.result) {
                forbidden_registers
                    .entry(*value)
                    .or_default()
                    .extend(call_clobbers.iter().copied());
            }
            live.remove(&instruction.result);
            live.extend(instruction_uses(instruction));
        }
    }

    // Linear scan is O(V log V) with a tiny active register set. Intervals may
    // over-approximate across CFG backedges, trading a few spills for speed/safety.
    let mut ordered_intervals: Vec<_> = intervals
        .iter()
        .map(|(value, (start, end))| (*value, *start, (*end).max(*start)))
        .collect();
    ordered_intervals.sort_by_key(|(value, start, _)| (*start, *value));

    let (caller_saved, callee_saved) = registers(architecture);
    let mut active: Vec<(usize, &'static str)> = Vec::new();
    let mut locations = HashMap::new();
    let mut spill_slots = 0_u32;

    for (value, start, end) in ordered_intervals {
        active.retain(|(active_end, _)| *active_end >= start);
        let forbidden = forbidden_registers.get(&value);
        let available = |register: &&'static str| {
            !forbidden.is_some_and(|set| set.contains(*register))
                && !active
                    .iter()
                    .any(|(_, active_register)| *active_register == *register)
        };
        let register = if crosses_call.contains(&value) {
            callee_saved
                .iter()
                .copied()
                .find(|register| available(register))
        } else {
            caller_saved
                .iter()
                .chain(callee_saved.iter())
                .copied()
                .find(|register| available(register))
        };
        if let Some(register) = register {
            locations.insert(value, Location::Register(register));
            active.push((end, register));
        } else {
            locations.insert(value, Location::Spill { slot: spill_slots });
            spill_slots =
                spill_slots
                    .checked_add(1)
                    .ok_or_else(|| AllocationError::SpillCountOverflow {
                        function: function.name.clone(),
                    })?;
        }
    }

    let mut callee_saved_used: Vec<_> = locations
        .values()
        .filter_map(|location| match location {
            Location::Register(register) if callee_saved.contains(register) => Some(*register),
            _ => None,
        })
        .collect();
    callee_saved_used.sort_unstable();
    callee_saved_used.dedup();

    let live_in_map = function
        .blocks
        .iter()
        .enumerate()
        .map(|(index, block)| (block.id, ordered(&live_in[index])))
        .collect();
    let live_out_map = function
        .blocks
        .iter()
        .enumerate()
        .map(|(index, block)| (block.id, ordered(&live_out[index])))
        .collect();

    Ok(FunctionAllocation {
        function: function.name.clone(),
        locations,
        callee_saved_used,
        spill_slots,
        live_in: live_in_map,
        live_out: live_out_map,
    })
}

/// Allocates virtual SSA values deterministically. Spill slots are logical here;
/// frame planning assigns offsets and the encoder expands spill/reload operations.
pub fn allocate_registers(program: &SelectedProgram) -> Result<AllocatedProgram, AllocationError> {
    let functions = program
        .functions
        .iter()
        .map(|function| allocate_function(function, program.architecture))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(AllocatedProgram {
        target_triple: program.target_triple.clone(),
        architecture: program.architecture,
        functions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Span;
    use crate::backend::lir::{LirSignature, LirType};
    use crate::backend::select::{
        Aarch64Opcode, SelectedBlock, SelectedInstruction, SelectedOperand, TargetOpcode, X86Opcode,
    };

    fn selected_program(
        architecture: Architecture,
        blocks: Vec<super::super::select::SelectedBlock>,
    ) -> SelectedProgram {
        SelectedProgram {
            target_triple: match architecture {
                Architecture::X86_64 => "x86_64-unknown-linux-gnu",
                Architecture::Aarch64 => "aarch64-linux-android",
            }
            .into(),
            architecture,
            functions: vec![SelectedFunction {
                name: "test".into(),
                signature: LirSignature {
                    parameters: Vec::new(),
                    result: LirType::Unit,
                },
                entry: LirBlockId(0),
                blocks,
                contracts: Vec::new(),
            }],
        }
    }

    fn constant(value: u32) -> SelectedInstruction {
        SelectedInstruction {
            result: LirValueId(value),
            ty: LirType::Integer {
                bits: 64,
                signed: true,
            },
            opcode: TargetOpcode::X86_64(X86Opcode::LoadSigned),
            operands: vec![SelectedOperand::SignedImmediate(value as i128)],
            numeric_contract: None,
            source: Span::new(0, 1),
        }
    }

    #[test]
    fn values_live_across_calls_use_callee_saved_registers() {
        let blocks = vec![SelectedBlock {
            id: LirBlockId(0),
            parameters: Vec::new(),
            instructions: vec![
                constant(0),
                SelectedInstruction {
                    result: LirValueId(1),
                    ty: LirType::Unit,
                    opcode: TargetOpcode::X86_64(X86Opcode::Call),
                    operands: vec![SelectedOperand::Symbol("callee".into())],
                    numeric_contract: None,
                    source: Span::new(1, 2),
                },
                SelectedInstruction {
                    result: LirValueId(2),
                    ty: LirType::Integer {
                        bits: 64,
                        signed: true,
                    },
                    opcode: TargetOpcode::X86_64(X86Opcode::Add),
                    operands: vec![
                        SelectedOperand::Value(LirValueId(0)),
                        SelectedOperand::Value(LirValueId(0)),
                    ],
                    numeric_contract: None,
                    source: Span::new(2, 3),
                },
            ],
            terminator: SelectedTerminator::Return {
                opcode: TargetOpcode::X86_64(X86Opcode::Return),
                value: Some(LirValueId(2)),
            },
        }];
        let allocation = allocate_registers(&selected_program(Architecture::X86_64, blocks))
            .expect("allocation");
        assert!(matches!(
            &allocation.functions[0].locations[&LirValueId(0)],
            Location::Register("rbx" | "r12" | "r13" | "r14" | "r15")
        ));
        assert!(allocation.functions[0].callee_saved_used.contains(
            &match &allocation.functions[0].locations[&LirValueId(0)] {
                Location::Register(register) => *register,
                Location::Spill { .. } =>
                    panic!("single call-crossing value should fit in a callee-saved register"),
            }
        ));
    }

    #[test]
    fn x86_division_clobbers_are_excluded_from_other_live_values() {
        let blocks = vec![SelectedBlock {
            id: LirBlockId(0),
            parameters: Vec::new(),
            instructions: vec![
                constant(0),
                constant(1),
                SelectedInstruction {
                    result: LirValueId(2),
                    ty: LirType::Integer {
                        bits: 64,
                        signed: true,
                    },
                    opcode: TargetOpcode::X86_64(X86Opcode::SignedDivide),
                    operands: vec![
                        SelectedOperand::Value(LirValueId(0)),
                        SelectedOperand::Value(LirValueId(1)),
                    ],
                    numeric_contract: None,
                    source: Span::new(1, 2),
                },
                SelectedInstruction {
                    result: LirValueId(3),
                    ty: LirType::Integer {
                        bits: 64,
                        signed: true,
                    },
                    opcode: TargetOpcode::X86_64(X86Opcode::Add),
                    operands: vec![
                        SelectedOperand::Value(LirValueId(0)),
                        SelectedOperand::Value(LirValueId(2)),
                    ],
                    numeric_contract: None,
                    source: Span::new(2, 3),
                },
            ],
            terminator: SelectedTerminator::Return {
                opcode: TargetOpcode::X86_64(X86Opcode::Return),
                value: Some(LirValueId(3)),
            },
        }];
        let allocation = allocate_registers(&selected_program(Architecture::X86_64, blocks))
            .expect("allocation");
        let register = match &allocation.functions[0].locations[&LirValueId(0)] {
            Location::Register(register) => *register,
            Location::Spill { .. } => panic!("register pressure is low"),
        };
        assert_ne!(register, "rax");
        assert_ne!(register, "rdx");
    }

    #[test]
    fn high_register_pressure_creates_deterministic_spills() {
        let mut parameters = Vec::new();
        let mut instructions = Vec::new();
        for index in 0..28_u32 {
            parameters.push((
                LirValueId(index),
                LirType::Integer {
                    bits: 64,
                    signed: true,
                },
            ));
        }
        let mut accumulator = LirValueId(0);
        for index in 1..28_u32 {
            let result = LirValueId(100 + index);
            instructions.push(SelectedInstruction {
                result,
                ty: LirType::Integer {
                    bits: 64,
                    signed: true,
                },
                opcode: TargetOpcode::X86_64(X86Opcode::Add),
                operands: vec![
                    SelectedOperand::Value(accumulator),
                    SelectedOperand::Value(LirValueId(index)),
                ],
                numeric_contract: None,
                source: Span::new(index as usize, index as usize + 1),
            });
            accumulator = result;
        }
        let blocks = vec![SelectedBlock {
            id: LirBlockId(0),
            parameters,
            instructions,
            terminator: SelectedTerminator::Return {
                opcode: TargetOpcode::X86_64(X86Opcode::Return),
                value: Some(accumulator),
            },
        }];
        let first = allocate_registers(&selected_program(Architecture::X86_64, blocks.clone()))
            .expect("allocation");
        let second = allocate_registers(&selected_program(Architecture::X86_64, blocks))
            .expect("repeat allocation");
        assert!(first.functions[0].spill_slots > 0);
        assert_eq!(first, second);
    }

    #[test]
    fn arm64_allocation_uses_aapcs64_callee_saved_registers_across_calls() {
        let blocks = vec![SelectedBlock {
            id: LirBlockId(0),
            parameters: Vec::new(),
            instructions: vec![
                constant(0),
                SelectedInstruction {
                    result: LirValueId(1),
                    ty: LirType::Unit,
                    opcode: TargetOpcode::Aarch64(Aarch64Opcode::Call),
                    operands: vec![SelectedOperand::Symbol("callee".into())],
                    numeric_contract: None,
                    source: Span::new(1, 2),
                },
                SelectedInstruction {
                    result: LirValueId(2),
                    ty: LirType::Integer {
                        bits: 64,
                        signed: true,
                    },
                    opcode: TargetOpcode::Aarch64(Aarch64Opcode::Add),
                    operands: vec![
                        SelectedOperand::Value(LirValueId(0)),
                        SelectedOperand::Value(LirValueId(0)),
                    ],
                    numeric_contract: None,
                    source: Span::new(2, 3),
                },
            ],
            terminator: SelectedTerminator::Return {
                opcode: TargetOpcode::Aarch64(Aarch64Opcode::Return),
                value: Some(LirValueId(2)),
            },
        }];
        let allocation = allocate_registers(&selected_program(Architecture::Aarch64, blocks))
            .expect("allocation");
        assert!(matches!(
            &allocation.functions[0].locations[&LirValueId(0)],
            Location::Register(
                "x19" | "x20" | "x21" | "x22" | "x23" | "x24" | "x25" | "x26" | "x27" | "x28"
            )
        ));
    }
}
