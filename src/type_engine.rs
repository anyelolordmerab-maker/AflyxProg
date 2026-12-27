//! Structural type terms and a deterministic unification engine.
//!
//! This module is the inference substrate for B02. It deliberately keeps
//! inference variables separate from source-level `Type::Unknown`: an
//! unresolved variable is a compiler-internal constraint, while Unknown is
//! only a recovery sentinel in the legacy semantic model.

use std::collections::BTreeMap;

use unicode_normalization::UnicodeNormalization;

use crate::types::Type;

/// Compilation-local identity of an inference variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InferVar(pub u32);

/// Identity of a generic parameter in a declared type or function signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeParameterId(pub u32);

/// Identity of a nominal type declaration; unlike a name, this survives shadowing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeDefId(pub u32);

/// Structural type expression accepted by the unifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TypeTerm {
    Concrete(Type),
    Variable(InferVar),
    Parameter(TypeParameterId),
    Tuple(Vec<TypeTerm>),
    Function {
        parameters: Vec<TypeTerm>,
        result: Box<TypeTerm>,
    },
    Reference {
        mutable: bool,
        target: Box<TypeTerm>,
    },
    Array {
        element: Box<TypeTerm>,
        /// `None` is an unconstrained length wildcard, not a shared inference variable.
        length: Option<u64>,
    },
    Named {
        name: String,
        arguments: Vec<TypeTerm>,
    },
    Nominal {
        definition: TypeDefId,
        arguments: Vec<TypeTerm>,
    },
}

impl From<Type> for TypeTerm {
    fn from(value: Type) -> Self {
        Self::Concrete(value)
    }
}

/// Stable, compilation-local identity for an interned structural type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeId(pub u32);

/// Errors raised while canonicalizing types for downstream compiler phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeStoreError {
    RecoveryUnknown,
    CapacityExceeded,
}

impl std::fmt::Display for TypeStoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RecoveryUnknown => formatter.write_str(
                "the recovery-only Unknown type cannot enter the canonical type store",
            ),
            Self::CapacityExceeded => formatter.write_str("canonical type store capacity exceeded"),
        }
    }
}

impl std::error::Error for TypeStoreError {}

/// Canonical structural type interner. IDs are assigned in first-use order;
/// callers must traverse compiler IR deterministically to obtain reproducible IDs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypeStore {
    types: Vec<TypeTerm>,
    ids: std::collections::HashMap<TypeTerm, TypeId>,
}

impl TypeStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn intern(&mut self, term: TypeTerm) -> Result<TypeId, TypeStoreError> {
        if Self::contains_recovery_unknown(&term) {
            return Err(TypeStoreError::RecoveryUnknown);
        }
        if let Some(id) = self.ids.get(&term) {
            return Ok(*id);
        }
        let raw_id =
            u32::try_from(self.types.len()).map_err(|_| TypeStoreError::CapacityExceeded)?;
        let id = TypeId(raw_id);
        self.types.push(term.clone());
        self.ids.insert(term, id);
        Ok(id)
    }

    pub fn get(&self, id: TypeId) -> Option<&TypeTerm> {
        self.types.get(usize::try_from(id.0).ok()?)
    }

    pub fn len(&self) -> usize {
        self.types.len()
    }

    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    fn contains_recovery_unknown(term: &TypeTerm) -> bool {
        match term {
            TypeTerm::Concrete(Type::Unknown) => true,
            TypeTerm::Tuple(items) => items.iter().any(Self::contains_recovery_unknown),
            TypeTerm::Function { parameters, result } => {
                parameters.iter().any(Self::contains_recovery_unknown)
                    || Self::contains_recovery_unknown(result)
            }
            TypeTerm::Reference { target, .. } => Self::contains_recovery_unknown(target),
            TypeTerm::Array { element, .. } => Self::contains_recovery_unknown(element),
            TypeTerm::Named { arguments, .. }
            | TypeTerm::Nominal { arguments, .. } => {
                arguments.iter().any(Self::contains_recovery_unknown)
            }
            TypeTerm::Concrete(_) | TypeTerm::Variable(_) | TypeTerm::Parameter(_) => false,
        }
    }
}

/// A per-instantiation mapping from declared generic parameters to fresh types.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GenericSubstitution {
    parameters: BTreeMap<TypeParameterId, TypeTerm>,
}

impl GenericSubstitution {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, parameter: TypeParameterId) -> Option<&TypeTerm> {
        self.parameters.get(&parameter)
    }

    /// Instantiate all declared parameters consistently. The substitution and
    /// inference table are committed together, so exhaustion cannot leave a
    /// half-instantiated signature behind.
    pub fn instantiate(
        &mut self,
        term: &TypeTerm,
        inference: &mut InferenceTable,
    ) -> Result<TypeTerm, InferenceCapacityError> {
        let mut staged_substitution = self.clone();
        let mut staged_inference = inference.clone();
        let instantiated =
            staged_substitution.instantiate_inner(term, &mut staged_inference)?;
        *self = staged_substitution;
        *inference = staged_inference;
        Ok(instantiated)
    }

    fn instantiate_inner(
        &mut self,
        term: &TypeTerm,
        inference: &mut InferenceTable,
    ) -> Result<TypeTerm, InferenceCapacityError> {
        Ok(match term {
            TypeTerm::Parameter(parameter) => {
                if let Some(existing) = self.parameters.get(parameter) {
                    existing.clone()
                } else {
                    let fresh = inference.try_fresh_variable()?;
                    self.parameters.insert(*parameter, fresh.clone());
                    fresh
                }
            }
            TypeTerm::Tuple(items) => TypeTerm::Tuple(
                items
                    .iter()
                    .map(|item| self.instantiate_inner(item, inference))
                    .collect::<Result<_, _>>()?,
            ),
            TypeTerm::Function { parameters, result } => TypeTerm::Function {
                parameters: parameters
                    .iter()
                    .map(|item| self.instantiate_inner(item, inference))
                    .collect::<Result<_, _>>()?,
                result: Box::new(self.instantiate_inner(result, inference)?),
            },
            TypeTerm::Reference { mutable, target } => TypeTerm::Reference {
                mutable: *mutable,
                target: Box::new(self.instantiate_inner(target, inference)?),
            },
            TypeTerm::Array { element, length } => TypeTerm::Array {
                element: Box::new(self.instantiate_inner(element, inference)?),
                length: *length,
            },
            TypeTerm::Named { name, arguments } => TypeTerm::Named {
                name: name.clone(),
                arguments: arguments
                    .iter()
                    .map(|item| self.instantiate_inner(item, inference))
                    .collect::<Result<_, _>>()?,
            },
            TypeTerm::Nominal {
                definition,
                arguments,
            } => TypeTerm::Nominal {
                definition: *definition,
                arguments: arguments
                    .iter()
                    .map(|item| self.instantiate_inner(item, inference))
                    .collect::<Result<_, _>>()?,
            },
            TypeTerm::Concrete(_) | TypeTerm::Variable(_) => term.clone(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeDefinitionKind {
    Struct,
    Enum,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeDefinition {
    pub id: TypeDefId,
    pub name: String,
    pub kind: TypeDefinitionKind,
    pub parameters: Vec<TypeParameterId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeContextError {
    DuplicateDefinition(TypeDefId),
    EmptyName,
    DuplicateName(String),
    DuplicateTypeParameter(TypeParameterId),
    DuplicateTypeParameterIdentity {
        parameter: TypeParameterId,
        existing: TypeDefId,
        candidate: TypeDefId,
    },
    UnknownDefinition(TypeDefId),
    UnknownName(String),
    GenericArityMismatch {
        definition: TypeDefId,
        expected: usize,
        actual: usize,
    },
    Store(TypeStoreError),
}

impl std::fmt::Display for TypeContextError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateDefinition(id) => {
                write!(formatter, "type definition {id:?} is already registered")
            }
            Self::EmptyName => formatter.write_str("type definition name cannot be empty"),
            Self::DuplicateName(name) => {
                write!(formatter, "type name '{name}' is already registered")
            }
            Self::DuplicateTypeParameter(parameter) => {
                write!(formatter, "generic parameter {parameter:?} is repeated")
            }
            Self::UnknownDefinition(id) => {
                write!(formatter, "nominal type definition {id:?} is not registered")
            }
            Self::UnknownName(name) => {
                write!(formatter, "nominal type '{name}' is not registered")
            }
            Self::DuplicateTypeParameterIdentity {
                parameter,
                existing,
                candidate,
            } => write!(
                formatter,
                "generic parameter identity {parameter:?} is shared by definitions {existing:?} and {candidate:?}"
            ),
            Self::GenericArityMismatch {
                definition,
                expected,
                actual,
            } => write!(
                formatter,
                "nominal type {definition:?} expects {expected} type argument(s), received {actual}"
            ),
            Self::Store(error) => std::fmt::Display::fmt(error, formatter),
        }
    }
}

impl std::error::Error for TypeContextError {}

impl From<TypeStoreError> for TypeContextError {
    fn from(error: TypeStoreError) -> Self {
        Self::Store(error)
    }
}

/// Compilation-local nominal type registry and canonical structural type store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypeContext {
    definitions: BTreeMap<TypeDefId, TypeDefinition>,
    names: BTreeMap<String, TypeDefId>,
    parameter_owners: BTreeMap<TypeParameterId, TypeDefId>,
    store: TypeStore,
}

impl TypeContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_definition(
        &mut self,
        mut definition: TypeDefinition,
    ) -> Result<(), TypeContextError> {
        definition.name = definition.name.nfc().collect();
        if definition.name.trim().is_empty() {
            return Err(TypeContextError::EmptyName);
        }
        if self.definitions.contains_key(&definition.id) {
            return Err(TypeContextError::DuplicateDefinition(definition.id));
        }
        if self.names.contains_key(&definition.name) {
            return Err(TypeContextError::DuplicateName(definition.name));
        }
        let mut parameters = std::collections::BTreeSet::new();
        for parameter in &definition.parameters {
            if !parameters.insert(*parameter) {
                return Err(TypeContextError::DuplicateTypeParameter(*parameter));
            }
            if let Some(existing) = self.parameter_owners.get(parameter) {
                return Err(TypeContextError::DuplicateTypeParameterIdentity {
                    parameter: *parameter,
                    existing: *existing,
                    candidate: definition.id,
                });
            }
        }
        for parameter in &definition.parameters {
            self.parameter_owners.insert(*parameter, definition.id);
        }
        self.names.insert(definition.name.clone(), definition.id);
        self.definitions.insert(definition.id, definition);
        Ok(())
    }

    pub fn definition(&self, id: TypeDefId) -> Option<&TypeDefinition> {
        self.definitions.get(&id)
    }

    pub fn definition_by_name(&self, name: &str) -> Option<&TypeDefinition> {
        let normalized: String = name.nfc().collect();
        self.names
            .get(&normalized)
            .and_then(|id| self.definitions.get(id))
    }

    /// Resolve every source-spelled nominal application to its registered
    /// definition identity before interning. Unresolved names and wrong generic
    /// arities are rejected at this boundary, including in nested types.
    pub fn intern(&mut self, term: TypeTerm) -> Result<TypeId, TypeContextError> {
        let canonical = self.resolve_named_types(&term)?;
        Ok(self.store.intern(canonical)?)
    }

    pub fn get(&self, id: TypeId) -> Option<&TypeTerm> {
        self.store.get(id)
    }

    pub fn definition_count(&self) -> usize {
        self.definitions.len()
    }

    pub fn type_count(&self) -> usize {
        self.store.len()
    }

    pub fn len(&self) -> usize {
        self.type_count()
    }

    pub fn is_empty(&self) -> bool {
        self.definitions.is_empty() && self.store.is_empty()
    }

    fn resolve_named_types(&self, term: &TypeTerm) -> Result<TypeTerm, TypeContextError> {
        Ok(match term {
            TypeTerm::Tuple(items) => TypeTerm::Tuple(
                items
                    .iter()
                    .map(|item| self.resolve_named_types(item))
                    .collect::<Result<_, _>>()?,
            ),
            TypeTerm::Function { parameters, result } => TypeTerm::Function {
                parameters: parameters
                    .iter()
                    .map(|parameter| self.resolve_named_types(parameter))
                    .collect::<Result<_, _>>()?,
                result: Box::new(self.resolve_named_types(result)?),
            },
            TypeTerm::Reference { mutable, target } => TypeTerm::Reference {
                mutable: *mutable,
                target: Box::new(self.resolve_named_types(target)?),
            },
            TypeTerm::Array { element, length } => TypeTerm::Array {
                element: Box::new(self.resolve_named_types(element)?),
                length: *length,
            },
            TypeTerm::Named { name, arguments } => {
                let normalized: String = name.nfc().collect();
                let definition = self
                    .names
                    .get(&normalized)
                    .copied()
                    .ok_or_else(|| TypeContextError::UnknownName(normalized.clone()))?;
                let metadata = self
                    .definitions
                    .get(&definition)
                    .ok_or(TypeContextError::UnknownDefinition(definition))?;
                if arguments.len() != metadata.parameters.len() {
                    return Err(TypeContextError::GenericArityMismatch {
                        definition,
                        expected: metadata.parameters.len(),
                        actual: arguments.len(),
                    });
                }
                TypeTerm::Nominal {
                    definition,
                    arguments: arguments
                        .iter()
                        .map(|argument| self.resolve_named_types(argument))
                        .collect::<Result<_, _>>()?,
                }
            }
            TypeTerm::Nominal {
                definition,
                arguments,
            } => {
                let metadata = self
                    .definitions
                    .get(definition)
                    .ok_or(TypeContextError::UnknownDefinition(*definition))?;
                if arguments.len() != metadata.parameters.len() {
                    return Err(TypeContextError::GenericArityMismatch {
                        definition: *definition,
                        expected: metadata.parameters.len(),
                        actual: arguments.len(),
                    });
                }
                TypeTerm::Nominal {
                    definition: *definition,
                    arguments: arguments
                        .iter()
                        .map(|argument| self.resolve_named_types(argument))
                        .collect::<Result<_, _>>()?,
                }
            }
            TypeTerm::Concrete(_) | TypeTerm::Variable(_) | TypeTerm::Parameter(_) => term.clone(),
        })
    }
}

/// Why two type terms could not be unified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnifyError {
    Mismatch {
        left: TypeTerm,
        right: TypeTerm,
    },
    OccursCheck {
        variable: InferVar,
        within: TypeTerm,
    },
    ArityMismatch {
        left: usize,
        right: usize,
        context: &'static str,
    },
    MutabilityMismatch,
    ArrayLengthMismatch {
        left: u64,
        right: u64,
    },
}

impl std::fmt::Display for UnifyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mismatch { left, right } => {
                write!(formatter, "incompatible types: {left:?} and {right:?}")
            }
            Self::OccursCheck { variable, within } => {
                write!(formatter, "infinite type: {variable:?} occurs in {within:?}")
            }
            Self::ArityMismatch {
                left,
                right,
                context,
            } => write!(formatter, "{context} arity mismatch: {left} versus {right}"),
            Self::MutabilityMismatch => formatter.write_str("reference mutability does not match"),
            Self::ArrayLengthMismatch { left, right } => {
                write!(formatter, "array lengths do not match: {left} versus {right}")
            }
        }
    }
}

impl std::error::Error for UnifyError {}

/// Failure to allocate another compilation-local inference variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InferenceCapacityError;

impl std::fmt::Display for InferenceCapacityError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("inference variable identity space exhausted")
    }
}

impl std::error::Error for InferenceCapacityError {}

/// A per-compilation constraint store. Bindings are kept in an ordered map so
/// snapshots and diagnostics remain deterministic across runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InferenceTable {
    next_variable: u32,
    bindings: BTreeMap<InferVar, TypeTerm>,
}

impl InferenceTable {
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocate a fresh variable without panicking on identity exhaustion.
    pub fn try_fresh_variable(&mut self) -> Result<TypeTerm, InferenceCapacityError> {
        let next = self
            .next_variable
            .checked_add(1)
            .ok_or(InferenceCapacityError)?;
        let variable = InferVar(self.next_variable);
        self.next_variable = next;
        Ok(TypeTerm::Variable(variable))
    }

    /// Convenience allocator for compiler-internal code with a bounded,
    /// compiler-controlled variable count. External callers should use
    /// `try_fresh_variable` when exhaustion must be handled.
    pub fn fresh_variable(&mut self) -> TypeTerm {
        self.try_fresh_variable()
            .expect("inference variable space exhausted")
    }

    pub fn variable_count(&self) -> u32 {
        self.next_variable
    }

    pub fn binding(&self, variable: InferVar) -> Option<&TypeTerm> {
        self.bindings.get(&variable)
    }

    /// Resolve all known bindings without mutating the table.
    pub fn resolve(&self, term: &TypeTerm) -> TypeTerm {
        match term {
            TypeTerm::Variable(variable) => match self.bindings.get(variable) {
                Some(bound) => self.resolve(bound),
                None => term.clone(),
            },
            TypeTerm::Tuple(items) => {
                TypeTerm::Tuple(items.iter().map(|item| self.resolve(item)).collect())
            }
            TypeTerm::Function { parameters, result } => TypeTerm::Function {
                parameters: parameters.iter().map(|item| self.resolve(item)).collect(),
                result: Box::new(self.resolve(result)),
            },
            TypeTerm::Reference { mutable, target } => TypeTerm::Reference {
                mutable: *mutable,
                target: Box::new(self.resolve(target)),
            },
            TypeTerm::Array { element, length } => TypeTerm::Array {
                element: Box::new(self.resolve(element)),
                length: *length,
            },
            TypeTerm::Named { name, arguments } => TypeTerm::Named {
                name: name.clone(),
                arguments: arguments.iter().map(|item| self.resolve(item)).collect(),
            },
            TypeTerm::Nominal {
                definition,
                arguments,
            } => TypeTerm::Nominal {
                definition: *definition,
                arguments: arguments.iter().map(|item| self.resolve(item)).collect(),
            },
            TypeTerm::Concrete(_) | TypeTerm::Parameter(_) => term.clone(),
        }
    }

    /// Unify two terms, committing bindings only when the entire constraint
    /// succeeds. A failed structural unification leaves the table unchanged.
    pub fn unify(&mut self, left: &TypeTerm, right: &TypeTerm) -> Result<TypeTerm, UnifyError> {
        let checkpoint = self.bindings.clone();
        match self.unify_inner(left, right) {
            Ok(()) => Ok(Self::merge_resolved(self.resolve(left), self.resolve(right))),
            Err(error) => {
                self.bindings = checkpoint;
                Err(error)
            }
        }
    }

    fn merge_resolved(left: TypeTerm, right: TypeTerm) -> TypeTerm {
        match (left, right) {
            (TypeTerm::Tuple(left), TypeTerm::Tuple(right)) => TypeTerm::Tuple(
                left.into_iter()
                    .zip(right)
                    .map(|(left, right)| Self::merge_resolved(left, right))
                    .collect(),
            ),
            (
                TypeTerm::Function {
                    parameters: left_parameters,
                    result: left_result,
                },
                TypeTerm::Function {
                    parameters: right_parameters,
                    result: right_result,
                },
            ) => TypeTerm::Function {
                parameters: left_parameters
                    .into_iter()
                    .zip(right_parameters)
                    .map(|(left, right)| Self::merge_resolved(left, right))
                    .collect(),
                result: Box::new(Self::merge_resolved(*left_result, *right_result)),
            },
            (
                TypeTerm::Reference {
                    mutable,
                    target: left_target,
                },
                TypeTerm::Reference {
                    target: right_target,
                    ..
                },
            ) => TypeTerm::Reference {
                mutable,
                target: Box::new(Self::merge_resolved(*left_target, *right_target)),
            },
            (
                TypeTerm::Array {
                    element: left_element,
                    length: left_length,
                },
                TypeTerm::Array {
                    element: right_element,
                    length: right_length,
                },
            ) => TypeTerm::Array {
                element: Box::new(Self::merge_resolved(*left_element, *right_element)),
                length: left_length.or(right_length),
            },
            (
                TypeTerm::Named {
                    name,
                    arguments: left_arguments,
                },
                TypeTerm::Named {
                    arguments: right_arguments,
                    ..
                },
            ) => TypeTerm::Named {
                name,
                arguments: left_arguments
                    .into_iter()
                    .zip(right_arguments)
                    .map(|(left, right)| Self::merge_resolved(left, right))
                    .collect(),
            },
            (
                TypeTerm::Nominal {
                    definition,
                    arguments: left_arguments,
                },
                TypeTerm::Nominal {
                    arguments: right_arguments,
                    ..
                },
            ) => TypeTerm::Nominal {
                definition,
                arguments: left_arguments
                    .into_iter()
                    .zip(right_arguments)
                    .map(|(left, right)| Self::merge_resolved(left, right))
                    .collect(),
            },
            (left, _) => left,
        }
    }

    fn unify_inner(&mut self, left: &TypeTerm, right: &TypeTerm) -> Result<(), UnifyError> {
        let left = self.resolve(left);
        let right = self.resolve(right);
        match (left, right) {
            // Unknown is a recovery sentinel, never a successful type constraint.
            (TypeTerm::Concrete(Type::Unknown), right) => Err(UnifyError::Mismatch {
                left: TypeTerm::Concrete(Type::Unknown),
                right,
            }),
            (left, TypeTerm::Concrete(Type::Unknown)) => Err(UnifyError::Mismatch {
                left,
                right: TypeTerm::Concrete(Type::Unknown),
            }),
            (TypeTerm::Variable(a), TypeTerm::Variable(b)) if a == b => Ok(()),
            (TypeTerm::Parameter(a), TypeTerm::Parameter(b)) if a == b => Ok(()),
            (TypeTerm::Variable(variable), term) | (term, TypeTerm::Variable(variable)) => {
                self.bind_variable(variable, term)
            }
            (TypeTerm::Concrete(a), TypeTerm::Concrete(b)) if a == b => Ok(()),
            (TypeTerm::Tuple(a), TypeTerm::Tuple(b)) => self.unify_lists(&a, &b, "tuple"),
            (
                TypeTerm::Function {
                    parameters: ap,
                    result: ar,
                },
                TypeTerm::Function {
                    parameters: bp,
                    result: br,
                },
            ) => {
                self.unify_lists(&ap, &bp, "function parameter")?;
                self.unify_inner(&ar, &br)
            }
            (
                TypeTerm::Reference {
                    mutable: am,
                    target: at,
                },
                TypeTerm::Reference {
                    mutable: bm,
                    target: bt,
                },
            ) => {
                if am != bm {
                    return Err(UnifyError::MutabilityMismatch);
                }
                self.unify_inner(&at, &bt)
            }
            (
                TypeTerm::Array {
                    element: ae,
                    length: al,
                },
                TypeTerm::Array {
                    element: be,
                    length: bl,
                },
            ) => {
                if let (Some(a), Some(b)) = (al, bl)
                    && a != b
                {
                    return Err(UnifyError::ArrayLengthMismatch { left: a, right: b });
                }
                self.unify_inner(&ae, &be)
            }
            (
                TypeTerm::Named {
                    name: an,
                    arguments: aa,
                },
                TypeTerm::Named {
                    name: bn,
                    arguments: ba,
                },
            ) if an == bn => self.unify_lists(&aa, &ba, "named type"),
            (
                TypeTerm::Nominal {
                    definition: ad,
                    arguments: aa,
                },
                TypeTerm::Nominal {
                    definition: bd,
                    arguments: ba,
                },
            ) if ad == bd => self.unify_lists(&aa, &ba, "nominal type"),
            (left, right) => Err(UnifyError::Mismatch { left, right }),
        }
    }

    fn unify_lists(
        &mut self,
        left: &[TypeTerm],
        right: &[TypeTerm],
        context: &'static str,
    ) -> Result<(), UnifyError> {
        if left.len() != right.len() {
            return Err(UnifyError::ArityMismatch {
                left: left.len(),
                right: right.len(),
                context,
            });
        }
        for (left, right) in left.iter().zip(right) {
            self.unify_inner(left, right)?;
        }
        Ok(())
    }

    fn bind_variable(&mut self, variable: InferVar, term: TypeTerm) -> Result<(), UnifyError> {
        let term = self.resolve(&term);
        if term == TypeTerm::Variable(variable) {
            return Ok(());
        }
        if self.occurs(variable, &term) {
            return Err(UnifyError::OccursCheck {
                variable,
                within: term,
            });
        }
        self.bindings.insert(variable, term);
        Ok(())
    }

    fn occurs(&self, variable: InferVar, term: &TypeTerm) -> bool {
        match term {
            TypeTerm::Variable(other) => {
                *other == variable
                    || self
                        .bindings
                        .get(other)
                        .is_some_and(|bound| self.occurs(variable, bound))
            }
            TypeTerm::Tuple(items) => items.iter().any(|item| self.occurs(variable, item)),
            TypeTerm::Function { parameters, result } => {
                parameters.iter().any(|item| self.occurs(variable, item))
                    || self.occurs(variable, result)
            }
            TypeTerm::Reference { target, .. }
            | TypeTerm::Array {
                element: target, ..
            } => self.occurs(variable, target),
            TypeTerm::Named { arguments, .. } | TypeTerm::Nominal { arguments, .. } => {
                arguments.iter().any(|item| self.occurs(variable, item))
            }
            TypeTerm::Concrete(_) | TypeTerm::Parameter(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{InferVar, InferenceCapacityError, InferenceTable, TypeTerm, UnifyError};
    use crate::types::Type;

    fn named(name: &str, arguments: Vec<TypeTerm>) -> TypeTerm {
        TypeTerm::Named {
            name: name.into(),
            arguments,
        }
    }

    #[test]
    fn fresh_variables_are_unique_and_deterministic() {
        let mut table = InferenceTable::new();
        assert_eq!(table.fresh_variable(), TypeTerm::Variable(InferVar(0)));
        assert_eq!(table.fresh_variable(), TypeTerm::Variable(InferVar(1)));
        assert_eq!(table.variable_count(), 2);
    }

    #[test]
    fn unifies_concrete_types_and_rejects_mismatches() {
        let mut table = InferenceTable::new();
        let integer = TypeTerm::Concrete(Type::from_name("Entero64").unwrap());
        let boolean = TypeTerm::Concrete(Type::Bool);
        assert_eq!(table.unify(&integer, &integer), Ok(integer.clone()));
        assert!(matches!(
            table.unify(&integer, &boolean),
            Err(UnifyError::Mismatch { .. })
        ));
    }

    #[test]
    fn variable_aliases_share_later_constraints() {
        let mut table = InferenceTable::new();
        let first = table.fresh_variable();
        let second = table.fresh_variable();
        table.unify(&first, &second).unwrap();
        table
            .unify(&second, &TypeTerm::Concrete(Type::Bool))
            .unwrap();
        assert_eq!(table.resolve(&first), TypeTerm::Concrete(Type::Bool));
        assert_eq!(table.resolve(&second), TypeTerm::Concrete(Type::Bool));
    }

    #[test]
    fn infers_variables_through_nested_generic_types() {
        let mut table = InferenceTable::new();
        let variable = table.fresh_variable();
        let left = named("Lista", vec![variable.clone()]);
        let right = named("Lista", vec![TypeTerm::Concrete(Type::Bool)]);
        assert_eq!(table.unify(&left, &right), Ok(right.clone()));
        assert_eq!(table.resolve(&variable), TypeTerm::Concrete(Type::Bool));
    }

    #[test]
    fn inference_variable_exhaustion_is_reported_without_panicking() {
        let mut table = InferenceTable {
            next_variable: u32::MAX,
            bindings: std::collections::BTreeMap::new(),
        };
        assert_eq!(
            table.try_fresh_variable(),
            Err(InferenceCapacityError)
        );
        assert_eq!(table.variable_count(), u32::MAX);
    }

    #[test]
    fn nested_array_unification_preserves_inferred_lengths() {
        let mut table = InferenceTable::new();
        let unsized = TypeTerm::Tuple(vec![TypeTerm::Array {
            element: Box::new(TypeTerm::Concrete(Type::Bool)),
            length: None,
        }]);
        let sized = TypeTerm::Tuple(vec![TypeTerm::Array {
            element: Box::new(TypeTerm::Concrete(Type::Bool)),
            length: Some(3),
        }]);
        assert_eq!(table.unify(&unsized, &sized), Ok(sized));
    }

    #[test]
    fn array_unification_returns_the_most_specific_known_length() {
        let mut table = InferenceTable::new();
        let unsized = TypeTerm::Array {
            element: Box::new(TypeTerm::Concrete(Type::Bool)),
            length: None,
        };
        let sized = TypeTerm::Array {
            element: Box::new(TypeTerm::Concrete(Type::Bool)),
            length: Some(8),
        };
        assert_eq!(table.unify(&unsized, &sized), Ok(sized.clone()));
        assert_eq!(table.unify(&sized, &unsized), Ok(sized));
    }

    #[test]
    fn occurs_check_rejects_recursive_infinite_types() {
        let mut table = InferenceTable::new();
        let variable = table.fresh_variable();
        let recursive = TypeTerm::Tuple(vec![variable.clone()]);
        assert!(matches!(
            table.unify(&variable, &recursive),
            Err(UnifyError::OccursCheck { .. })
        ));
        assert_eq!(table.resolve(&variable), variable);
    }

    #[test]
    fn function_types_unify_parameters_and_result() {
        let mut table = InferenceTable::new();
        let parameter = table.fresh_variable();
        let result = table.fresh_variable();
        let inferred = TypeTerm::Function {
            parameters: vec![parameter.clone()],
            result: Box::new(result.clone()),
        };
        let concrete = TypeTerm::Function {
            parameters: vec![TypeTerm::Concrete(Type::Bool)],
            result: Box::new(TypeTerm::Concrete(Type::Unit)),
        };
        table.unify(&inferred, &concrete).unwrap();
        assert_eq!(table.resolve(&parameter), TypeTerm::Concrete(Type::Bool));
        assert_eq!(table.resolve(&result), TypeTerm::Concrete(Type::Unit));
    }

    #[test]
    fn references_require_matching_mutability() {
        let mut table = InferenceTable::new();
        let left = TypeTerm::Reference {
            mutable: true,
            target: Box::new(TypeTerm::Concrete(Type::Bool)),
        };
        let right = TypeTerm::Reference {
            mutable: false,
            target: Box::new(TypeTerm::Concrete(Type::Bool)),
        };
        assert_eq!(
            table.unify(&left, &right),
            Err(UnifyError::MutabilityMismatch)
        );
    }

    #[test]
    fn arrays_unify_unknown_lengths_but_not_conflicting_known_lengths() {
        let mut table = InferenceTable::new();
        let left = TypeTerm::Array {
            element: Box::new(TypeTerm::Concrete(Type::Bool)),
            length: None,
        };
        let right = TypeTerm::Array {
            element: Box::new(TypeTerm::Concrete(Type::Bool)),
            length: Some(4),
        };
        assert!(table.unify(&left, &right).is_ok());
        let mismatch = TypeTerm::Array {
            element: Box::new(TypeTerm::Concrete(Type::Bool)),
            length: Some(5),
        };
        assert!(matches!(
            table.unify(&right, &mismatch),
            Err(UnifyError::ArrayLengthMismatch { .. })
        ));
    }

    #[test]
    fn failed_structural_unification_rolls_back_all_bindings() {
        let mut table = InferenceTable::new();
        let variable = table.fresh_variable();
        let left = TypeTerm::Tuple(vec![variable.clone(), TypeTerm::Concrete(Type::Bool)]);
        let right = TypeTerm::Tuple(vec![
            TypeTerm::Concrete(Type::Unit),
            TypeTerm::Concrete(Type::Unit),
        ]);
        assert!(table.unify(&left, &right).is_err());
        assert_eq!(table.resolve(&variable), variable);
    }

    #[test]
    fn recovery_unknown_cannot_become_a_successful_inference_constraint() {
        let mut table = InferenceTable::new();
        let variable = table.fresh_variable();
        let unknown = TypeTerm::Concrete(Type::Unknown);
        assert!(matches!(
            table.unify(&variable, &unknown),
            Err(UnifyError::Mismatch { .. })
        ));
        assert_eq!(table.resolve(&variable), variable);
        assert!(matches!(
            table.unify(&unknown, &unknown),
            Err(UnifyError::Mismatch { .. })
        ));
    }


    #[test]
    fn type_context_registers_and_validates_nominal_generic_definitions() {
        use super::{
            TypeContext, TypeContextError, TypeDefinition, TypeDefinitionKind, TypeDefId,
            TypeParameterId,
        };
        let definition = TypeDefId(90);
        let parameter = TypeParameterId(3);
        let mut context = TypeContext::new();
        context
            .register_definition(TypeDefinition {
                id: definition,
                name: "Lista".into(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![parameter],
            })
            .unwrap();
        assert_eq!(context.definition_by_name("Lista").unwrap().id, definition);
        let list_of_bool = TypeTerm::Nominal {
            definition,
            arguments: vec![TypeTerm::Concrete(Type::Bool)],
        };
        let type_id = context.intern(list_of_bool.clone()).unwrap();
        assert_eq!(context.get(type_id), Some(&list_of_bool));

        let wrong_arity = TypeTerm::Nominal {
            definition,
            arguments: vec![],
        };
        assert!(matches!(
            context.intern(wrong_arity),
            Err(TypeContextError::GenericArityMismatch { .. })
        ));
    }

    #[test]
    fn type_context_canonicalizes_named_generic_applications_to_definition_ids() {
        use super::{
            TypeContext, TypeDefinition, TypeDefinitionKind, TypeDefId, TypeParameterId,
        };
        let mut context = TypeContext::new();
        context
            .register_definition(TypeDefinition {
                id: TypeDefId(40),
                name: "Lista".into(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![TypeParameterId(40)],
            })
            .unwrap();
        let spelled = TypeTerm::Named {
            name: "Lista".into(),
            arguments: vec![TypeTerm::Concrete(Type::Bool)],
        };
        let canonical = TypeTerm::Nominal {
            definition: TypeDefId(40),
            arguments: vec![TypeTerm::Concrete(Type::Bool)],
        };
        let named_id = context.intern(spelled).unwrap();
        let nominal_id = context.intern(canonical.clone()).unwrap();
        assert_eq!(named_id, nominal_id);
        assert_eq!(context.get(named_id), Some(&canonical));
    }

    #[test]
    fn type_context_rejects_unresolved_or_misapplied_named_types() {
        use super::{
            TypeContext, TypeContextError, TypeDefinition, TypeDefinitionKind, TypeDefId,
            TypeParameterId,
        };
        let mut context = TypeContext::new();
        context
            .register_definition(TypeDefinition {
                id: TypeDefId(41),
                name: "Resultado".into(),
                kind: TypeDefinitionKind::Enum,
                parameters: vec![TypeParameterId(41)],
            })
            .unwrap();
        assert_eq!(
            context.intern(named("NoExiste", vec![])),
            Err(TypeContextError::UnknownName("NoExiste".into()))
        );
        assert!(matches!(
            context.intern(named("Resultado", vec![])),
            Err(TypeContextError::GenericArityMismatch {
                definition: TypeDefId(41),
                expected: 1,
                actual: 0,
            })
        ));
        assert_eq!(context.type_count(), 0);
    }

    #[test]
    fn type_context_canonicalizes_named_types_recursively() {
        use super::{
            TypeContext, TypeDefinition, TypeDefinitionKind, TypeDefId, TypeParameterId,
        };
        let mut context = TypeContext::new();
        context
            .register_definition(TypeDefinition {
                id: TypeDefId(42),
                name: "Contenedor".into(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![TypeParameterId(42)],
            })
            .unwrap();
        context
            .register_definition(TypeDefinition {
                id: TypeDefId(43),
                name: "Punto".into(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![],
            })
            .unwrap();
        let source = TypeTerm::Function {
            parameters: vec![TypeTerm::Named {
                name: "Contenedor".into(),
                arguments: vec![TypeTerm::Named {
                    name: "Punto".into(),
                    arguments: vec![],
                }],
            }],
            result: Box::new(TypeTerm::Concrete(Type::Bool)),
        };
        let expected = TypeTerm::Function {
            parameters: vec![TypeTerm::Nominal {
                definition: TypeDefId(42),
                arguments: vec![TypeTerm::Nominal {
                    definition: TypeDefId(43),
                    arguments: vec![],
                }],
            }],
            result: Box::new(TypeTerm::Concrete(Type::Bool)),
        };
        let id = context.intern(source).unwrap();
        assert_eq!(context.get(id), Some(&expected));
    }

    #[test]
    fn type_context_rejects_generic_parameter_ids_shared_between_definitions() {
        use super::{
            TypeContext, TypeContextError, TypeDefinition, TypeDefinitionKind, TypeDefId,
            TypeParameterId,
        };
        let mut context = TypeContext::new();
        let parameter = TypeParameterId(44);
        context
            .register_definition(TypeDefinition {
                id: TypeDefId(44),
                name: "Primero".into(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![parameter],
            })
            .unwrap();
        assert_eq!(
            context.register_definition(TypeDefinition {
                id: TypeDefId(45), name: "Segundo".into(), kind: TypeDefinitionKind::Struct,
                parameters: vec![parameter],
            }),
            Err(TypeContextError::DuplicateTypeParameterIdentity {
                parameter,
                existing: TypeDefId(44),
                candidate: TypeDefId(45),
            })
        );
        assert_eq!(context.definition_count(), 1);
    }

    #[test]
    fn type_context_normalizes_nominal_names_before_duplicate_checks() {
        use super::{TypeContext, TypeContextError, TypeDefinition, TypeDefinitionKind, TypeDefId};
        let mut context = TypeContext::new();
        context
            .register_definition(TypeDefinition {
                id: TypeDefId(1),
                name: "Café".into(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![],
            })
            .unwrap();
        assert_eq!(
            context.register_definition(TypeDefinition {
                id: TypeDefId(2),
                name: "Cafe\u{301}".into(),
                kind: TypeDefinitionKind::Enum,
                parameters: vec![],
            }),
            Err(TypeContextError::DuplicateName("Café".into()))
        );
        assert_eq!(
            context.definition_by_name("Cafe\\u{301}").map(|definition| definition.id),
            Some(TypeDefId(1))
        );
    }

    #[test]
    fn type_context_rejects_empty_nominal_names() {
        use super::{TypeContext, TypeContextError, TypeDefinition, TypeDefinitionKind, TypeDefId};
        let mut context = TypeContext::new();
        assert_eq!(
            context.register_definition(TypeDefinition {
                id: TypeDefId(3),
                name: "  ".into(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![],
            }),
            Err(TypeContextError::EmptyName)
        );
        assert!(context.is_empty());
    }

    #[test]
    fn type_context_rejects_repeated_generic_parameter_identities() {
        use super::{
            TypeContext, TypeContextError, TypeDefinition, TypeDefinitionKind, TypeDefId,
            TypeParameterId,
        };
        let mut context = TypeContext::new();
        let repeated = TypeParameterId(4);
        assert_eq!(
            context.register_definition(TypeDefinition {
                id: TypeDefId(4),
                name: "Par".into(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![repeated, repeated],
            }),
            Err(TypeContextError::DuplicateTypeParameter(repeated))
        );
        assert!(context.is_empty());
    }

    #[test]
    fn type_context_validates_nested_nominal_types_recursively() {
        use super::{
            TypeContext, TypeContextError, TypeDefinition, TypeDefinitionKind, TypeDefId,
            TypeParameterId,
        };
        let mut context = TypeContext::new();
        context
            .register_definition(TypeDefinition {
                id: TypeDefId(5),
                name: "Lista".into(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![TypeParameterId(0)],
            })
            .unwrap();
        let nested = TypeTerm::Tuple(vec![TypeTerm::Nominal {
            definition: TypeDefId(5),
            arguments: vec![TypeTerm::Nominal {
                definition: TypeDefId(999),
                arguments: vec![],
            }],
        }]);
        assert_eq!(
            context.intern(nested),
            Err(TypeContextError::UnknownDefinition(TypeDefId(999)))
        );
        assert_eq!(context.type_count(), 0);
        assert_eq!(context.definition_count(), 1);
        assert!(!context.is_empty());
    }

    #[test]
    fn type_context_rejects_unknown_nominal_definitions_and_duplicate_names() {
        use super::{
            TypeContext, TypeContextError, TypeDefinition, TypeDefinitionKind, TypeDefId,
        };
        let mut context = TypeContext::new();
        context
            .register_definition(TypeDefinition {
                id: TypeDefId(1),
                name: "Punto".into(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![],
            })
            .unwrap();
        assert_eq!(
            context.register_definition(TypeDefinition {
                id: TypeDefId(2),
                name: "Punto".into(),
                kind: TypeDefinitionKind::Enum,
                parameters: vec![],
            }),
            Err(TypeContextError::DuplicateName("Punto".into()))
        );
        let unknown = TypeTerm::Nominal {
            definition: TypeDefId(99),
            arguments: vec![],
        };
        assert_eq!(
            context.intern(unknown),
            Err(TypeContextError::UnknownDefinition(TypeDefId(99)))
        );
    }

    #[test]
    fn type_store_interns_structural_terms_and_reuses_stable_ids() {
        use super::{TypeId, TypeStore};
        let mut store = TypeStore::new();
        let term = named("Lista", vec![TypeTerm::Concrete(Type::Bool)]);
        let first = store.intern(term.clone()).unwrap();
        let second = store.intern(term.clone()).unwrap();
        assert_eq!(first, TypeId(0));
        assert_eq!(first, second);
        assert_eq!(store.get(first), Some(&term));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn type_store_rejects_recovery_unknown_even_when_nested() {
        use super::{TypeStore, TypeStoreError};
        let mut store = TypeStore::new();
        let nested = named("Lista", vec![TypeTerm::Concrete(Type::Unknown)]);
        assert_eq!(
            store.intern(nested),
            Err(TypeStoreError::RecoveryUnknown)
        );
        assert!(store.is_empty());
    }

    #[test]
    fn generic_instantiation_reuses_one_fresh_variable_for_repeated_parameters() {
        use super::{GenericSubstitution, TypeParameterId};
        let parameter = TypeTerm::Parameter(TypeParameterId(0));
        let signature = TypeTerm::Function {
            parameters: vec![parameter.clone(), parameter.clone()],
            result: Box::new(parameter),
        };
        let mut substitution = GenericSubstitution::new();
        let mut inference = InferenceTable::new();
        let TypeTerm::Function {
            parameters,
            result,
        } = substitution.instantiate(&signature, &mut inference).unwrap()
        else {
            panic!("expected function type");
        };
        assert_eq!(parameters[0], parameters[1]);
        assert_eq!(parameters[0], *result);
        inference
            .unify(&parameters[0], &TypeTerm::Concrete(Type::Bool))
            .unwrap();
        assert_eq!(inference.resolve(&result), TypeTerm::Concrete(Type::Bool));
    }

    #[test]
    fn generic_instantiation_rolls_back_on_variable_capacity_exhaustion() {
        use super::{GenericSubstitution, TypeParameterId};
        let term = TypeTerm::Tuple(vec![
            TypeTerm::Parameter(TypeParameterId(0)),
            TypeTerm::Parameter(TypeParameterId(1)),
        ]);
        let mut substitution = GenericSubstitution::new();
        let mut inference = InferenceTable {
            next_variable: u32::MAX,
            bindings: std::collections::BTreeMap::new(),
        };
        assert!(substitution.instantiate(&term, &mut inference).is_err());
        assert!(substitution.parameters.is_empty());
        assert_eq!(inference.variable_count(), u32::MAX);
    }

    #[test]
    fn separate_generic_instantiations_receive_fresh_variables() {
        use super::{GenericSubstitution, TypeParameterId};
        let parameter = TypeTerm::Parameter(TypeParameterId(7));
        let mut inference = InferenceTable::new();
        let first = GenericSubstitution::new()
            .instantiate(&parameter, &mut inference)
            .unwrap();
        let second = GenericSubstitution::new()
            .instantiate(&parameter, &mut inference)
            .unwrap();
        assert_ne!(first, second);
    }

    #[test]
    fn nominal_type_identity_uses_definition_ids_not_spelling() {
        use super::TypeDefId;
        let mut inference = InferenceTable::new();
        let first = TypeTerm::Nominal {
            definition: TypeDefId(1),
            arguments: vec![TypeTerm::Concrete(Type::Bool)],
        };
        let second = TypeTerm::Nominal {
            definition: TypeDefId(2),
            arguments: vec![TypeTerm::Concrete(Type::Bool)],
        };
        assert!(matches!(
            inference.unify(&first, &second),
            Err(UnifyError::Mismatch { .. })
        ));
    }

    #[test]
    fn named_type_identity_includes_its_name_and_arity() {
        let mut table = InferenceTable::new();
        let left = named("Resultado", vec![TypeTerm::Concrete(Type::Bool)]);
        let right = named("Opcion", vec![TypeTerm::Concrete(Type::Bool)]);
        assert!(matches!(
            table.unify(&left, &right),
            Err(UnifyError::Mismatch { .. })
        ));
        let wrong_arity = named("Resultado", vec![]);
        assert!(matches!(
            table.unify(&left, &wrong_arity),
            Err(UnifyError::ArityMismatch { .. })
        ));
    }
}
