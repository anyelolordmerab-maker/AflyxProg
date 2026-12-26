//! Canonical semantic types shared by type checking, HIR, THIR and lower IRs.
//!
//! A type has one identity throughout the compiler. IRs may add representation
//! metadata, but must not redefine source-level type equality independently.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InferVarId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Type {
    Unit,
    Bool,
    Integer { bits: u16, signed: bool },
    Numeric(crate::numeric::NumericType),
    Text,
    Error,
    InferVar(InferVarId),
    Dynamic,
}

impl Type {
    /// Error recovery is valid only after a diagnostic has been emitted.
    pub fn is_error(self) -> bool {
        matches!(self, Self::Error)
    }

    /// True for types that are not concrete yet and must not cross a verified IR boundary.
    pub fn is_unresolved(self) -> bool {
        matches!(self, Self::InferVar(_))
    }

    /// True for recovery and unresolved inference states; used to suppress cascaded mismatches.
    pub fn is_recovery_or_unresolved(self) -> bool {
        matches!(self, Self::Error | Self::InferVar(_))
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Unidad" => Self::Unit,
            "Booleano" => Self::Bool,
            "Cadena" | "Texto" => Self::Text,
            "Entero8" => Self::Integer {
                bits: 8,
                signed: true,
            },
            "Entero16" => Self::Integer {
                bits: 16,
                signed: true,
            },
            "Entero32" => Self::Integer {
                bits: 32,
                signed: true,
            },
            "Entero64" => Self::Integer {
                bits: 64,
                signed: true,
            },
            "Entero128" => Self::Integer {
                bits: 128,
                signed: true,
            },
            "Natural" | "U128" => Self::Integer {
                bits: 128,
                signed: false,
            },
            "U8" | "Natural8" => Self::Integer {
                bits: 8,
                signed: false,
            },
            "U16" | "Natural16" => Self::Integer {
                bits: 16,
                signed: false,
            },
            "U32" | "Natural32" => Self::Integer {
                bits: 32,
                signed: false,
            },
            "U64" | "Natural64" => Self::Integer {
                bits: 64,
                signed: false,
            },
            _ => Self::Numeric(crate::numeric::NumericType::from_source_name(name)?),
        })
    }

    pub fn name(self) -> String {
        match self {
            Self::Unit => "Unidad".into(),
            Self::Bool => "Booleano".into(),
            Self::Integer {
                bits: 128,
                signed: false,
            } => "Natural".into(),
            Self::Integer { bits, signed: true } => format!("Entero{bits}"),
            Self::Integer {
                bits,
                signed: false,
            } => format!("Natural{bits}"),
            Self::Numeric(ty) => ty.source_name().into(),
            Self::Text => "Cadena".into(),
            Self::Error => "error de tipo".into(),
            Self::InferVar(id) => format!("variable de inferencia ?T{}", id.0),
            Self::Dynamic => "Dinamico".into(),
        }
    }

    pub fn is_integer(self) -> bool {
        self.numeric_type()
            .is_some_and(crate::numeric::NumericType::is_integer)
    }

    pub fn is_signed_integer(self) -> bool {
        self.numeric_type()
            .is_some_and(crate::numeric::NumericType::is_signed_integer)
    }

    pub fn numeric_type(self) -> Option<crate::numeric::NumericType> {
        use crate::numeric::NumericType as N;
        match self {
            Self::Numeric(ty) => Some(ty),
            Self::Integer {
                bits: 8,
                signed: true,
            } => Some(N::I8),
            Self::Integer {
                bits: 16,
                signed: true,
            } => Some(N::I16),
            Self::Integer {
                bits: 32,
                signed: true,
            } => Some(N::I32),
            Self::Integer {
                bits: 64,
                signed: true,
            } => Some(N::I64),
            Self::Integer {
                bits: 128,
                signed: true,
            } => Some(N::I128),
            Self::Integer {
                bits: 8,
                signed: false,
            } => Some(N::U8),
            Self::Integer {
                bits: 16,
                signed: false,
            } => Some(N::U16),
            Self::Integer {
                bits: 32,
                signed: false,
            } => Some(N::U32),
            Self::Integer {
                bits: 64,
                signed: false,
            } => Some(N::U64),
            Self::Integer {
                bits: 128,
                signed: false,
            } => Some(N::U128),
            _ => None,
        }
    }

    pub fn integer_range(self) -> Option<(i128, u128)> {
        let ty = self.numeric_type()?;
        let bits = ty.integer_bits()?;
        crate::numeric::integer_bounds(bits, ty.is_signed_integer())
    }

    pub fn numeric_contract(self) -> Option<crate::numeric::NumericContract> {
        self.numeric_type()
            .filter(|ty| *ty != crate::numeric::NumericType::Bool && !ty.is_quantized())
            .map(crate::numeric::NumericContract::checked)
    }

    pub fn from_numeric_type(ty: crate::numeric::NumericType) -> Self {
        use crate::numeric::NumericType as N;
        match ty {
            N::I8 => Self::Integer {
                bits: 8,
                signed: true,
            },
            N::I16 => Self::Integer {
                bits: 16,
                signed: true,
            },
            N::I32 => Self::Integer {
                bits: 32,
                signed: true,
            },
            N::I64 => Self::Integer {
                bits: 64,
                signed: true,
            },
            N::I128 => Self::Integer {
                bits: 128,
                signed: true,
            },
            N::U8 => Self::Integer {
                bits: 8,
                signed: false,
            },
            N::U16 => Self::Integer {
                bits: 16,
                signed: false,
            },
            N::U32 => Self::Integer {
                bits: 32,
                signed: false,
            },
            N::U64 => Self::Integer {
                bits: 64,
                signed: false,
            },
            N::U128 => Self::Integer {
                bits: 128,
                signed: false,
            },
            N::Bool => Self::Bool,
            _ => Self::Numeric(ty),
        }
    }

    pub(crate) fn accepts_integer(self, literal: &str) -> bool {
        let Some(ty) = self.numeric_type() else {
            return false;
        };
        let Some(bits) = ty.integer_bits() else {
            return false;
        };
        if !ty.is_integer() {
            return false;
        }
        let signed = ty.is_signed_integer();
        let Some(value) = crate::numeric::parse_integer_literal(literal) else {
            return false;
        };
        crate::numeric::integer_bounds(bits, signed).is_some_and(|(_, maximum)| value <= maximum)
    }

    pub(crate) fn accepts_negative_integer(self, magnitude: &str) -> bool {
        let Some(ty) = self.numeric_type() else {
            return false;
        };
        let Some(bits) = ty.integer_bits() else {
            return false;
        };
        if !ty.is_signed_integer() {
            return false;
        }
        let Some(value) = crate::numeric::parse_integer_literal(magnitude) else {
            return false;
        };
        crate::numeric::integer_bounds(bits, true)
            .is_some_and(|(minimum, _)| value <= minimum.unsigned_abs())
    }
}

#[cfg(test)]
mod tests {
    use super::{InferVarId, Type};
    use crate::numeric::NumericType;

    #[test]
    fn source_aliases_have_one_canonical_type_identity() {
        assert_eq!(Type::from_name("Natural"), Type::from_name("U128"));
        assert_eq!(Type::from_name("Natural8"), Type::from_name("U8"));
        assert_eq!(Type::from_name("Cadena"), Type::from_name("Texto"));
        assert_eq!(
            Type::from_name("Entero64"),
            Some(Type::from_numeric_type(NumericType::I64))
        );
        assert_eq!(
            Type::from_name("Natural"),
            Some(Type::from_numeric_type(NumericType::U128))
        );
    }

    #[test]
    fn integer_literal_fit_uses_the_shared_canonical_type() {
        let signed = Type::from_name("Entero8").expect("signed integer type");
        assert!(signed.accepts_integer("127"));
        assert!(!signed.accepts_integer("128"));
        assert!(signed.accepts_negative_integer("128"));
        assert!(!signed.accepts_negative_integer("129"));

        let unsigned = Type::from_name("U8").expect("unsigned integer type");
        assert!(unsigned.accepts_integer("255"));
        assert!(!unsigned.accepts_integer("256"));
        assert!(!unsigned.accepts_negative_integer("1"));
    }

    #[test]
    fn integer_ranges_come_from_the_canonical_numeric_contract() {
        assert_eq!(
            Type::from_name("Entero8").and_then(Type::integer_range),
            Some((-128, 127))
        );
        assert_eq!(
            Type::from_name("U8").and_then(Type::integer_range),
            Some((0, 255))
        );
        assert_eq!(
            Type::from_name("Natural").and_then(Type::integer_range),
            Some((0, u128::MAX))
        );
    }
    #[test]
    fn error_inference_and_dynamic_types_are_distinct() {
        let inference = Type::InferVar(InferVarId(7));
        assert!(Type::Error.is_error());
        assert!(!Type::Error.is_unresolved());
        assert!(Type::Error.is_recovery_or_unresolved());
        assert!(inference.is_unresolved());
        assert!(inference.is_recovery_or_unresolved());
        assert!(!Type::Dynamic.is_recovery_or_unresolved());
        assert_ne!(Type::Error, inference);
        assert_ne!(inference, Type::Dynamic);
        assert!(Type::from_name("Dinamico").is_none());
    }


}
