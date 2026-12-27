//! Shared numeric domains, promotion rules and numeric contracts.
//!
//! Descriptors do not imply source syntax or runtime support.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NumericType {
    Bool,
    I8,
    I16,
    I32,
    I64,
    I128,
    U8,
    U16,
    U32,
    U64,
    U128,
    BigInt,
    Rational,
    Decimal32,
    Decimal64,
    F16,
    BF16,
    F32,
    F64,
    C64,
    C128,
    Interval32,
    Interval64,
    QInt4,
    QInt8,
    QUInt8,
}

impl NumericType {
    pub fn from_source_name(name: &str) -> Option<Self> {
        Some(match name {
            "Entero8" => Self::I8,
            "Entero16" => Self::I16,
            "Entero32" => Self::I32,
            "Entero64" => Self::I64,
            "Entero128" => Self::I128,
            "Natural" | "U128" => Self::U128,
            "U8" | "Natural8" => Self::U8,
            "U16" | "Natural16" => Self::U16,
            "U32" | "Natural32" => Self::U32,
            "U64" | "Natural64" => Self::U64,
            "EnteroArbitrario" | "BigInt" => Self::BigInt,
            "Racional" | "Rational" => Self::Rational,
            "Decimal32" => Self::Decimal32,
            "Decimal64" => Self::Decimal64,
            "Real16" => Self::F16,
            "BFloat16" | "BF16" => Self::BF16,
            "Real32" | "Float32" => Self::F32,
            "Real64" | "Float64" => Self::F64,
            "Complejo64" | "Complex64" => Self::C64,
            "Complejo128" | "Complex128" => Self::C128,
            "Intervalo32" | "Interval32" => Self::Interval32,
            "Intervalo64" | "Interval64" => Self::Interval64,
            "CuantizadoInt4" | "QInt4" => Self::QInt4,
            "CuantizadoInt8" | "QInt8" => Self::QInt8,
            "CuantizadoNatural8" | "QUInt8" => Self::QUInt8,
            _ => return None,
        })
    }

    pub const fn source_name(self) -> &'static str {
        match self {
            Self::Bool => "Booleano",
            Self::I8 => "Entero8",
            Self::I16 => "Entero16",
            Self::I32 => "Entero32",
            Self::I64 => "Entero64",
            Self::I128 => "Entero128",
            Self::U8 => "U8",
            Self::U16 => "U16",
            Self::U32 => "U32",
            Self::U64 => "U64",
            Self::U128 => "Natural",
            Self::BigInt => "EnteroArbitrario",
            Self::Rational => "Racional",
            Self::Decimal32 => "Decimal32",
            Self::Decimal64 => "Decimal64",
            Self::F16 => "Real16",
            Self::BF16 => "BFloat16",
            Self::F32 => "Real32",
            Self::F64 => "Real64",
            Self::C64 => "Complejo64",
            Self::C128 => "Complejo128",
            Self::Interval32 => "Intervalo32",
            Self::Interval64 => "Intervalo64",
            Self::QInt4 => "CuantizadoInt4",
            Self::QInt8 => "CuantizadoInt8",
            Self::QUInt8 => "CuantizadoNatural8",
        }
    }

    pub const fn is_integer(self) -> bool {
        matches!(
            self,
            Self::I8
                | Self::I16
                | Self::I32
                | Self::I64
                | Self::I128
                | Self::U8
                | Self::U16
                | Self::U32
                | Self::U64
                | Self::U128
                | Self::BigInt
        )
    }

    pub const fn is_float(self) -> bool {
        matches!(self, Self::F16 | Self::BF16 | Self::F32 | Self::F64)
    }

    pub const fn is_complex(self) -> bool {
        matches!(self, Self::C64 | Self::C128)
    }

    pub const fn is_exact(self) -> bool {
        self.is_integer() || matches!(self, Self::Rational | Self::Decimal32 | Self::Decimal64)
    }

    pub const fn is_quantized(self) -> bool {
        matches!(self, Self::QInt4 | Self::QInt8 | Self::QUInt8)
    }

    pub const fn is_interval(self) -> bool {
        matches!(self, Self::Interval32 | Self::Interval64)
    }

    pub const fn is_fixed_integer(self) -> bool {
        self.integer_bits().is_some()
    }

    pub const fn supports_arithmetic(self) -> bool {
        self.is_integer()
            || self.is_quantized()
            || matches!(
                self,
                Self::Rational
                    | Self::Decimal32
                    | Self::Decimal64
                    | Self::F16
                    | Self::BF16
                    | Self::F32
                    | Self::F64
                    | Self::C64
                    | Self::C128
                    | Self::Interval32
                    | Self::Interval64
            )
    }

    pub fn supports_binary_operator(self, operator: &str) -> bool {
        match operator {
            "+" | "-" | "*" | "/" => self.supports_arithmetic(),
            "//" | "%" => {
                self.is_integer()
                    || self.is_float()
                    || matches!(self, Self::Rational | Self::Decimal32 | Self::Decimal64)
            }
            "**" => {
                self.is_integer()
                    || self.is_float()
                    || self.is_complex()
                    || self.is_interval()
                    || matches!(self, Self::Rational | Self::Decimal32 | Self::Decimal64)
            }
            "&" | "|" | "^" | "<<" | ">>" => self.is_integer(),
            _ => false,
        }
    }

    pub const fn supports_ordering(self) -> bool {
        self.is_integer()
            || self.is_quantized()
            || matches!(
                self,
                Self::Rational
                    | Self::Decimal32
                    | Self::Decimal64
                    | Self::F16
                    | Self::BF16
                    | Self::F32
                    | Self::F64
            )
    }

    pub const fn supports_negation(self) -> bool {
        self.is_signed_integer()
            || matches!(
                self,
                Self::BigInt
                    | Self::QInt4
                    | Self::QInt8
                    | Self::Rational
                    | Self::Decimal32
                    | Self::Decimal64
                    | Self::F16
                    | Self::BF16
                    | Self::F32
                    | Self::F64
                    | Self::C64
                    | Self::C128
                    | Self::Interval32
                    | Self::Interval64
            )
    }

    pub const fn is_signed_integer(self) -> bool {
        matches!(
            self,
            Self::I8 | Self::I16 | Self::I32 | Self::I64 | Self::I128
        )
    }

    pub const fn integer_bits(self) -> Option<u16> {
        match self {
            Self::I8 | Self::U8 => Some(8),
            Self::I16 | Self::U16 => Some(16),
            Self::I32 | Self::U32 => Some(32),
            Self::I64 | Self::U64 => Some(64),
            Self::I128 | Self::U128 => Some(128),
            _ => None,
        }
    }

    /// Finds a common type only when the conversion preserves all input values.
    pub fn promote(self, other: Self) -> Result<Self, PromotionError> {
        use NumericType::*;

        if self == other {
            return Ok(self);
        }
        if self == Bool || other == Bool || self.is_quantized() || other.is_quantized() {
            return Err(PromotionError::ExplicitConversionRequired);
        }

        if self.is_integer() && other.is_integer() {
            if self == BigInt || other == BigInt {
                return Ok(BigInt);
            }

            let a_bits = self
                .integer_bits()
                .ok_or(PromotionError::UnsupportedDomain)?;
            let b_bits = other
                .integer_bits()
                .ok_or(PromotionError::UnsupportedDomain)?;
            let a_signed = self.is_signed_integer();
            let b_signed = other.is_signed_integer();

            if a_signed == b_signed {
                return Ok(integer_type(a_signed, a_bits.max(b_bits)));
            }

            let (signed_bits, unsigned_bits) = if a_signed {
                (a_bits, b_bits)
            } else {
                (b_bits, a_bits)
            };

            if signed_bits > unsigned_bits {
                return Ok(integer_type(true, signed_bits));
            }

            if let Some(width) = [8_u16, 16, 32, 64, 128]
                .into_iter()
                .find(|width| *width >= signed_bits && *width > unsigned_bits)
            {
                return Ok(integer_type(true, width));
            }

            return Ok(BigInt);
        }

        if (self == Rational && other.is_integer()) || (other == Rational && self.is_integer()) {
            return Ok(Rational);
        }

        if matches!(self, Decimal32 | Decimal64) && matches!(other, Decimal32 | Decimal64) {
            return Ok(if self == Decimal64 || other == Decimal64 {
                Decimal64
            } else {
                Decimal32
            });
        }
        if matches!(self, Decimal32 | Decimal64) && other.is_integer() {
            return decimal_integer(self, other);
        }
        if matches!(other, Decimal32 | Decimal64) && self.is_integer() {
            return decimal_integer(other, self);
        }

        if self.is_float() && other.is_float() {
            return Ok(promote_float(self, other));
        }
        if self.is_complex() && other.is_complex() {
            return Ok(if self == C128 || other == C128 {
                C128
            } else {
                C64
            });
        }
        if self.is_interval() && other.is_interval() {
            return Ok(if self == Interval64 || other == Interval64 {
                Interval64
            } else {
                Interval32
            });
        }

        Err(PromotionError::ExplicitConversionRequired)
    }

    /// Classifies an explicit conversion without performing it.
    pub fn conversion_to(self, target: Self) -> ConversionKind {
        use NumericType::*;

        if self == target {
            return ConversionKind::Exact;
        }
        if self.is_integer() && matches!(target, BigInt | Rational) {
            return ConversionKind::Exact;
        }
        if self.is_integer() && target.is_integer() {
            return if self.promote(target).ok() == Some(target) {
                ConversionKind::Exact
            } else {
                ConversionKind::Checked
            };
        }
        if (matches!(self, F16 | BF16) && matches!(target, F32 | F64))
            || (self == F32 && target == F64)
            || (self == C64 && target == C128)
        {
            return ConversionKind::Exact;
        }
        if self == Interval32 && target == Interval64 {
            return ConversionKind::Exact;
        }
        if (self == Interval64 && target == Interval32) || (self == C128 && target == C64) {
            return ConversionKind::Rounded;
        }
        if self.is_float() && target.is_float() {
            return ConversionKind::Rounded;
        }
        if self.is_integer() && target.is_float() {
            return ConversionKind::PotentiallyLossy;
        }
        if self.is_float() && target.is_integer() {
            return ConversionKind::Checked;
        }
        if self.is_integer() && matches!(target, C64 | C128) {
            let exact_integer_bits = if target == C64 { 16 } else { 32 };
            return if self
                .integer_bits()
                .is_some_and(|bits| bits <= exact_integer_bits)
            {
                ConversionKind::Exact
            } else {
                ConversionKind::PotentiallyLossy
            };
        }
        if self == Rational && matches!(target, C64 | C128) {
            return ConversionKind::Rounded;
        }
        if matches!(self, Decimal32 | Decimal64) && matches!(target, C64 | C128) {
            return ConversionKind::PotentiallyLossy;
        }
        if self.is_float() && matches!(target, C64 | C128) {
            return if matches!(
                (self, target),
                (F16, C64)
                    | (BF16, C64)
                    | (F16, C128)
                    | (BF16, C128)
                    | (F32, C64)
                    | (F32, C128)
                    | (F64, C128)
            ) {
                ConversionKind::Exact
            } else {
                ConversionKind::PotentiallyLossy
            };
        }
        if self.is_float() && matches!(target, Interval32 | Interval64) {
            return ConversionKind::Checked;
        }
        if matches!(self, Decimal32 | Decimal64) && matches!(target, Interval32 | Interval64) {
            return ConversionKind::Checked;
        }
        if (self.is_integer() || self == Rational) && matches!(target, Interval32 | Interval64) {
            return ConversionKind::PotentiallyLossy;
        }
        if self.is_integer() && matches!(target, Decimal32 | Decimal64) {
            return if self.promote(target).ok() == Some(target) {
                ConversionKind::Exact
            } else {
                ConversionKind::PotentiallyLossy
            };
        }
        if matches!(self, Decimal32 | Decimal64) && target == Rational {
            return ConversionKind::Checked;
        }
        if self.is_float() && target == Rational {
            return ConversionKind::Checked;
        }
        if matches!(self, Decimal32 | Decimal64) && target.is_integer() {
            return ConversionKind::Checked;
        }
        if self == Rational && target.is_integer() {
            return ConversionKind::Checked;
        }
        if matches!(self, Decimal32 | Decimal64) && target.is_float() {
            return ConversionKind::PotentiallyLossy;
        }
        if self.is_float() && matches!(target, Decimal32 | Decimal64) {
            return ConversionKind::Rounded;
        }
        if self == Rational && (target.is_float() || matches!(target, Decimal32 | Decimal64)) {
            return ConversionKind::Rounded;
        }
        if matches!(self, Decimal32 | Decimal64) && matches!(target, Decimal32 | Decimal64) {
            return if self == Decimal32 && target == Decimal64 {
                ConversionKind::Exact
            } else {
                ConversionKind::Rounded
            };
        }
        if self.is_quantized() {
            if target == Rational {
                return ConversionKind::Exact;
            }
            if target.is_integer() {
                return ConversionKind::Checked;
            }
            if target == F64 || target == C128 {
                return ConversionKind::Exact;
            }
            if target.is_float() || target.is_complex() || matches!(target, Decimal32 | Decimal64) {
                return ConversionKind::Rounded;
            }
            if target.is_interval() {
                return ConversionKind::PotentiallyLossy;
            }
        }
        ConversionKind::Unsupported
    }
}

fn integer_type(signed: bool, bits: u16) -> NumericType {
    match (signed, bits) {
        (true, 8) => NumericType::I8,
        (true, 16) => NumericType::I16,
        (true, 32) => NumericType::I32,
        (true, 64) => NumericType::I64,
        (true, _) => NumericType::I128,
        (false, 8) => NumericType::U8,
        (false, 16) => NumericType::U16,
        (false, 32) => NumericType::U32,
        (false, 64) => NumericType::U64,
        (false, _) => NumericType::U128,
    }
}

fn promote_float(a: NumericType, b: NumericType) -> NumericType {
    use NumericType::*;

    if a == F64 || b == F64 {
        F64
    } else if a == F32 || b == F32 || a != b {
        F32
    } else {
        a
    }
}

fn decimal_integer(
    decimal: NumericType,
    integer: NumericType,
) -> Result<NumericType, PromotionError> {
    let precision = if decimal == NumericType::Decimal32 {
        7
    } else {
        16
    };
    let bits = integer
        .integer_bits()
        .ok_or(PromotionError::UnsupportedDomain)?;
    let digits = match bits {
        8 => 3,
        16 => 5,
        32 => 10,
        64 => 20,
        _ => 39,
    };

    if digits <= precision {
        Ok(decimal)
    } else {
        Err(PromotionError::ExplicitConversionRequired)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromotionError {
    ExplicitConversionRequired,
    UnsupportedDomain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversionKind {
    Exact,
    Checked,
    Rounded,
    PotentiallyLossy,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverflowMode {
    Checked,
    Wrapping,
    Saturating,
    Trap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundingMode {
    Outward,
    TiesToEven,
    TiesAway,
    TowardZero,
    TowardPositive,
    TowardNegative,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DivisionMode {
    Truncating,
    Euclidean,
    Exact,
    Rounded,
    Ieee754,
    Directed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegerBound {
    Signed(i128),
    Unsigned(u128),
}

impl IntegerBound {
    pub const fn as_signed(self) -> Option<i128> {
        match self {
            Self::Signed(value) => Some(value),
            Self::Unsigned(value) if value <= i128::MAX as u128 => Some(value as i128),
            Self::Unsigned(_) => None,
        }
    }

    pub const fn as_unsigned(self) -> Option<u128> {
        match self {
            Self::Unsigned(value) => Some(value),
            Self::Signed(value) if value >= 0 => Some(value as u128),
            Self::Signed(_) => None,
        }
    }
}

/// Inclusive bounds retain endpoint signedness, including negative maxima and U128.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntegerRange {
    pub minimum: IntegerBound,
    pub maximum: IntegerBound,
}

impl IntegerRange {
    pub const fn signed(minimum: i128, maximum: i128) -> Self {
        Self {
            minimum: IntegerBound::Signed(minimum),
            maximum: IntegerBound::Signed(maximum),
        }
    }

    pub const fn unsigned(minimum: u128, maximum: u128) -> Self {
        Self {
            minimum: IntegerBound::Unsigned(minimum),
            maximum: IntegerBound::Unsigned(maximum),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuantizedOutputScale(u32);

impl QuantizedOutputScale {
    pub fn new(value: f32) -> Result<Self, ContractError> {
        if value.is_finite() && value > 0.0 {
            Ok(Self(value.to_bits()))
        } else {
            Err(ContractError::InvalidQuantizedOutputScale)
        }
    }

    pub fn value(self) -> f32 {
        f32::from_bits(self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumericContract {
    pub value_type: NumericType,
    pub accumulation_type: NumericType,
    pub result_type: NumericType,
    pub overflow: OverflowMode,
    pub rounding: RoundingMode,
    pub division: DivisionMode,
    pub require_finite: bool,
    pub trap_fp_exceptions: bool,
    pub decimal_precision: Option<u32>,
    pub absolute_error: Option<RationalTolerance>,
    pub relative_error: Option<RationalTolerance>,
    pub integer_range: Option<IntegerRange>,
    pub quantized_output_scale: Option<QuantizedOutputScale>,
    pub quantized_output_zero_point: Option<i16>,
}

const fn default_division(ty: NumericType) -> DivisionMode {
    if ty.is_interval() {
        DivisionMode::Directed
    } else if ty.is_float() || ty.is_complex() {
        DivisionMode::Ieee754
    } else if matches!(ty, NumericType::Rational) {
        DivisionMode::Exact
    } else if matches!(
        ty,
        NumericType::Decimal32
            | NumericType::Decimal64
            | NumericType::QInt4
            | NumericType::QInt8
            | NumericType::QUInt8
    ) {
        DivisionMode::Rounded
    } else {
        DivisionMode::Euclidean
    }
}

fn division_mode_valid(ty: NumericType, mode: DivisionMode) -> bool {
    if ty.is_interval() {
        mode == DivisionMode::Directed
    } else if ty.is_float() || ty.is_complex() {
        mode == DivisionMode::Ieee754
    } else if ty == NumericType::Rational {
        mode == DivisionMode::Exact
    } else if matches!(
        ty,
        NumericType::Decimal32
            | NumericType::Decimal64
            | NumericType::QInt4
            | NumericType::QInt8
            | NumericType::QUInt8
    ) {
        matches!(mode, DivisionMode::Rounded | DivisionMode::Exact)
    } else {
        matches!(
            mode,
            DivisionMode::Truncating | DivisionMode::Euclidean | DivisionMode::Exact
        )
    }
}

const fn default_rounding(ty: NumericType) -> RoundingMode {
    if ty.is_interval() {
        RoundingMode::Outward
    } else {
        RoundingMode::TiesToEven
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RationalTolerance {
    numerator: u128,
    denominator: u128,
}

impl RationalTolerance {
    pub const fn numerator(self) -> u128 {
        self.numerator
    }

    pub const fn denominator(self) -> u128 {
        self.denominator
    }

    pub const fn new(numerator: u128, denominator: u128) -> Option<Self> {
        if denominator == 0 {
            return None;
        }
        let divisor = gcd(numerator, denominator);
        Some(Self {
            numerator: numerator / divisor,
            denominator: denominator / divisor,
        })
    }
}

const fn gcd(mut left: u128, mut right: u128) -> u128 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    if left == 0 { 1 } else { left }
}

impl NumericContract {
    pub fn with_quantized_output(
        mut self,
        scale: f32,
        zero_point: i16,
    ) -> Result<Self, ContractError> {
        self.quantized_output_scale = Some(QuantizedOutputScale::new(scale)?);
        self.quantized_output_zero_point = Some(zero_point);
        self.validate()?;
        Ok(self)
    }

    pub const fn checked(value_type: NumericType) -> Self {
        Self {
            value_type,
            accumulation_type: value_type,
            result_type: value_type,
            overflow: OverflowMode::Checked,
            rounding: default_rounding(value_type),
            division: default_division(value_type),
            require_finite: false,
            trap_fp_exceptions: false,
            decimal_precision: None,
            absolute_error: None,
            relative_error: None,
            integer_range: None,
            quantized_output_scale: None,
            quantized_output_zero_point: None,
        }
    }

    pub fn validate(self) -> Result<(), ContractError> {
        if self.value_type == NumericType::Bool
            || self.accumulation_type == NumericType::Bool
            || self.result_type == NumericType::Bool
        {
            return Err(ContractError::BooleanIsNotNumeric);
        }

        if let Some(range) = self.integer_range {
            if !self.value_type.is_fixed_integer() {
                return Err(ContractError::RangePolicyNotApplicable);
            }
            let Some(bits) = self.value_type.integer_bits() else {
                return Err(ContractError::InvalidIntegerRange);
            };
            let Some((type_minimum, type_maximum)) =
                integer_bounds(bits, self.value_type.is_signed_integer())
            else {
                return Err(ContractError::InvalidIntegerRange);
            };
            if self.value_type.is_signed_integer() {
                let (Some(minimum), Some(maximum), Ok(type_maximum)) = (
                    range.minimum.as_signed(),
                    range.maximum.as_signed(),
                    i128::try_from(type_maximum),
                ) else {
                    return Err(ContractError::InvalidIntegerRange);
                };
                if minimum < type_minimum || maximum > type_maximum || minimum > maximum {
                    return Err(ContractError::InvalidIntegerRange);
                }
            } else {
                let (Some(minimum), Some(maximum)) =
                    (range.minimum.as_unsigned(), range.maximum.as_unsigned())
                else {
                    return Err(ContractError::InvalidIntegerRange);
                };
                if maximum < minimum || maximum > type_maximum {
                    return Err(ContractError::InvalidIntegerRange);
                }
            }
        }

        if let Some(precision) = self.decimal_precision {
            let maximum = match self.value_type {
                NumericType::Decimal32 => 7,
                NumericType::Decimal64 => 16,
                _ => return Err(ContractError::DecimalPrecisionPolicyNotApplicable),
            };
            if precision == 0 || precision > maximum {
                return Err(ContractError::InvalidDecimalPrecision);
            }
        }

        if self.value_type.is_quantized()
            || self.accumulation_type.is_quantized()
            || self.result_type.is_quantized()
        {
            if self.value_type != self.accumulation_type
                || self.accumulation_type != self.result_type
            {
                return Err(ContractError::QuantizedConversionRequiresParameters);
            }
        } else if self.value_type.promote(self.accumulation_type).ok()
            != Some(self.accumulation_type)
        {
            return Err(ContractError::UnsafeAccumulationType);
        }

        if self.accumulation_type.conversion_to(self.result_type) == ConversionKind::Unsupported {
            return Err(ContractError::UnsupportedResultConversion);
        }
        if self.overflow == OverflowMode::Trap
            && (self.accumulation_type.is_float() || self.accumulation_type.is_complex())
            && !(self.result_type.is_float() || self.result_type.is_complex())
        {
            return Err(ContractError::OverflowPolicyNotApplicable);
        }
        let fixed_integer_result = self.result_type.is_fixed_integer();
        let same_quantized = self.accumulation_type.is_quantized()
            && self.result_type.is_quantized()
            && self.accumulation_type == self.result_type;
        let trap_overflow_supported = fixed_integer_result
            || same_quantized
            || self.accumulation_type.is_float()
            || self.accumulation_type.is_complex()
            || self.result_type.is_float()
            || self.result_type.is_complex()
            || matches!(
                self.accumulation_type,
                NumericType::Decimal32 | NumericType::Decimal64
            )
            || matches!(
                self.result_type,
                NumericType::Decimal32 | NumericType::Decimal64
            );
        if (self.overflow == OverflowMode::Wrapping && !fixed_integer_result)
            || (self.overflow == OverflowMode::Saturating
                && !fixed_integer_result
                && !same_quantized)
            || (self.overflow == OverflowMode::Trap && !trap_overflow_supported)
        {
            return Err(ContractError::OverflowPolicyNotApplicable);
        }
        if self.accumulation_type.is_interval() && self.rounding != RoundingMode::Outward {
            return Err(ContractError::RoundingPolicyNotApplicable);
        }
        if self.accumulation_type.is_complex() && self.rounding != RoundingMode::TiesToEven {
            return Err(ContractError::RoundingPolicyNotApplicable);
        }
        if !self.accumulation_type.is_interval() && self.rounding == RoundingMode::Outward {
            return Err(ContractError::RoundingPolicyNotApplicable);
        }
        if !(self.accumulation_type.is_float()
            || self.accumulation_type.is_complex()
            || self.accumulation_type.is_interval()
            || matches!(
                self.accumulation_type,
                NumericType::Decimal32
                    | NumericType::Decimal64
                    | NumericType::QInt4
                    | NumericType::QInt8
                    | NumericType::QUInt8
            ))
            && self.rounding != RoundingMode::TiesToEven
        {
            return Err(ContractError::RoundingPolicyNotApplicable);
        }
        if !division_mode_valid(self.accumulation_type, self.division) {
            return Err(ContractError::DivisionPolicyNotApplicable);
        }
        if (self.absolute_error.is_some() || self.relative_error.is_some())
            && (self.accumulation_type.is_interval() || self.result_type.is_interval())
        {
            return Err(ContractError::ErrorBoundPolicyNotApplicable);
        }

        let quantized_contract = self.value_type.is_quantized()
            && self.accumulation_type.is_quantized()
            && self.result_type.is_quantized();
        if self.quantized_output_scale.is_some() || self.quantized_output_zero_point.is_some() {
            if !quantized_contract {
                return Err(ContractError::QuantizationPolicyNotApplicable);
            }
            if let Some(zero_point) = self.quantized_output_zero_point {
                let (minimum, maximum) = match self.result_type {
                    NumericType::QInt4 => (-8, 7),
                    NumericType::QInt8 => (i8::MIN as i16, i8::MAX as i16),
                    NumericType::QUInt8 => (0, u8::MAX as i16),
                    _ => return Err(ContractError::QuantizationPolicyNotApplicable),
                };
                if zero_point < minimum || zero_point > maximum {
                    return Err(ContractError::InvalidQuantizedOutputZeroPoint);
                }
            }
        }

        if self.trap_fp_exceptions
            && (self.accumulation_type.is_float() || self.accumulation_type.is_complex())
            && !(self.result_type.is_float() || self.result_type.is_complex())
        {
            return Err(ContractError::FloatingExceptionPolicyNotApplicable);
        }

        if self.trap_fp_exceptions
            && !(self.accumulation_type.is_float()
                || self.accumulation_type.is_complex()
                || self.result_type.is_float()
                || self.result_type.is_complex()
                || matches!(
                    self.accumulation_type,
                    NumericType::Decimal32 | NumericType::Decimal64
                )
                || matches!(
                    self.result_type,
                    NumericType::Decimal32 | NumericType::Decimal64
                ))
        {
            return Err(ContractError::FloatingExceptionPolicyNotApplicable);
        }

        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractError {
    BooleanIsNotNumeric,
    QuantizedConversionRequiresParameters,
    UnsafeAccumulationType,
    UnsupportedResultConversion,
    ResultTypePolicyNotApplicable,
    OverflowPolicyNotApplicable,
    RoundingPolicyNotApplicable,
    DivisionPolicyNotApplicable,
    FloatingExceptionPolicyNotApplicable,
    RangePolicyNotApplicable,
    InvalidIntegerRange,
    ErrorBoundPolicyNotApplicable,
    QuantizationPolicyNotApplicable,
    InvalidQuantizedOutputScale,
    InvalidQuantizedOutputZeroPoint,
    DecimalPrecisionPolicyNotApplicable,
    InvalidDecimalPrecision,
}

/// Source-level numeric policy. It is type-independent until semantic lowering
/// knows the concrete result type of each arithmetic operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NumericPolicy {
    pub overflow: Option<OverflowMode>,
    pub accumulation_type: Option<NumericType>,
    pub result_type: Option<NumericType>,
    pub rounding: Option<RoundingMode>,
    pub division: Option<DivisionMode>,
    pub require_finite: Option<bool>,
    pub trap_fp_exceptions: Option<bool>,
    pub decimal_precision: Option<u32>,
    pub absolute_error: Option<RationalTolerance>,
    pub relative_error: Option<RationalTolerance>,
    pub integer_range: Option<IntegerRange>,
    pub quantized_output_scale: Option<QuantizedOutputScale>,
    pub quantized_output_zero_point: Option<i16>,
}

impl NumericPolicy {
    pub fn apply(self, value_type: NumericType) -> Result<NumericContract, ContractError> {
        if self
            .result_type
            .is_some_and(|result_type| result_type != value_type)
        {
            return Err(ContractError::ResultTypePolicyNotApplicable);
        }
        let mut contract = NumericContract::checked(value_type);
        if let Some(overflow) = self.overflow {
            contract.overflow = overflow;
        }
        if let Some(accumulation_type) = self.accumulation_type {
            contract.accumulation_type = accumulation_type;
        }
        if let Some(result_type) = self.result_type {
            contract.result_type = result_type;
        }
        if let Some(rounding) = self.rounding {
            contract.rounding = rounding;
        }
        if let Some(division) = self.division {
            contract.division = division;
        }
        if let Some(require_finite) = self.require_finite {
            contract.require_finite = require_finite;
        }
        if let Some(trap_fp_exceptions) = self.trap_fp_exceptions {
            contract.trap_fp_exceptions = trap_fp_exceptions;
        }
        if let Some(decimal_precision) = self.decimal_precision {
            contract.decimal_precision = Some(decimal_precision);
        }
        if let Some(absolute_error) = self.absolute_error {
            contract.absolute_error = Some(absolute_error);
        }
        if let Some(relative_error) = self.relative_error {
            contract.relative_error = Some(relative_error);
        }
        if let Some(integer_range) = self.integer_range {
            contract.integer_range = Some(integer_range);
        }
        if let Some(scale) = self.quantized_output_scale {
            contract.quantized_output_scale = Some(scale);
        }
        if let Some(zero_point) = self.quantized_output_zero_point {
            contract.quantized_output_zero_point = Some(zero_point);
        }
        contract.validate()?;
        Ok(contract)
    }

    /// Build a conversion contract without applying the enclosing function's
    /// arithmetic result/accumulation type to an intermediate cast.
    pub fn apply_conversion(self, target: NumericType) -> Result<NumericContract, ContractError> {
        let mut contract = NumericContract::checked(target);
        if let Some(overflow) = self.overflow {
            contract.overflow = overflow;
        }
        if let Some(rounding) = self.rounding {
            contract.rounding = rounding;
        }
        if (target.is_float() || target.is_complex() || target.is_interval())
            && let Some(require_finite) = self.require_finite
        {
            contract.require_finite = require_finite;
        }
        if (target.is_float()
            || target.is_complex()
            || matches!(target, NumericType::Decimal32 | NumericType::Decimal64))
            && let Some(trap_fp_exceptions) = self.trap_fp_exceptions
        {
            contract.trap_fp_exceptions = trap_fp_exceptions;
        }
        if matches!(target, NumericType::Decimal32 | NumericType::Decimal64) {
            contract.decimal_precision = self.decimal_precision;
        }
        if target.is_fixed_integer() {
            contract.integer_range = self.integer_range;
        }
        if target.is_quantized() {
            contract.quantized_output_scale = self.quantized_output_scale;
            contract.quantized_output_zero_point = self.quantized_output_zero_point;
        }
        if target.is_float()
            || target.is_complex()
            || matches!(target, NumericType::Decimal32 | NumericType::Decimal64)
        {
            contract.absolute_error = self.absolute_error;
            contract.relative_error = self.relative_error;
        }
        contract.validate()?;
        Ok(contract)
    }
}

/// Inclusive range (minimum, maximum); unsigned 128-bit uses u128::MAX.
pub const fn integer_bounds(bits: u16, signed: bool) -> Option<(i128, u128)> {
    match (bits, signed) {
        (8, true) => Some((i8::MIN as i128, i8::MAX as u128)),
        (16, true) => Some((i16::MIN as i128, i16::MAX as u128)),
        (32, true) => Some((i32::MIN as i128, i32::MAX as u128)),
        (64, true) => Some((i64::MIN as i128, i64::MAX as u128)),
        (128, true) => Some((i128::MIN, i128::MAX as u128)),
        (8, false) => Some((0, u8::MAX as u128)),
        (16, false) => Some((0, u16::MAX as u128)),
        (32, false) => Some((0, u32::MAX as u128)),
        (64, false) => Some((0, u64::MAX as u128)),
        (128, false) => Some((0, u128::MAX)),
        _ => None,
    }
}

/// Parses decimal, hexadecimal, binary and octal integer literals with strict separators.
pub fn parse_integer_literal(source: &str) -> Option<u128> {
    if source.is_empty()
        || source.starts_with('_')
        || source.ends_with('_')
        || source.contains("__")
    {
        return None;
    }

    let (radix, digits) = if let Some(value) = source
        .strip_prefix("0x")
        .or_else(|| source.strip_prefix("0X"))
    {
        (16, value)
    } else if let Some(value) = source
        .strip_prefix("0b")
        .or_else(|| source.strip_prefix("0B"))
    {
        (2, value)
    } else if let Some(value) = source
        .strip_prefix("0o")
        .or_else(|| source.strip_prefix("0O"))
    {
        (8, value)
    } else {
        (10, source)
    };

    if digits.is_empty()
        || digits.starts_with('_')
        || digits.ends_with('_')
        || digits.contains("__")
    {
        return None;
    }

    u128::from_str_radix(&digits.replace('_', ""), radix).ok()
}

pub fn is_valid_integer_literal(source: &str) -> bool {
    if source.is_empty()
        || source.starts_with('_')
        || source.ends_with('_')
        || source.contains("__")
    {
        return false;
    }

    let (radix, digits) = if let Some(value) = source
        .strip_prefix("0x")
        .or_else(|| source.strip_prefix("0X"))
    {
        (16, value)
    } else if let Some(value) = source
        .strip_prefix("0b")
        .or_else(|| source.strip_prefix("0B"))
    {
        (2, value)
    } else if let Some(value) = source
        .strip_prefix("0o")
        .or_else(|| source.strip_prefix("0O"))
    {
        (8, value)
    } else {
        (10, source)
    };

    !digits.is_empty()
        && !digits.starts_with('_')
        && !digits.ends_with('_')
        && !digits.contains("__")
        && digits
            .chars()
            .filter(|character| *character != '_')
            .all(|character| character.is_digit(radix))
}

/// Parses a Decimal32/Decimal64 literal with an explicit d32/d64 suffix.
pub fn parse_decimal_literal(source: &str) -> Option<NumericType> {
    let (ty, value) = if let Some(value) = source
        .strip_suffix("d32")
        .or_else(|| source.strip_suffix("D32"))
    {
        (NumericType::Decimal32, value)
    } else {
        let value = source
            .strip_suffix("d64")
            .or_else(|| source.strip_suffix("D64"))?;
        (NumericType::Decimal64, value)
    };
    if !is_valid_decimal_literal_body(value) {
        return None;
    }
    Some(ty)
}

fn is_valid_decimal_literal_body(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    let characters = value.chars().collect::<Vec<_>>();
    for (index, character) in characters.iter().copied().enumerate() {
        if character == '_'
            && (index == 0
                || index + 1 == characters.len()
                || !characters[index - 1].is_ascii_digit()
                || !characters[index + 1].is_ascii_digit())
        {
            return false;
        }
    }

    let exponent_index = value.find(['e', 'E']);
    let (mantissa, exponent) = if let Some(index) = exponent_index {
        let (mantissa, exponent) = value.split_at(index);
        (mantissa, Some(&exponent[1..]))
    } else {
        (value, None)
    };
    let mantissa = mantissa.replace('_', "");
    if mantissa.is_empty()
        || mantissa.matches('.').count() > 1
        || !mantissa
            .chars()
            .all(|character| character.is_ascii_digit() || character == '.')
        || !mantissa.chars().any(|character| character.is_ascii_digit())
    {
        return false;
    }
    if let Some(exponent) = exponent {
        let exponent = exponent.replace('_', "");
        let exponent = exponent
            .strip_prefix('+')
            .or_else(|| exponent.strip_prefix('-'))
            .unwrap_or(exponent.as_str());
        if exponent.is_empty() || !exponent.chars().all(|character| character.is_ascii_digit()) {
            return false;
        }
    }
    true
}
pub fn parse_float_literal(source: &str) -> Option<f64> {
    let normalized = source.replace('_', "");
    let parsed = normalized.parse::<f64>().ok()?;
    parsed.is_finite().then_some(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radix_literals_and_separators() {
        assert_eq!(parse_integer_literal("0xff_ff"), Some(65_535));
        assert_eq!(parse_integer_literal("0b1010_0101"), Some(165));
        assert_eq!(parse_integer_literal("0o7_7"), Some(63));
        assert_eq!(parse_integer_literal("1_000_000"), Some(1_000_000));

        for invalid in ["", "_1", "1_", "1__0", "0x_ff", "0b_1", "0o__7", "0x"] {
            assert_eq!(parse_integer_literal(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn source_names_round_trip_numeric_domains() {
        for name in [
            "EnteroArbitrario",
            "Racional",
            "Decimal32",
            "Real64",
            "Complejo128",
            "Intervalo64",
            "CuantizadoInt8",
        ] {
            let ty = NumericType::from_source_name(name).expect("known numeric type name");
            assert_eq!(ty.source_name(), name);
        }
    }

    #[test]
    fn integer_promotions_cover_mixed_signedness() {
        assert_eq!(
            NumericType::I8.promote(NumericType::U8),
            Ok(NumericType::I16)
        );
        assert_eq!(
            NumericType::I16.promote(NumericType::U8),
            Ok(NumericType::I16)
        );
        assert_eq!(
            NumericType::I32.promote(NumericType::U32),
            Ok(NumericType::I64)
        );
        assert_eq!(
            NumericType::I64.promote(NumericType::U64),
            Ok(NumericType::I128)
        );
        assert_eq!(
            NumericType::I128.promote(NumericType::U128),
            Ok(NumericType::BigInt)
        );
    }

    #[test]
    fn exact_and_binary_domains_do_not_mix_silently() {
        assert!(NumericType::Rational.promote(NumericType::F64).is_err());
        assert!(NumericType::I64.promote(NumericType::F64).is_err());
        assert_eq!(
            NumericType::I64.promote(NumericType::Rational),
            Ok(NumericType::Rational)
        );
    }

    #[test]
    fn float_and_complex_promotions() {
        assert_eq!(
            NumericType::F16.promote(NumericType::BF16),
            Ok(NumericType::F32)
        );
        assert_eq!(
            NumericType::F32.promote(NumericType::F64),
            Ok(NumericType::F64)
        );
        assert_eq!(
            NumericType::C64.promote(NumericType::C128),
            Ok(NumericType::C128)
        );
        assert!(NumericType::C64.promote(NumericType::I32).is_err());
    }

    #[test]
    fn decimal_promotion_checks_significant_digits() {
        assert_eq!(
            NumericType::Decimal32.promote(NumericType::U16),
            Ok(NumericType::Decimal32)
        );
        assert!(NumericType::Decimal32.promote(NumericType::I32).is_err());
        assert_eq!(
            NumericType::Decimal64.promote(NumericType::U32),
            Ok(NumericType::Decimal64)
        );
        assert!(NumericType::Decimal64.promote(NumericType::I64).is_err());
    }

    #[test]
    fn conversion_classes_are_not_conflated() {
        assert_eq!(
            NumericType::F32.conversion_to(NumericType::F64),
            ConversionKind::Exact
        );
        assert_eq!(
            NumericType::I64.conversion_to(NumericType::F64),
            ConversionKind::PotentiallyLossy
        );
        assert_eq!(
            NumericType::F64.conversion_to(NumericType::I32),
            ConversionKind::Checked
        );
        assert_eq!(
            NumericType::Rational.conversion_to(NumericType::F64),
            ConversionKind::Rounded
        );
        assert_eq!(
            NumericType::F64.conversion_to(NumericType::Rational),
            ConversionKind::Checked
        );
        assert_eq!(
            NumericType::Decimal64.conversion_to(NumericType::Rational),
            ConversionKind::Checked
        );
    }

    #[test]
    fn integer_promotion_is_commutative_and_preserves_every_source_range() {
        let types = [
            NumericType::I8,
            NumericType::I16,
            NumericType::I32,
            NumericType::I64,
            NumericType::I128,
            NumericType::U8,
            NumericType::U16,
            NumericType::U32,
            NumericType::U64,
            NumericType::U128,
        ];

        for left in types {
            for right in types {
                let promoted = left.promote(right).unwrap();
                assert_eq!(left.promote(right), right.promote(left));
                if promoted == NumericType::BigInt {
                    continue;
                }

                let left_bits = left.integer_bits().unwrap();
                let left_signed = left.is_signed_integer();
                let right_bits = right.integer_bits().unwrap();
                let right_signed = right.is_signed_integer();
                let (promoted_bits, promoted_signed) = (
                    promoted.integer_bits().unwrap(),
                    promoted.is_signed_integer(),
                );
                let (promoted_min, promoted_max) =
                    integer_bounds(promoted_bits, promoted_signed).unwrap();
                let (left_min, left_max) = integer_bounds(left_bits, left_signed).unwrap();
                let (right_min, right_max) = integer_bounds(right_bits, right_signed).unwrap();

                assert!(promoted_min <= left_min && promoted_max >= left_max);
                assert!(promoted_min <= right_min && promoted_max >= right_max);
            }
        }
    }

    #[test]
    fn ieee_binary_widening_round_trips_finite_f32_values() {
        let mut state = 0x9e37_79b9_u32;
        for _ in 0..20_000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let value = f32::from_bits(state);
            if value.is_finite() {
                assert_eq!((value as f64) as f32, value);
            }
        }
        assert_eq!(
            NumericType::F32.conversion_to(NumericType::F64),
            ConversionKind::Exact
        );
        assert_eq!(
            NumericType::F64.conversion_to(NumericType::F32),
            ConversionKind::Rounded
        );
    }

    #[test]
    fn ieee_f32_addition_matches_exact_f64_reference_for_bounded_exponents() {
        let mut state = 0x243f_6a88_u32;
        let mut compared = 0;

        for _ in 0..20_000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let left_bits = state;
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let right_bits = state;
            let left = f32::from_bits(left_bits);
            let right = f32::from_bits(right_bits);
            let left_exponent = ((left_bits >> 23) & 0xff) as i32;
            let right_exponent = ((right_bits >> 23) & 0xff) as i32;

            if left.is_finite()
                && right.is_finite()
                && left_exponent != 0
                && right_exponent != 0
                && (left_exponent - right_exponent).abs() <= 20
            {
                let reference = (left as f64 + right as f64) as f32;
                assert_eq!((left + right).to_bits(), reference.to_bits());
                compared += 1;
            }
        }

        assert!(compared > 0);
    }

    #[test]
    fn scalar_to_complex_and_interval_conversions_are_classified() {
        assert_eq!(
            NumericType::F64.conversion_to(NumericType::C128),
            ConversionKind::Exact
        );
        assert_eq!(
            NumericType::F64.conversion_to(NumericType::C64),
            ConversionKind::PotentiallyLossy
        );
        assert_eq!(
            NumericType::I16.conversion_to(NumericType::C64),
            ConversionKind::Exact
        );
        assert_eq!(
            NumericType::I32.conversion_to(NumericType::C64),
            ConversionKind::PotentiallyLossy
        );
        assert_eq!(
            NumericType::I32.conversion_to(NumericType::C128),
            ConversionKind::Exact
        );
        assert_eq!(
            NumericType::I64.conversion_to(NumericType::C128),
            ConversionKind::PotentiallyLossy
        );
        assert_eq!(
            NumericType::Rational.conversion_to(NumericType::C128),
            ConversionKind::Rounded
        );
        assert_eq!(
            NumericType::Decimal64.conversion_to(NumericType::C128),
            ConversionKind::PotentiallyLossy
        );
        assert_eq!(
            NumericType::F16.conversion_to(NumericType::C64),
            ConversionKind::Exact
        );
        assert_eq!(
            NumericType::BF16.conversion_to(NumericType::C128),
            ConversionKind::Exact
        );
        assert_eq!(
            NumericType::F64.conversion_to(NumericType::Interval64),
            ConversionKind::Checked
        );
        assert_eq!(
            NumericType::F64.conversion_to(NumericType::Interval32),
            ConversionKind::Checked
        );
    }

    #[test]
    fn decimal_conversions_respect_precision_and_explicit_rounding() {
        assert_eq!(
            NumericType::I16.conversion_to(NumericType::Decimal32),
            ConversionKind::Exact
        );
        assert_eq!(
            NumericType::I64.conversion_to(NumericType::Decimal32),
            ConversionKind::PotentiallyLossy
        );
        assert_eq!(
            NumericType::Decimal64.conversion_to(NumericType::F64),
            ConversionKind::PotentiallyLossy
        );
        assert_eq!(
            NumericType::F64.conversion_to(NumericType::Decimal64),
            ConversionKind::Rounded
        );
    }

    #[test]
    fn interval_widening_preserves_bounds_and_narrowing_rounds_outward() {
        assert_eq!(
            NumericType::Interval32.conversion_to(NumericType::Interval64),
            ConversionKind::Exact
        );
        assert_eq!(
            NumericType::Interval64.conversion_to(NumericType::Interval32),
            ConversionKind::Rounded
        );
    }

    #[test]
    fn numeric_contract_checks_accumulation_and_bool() {
        let mut contract = NumericContract::checked(NumericType::F16);
        contract.accumulation_type = NumericType::F32;
        assert_eq!(contract.division, DivisionMode::Ieee754);
        assert!(contract.validate().is_ok());

        contract.value_type = NumericType::Bool;
        assert_eq!(contract.validate(), Err(ContractError::BooleanIsNotNumeric));
    }

    #[test]
    fn numeric_contract_rejects_incompatible_division_and_overflow_policies() {
        let mut contract = NumericContract::checked(NumericType::F64);
        contract.division = DivisionMode::Euclidean;
        assert_eq!(
            contract.validate(),
            Err(ContractError::DivisionPolicyNotApplicable)
        );

        let mut big_integer = NumericContract::checked(NumericType::BigInt);
        big_integer.overflow = OverflowMode::Wrapping;
        assert_eq!(
            big_integer.validate(),
            Err(ContractError::OverflowPolicyNotApplicable)
        );
    }

    #[test]
    fn decimal_precision_contracts_are_bounded_by_the_format() {
        let mut decimal32 = NumericContract::checked(NumericType::Decimal32);
        decimal32.decimal_precision = Some(3);
        assert!(decimal32.validate().is_ok());
        decimal32.decimal_precision = Some(8);
        assert_eq!(
            decimal32.validate(),
            Err(ContractError::InvalidDecimalPrecision)
        );

        let mut decimal64 = NumericContract::checked(NumericType::Decimal64);
        decimal64.decimal_precision = Some(16);
        assert!(decimal64.validate().is_ok());

        let mut binary = NumericContract::checked(NumericType::F32);
        binary.decimal_precision = Some(3);
        assert_eq!(
            binary.validate(),
            Err(ContractError::DecimalPrecisionPolicyNotApplicable)
        );
    }

    #[test]
    fn integer_range_contracts_are_checked_against_the_storage_type() {
        let mut contract = NumericContract::checked(NumericType::I8);
        contract.integer_range = Some(IntegerRange {
            minimum: IntegerBound::Signed(-100),
            maximum: IntegerBound::Signed(100),
        });
        assert!(contract.validate().is_ok());

        contract.integer_range = Some(IntegerRange {
            minimum: IntegerBound::Signed(-129),
            maximum: IntegerBound::Signed(100),
        });
        assert_eq!(contract.validate(), Err(ContractError::InvalidIntegerRange));

        contract.value_type = NumericType::I8;
        contract.integer_range = Some(IntegerRange::signed(-10, -1));
        assert!(contract.validate().is_ok());

        let mut unsigned_wide = NumericContract::checked(NumericType::U128);
        unsigned_wide.integer_range = Some(IntegerRange::unsigned(0, u128::MAX));
        assert!(unsigned_wide.validate().is_ok());

        let mut unsigned = NumericContract::checked(NumericType::U8);
        unsigned.integer_range = Some(IntegerRange {
            minimum: IntegerBound::Unsigned(0),
            maximum: IntegerBound::Unsigned(u8::MAX as u128),
        });
        assert!(unsigned.validate().is_ok());
        unsigned.integer_range = Some(IntegerRange {
            minimum: IntegerBound::Unsigned(0),
            maximum: IntegerBound::Unsigned(u8::MAX as u128 + 1),
        });
        assert_eq!(unsigned.validate(), Err(ContractError::InvalidIntegerRange));

        contract.value_type = NumericType::F64;
        assert_eq!(
            contract.validate(),
            Err(ContractError::RangePolicyNotApplicable)
        );
    }

    #[test]
    fn interval_contracts_require_outward_rounding_and_directed_division() {
        let contract = NumericContract::checked(NumericType::Interval32);
        assert_eq!(contract.rounding, RoundingMode::Outward);
        assert_eq!(contract.division, DivisionMode::Directed);
        assert!(contract.validate().is_ok());
    }

    #[test]
    fn error_tolerances_are_exact_and_normalized() {
        assert_eq!(
            RationalTolerance::new(25, 100),
            RationalTolerance::new(1, 4)
        );
        let tolerance = RationalTolerance::new(1, 4).unwrap();
        assert_eq!(tolerance.numerator(), 1);
        assert_eq!(tolerance.denominator(), 4);
        assert_eq!(RationalTolerance::new(1, 0), None);
        let mut contract = NumericContract::checked(NumericType::F64);
        contract.absolute_error = RationalTolerance::new(1, 1_000_000);
        contract.relative_error = RationalTolerance::new(1, 10_000);
        assert!(contract.validate().is_ok());
    }

    #[test]
    fn integer_bounds_are_shared() {
        assert_eq!(integer_bounds(8, true), Some((-128, 127)));
        assert_eq!(integer_bounds(64, false), Some((0, u64::MAX as u128)));
        assert_eq!(
            integer_bounds(128, true),
            Some((i128::MIN, i128::MAX as u128))
        );
        assert_eq!(integer_bounds(7, true), None);
    }
    #[test]
    fn arbitrary_integer_lexemes_validate_beyond_u128() {
        let huge = "340282366920938463463374607431768211456";
        assert!(is_valid_integer_literal(huge));
        assert_eq!(parse_integer_literal(huge), None);
        assert!(!is_valid_integer_literal("0xGG"));
        assert!(!is_valid_integer_literal("12__34"));
    }

    #[test]
    fn decimal_suffixes_preserve_explicit_decimal_precision() {
        assert_eq!(
            parse_decimal_literal("1.25d32"),
            Some(NumericType::Decimal32)
        );
        assert_eq!(
            parse_decimal_literal("6.02e23D64"),
            Some(NumericType::Decimal64)
        );
        assert_eq!(parse_decimal_literal("1.25d16"), None);
        assert_eq!(
            parse_decimal_literal("1e999d64"),
            Some(NumericType::Decimal64)
        );
        assert_eq!(parse_decimal_literal("1_.25d32"), None);
        assert_eq!(parse_decimal_literal("1e+d32"), None);
    }

    #[test]
    fn float_literals_accept_finite_ieee_values_and_reject_overflow() {
        assert_eq!(parse_float_literal("1.25"), Some(1.25));
        assert_eq!(parse_float_literal("1_000.5"), Some(1_000.5));
        assert_eq!(parse_float_literal("2.5e2"), Some(250.0));
        assert_eq!(parse_float_literal("1e400"), None);
        assert_eq!(parse_float_literal("not-a-number"), None);
    }

    #[test]
    fn decimal_contracts_can_trap_decimal_floating_exceptions() {
        let mut decimal = NumericContract::checked(NumericType::Decimal32);
        decimal.trap_fp_exceptions = true;
        assert_eq!(decimal.validate(), Ok(()));

        let mut integer = NumericContract::checked(NumericType::I64);
        integer.trap_fp_exceptions = true;
        assert_eq!(
            integer.validate(),
            Err(ContractError::FloatingExceptionPolicyNotApplicable)
        );
    }

    #[test]
    fn arithmetic_capabilities_match_numeric_domains() {
        assert!(NumericType::Rational.supports_arithmetic());
        assert!(NumericType::Decimal32.supports_arithmetic());
        assert!(NumericType::F64.supports_arithmetic());
        assert!(NumericType::C128.supports_arithmetic());
        assert!(NumericType::Interval64.supports_arithmetic());
        assert!(NumericType::QInt8.supports_arithmetic());

        assert!(NumericType::F64.supports_ordering());
        assert!(!NumericType::C128.supports_ordering());
        assert!(!NumericType::Interval64.supports_ordering());
        assert!(NumericType::QInt8.supports_ordering());

        assert!(NumericType::C128.supports_negation());
        assert!(!NumericType::U128.supports_negation());
        assert!(NumericType::QInt8.supports_negation());
        assert!(!NumericType::QUInt8.supports_negation());
    }
    #[test]
    fn complex_contract_rejects_rounding_modes_not_applied_by_complex_arithmetic() {
        let mut contract = NumericContract::checked(NumericType::C128);
        contract.rounding = RoundingMode::TowardPositive;
        assert_eq!(
            contract.validate(),
            Err(ContractError::RoundingPolicyNotApplicable)
        );
    }

    #[test]
    fn trap_overflow_is_rejected_for_unbounded_and_interval_domains() {
        let mut rational = NumericContract::checked(NumericType::Rational);
        rational.overflow = OverflowMode::Trap;
        assert_eq!(
            rational.validate(),
            Err(ContractError::OverflowPolicyNotApplicable)
        );

        let mut interval = NumericContract::checked(NumericType::Interval64);
        interval.overflow = OverflowMode::Trap;
        assert_eq!(
            interval.validate(),
            Err(ContractError::OverflowPolicyNotApplicable)
        );
    }

    #[test]
    fn numeric_operator_support_matrix_matches_runtime_domains() {
        use NumericType as N;

        for operator in ["+", "-", "*", "/"] {
            assert!(N::F64.supports_binary_operator(operator));
            assert!(N::C128.supports_binary_operator(operator));
            assert!(N::Interval64.supports_binary_operator(operator));
            assert!(N::QInt8.supports_binary_operator(operator));
        }
        for operator in ["//", "%"] {
            assert!(N::F64.supports_binary_operator(operator));
            assert!(N::Decimal64.supports_binary_operator(operator));
            assert!(N::Rational.supports_binary_operator(operator));
            assert!(!N::C128.supports_binary_operator(operator));
            assert!(!N::Interval64.supports_binary_operator(operator));
            assert!(!N::QInt8.supports_binary_operator(operator));
        }
        assert!(N::C128.supports_binary_operator("**"));
        assert!(N::Interval64.supports_binary_operator("**"));
        assert!(!N::QInt8.supports_binary_operator("**"));
        assert!(N::I8.supports_binary_operator("<<"));
        assert!(!N::F64.supports_binary_operator("<<"));
    }
    #[test]
    fn floating_exception_traps_apply_to_fp_result_conversions() {
        let mut rational_to_float = NumericContract::checked(NumericType::Rational);
        rational_to_float.result_type = NumericType::F32;
        rational_to_float.trap_fp_exceptions = true;
        assert_eq!(rational_to_float.validate(), Ok(()));

        let mut integer_to_decimal = NumericContract::checked(NumericType::I32);
        integer_to_decimal.result_type = NumericType::Decimal64;
        integer_to_decimal.trap_fp_exceptions = true;
        assert_eq!(integer_to_decimal.validate(), Ok(()));
    }

    #[test]
    fn error_bounds_are_rejected_for_interval_contracts_until_defined() {
        let mut interval = NumericContract::checked(NumericType::Interval64);
        interval.absolute_error = RationalTolerance::new(1, 100);
        assert_eq!(
            interval.validate(),
            Err(ContractError::ErrorBoundPolicyNotApplicable)
        );

        let mut rational_to_interval = NumericContract::checked(NumericType::Rational);
        rational_to_interval.result_type = NumericType::Interval64;
        rational_to_interval.relative_error = RationalTolerance::new(1, 100);
        assert_eq!(
            rational_to_interval.validate(),
            Err(ContractError::ErrorBoundPolicyNotApplicable)
        );
    }

    #[test]
    fn floating_exception_traps_reject_unsupported_fp_to_decimal_result_paths() {
        let mut float_to_decimal = NumericContract::checked(NumericType::F32);
        float_to_decimal.result_type = NumericType::Decimal64;
        float_to_decimal.trap_fp_exceptions = true;
        assert_eq!(
            float_to_decimal.validate(),
            Err(ContractError::FloatingExceptionPolicyNotApplicable)
        );
    }

    #[test]
    fn overflow_trap_rejects_ieee_accumulation_with_non_ieee_result() {
        let mut float_to_decimal = NumericContract::checked(NumericType::F32);
        float_to_decimal.result_type = NumericType::Decimal64;
        float_to_decimal.overflow = OverflowMode::Trap;
        assert_eq!(
            float_to_decimal.validate(),
            Err(ContractError::OverflowPolicyNotApplicable)
        );
    }

    #[test]
    fn quantized_output_builder_validates_dtype_scale_and_zero_point() {
        let contract = NumericContract::checked(NumericType::QInt8)
            .with_quantized_output(0.25, 10)
            .unwrap();
        assert_eq!(contract.quantized_output_scale.unwrap().value(), 0.25);
        assert_eq!(contract.quantized_output_zero_point, Some(10));

        assert_eq!(
            NumericContract::checked(NumericType::F64).with_quantized_output(1.0, 0),
            Err(ContractError::QuantizationPolicyNotApplicable)
        );
        assert_eq!(
            NumericContract::checked(NumericType::QUInt8).with_quantized_output(1.0, -1),
            Err(ContractError::InvalidQuantizedOutputZeroPoint)
        );
    }

    #[test]
    fn conversion_contract_uses_target_type_not_function_result_type() {
        let policy = NumericPolicy {
            result_type: Some(NumericType::I32),
            rounding: Some(RoundingMode::TowardZero),
            ..NumericPolicy::default()
        };
        let contract = policy
            .apply_conversion(NumericType::F64)
            .expect("an intermediate cast may target a type distinct from function result");
        assert_eq!(contract.value_type, NumericType::F64);
        assert_eq!(contract.result_type, NumericType::F64);
        assert_eq!(contract.rounding, RoundingMode::TowardZero);
    }

    #[test]
    fn source_numeric_result_type_policy_must_match_inferred_operation_type() {
        let policy = NumericPolicy {
            result_type: Some(NumericType::F64),
            ..NumericPolicy::default()
        };
        assert_eq!(
            policy.apply(NumericType::F32),
            Err(ContractError::ResultTypePolicyNotApplicable)
        );
        assert_eq!(
            policy.apply(NumericType::F64),
            Ok(NumericContract::checked(NumericType::F64))
        );
    }
}
