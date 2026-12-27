//! Deterministic first-order trait obligation solver.
//!
//! The solver provides coherence checking and unique implementation selection
//! over the structural type terms. It intentionally does not implement
//! specialization, negative implementations, orphan rules, or source syntax.

use std::collections::BTreeMap;

use crate::type_engine::{
    GenericSubstitution, InferenceCapacityError, InferenceTable, TypeTerm,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TraitId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ImplId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitObligation {
    pub trait_id: TraitId,
    pub self_type: TypeTerm,
    pub arguments: Vec<TypeTerm>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImplDefinition {
    pub id: ImplId,
    pub trait_id: TraitId,
    pub self_pattern: TypeTerm,
    pub arguments: Vec<TypeTerm>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitSolution {
    pub implementation: ImplId,
    pub substitution: GenericSubstitution,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraitSolverError {
    DuplicateTrait(TraitId),
    UnknownTrait(TraitId),
    DuplicateImplementation(ImplId),
    OverlappingImplementations {
        existing: ImplId,
        candidate: ImplId,
    },
    TraitArityMismatch {
        trait_id: TraitId,
        expected: usize,
        actual: usize,
    },
    Unsatisfied(TraitObligation),
    Ambiguous {
        obligation: TraitObligation,
        candidates: Vec<ImplId>,
    },
    InferenceCapacity,
}

impl std::fmt::Display for TraitSolverError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateTrait(id) => write!(formatter, "trait {id:?} is already registered"),
            Self::UnknownTrait(id) => write!(formatter, "trait {id:?} is not registered"),
            Self::DuplicateImplementation(id) => {
                write!(formatter, "implementation {id:?} is already registered")
            }
            Self::OverlappingImplementations {
                existing,
                candidate,
            } => write!(
                formatter,
                "implementation {candidate:?} overlaps with {existing:?}"
            ),
            Self::TraitArityMismatch {
                trait_id,
                expected,
                actual,
            } => write!(
                formatter,
                "trait {trait_id:?} expects {expected} argument(s), received {actual}"
            ),
            Self::Unsatisfied(obligation) => {
                write!(formatter, "trait obligation is not satisfied: {obligation:?}")
            }
            Self::Ambiguous {
                obligation,
                candidates,
            } => write!(
                formatter,
                "trait obligation {obligation:?} is ambiguous between {candidates:?}"
            ),
            Self::InferenceCapacity => {
                formatter.write_str("trait solver inference capacity exceeded")
            }
        }
    }
}

impl std::error::Error for TraitSolverError {}

impl From<InferenceCapacityError> for TraitSolverError {
    fn from(_: InferenceCapacityError) -> Self {
        Self::InferenceCapacity
    }
}

type ImplMatch = Option<(InferenceTable, GenericSubstitution)>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraitSolver {
    trait_arities: BTreeMap<TraitId, usize>,
    implementations: BTreeMap<TraitId, Vec<ImplDefinition>>,
}

impl TraitSolver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_trait(
        &mut self,
        trait_id: TraitId,
        generic_arity: usize,
    ) -> Result<(), TraitSolverError> {
        if self.trait_arities.contains_key(&trait_id) {
            return Err(TraitSolverError::DuplicateTrait(trait_id));
        }
        self.trait_arities.insert(trait_id, generic_arity);
        Ok(())
    }

    pub fn register_impl(
        &mut self,
        implementation: ImplDefinition,
    ) -> Result<(), TraitSolverError> {
        let expected_arity = self
            .trait_arities
            .get(&implementation.trait_id)
            .copied()
            .ok_or(TraitSolverError::UnknownTrait(implementation.trait_id))?;
        if implementation.arguments.len() != expected_arity {
            return Err(TraitSolverError::TraitArityMismatch {
                trait_id: implementation.trait_id,
                expected: expected_arity,
                actual: implementation.arguments.len(),
            });
        }
        if self
            .implementations
            .values()
            .flatten()
            .any(|existing| existing.id == implementation.id)
        {
            return Err(TraitSolverError::DuplicateImplementation(
                implementation.id,
            ));
        }

        if let Some(existing_implementations) =
            self.implementations.get(&implementation.trait_id)
        {
            for existing in existing_implementations {
                if Self::heads_overlap(existing, &implementation)? {
                    return Err(TraitSolverError::OverlappingImplementations {
                        existing: existing.id,
                        candidate: implementation.id,
                    });
                }
            }
        }

        let entries = self
            .implementations
            .entry(implementation.trait_id)
            .or_default();
        entries.push(implementation);
        entries.sort_by_key(|entry| entry.id);
        Ok(())
    }

    fn heads_overlap(
        left: &ImplDefinition,
        right: &ImplDefinition,
    ) -> Result<bool, TraitSolverError> {
        if left.arguments.len() != right.arguments.len() {
            return Ok(false);
        }
        let mut inference = InferenceTable::new();
        let mut left_substitution = GenericSubstitution::new();
        let mut right_substitution = GenericSubstitution::new();
        let left_self = left_substitution.instantiate(&left.self_pattern, &mut inference)?;
        let right_self = right_substitution.instantiate(&right.self_pattern, &mut inference)?;
        if inference.unify(&left_self, &right_self).is_err() {
            return Ok(false);
        }
        for (left_argument, right_argument) in
            left.arguments.iter().zip(&right.arguments)
        {
            let left_argument =
                left_substitution.instantiate(left_argument, &mut inference)?;
            let right_argument =
                right_substitution.instantiate(right_argument, &mut inference)?;
            if inference.unify(&left_argument, &right_argument).is_err() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn match_impl(
        implementation: &ImplDefinition,
        obligation: &TraitObligation,
        base_inference: &InferenceTable,
    ) -> Result<ImplMatch, TraitSolverError> {
        if implementation.arguments.len() != obligation.arguments.len() {
            return Ok(None);
        }
        let mut inference = base_inference.clone();
        let mut substitution = GenericSubstitution::new();
        let self_pattern =
            substitution.instantiate(&implementation.self_pattern, &mut inference)?;
        if inference
            .unify(&self_pattern, &obligation.self_type)
            .is_err()
        {
            return Ok(None);
        }

        for (pattern, actual) in implementation.arguments.iter().zip(&obligation.arguments) {
            let pattern = substitution.instantiate(pattern, &mut inference)?;
            if inference.unify(&pattern, actual).is_err() {
                return Ok(None);
            }
        }
        Ok(Some((inference, substitution)))
    }

    pub fn solve(
        &self,
        obligation: &TraitObligation,
        inference: &mut InferenceTable,
    ) -> Result<TraitSolution, TraitSolverError> {
        let expected_arity = self
            .trait_arities
            .get(&obligation.trait_id)
            .copied()
            .ok_or(TraitSolverError::UnknownTrait(obligation.trait_id))?;
        if obligation.arguments.len() != expected_arity {
            return Err(TraitSolverError::TraitArityMismatch {
                trait_id: obligation.trait_id,
                expected: expected_arity,
                actual: obligation.arguments.len(),
            });
        }

        let mut matches = Vec::new();
        if let Some(implementations) = self.implementations.get(&obligation.trait_id) {
            for implementation in implementations {
                if let Some((trial_inference, substitution)) =
                    Self::match_impl(implementation, obligation, inference)?
                {
                    matches.push((implementation.id, trial_inference, substitution));
                }
            }
        }

        match matches.len() {
            0 => Err(TraitSolverError::Unsatisfied(obligation.clone())),
            1 => {
                let (implementation, solved_inference, substitution) =
                    matches.pop().expect("one trait implementation match");
                *inference = solved_inference;
                Ok(TraitSolution {
                    implementation,
                    substitution,
                })
            }
            _ => Err(TraitSolverError::Ambiguous {
                obligation: obligation.clone(),
                candidates: matches.into_iter().map(|(id, _, _)| id).collect(),
            }),
        }
    }

    pub fn implementation_count(&self, trait_id: TraitId) -> usize {
        self.implementations
            .get(&trait_id)
            .map_or(0, Vec::len)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ImplDefinition, ImplId, TraitId, TraitObligation, TraitSolver, TraitSolverError,
    };
    use crate::type_engine::{
        InferenceTable, TypeDefId, TypeParameterId, TypeTerm,
    };
    use crate::types::Type;

    #[test]
    fn resolves_a_unique_concrete_implementation() {
        let trait_id = TraitId(1);
        let mut solver = TraitSolver::new();
        solver.register_trait(trait_id, 0).unwrap();
        solver
            .register_impl(ImplDefinition {
                id: ImplId(10),
                trait_id,
                self_pattern: TypeTerm::Concrete(Type::Bool),
                arguments: vec![],
            })
            .unwrap();
        let obligation = TraitObligation {
            trait_id,
            self_type: TypeTerm::Concrete(Type::Bool),
            arguments: vec![],
        };
        let solution = solver
            .solve(&obligation, &mut InferenceTable::new())
            .unwrap();
        assert_eq!(solution.implementation, ImplId(10));
    }

    #[test]
    fn instantiates_generic_impl_parameters_for_the_obligation() {
        let trait_id = TraitId(2);
        let definition = TypeDefId(20);
        let parameter = TypeTerm::Parameter(TypeParameterId(0));
        let mut solver = TraitSolver::new();
        solver.register_trait(trait_id, 0).unwrap();
        solver
            .register_impl(ImplDefinition {
                id: ImplId(21),
                trait_id,
                self_pattern: TypeTerm::Nominal {
                    definition,
                    arguments: vec![parameter.clone()],
                },
                arguments: vec![],
            })
            .unwrap();

        let obligation = TraitObligation {
            trait_id,
            self_type: TypeTerm::Nominal {
                definition,
                arguments: vec![TypeTerm::Concrete(Type::Bool)],
            },
            arguments: vec![],
        };
        let mut inference = InferenceTable::new();
        let solution = solver.solve(&obligation, &mut inference).unwrap();
        let variable = solution
            .substitution
            .get(TypeParameterId(0))
            .expect("generic parameter substitution");
        assert_eq!(
            inference.resolve(variable),
            TypeTerm::Concrete(Type::Bool)
        );
    }

    #[test]
    fn generic_parameters_are_shared_between_self_type_and_trait_arguments() {
        let trait_id = TraitId(7);
        let definition = TypeDefId(70);
        let parameter = TypeTerm::Parameter(TypeParameterId(0));
        let mut solver = TraitSolver::new();
        solver.register_trait(trait_id, 1).unwrap();
        solver
            .register_impl(ImplDefinition {
                id: ImplId(71),
                trait_id,
                self_pattern: TypeTerm::Nominal {
                    definition,
                    arguments: vec![parameter.clone()],
                },
                arguments: vec![parameter],
            })
            .unwrap();

        let mut inference = InferenceTable::new();
        let obligation = TraitObligation {
            trait_id,
            self_type: TypeTerm::Nominal {
                definition,
                arguments: vec![TypeTerm::Concrete(Type::Bool)],
            },
            arguments: vec![TypeTerm::Concrete(Type::Bool)],
        };
        assert_eq!(
            solver.solve(&obligation, &mut inference).unwrap().implementation,
            ImplId(71)
        );

        let conflicting = TraitObligation {
            trait_id,
            self_type: TypeTerm::Nominal {
                definition,
                arguments: vec![TypeTerm::Concrete(Type::Bool)],
            },
            arguments: vec![TypeTerm::Concrete(Type::Unit)],
        };
        assert!(matches!(
            solver.solve(&conflicting, &mut InferenceTable::new()),
            Err(TraitSolverError::Unsatisfied(_))
        ));
    }

    #[test]
    fn coherence_rejects_a_generic_impl_overlapping_a_concrete_impl() {
        let trait_id = TraitId(3);
        let mut solver = TraitSolver::new();
        solver.register_trait(trait_id, 0).unwrap();
        solver
            .register_impl(ImplDefinition {
                id: ImplId(30),
                trait_id,
                self_pattern: TypeTerm::Concrete(Type::Bool),
                arguments: vec![],
            })
            .unwrap();
        let overlapping = ImplDefinition {
            id: ImplId(31),
            trait_id,
            self_pattern: TypeTerm::Parameter(TypeParameterId(0)),
            arguments: vec![],
        };
        assert!(matches!(
            solver.register_impl(overlapping),
            Err(TraitSolverError::OverlappingImplementations { .. })
        ));
    }

    #[test]
    fn unrelated_nominal_types_do_not_overlap() {
        let trait_id = TraitId(4);
        let mut solver = TraitSolver::new();
        solver.register_trait(trait_id, 0).unwrap();
        for (id, definition) in [(40, 4), (41, 5)] {
            solver
                .register_impl(ImplDefinition {
                    id: ImplId(id),
                    trait_id,
                    self_pattern: TypeTerm::Nominal {
                        definition: TypeDefId(definition),
                        arguments: vec![],
                    },
                    arguments: vec![],
                })
                .unwrap();
        }
        assert_eq!(solver.implementation_count(trait_id), 2);
    }

    #[test]
    fn unsatisfied_obligations_leave_inference_state_unchanged() {
        let trait_id = TraitId(5);
        let mut solver = TraitSolver::new();
        solver.register_trait(trait_id, 0).unwrap();
        let obligation = TraitObligation {
            trait_id,
            self_type: TypeTerm::Concrete(Type::Bool),
            arguments: vec![],
        };
        let mut inference = InferenceTable::new();
        let variable = inference.fresh_variable();
        assert!(matches!(
            solver.solve(&obligation, &mut inference),
            Err(TraitSolverError::Unsatisfied(_))
        ));
        assert_eq!(inference.resolve(&variable), variable);
    }

    #[test]
    fn trait_arity_is_checked_before_candidate_search() {
        let trait_id = TraitId(6);
        let mut solver = TraitSolver::new();
        solver.register_trait(trait_id, 1).unwrap();
        let obligation = TraitObligation {
            trait_id,
            self_type: TypeTerm::Concrete(Type::Bool),
            arguments: vec![],
        };
        assert!(matches!(
            solver.solve(&obligation, &mut InferenceTable::new()),
            Err(TraitSolverError::TraitArityMismatch { .. })
        ));
    }

}
