//! Constraint-based trait obligation solver with coherence and bounded search.
//!
//! The solver provides coherence checking and unique implementation selection
//! over the structural type terms. It intentionally does not implement
//! specialization, negative implementations, orphan rules, or source syntax.

use std::collections::{BTreeMap, BTreeSet};

use crate::type_engine::{
    GenericSubstitution, InferenceCapacityError, InferenceTable, TypeParameterId, TypeTerm,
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
    RecursiveObligation(TraitObligation),
    RecursionLimit { limit: usize },
    CandidateLimit { limit: usize },
    UnconstrainedImplementationParameter(TypeParameterId),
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
            Self::RecursiveObligation(obligation) => write!(
                formatter,
                "recursive trait obligation has no coinductive rule: {obligation:?}"
            ),
            Self::RecursionLimit { limit } => {
                write!(formatter, "trait solver recursion limit ({limit}) exceeded")
            }
            Self::CandidateLimit { limit } => {
                write!(formatter, "trait solver candidate limit ({limit}) exceeded")
            }
            Self::UnconstrainedImplementationParameter(parameter) => write!(
                formatter,
                "implementation generic parameter {parameter:?} does not occur in its head"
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

/// Resource limits for recursive obligation search. Exceeding a limit is an
/// explicit compiler error, never an implicit success or an unsatisfied trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraitSolverLimits {
    pub max_recursion_depth: usize,
    pub max_candidate_evaluations: usize,
}

impl Default for TraitSolverLimits {
    fn default() -> Self {
        Self {
            max_recursion_depth: 64,
            max_candidate_evaluations: 100_000,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraitSolver {
    trait_arities: BTreeMap<TraitId, usize>,
    implementations: BTreeMap<TraitId, Vec<ImplDefinition>>,
    implementation_obligations: BTreeMap<ImplId, Vec<TraitObligation>>,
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
        self.register_impl_with_obligations(implementation, Vec::new())
    }

    /// Register an implementation together with its generic where-clauses.
    /// Registration is transactional: malformed obligations, unconstrained
    /// parameters, duplicate IDs and overlapping heads leave the solver intact.
    pub fn register_impl_with_obligations(
        &mut self,
        implementation: ImplDefinition,
        obligations: Vec<TraitObligation>,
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

        let mut head_parameters = BTreeSet::new();
        Self::collect_parameters(&implementation.self_pattern, &mut head_parameters);
        for argument in &implementation.arguments {
            Self::collect_parameters(argument, &mut head_parameters);
        }
        for obligation in &obligations {
            let expected = self
                .trait_arities
                .get(&obligation.trait_id)
                .copied()
                .ok_or(TraitSolverError::UnknownTrait(obligation.trait_id))?;
            if obligation.arguments.len() != expected {
                return Err(TraitSolverError::TraitArityMismatch {
                    trait_id: obligation.trait_id,
                    expected,
                    actual: obligation.arguments.len(),
                });
            }
            let mut required_parameters = BTreeSet::new();
            Self::collect_parameters(&obligation.self_type, &mut required_parameters);
            for argument in &obligation.arguments {
                Self::collect_parameters(argument, &mut required_parameters);
            }
            if let Some(unconstrained) = required_parameters
                .difference(&head_parameters)
                .next()
                .copied()
            {
                return Err(TraitSolverError::UnconstrainedImplementationParameter(
                    unconstrained,
                ));
            }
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

        let implementation_id = implementation.id;
        let entries = self
            .implementations
            .entry(implementation.trait_id)
            .or_default();
        entries.push(implementation);
        entries.sort_by_key(|entry| entry.id);
        self.implementation_obligations
            .insert(implementation_id, obligations);
        Ok(())
    }

    fn collect_parameters(
        term: &TypeTerm,
        output: &mut BTreeSet<TypeParameterId>,
    ) {
        match term {
            TypeTerm::Parameter(parameter) => {
                output.insert(*parameter);
            }
            TypeTerm::Tuple(items) => {
                for item in items {
                    Self::collect_parameters(item, output);
                }
            }
            TypeTerm::Function { parameters, result } => {
                for parameter in parameters {
                    Self::collect_parameters(parameter, output);
                }
                Self::collect_parameters(result, output);
            }
            TypeTerm::Reference { target, .. } => Self::collect_parameters(target, output),
            TypeTerm::Array { element, .. } => Self::collect_parameters(element, output),
            TypeTerm::Named { arguments, .. } | TypeTerm::Nominal { arguments, .. } => {
                for argument in arguments {
                    Self::collect_parameters(argument, output);
                }
            }
            TypeTerm::Concrete(_) | TypeTerm::Variable(_) => {}
        }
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
        for (left_argument, right_argument) in left.arguments.iter().zip(&right.arguments) {
            let left_argument = left_substitution.instantiate(left_argument, &mut inference)?;
            let right_argument = right_substitution.instantiate(right_argument, &mut inference)?;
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
        let self_pattern = substitution.instantiate(&implementation.self_pattern, &mut inference)?;
        if inference.unify(&self_pattern, &obligation.self_type).is_err() {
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
        self.solve_with_limits(obligation, inference, TraitSolverLimits::default())
    }

    /// Solve an obligation and all implementation where-clauses. Inference
    /// changes are committed only when the complete proof search succeeds.
    pub fn solve_with_limits(
        &self,
        obligation: &TraitObligation,
        inference: &mut InferenceTable,
        limits: TraitSolverLimits,
    ) -> Result<TraitSolution, TraitSolverError> {
        let mut trial_inference = inference.clone();
        let mut stack = Vec::new();
        let mut candidate_evaluations = 0usize;
        let solution = self.solve_inner(
            obligation,
            &mut trial_inference,
            &mut stack,
            0,
            &mut candidate_evaluations,
            limits,
        )?;
        *inference = trial_inference;
        Ok(solution)
    }

    fn solve_inner(
        &self,
        obligation: &TraitObligation,
        inference: &mut InferenceTable,
        stack: &mut Vec<TraitObligation>,
        depth: usize,
        candidate_evaluations: &mut usize,
        limits: TraitSolverLimits,
    ) -> Result<TraitSolution, TraitSolverError> {
        if depth >= limits.max_recursion_depth {
            return Err(TraitSolverError::RecursionLimit {
                limit: limits.max_recursion_depth,
            });
        }
        // Normalize through the current inference state before cycle detection.
        // Otherwise Foo<?T> and Foo<Bool> could evade the recursion guard even
        // when ?T is already bound to Bool.
        let obligation = TraitObligation {
            trait_id: obligation.trait_id,
            self_type: inference.resolve(&obligation.self_type),
            arguments: obligation
                .arguments
                .iter()
                .map(|argument| inference.resolve(argument))
                .collect(),
        };
        if stack.iter().any(|active| active == &obligation) {
            return Err(TraitSolverError::RecursiveObligation(obligation));
        }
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

        stack.push(obligation.clone());
        let result = self.solve_candidates(
            &obligation,
            inference,
            stack,
            depth,
            candidate_evaluations,
            limits,
        );
        let _ = stack.pop();
        result
    }

    fn solve_candidates(
        &self,
        obligation: &TraitObligation,
        inference: &mut InferenceTable,
        stack: &mut Vec<TraitObligation>,
        depth: usize,
        candidate_evaluations: &mut usize,
        limits: TraitSolverLimits,
    ) -> Result<TraitSolution, TraitSolverError> {
        let mut matches = Vec::new();
        if let Some(implementations) = self.implementations.get(&obligation.trait_id) {
            for implementation in implementations {
                *candidate_evaluations = (*candidate_evaluations)
                    .checked_add(1)
                    .ok_or(TraitSolverError::CandidateLimit {
                        limit: limits.max_candidate_evaluations,
                    })?;
                if *candidate_evaluations > limits.max_candidate_evaluations {
                    return Err(TraitSolverError::CandidateLimit {
                        limit: limits.max_candidate_evaluations,
                    });
                }
                let Some((mut trial_inference, mut substitution)) =
                    Self::match_impl(implementation, obligation, inference)?
                else {
                    continue;
                };

                let mut applicable = true;
                if let Some(requirements) =
                    self.implementation_obligations.get(&implementation.id)
                {
                    for requirement in requirements {
                        let instantiated = TraitObligation {
                            trait_id: requirement.trait_id,
                            self_type: substitution
                                .instantiate(&requirement.self_type, &mut trial_inference)?,
                            arguments: requirement
                                .arguments
                                .iter()
                                .map(|argument| {
                                    substitution.instantiate(argument, &mut trial_inference)
                                })
                                .collect::<Result<_, _>>()?,
                        };
                        match self.solve_inner(
                            &instantiated,
                            &mut trial_inference,
                            stack,
                            depth + 1,
                            candidate_evaluations,
                            limits,
                        ) {
                            Ok(_) => {}
                            Err(TraitSolverError::Unsatisfied(_)) => {
                                applicable = false;
                                break;
                            }
                            Err(error) => return Err(error),
                        }
                    }
                }
                if applicable {
                    matches.push((implementation.id, trial_inference, substitution));
                }
            }
        }

        match matches.len() {
            0 => Err(TraitSolverError::Unsatisfied(obligation.clone())),
            1 => {
                let (implementation, solved_inference, substitution) = matches
                    .pop()
                    .ok_or_else(|| TraitSolverError::Unsatisfied(obligation.clone()))?;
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
        self.implementations.get(&trait_id).map_or(0, Vec::len)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ImplDefinition, ImplId, TraitId, TraitObligation, TraitSolver, TraitSolverError,
    };
    use crate::type_engine::{InferenceTable, TypeDefId, TypeParameterId, TypeTerm};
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
        assert_eq!(inference.resolve(variable), TypeTerm::Concrete(Type::Bool));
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
    fn generic_impl_where_clauses_are_solved_recursively() {
        let copy_trait = TraitId(20);
        let display_trait = TraitId(21);
        let parameter = TypeParameterId(20);
        let mut solver = TraitSolver::new();
        solver.register_trait(copy_trait, 0).unwrap();
        solver.register_trait(display_trait, 0).unwrap();
        solver
            .register_impl(ImplDefinition {
                id: ImplId(200),
                trait_id: copy_trait,
                self_pattern: TypeTerm::Concrete(Type::Bool),
                arguments: vec![],
            })
            .unwrap();
        solver
            .register_impl_with_obligations(
                ImplDefinition {
                    id: ImplId(201),
                    trait_id: display_trait,
                    self_pattern: TypeTerm::Named {
                        name: "Caja".into(),
                        arguments: vec![TypeTerm::Parameter(parameter)],
                    },
                    arguments: vec![],
                },
                vec![TraitObligation {
                    trait_id: copy_trait,
                    self_type: TypeTerm::Parameter(parameter),
                    arguments: vec![],
                }],
            )
            .unwrap();

        let obligation = TraitObligation {
            trait_id: display_trait,
            self_type: TypeTerm::Named {
                name: "Caja".into(),
                arguments: vec![TypeTerm::Concrete(Type::Bool)],
            },
            arguments: vec![],
        };
        let solution = solver.solve(&obligation, &mut InferenceTable::new()).unwrap();
        assert_eq!(solution.implementation, ImplId(201));
    }

    #[test]
    fn unsatisfied_where_clause_rejects_candidate_without_committing_inference() {
        let copy_trait = TraitId(22);
        let display_trait = TraitId(23);
        let parameter = TypeParameterId(22);
        let mut solver = TraitSolver::new();
        solver.register_trait(copy_trait, 0).unwrap();
        solver.register_trait(display_trait, 0).unwrap();
        solver
            .register_impl_with_obligations(
                ImplDefinition {
                    id: ImplId(220),
                    trait_id: display_trait,
                    self_pattern: TypeTerm::Named {
                        name: "Caja".into(),
                        arguments: vec![TypeTerm::Parameter(parameter)],
                    },
                    arguments: vec![],
                },
                vec![TraitObligation {
                    trait_id: copy_trait,
                    self_type: TypeTerm::Parameter(parameter),
                    arguments: vec![],
                }],
            )
            .unwrap();
        let mut inference = InferenceTable::new();
        let variable = inference.fresh_variable();
        let obligation = TraitObligation {
            trait_id: display_trait,
            self_type: TypeTerm::Named {
                name: "Caja".into(),
                arguments: vec![variable.clone()],
            },
            arguments: vec![],
        };
        assert!(matches!(
            solver.solve(&obligation, &mut inference),
            Err(TraitSolverError::Unsatisfied(_))
        ));
        assert_eq!(inference.variable_count(), 1);
        assert_eq!(inference.resolve(&variable), variable);
    }

    #[test]
    fn recursive_where_clauses_fail_closed_instead_of_accepting_cycles() {
        let trait_id = TraitId(24);
        let parameter = TypeParameterId(24);
        let mut solver = TraitSolver::new();
        solver.register_trait(trait_id, 0).unwrap();
        solver
            .register_impl_with_obligations(
                ImplDefinition {
                    id: ImplId(240),
                    trait_id,
                    self_pattern: TypeTerm::Named {
                        name: "Nodo".into(),
                        arguments: vec![TypeTerm::Parameter(parameter)],
                    },
                    arguments: vec![],
                },
                vec![TraitObligation {
                    trait_id,
                    self_type: TypeTerm::Named {
                        name: "Nodo".into(),
                        arguments: vec![TypeTerm::Parameter(parameter)],
                    },
                    arguments: vec![],
                }],
            )
            .unwrap();
        let obligation = TraitObligation {
            trait_id,
            self_type: TypeTerm::Named {
                name: "Nodo".into(),
                arguments: vec![TypeTerm::Concrete(Type::Bool)],
            },
            arguments: vec![],
        };
        assert!(matches!(
            solver.solve(&obligation, &mut InferenceTable::new()),
            Err(TraitSolverError::RecursiveObligation(_))
        ));
    }

    #[test]
    fn implementation_where_clauses_cannot_introduce_unconstrained_parameters() {
        let trait_id = TraitId(25);
        let required_trait = TraitId(26);
        let parameter = TypeParameterId(25);
        let mut solver = TraitSolver::new();
        solver.register_trait(trait_id, 0).unwrap();
        solver.register_trait(required_trait, 0).unwrap();
        assert_eq!(
            solver.register_impl_with_obligations(
                ImplDefinition {
                    id: ImplId(250),
                    trait_id,
                    self_pattern: TypeTerm::Concrete(Type::Bool),
                    arguments: vec![],
                },
                vec![TraitObligation {
                    trait_id: required_trait,
                    self_type: TypeTerm::Parameter(parameter),
                    arguments: vec![],
                }],
            ),
            Err(TraitSolverError::UnconstrainedImplementationParameter(parameter))
        );
        assert_eq!(solver.implementation_count(trait_id), 0);
    }

    #[test]
    fn trait_solver_enforces_candidate_budget() {
        let trait_id = TraitId(27);
        let mut solver = TraitSolver::new();
        solver.register_trait(trait_id, 0).unwrap();
        let obligation = TraitObligation {
            trait_id,
            self_type: TypeTerm::Concrete(Type::Bool),
            arguments: vec![],
        };
        assert!(matches!(
            solver.solve_with_limits(
                &obligation,
                &mut InferenceTable::new(),
                super::TraitSolverLimits {
                    max_recursion_depth: 4,
                    max_candidate_evaluations: 0,
                },
            ),
            Err(TraitSolverError::CandidateLimit { limit: 0 })
        ));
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
