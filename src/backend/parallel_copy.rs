//! Deterministic resolution of SSA edge parallel copies.

use super::lir::LirType;
use super::regalloc::Location;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParallelCopy {
    pub source: Location,
    pub destination: Location,
    pub ty: LirType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParallelCopyError {
    ScratchRegisterAlreadyUsed,
    ConflictingSourceTypes,
}

/// Produces a sequential move list with the same simultaneous-copy semantics.
/// Cycles are broken by saving one old source value into a reserved scratch register.
pub fn resolve_parallel_copies(
    mut pending: Vec<ParallelCopy>,
    scratch_register: &'static str,
) -> Result<Vec<ParallelCopy>, ParallelCopyError> {
    let scratch = Location::Register(scratch_register);
    if pending
        .iter()
        .any(|copy| copy.source == scratch || copy.destination == scratch)
    {
        return Err(ParallelCopyError::ScratchRegisterAlreadyUsed);
    }

    pending.retain(|copy| copy.source != copy.destination);
    let mut resolved = Vec::with_capacity(pending.len().saturating_mul(2));

    while !pending.is_empty() {
        let ready = pending.iter().position(|copy| {
            !pending
                .iter()
                .any(|candidate| candidate.source == copy.destination)
        });
        if let Some(index) = ready {
            resolved.push(pending.remove(index));
            continue;
        }

        let saved_source = pending[0].source.clone();
        let saved_type = pending[0].ty;
        if pending
            .iter()
            .any(|copy| copy.source == saved_source && copy.ty != saved_type)
        {
            return Err(ParallelCopyError::ConflictingSourceTypes);
        }
        resolved.push(ParallelCopy {
            source: saved_source.clone(),
            destination: scratch.clone(),
            ty: saved_type,
        });
        for copy in &mut pending {
            if copy.source == saved_source {
                copy.source = scratch.clone();
            }
        }
    }

    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn register(name: &'static str) -> Location {
        Location::Register(name)
    }

    fn copy(source: &'static str, destination: &'static str) -> ParallelCopy {
        ParallelCopy {
            source: register(source),
            destination: register(destination),
            ty: LirType::Integer {
                bits: 64,
                signed: true,
            },
        }
    }

    #[test]
    fn removes_identity_copies_and_orders_acyclic_moves() {
        let resolved = resolve_parallel_copies(
            vec![copy("rax", "rax"), copy("rbx", "rcx"), copy("rcx", "rdx")],
            "r10",
        )
        .expect("acyclic copies");
        assert_eq!(resolved, vec![copy("rcx", "rdx"), copy("rbx", "rcx")]);
    }

    #[test]
    fn resolves_two_register_swap_without_losing_either_old_value() {
        let resolved = resolve_parallel_copies(vec![copy("rbx", "r12"), copy("r12", "rbx")], "r10")
            .expect("two-register cycle");
        assert_eq!(
            resolved,
            vec![copy("rbx", "r10"), copy("r12", "rbx"), copy("r10", "r12")]
        );
    }

    #[test]
    fn resolves_three_register_cycle_deterministically() {
        let resolved = resolve_parallel_copies(
            vec![copy("rax", "rbx"), copy("rbx", "rcx"), copy("rcx", "rax")],
            "r10",
        )
        .expect("three-register cycle");
        assert_eq!(
            resolved,
            vec![
                copy("rax", "r10"),
                copy("rcx", "rax"),
                copy("rbx", "rcx"),
                copy("r10", "rbx"),
            ]
        );
    }

    #[test]
    fn resolves_cycles_that_cross_register_and_spill_locations() {
        let ty = LirType::Integer {
            bits: 64,
            signed: true,
        };
        let spill_zero = Location::Spill { slot: 0 };
        let spill_one = Location::Spill { slot: 1 };
        let resolved = resolve_parallel_copies(
            vec![
                ParallelCopy {
                    source: spill_zero.clone(),
                    destination: spill_one.clone(),
                    ty,
                },
                ParallelCopy {
                    source: spill_one.clone(),
                    destination: spill_zero.clone(),
                    ty,
                },
            ],
            "r10",
        )
        .expect("spilled cycle");
        assert_eq!(
            resolved,
            vec![
                ParallelCopy {
                    source: spill_zero,
                    destination: register("r10"),
                    ty,
                },
                ParallelCopy {
                    source: spill_one.clone(),
                    destination: Location::Spill { slot: 0 },
                    ty,
                },
                ParallelCopy {
                    source: register("r10"),
                    destination: spill_one,
                    ty,
                },
            ]
        );
    }

    #[test]
    fn rejects_one_source_used_with_conflicting_types_in_a_cycle() {
        let mut narrow = copy("rbx", "r13");
        narrow.ty = LirType::Integer {
            bits: 32,
            signed: false,
        };
        assert_eq!(
            resolve_parallel_copies(
                vec![
                    copy("rbx", "r12"),
                    copy("r12", "rbx"),
                    narrow,
                    copy("r13", "rbx"),
                ],
                "r10",
            ),
            Err(ParallelCopyError::ConflictingSourceTypes)
        );
    }

    #[test]
    fn rejects_a_scratch_register_that_is_already_in_the_copy_set() {
        assert_eq!(
            resolve_parallel_copies(vec![copy("r10", "rax")], "r10"),
            Err(ParallelCopyError::ScratchRegisterAlreadyUsed)
        );
    }
}
