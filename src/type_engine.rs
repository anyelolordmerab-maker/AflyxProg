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

/// A named field in a nominal structure or enum variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeField {
    pub name: String,
    pub ty: TypeTerm,
}

/// A named enum case with zero or more payload fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeVariant {
    pub name: String,
    pub fields: Vec<TypeField>,
}

/// Fully declared nominal layout. Structs use fields; enums use variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeLayout {
    pub definition: TypeDefId,
    pub fields: Vec<TypeField>,
    pub variants: Vec<TypeVariant>,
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
    DuplicateLayout(TypeDefId),
    WrongLayoutKind(TypeDefId),
    EmptyMemberName,
    DuplicateMemberName(String),
    UnknownTypeParameter {
        definition: TypeDefId,
        parameter: TypeParameterId,
    },
    InvalidLayoutType {
        definition: TypeDefId,
        reason: &'static str,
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
            Self::DuplicateLayout(id) => write!(formatter, "nominal type {id:?} already has a layout"),
            Self::WrongLayoutKind(id) => write!(formatter, "layout shape does not match nominal type {id:?}"),
            Self::EmptyMemberName => formatter.write_str("nominal member name cannot be empty"),
            Self::DuplicateMemberName(name) => write!(formatter, "nominal member '{name}' is duplicated"),
            Self::UnknownTypeParameter { definition, parameter } => write!(
                formatter,
                "type parameter {parameter:?} is not declared by nominal type {definition:?}"
            ),
            Self::InvalidLayoutType { definition, reason } => {
                write!(formatter, "invalid field type in nominal definition {definition:?}: {reason}")
            }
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
    layouts: BTreeMap<TypeDefId, TypeLayout>,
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

    /// Register a complete struct/enum layout. Names are NFC-normalized,
    /// member namespaces are checked for duplicates, and every field type is
    /// resolved against the same nominal registry before the layout is stored.
    /// Registration is atomic: invalid layouts never become partially visible.
    pub fn register_layout(&mut self, mut layout: TypeLayout) -> Result<(), TypeContextError> {
        let definition = self
            .definitions
            .get(&layout.definition)
            .ok_or(TypeContextError::UnknownDefinition(layout.definition))?;

        if self.layouts.contains_key(&layout.definition) {
            return Err(TypeContextError::DuplicateLayout(layout.definition));
        }
        let kind_matches = match definition.kind {
            TypeDefinitionKind::Struct => layout.variants.is_empty(),
            TypeDefinitionKind::Enum => layout.fields.is_empty(),
        };
        if !kind_matches {
            return Err(TypeContextError::WrongLayoutKind(layout.definition));
        }

        let allowed_parameters = definition.parameters.iter().copied().collect::<std::collections::BTreeSet<_>>();
        let mut member_names = std::collections::BTreeSet::new();
        for field in &mut layout.fields {
            field.name = field.name.nfc().collect();
            if field.name.trim().is_empty() {
                return Err(TypeContextError::EmptyMemberName);
            }
            if !member_names.insert(field.name.clone()) {
                return Err(TypeContextError::DuplicateMemberName(field.name.clone()));
            }
            field.ty = self.resolve_named_types(&field.ty)?;
            self.validate_layout_parameters(layout.definition, &field.ty, &allowed_parameters)?;
        }

        let mut variant_names = std::collections::BTreeSet::new();
        for variant in &mut layout.variants {
            variant.name = variant.name.nfc().collect();
            if variant.name.trim().is_empty() {
                return Err(TypeContextError::EmptyMemberName);
            }
            if !variant_names.insert(variant.name.clone()) {
                return Err(TypeContextError::DuplicateMemberName(variant.name.clone()));
            }
            let mut field_names = std::collections::BTreeSet::new();
            for field in &mut variant.fields {
                field.name = field.name.nfc().collect();
                if field.name.trim().is_empty() {
                    return Err(TypeContextError::EmptyMemberName);
                }
                if !field_names.insert(field.name.clone()) {
                    return Err(TypeContextError::DuplicateMemberName(field.name.clone()));
                }
                field.ty = self.resolve_named_types(&field.ty)?;
                self.validate_layout_parameters(layout.definition, &field.ty, &allowed_parameters)?;
            }
        }

        self.layouts.insert(layout.definition, layout);
        Ok(())
    }

    pub fn layout(&self, definition: TypeDefId) -> Option<&TypeLayout> {
        self.layouts.get(&definition)
    }

    /// Instantiate a struct field type using the concrete arguments supplied
    /// for the nominal type application.
    pub fn instantiate_field_type(
        &self,
        definition: TypeDefId,
        arguments: &[TypeTerm],
        field_name: &str,
    ) -> Result<Option<TypeTerm>, TypeContextError> {
        let metadata = self
            .definitions
            .get(&definition)
            .ok_or(TypeContextError::UnknownDefinition(definition))?;
        Self::check_generic_arity(definition, metadata.parameters.len(), arguments.len())?;
        let Some(layout) = self.layouts.get(&definition) else {
            return Ok(None);
        };
        let normalized: String = field_name.nfc().collect();
        let Some(field) = layout.fields.iter().find(|field| field.name == normalized) else {
            return Ok(None);
        };
        let substitutions = metadata
            .parameters
            .iter()
            .copied()
            .zip(arguments.iter().cloned())
            .collect::<BTreeMap<_, _>>();
        Ok(Some(Self::substitute_parameters(&field.ty, &substitutions)))
    }

    /// Instantiate the payload field types for a named enum variant.
    pub fn instantiate_variant_fields(
        &self,
        definition: TypeDefId,
        arguments: &[TypeTerm],
        variant_name: &str,
    ) -> Result<Option<Vec<TypeField>>, TypeContextError> {
        let metadata = self
            .definitions
            .get(&definition)
            .ok_or(TypeContextError::UnknownDefinition(definition))?;
        Self::check_generic_arity(definition, metadata.parameters.len(), arguments.len())?;
        let Some(layout) = self.layouts.get(&definition) else {
            return Ok(None);
        };
        let normalized: String = variant_name.nfc().collect();
        let Some(variant) = layout.variants.iter().find(|variant| variant.name == normalized) else {
            return Ok(None);
        };
        let substitutions = metadata
            .parameters
            .iter()
            .copied()
            .zip(arguments.iter().cloned())
            .collect::<BTreeMap<_, _>>();
        Ok(Some(
            variant
                .fields
                .iter()
                .map(|field| TypeField {
                    name: field.name.clone(),
                    ty: Self::substitute_parameters(&field.ty, &substitutions),
                })
                .collect(),
        ))
    }

    fn check_generic_arity(
        definition: TypeDefId,
        expected: usize,
        actual: usize,
    ) -> Result<(), TypeContextError> {
        if expected == actual {
            Ok(())
        } else {
            Err(TypeContextError::GenericArityMismatch {
                definition,
                expected,
                actual,
            })
        }
    }

    fn validate_layout_parameters(
        &self,
        definition: TypeDefId,
        term: &TypeTerm,
        allowed: &std::collections::BTreeSet<TypeParameterId>,
    ) -> Result<(), TypeContextError> {
        let mut pending = vec![term];
        while let Some(term) = pending.pop() {
            match term {
                TypeTerm::Parameter(parameter) if !allowed.contains(parameter) => {
                    return Err(TypeContextError::UnknownTypeParameter {
                        definition,
                        parameter: *parameter,
                    });
                }
                TypeTerm::Variable(_) => {
                    return Err(TypeContextError::InvalidLayoutType {
                        definition,
                        reason: "inference variables cannot appear in declared layouts",
                    });
                }
                TypeTerm::Concrete(Type::Unknown) => {
                    return Err(TypeContextError::InvalidLayoutType {
                        definition,
                        reason: "recovery-only Unknown cannot appear in declared layouts",
                    });
                }
                TypeTerm::Tuple(items) => pending.extend(items),
                TypeTerm::Function { parameters, result } => {
                    pending.push(result);
                    pending.extend(parameters);
                }
                TypeTerm::Reference { target, .. } => pending.push(target),
                TypeTerm::Array { element, .. } => pending.push(element),
                TypeTerm::Named { arguments, .. } | TypeTerm::Nominal { arguments, .. } => {
                    pending.extend(arguments);
                }
                TypeTerm::Concrete(_) | TypeTerm::Variable(_) | TypeTerm::Parameter(_) => {}
            }
        }
        Ok(())
    }

    fn substitute_parameters(
        term: &TypeTerm,
        substitutions: &BTreeMap<TypeParameterId, TypeTerm>,
    ) -> TypeTerm {
        match term {
            TypeTerm::Parameter(parameter) => substitutions
                .get(parameter)
                .cloned()
                .unwrap_or_else(|| term.clone()),
            TypeTerm::Tuple(items) => TypeTerm::Tuple(
                items
                    .iter()
                    .map(|item| Self::substitute_parameters(item, substitutions))
                    .collect(),
            ),
            TypeTerm::Function { parameters, result } => TypeTerm::Function {
                parameters: parameters
                    .iter()
                    .map(|item| Self::substitute_parameters(item, substitutions))
                    .collect(),
                result: Box::new(Self::substitute_parameters(result, substitutions)),
            },
            TypeTerm::Reference { mutable, target } => TypeTerm::Reference {
                mutable: *mutable,
                target: Box::new(Self::substitute_parameters(target, substitutions)),
            },
            TypeTerm::Array { element, length } => TypeTerm::Array {
                element: Box::new(Self::substitute_parameters(element, substitutions)),
                length: *length,
            },
            TypeTerm::Named { name, arguments } => TypeTerm::Named {
                name: name.clone(),
                arguments: arguments
                    .iter()
                    .map(|item| Self::substitute_parameters(item, substitutions))
                    .collect(),
            },
            TypeTerm::Nominal { definition, arguments } => TypeTerm::Nominal {
                definition: *definition,
                arguments: arguments
                    .iter()
                    .map(|item| Self::substitute_parameters(item, substitutions))
                    .collect(),
            },
            TypeTerm::Concrete(_) | TypeTerm::Variable(_) => term.clone(),
        }
    }

    pub fn type_count(&self) -> usize {
        self.store.len()
    }

    /// Clear only interned structural instances while preserving nominal
    /// declarations and their namespace identities. Type-check result indexes
    /// are rebuilt from scratch, but the compilation's type environment is not.
    pub fn clear_interned_types(&mut self) {
        self.store = TypeStore::new();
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

    /// Resolve inference variables throughout a type term without using the
    /// host call stack. Deeply nested source types must not be able to overflow
    /// the compiler stack merely by being normalized.
    pub fn resolve(&self, term: &TypeTerm) -> TypeTerm {
        enum Task<'a> {
            Visit(&'a TypeTerm),
            Tuple(usize),
            Function(usize),
            Reference(bool),
            Array(Option<u64>),
            Named(String, usize),
            Nominal(TypeDefId, usize),
        }

        let mut tasks = vec![Task::Visit(term)];
        let mut values = Vec::new();

        while let Some(task) = tasks.pop() {
            match task {
                Task::Visit(TypeTerm::Variable(variable)) => {
                    let mut current = *variable;
                    let mut seen = std::collections::BTreeSet::new();
                    loop {
                        if !seen.insert(current) {
                            values.push(TypeTerm::Variable(current));
                            break;
                        }
                        match self.bindings.get(&current) {
                            Some(TypeTerm::Variable(next)) => current = *next,
                            Some(bound) => {
                                tasks.push(Task::Visit(bound));
                                break;
                            }
                            None => {
                                values.push(TypeTerm::Variable(current));
                                break;
                            }
                        }
                    }
                }
                Task::Visit(TypeTerm::Tuple(items)) => {
                    tasks.push(Task::Tuple(items.len()));
                    for item in items.iter().rev() {
                        tasks.push(Task::Visit(item));
                    }
                }
                Task::Visit(TypeTerm::Function { parameters, result }) => {
                    tasks.push(Task::Function(parameters.len()));
                    tasks.push(Task::Visit(result));
                    for parameter in parameters.iter().rev() {
                        tasks.push(Task::Visit(parameter));
                    }
                }
                Task::Visit(TypeTerm::Reference { mutable, target }) => {
                    tasks.push(Task::Reference(*mutable));
                    tasks.push(Task::Visit(target));
                }
                Task::Visit(TypeTerm::Array { element, length }) => {
                    tasks.push(Task::Array(*length));
                    tasks.push(Task::Visit(element));
                }
                Task::Visit(TypeTerm::Named { name, arguments }) => {
                    tasks.push(Task::Named(name.clone(), arguments.len()));
                    for argument in arguments.iter().rev() {
                        tasks.push(Task::Visit(argument));
                    }
                }
                Task::Visit(TypeTerm::Nominal { definition, arguments }) => {
                    tasks.push(Task::Nominal(*definition, arguments.len()));
                    for argument in arguments.iter().rev() {
                        tasks.push(Task::Visit(argument));
                    }
                }
                Task::Visit(value @ (TypeTerm::Concrete(_) | TypeTerm::Parameter(_))) => {
                    values.push(value.clone());
                }
                Task::Tuple(count) => {
                    let start = values.len().saturating_sub(count);
                    values.push(TypeTerm::Tuple(values.split_off(start)));
                }
                Task::Function(count) => {
                    let start = values.len().saturating_sub(count.saturating_add(1));
                    let mut children = values.split_off(start);
                    let result = children.pop().unwrap_or(TypeTerm::Concrete(Type::Unknown));
                    values.push(TypeTerm::Function {
                        parameters: children,
                        result: Box::new(result),
                    });
                }
                Task::Reference(mutable) => {
                    let target = values.pop().unwrap_or(TypeTerm::Concrete(Type::Unknown));
                    values.push(TypeTerm::Reference {
                        mutable,
                        target: Box::new(target),
                    });
                }
                Task::Array(length) => {
                    let element = values.pop().unwrap_or(TypeTerm::Concrete(Type::Unknown));
                    values.push(TypeTerm::Array {
                        element: Box::new(element),
                        length,
                    });
                }
                Task::Named(name, count) => {
                    let start = values.len().saturating_sub(count);
                    values.push(TypeTerm::Named {
                        name,
                        arguments: values.split_off(start),
                    });
                }
                Task::Nominal(definition, count) => {
                    let start = values.len().saturating_sub(count);
                    values.push(TypeTerm::Nominal {
                        definition,
                        arguments: values.split_off(start),
                    });
                }
            }
        }

        values.pop().unwrap_or_else(|| term.clone())
    }

    /// Follow only the outer inference-variable chain. Composite children are
    /// deliberately left untouched so unification can process them iteratively.
    fn resolve_head(&self, term: TypeTerm) -> TypeTerm {
        let mut current = term;
        let mut seen = std::collections::BTreeSet::new();
        loop {
            let TypeTerm::Variable(variable) = current else {
                return current;
            };
            if !seen.insert(variable) {
                return TypeTerm::Variable(variable);
            }
            match self.bindings.get(&variable) {
                Some(bound) => current = bound.clone(),
                None => return TypeTerm::Variable(variable),
            }
        }
    }

    /// Merge two successfully unified terms, retaining information that is
    /// more specific on either side (notably inferred array lengths). This is
    /// an iterative post-order traversal to remain safe for deeply nested types.
    fn merge_resolved(left: TypeTerm, right: TypeTerm) -> TypeTerm {
        enum Build {
            Tuple(usize),
            Function(usize),
            Reference(bool),
            Array(Option<u64>),
            Named(String, usize),
            Nominal(TypeDefId, usize),
        }

        let mut pending = vec![(left, right)];
        let mut builds: Vec<Build> = Vec::new();
        let mut values = Vec::new();

        while let Some((left, right)) = pending.pop() {
            match (left, right) {
                (TypeTerm::Tuple(left), TypeTerm::Tuple(right)) => {
                    let count = left.len().min(right.len());
                    builds.push(Build::Tuple(count));
                    for (left, right) in left.into_iter().zip(right).take(count).rev() {
                        pending.push((left, right));
                    }
                }
                (
                    TypeTerm::Function { parameters: lp, result: lr },
                    TypeTerm::Function { parameters: rp, result: rr },
                ) => {
                    let count = lp.len().min(rp.len());
                    builds.push(Build::Function(count));
                    pending.push((*lr, *rr));
                    for (left, right) in lp.into_iter().zip(rp).take(count).rev() {
                        pending.push((left, right));
                    }
                }
                (
                    TypeTerm::Reference { mutable, target: left },
                    TypeTerm::Reference { target: right, .. },
                ) => {
                    builds.push(Build::Reference(mutable));
                    pending.push((*left, *right));
                }
                (
                    TypeTerm::Array { element: left, length: left_length },
                    TypeTerm::Array { element: right, length: right_length },
                ) => {
                    builds.push(Build::Array(left_length.or(right_length)));
                    pending.push((*left, *right));
                }
                (
                    TypeTerm::Named { name, arguments: left },
                    TypeTerm::Named { arguments: right, .. },
                ) => {
                    let count = left.len().min(right.len());
                    builds.push(Build::Named(name, count));
                    for (left, right) in left.into_iter().zip(right).take(count).rev() {
                        pending.push((left, right));
                    }
                }
                (
                    TypeTerm::Nominal { definition, arguments: left },
                    TypeTerm::Nominal { arguments: right, .. },
                ) => {
                    let count = left.len().min(right.len());
                    builds.push(Build::Nominal(definition, count));
                    for (left, right) in left.into_iter().zip(right).take(count).rev() {
                        pending.push((left, right));
                    }
                }
                (left, _) => values.push(left),
            }

            while let Some(build) = builds.pop() {
                let ready = match &build {
                    Build::Tuple(count) | Build::Named(_, count) | Build::Nominal(_, count) => {
                        values.len() >= *count
                    }
                    Build::Function(count) => values.len() > *count,
                    Build::Reference(_) | Build::Array(_) => !values.is_empty(),
                };
                if !ready {
                    builds.push(build);
                    break;
                }
                match build {
                    Build::Tuple(count) => {
                        let start = values.len() - count;
                        values.push(TypeTerm::Tuple(values.split_off(start)));
                    }
                    Build::Function(count) => {
                        let start = values.len() - count - 1;
                        let mut children = values.split_off(start);
                        let result = children.pop().unwrap_or(TypeTerm::Concrete(Type::Unknown));
                        values.push(TypeTerm::Function {
                            parameters: children,
                            result: Box::new(result),
                        });
                    }
                    Build::Reference(mutable) => {
                        let target = values.pop().unwrap_or(TypeTerm::Concrete(Type::Unknown));
                        values.push(TypeTerm::Reference { mutable, target: Box::new(target) });
                    }
                    Build::Array(length) => {
                        let element = values.pop().unwrap_or(TypeTerm::Concrete(Type::Unknown));
                        values.push(TypeTerm::Array { element: Box::new(element), length });
                    }
                    Build::Named(name, count) => {
                        let start = values.len() - count;
                        values.push(TypeTerm::Named { name, arguments: values.split_off(start) });
                    }
                    Build::Nominal(definition, count) => {
                        let start = values.len() - count;
                        values.push(TypeTerm::Nominal { definition, arguments: values.split_off(start) });
                    }
                }
            }
        }

        values.pop().unwrap_or(TypeTerm::Concrete(Type::Unknown))
    }

    /// Unify two type terms with a work-list algorithm. Bindings are recorded
    /// in a rollback trail, so a failed constraint is atomic without cloning
    /// the entire inference environment for every equality operation.
    pub fn unify(&mut self, left: &TypeTerm, right: &TypeTerm) -> Result<TypeTerm, UnifyError> {
        let mut trail: Vec<(InferVar, Option<TypeTerm>)> = Vec::new();
        let mut pending = vec![(left.clone(), right.clone())];

        while let Some((left_term, right_term)) = pending.pop() {
            let left_term = self.resolve_head(left_term);
            let right_term = self.resolve_head(right_term);

            match (left_term, right_term) {
                (TypeTerm::Concrete(Type::Unknown), right) => {
                    self.rollback_bindings(trail);
                    return Err(UnifyError::Mismatch {
                        left: TypeTerm::Concrete(Type::Unknown),
                        right,
                    });
                }
                (left, TypeTerm::Concrete(Type::Unknown)) => {
                    self.rollback_bindings(trail);
                    return Err(UnifyError::Mismatch {
                        left,
                        right: TypeTerm::Concrete(Type::Unknown),
                    });
                }
                (TypeTerm::Variable(left), TypeTerm::Variable(right)) if left == right => {}
                (TypeTerm::Parameter(left), TypeTerm::Parameter(right)) if left == right => {}
                (TypeTerm::Variable(variable), term) | (term, TypeTerm::Variable(variable)) => {
                    if self.occurs(variable, &term) {
                        let within = self.resolve(&term);
                        self.rollback_bindings(trail);
                        return Err(UnifyError::OccursCheck { variable, within });
                    }
                    trail.push((variable, self.bindings.get(&variable).cloned()));
                    self.bindings.insert(variable, term);
                }
                (TypeTerm::Concrete(left), TypeTerm::Concrete(right)) if left == right => {}
                (TypeTerm::Tuple(left), TypeTerm::Tuple(right)) => {
                    if left.len() != right.len() {
                        let error = UnifyError::ArityMismatch {
                            left: left.len(),
                            right: right.len(),
                            context: "tuple",
                        };
                        self.rollback_bindings(trail);
                        return Err(error);
                    }
                    for (left, right) in left.into_iter().zip(right).rev() {
                        pending.push((left, right));
                    }
                }
                (
                    TypeTerm::Function { parameters: left_parameters, result: left_result },
                    TypeTerm::Function { parameters: right_parameters, result: right_result },
                ) => {
                    if left_parameters.len() != right_parameters.len() {
                        let error = UnifyError::ArityMismatch {
                            left: left_parameters.len(),
                            right: right_parameters.len(),
                            context: "function parameter",
                        };
                        self.rollback_bindings(trail);
                        return Err(error);
                    }
                    pending.push((*left_result, *right_result));
                    for (left, right) in left_parameters.into_iter().zip(right_parameters).rev() {
                        pending.push((left, right));
                    }
                }
                (
                    TypeTerm::Reference { mutable: left_mutable, target: left },
                    TypeTerm::Reference { mutable: right_mutable, target: right },
                ) => {
                    if left_mutable != right_mutable {
                        self.rollback_bindings(trail);
                        return Err(UnifyError::MutabilityMismatch);
                    }
                    pending.push((*left, *right));
                }
                (
                    TypeTerm::Array { element: left, length: left_length },
                    TypeTerm::Array { element: right, length: right_length },
                ) => {
                    if let (Some(left), Some(right)) = (left_length, right_length) {
                        if left != right {
                            self.rollback_bindings(trail);
                            return Err(UnifyError::ArrayLengthMismatch { left, right });
                        }
                    }
                    pending.push((*left, *right));
                }
                (
                    TypeTerm::Named { name: left_name, arguments: left },
                    TypeTerm::Named { name: right_name, arguments: right },
                ) if left_name == right_name => {
                    if left.len() != right.len() {
                        let error = UnifyError::ArityMismatch {
                            left: left.len(),
                            right: right.len(),
                            context: "named type",
                        };
                        self.rollback_bindings(trail);
                        return Err(error);
                    }
                    for (left, right) in left.into_iter().zip(right).rev() {
                        pending.push((left, right));
                    }
                }
                (
                    TypeTerm::Nominal { definition: left_definition, arguments: left },
                    TypeTerm::Nominal { definition: right_definition, arguments: right },
                ) if left_definition == right_definition => {
                    if left.len() != right.len() {
                        let error = UnifyError::ArityMismatch {
                            left: left.len(),
                            right: right.len(),
                            context: "nominal type",
                        };
                        self.rollback_bindings(trail);
                        return Err(error);
                    }
                    for (left, right) in left.into_iter().zip(right).rev() {
                        pending.push((left, right));
                    }
                }
                (left, right) => {
                    self.rollback_bindings(trail);
                    return Err(UnifyError::Mismatch { left, right });
                }
            }
        }

        Ok(Self::merge_resolved(self.resolve(left), self.resolve(right)))
    }

    fn rollback_bindings(&mut self, trail: Vec<(InferVar, Option<TypeTerm>)>) {
        for (variable, previous) in trail.into_iter().rev() {
            if let Some(previous) = previous {
                self.bindings.insert(variable, previous);
            } else {
                self.bindings.remove(&variable);
            }
        }
    }

    fn occurs(&self, variable: InferVar, term: &TypeTerm) -> bool {
        let mut pending = vec![term];
        let mut visited = std::collections::BTreeSet::new();

        while let Some(term) = pending.pop() {
            match term {
                TypeTerm::Variable(other) => {
                    if *other == variable {
                        return true;
                    }
                    if visited.insert(*other)
                        && let Some(bound) = self.bindings.get(other)
                    {
                        pending.push(bound);
                    }
                }
                TypeTerm::Tuple(items) => pending.extend(items),
                TypeTerm::Function { parameters, result } => {
                    pending.push(result);
                    pending.extend(parameters);
                }
                TypeTerm::Reference { target, .. } => pending.push(target),
                TypeTerm::Array { element, .. } => pending.push(element),
                TypeTerm::Named { arguments, .. } | TypeTerm::Nominal { arguments, .. } => {
                    pending.extend(arguments);
                }
                TypeTerm::Concrete(_) | TypeTerm::Parameter(_) => {}
            }
        }

        false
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
    fn unifies_deep_structural_terms_without_recursive_solver_frames() {
        let mut left = TypeTerm::Concrete(Type::Bool);
        let mut right = TypeTerm::Concrete(Type::Bool);
        for _ in 0..1_024 {
            left = TypeTerm::Reference { mutable: false, target: Box::new(left) };
            right = TypeTerm::Reference { mutable: false, target: Box::new(right) };
        }
        let mut inference = InferenceTable::new();
        assert_eq!(inference.unify(&left, &right), Ok(left));
    }

    #[test]
    fn failed_nested_unification_rolls_back_only_bindings_created_by_the_attempt() {
        let mut inference = InferenceTable::new();
        let first = inference.fresh_variable();
        let second = inference.fresh_variable();
        inference.unify(&first, &TypeTerm::Concrete(Type::Bool)).unwrap();
        let before = inference.clone();
        let left = TypeTerm::Tuple(vec![second.clone(), TypeTerm::Concrete(Type::Bool)]);
        let right = TypeTerm::Tuple(vec![TypeTerm::Concrete(Type::Unit), TypeTerm::Concrete(Type::Unit)]);
        assert!(inference.unify(&left, &right).is_err());
        assert_eq!(inference, before);
        assert_eq!(inference.resolve(&first), TypeTerm::Concrete(Type::Bool));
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

    #[test]
    fn nominal_layout_registration_is_atomic_and_rejects_unbound_type_state() {
        use super::{
            InferVar, TypeContext, TypeContextError, TypeDefinition, TypeDefinitionKind,
            TypeDefId, TypeField, TypeLayout, TypeParameterId, TypeTerm,
        };

        let definition = TypeDefId(910);
        let parameter = TypeParameterId(910);
        let mut context = TypeContext::new();
        context
            .register_definition(TypeDefinition {
                id: definition,
                name: "Nodo".to_owned(),
                kind: TypeDefinitionKind::Struct,
                parameters: vec![parameter],
            })
            .unwrap();

        let duplicate = TypeLayout {
            definition,
            fields: vec![
                TypeField { name: "valor".to_owned(), ty: TypeTerm::Parameter(parameter) },
                TypeField { name: "valor".to_owned(), ty: TypeTerm::Concrete(Type::Bool) },
            ],
            variants: vec![],
        };
        assert_eq!(
            context.register_layout(duplicate),
            Err(TypeContextError::DuplicateMemberName("valor".to_owned()))
        );
        assert!(context.layout(definition).is_none());

        let unresolved = TypeLayout {
            definition,
            fields: vec![TypeField {
                name: "valor".to_owned(),
                ty: TypeTerm::Variable(InferVar(0)),
            }],
            variants: vec![],
        };
        assert!(matches!(
            context.register_layout(unresolved),
            Err(TypeContextError::InvalidLayoutType { .. })
        ));
        assert!(context.layout(definition).is_none());

        let valid = TypeLayout {
            definition,
            fields: vec![TypeField {
                name: "siguiente".to_owned(),
                ty: TypeTerm::Named {
                    name: "Nodo".to_owned(),
                    arguments: vec![TypeTerm::Parameter(parameter)],
                },
            }],
            variants: vec![],
        };
        context.register_layout(valid.clone()).unwrap();
        assert_eq!(
            context.layout(definition),
            Some(&TypeLayout {
                definition,
                fields: vec![TypeField {
                    name: "siguiente".to_owned(),
                    ty: TypeTerm::Nominal {
                        definition,
                        arguments: vec![TypeTerm::Parameter(parameter)],
                    },
                }],
                variants: vec![],
            })
        );
        assert_eq!(
            context.register_layout(valid),
            Err(TypeContextError::DuplicateLayout(definition))
        );
    }


}
