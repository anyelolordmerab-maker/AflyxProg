//! Executable exact numeric primitives shared by the compiler and runtime.
//!
//! This module deliberately uses pure-Rust arbitrary-precision arithmetic so the
//! same semantics are available on Linux and Android/Bionic without a C runtime.
use num_bigint::BigInt as InnerBigInt;
use num_integer::Integer;
use num_traits::{One, Signed, Zero};
use std::cmp::Ordering;
use std::str::FromStr;

pub mod complex;
pub mod decimal;
pub mod float;
pub mod interval;
pub mod quantized;
pub mod value;

pub use value::{NumericOperator, NumericValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericRuntimeError {
    DivisionByZero,
    InexactDivision,
    InvalidLiteral,
    InvalidRadix,
    Overflow,
    InvalidDecimal,
    InvalidPrecision,
    InvalidInterval,
    IntervalContainsZero,
    InvalidQuantization,
    UnsupportedOperation,
    NonFinite,
    InvalidContract,
    ErrorBoundExceeded,
    FloatingPointException,
}

impl std::fmt::Display for NumericRuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::DivisionByZero => "division by zero",
            Self::InexactDivision => "division is not exact",
            Self::InvalidLiteral => "invalid numeric literal",
            Self::InvalidRadix => "radix must be between 2 and 36",
            Self::Overflow => "numeric overflow",
            Self::InvalidDecimal => "invalid decimal operation or literal",
            Self::InvalidPrecision => "invalid or excessive numeric precision",
            Self::InvalidInterval => "invalid interval",
            Self::IntervalContainsZero => "interval divisor contains zero",
            Self::InvalidQuantization => "invalid quantized value or parameters",
            Self::UnsupportedOperation => "unsupported numeric operation or conversion",
            Self::NonFinite => "non-finite value is not permitted",
            Self::InvalidContract => "invalid numeric contract",
            Self::ErrorBoundExceeded => "numeric error bound exceeded",
            Self::FloatingPointException => "trapped floating-point exception",
        })
    }
}

impl std::error::Error for NumericRuntimeError {}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BigInteger(InnerBigInt);

impl BigInteger {
    pub fn parse(text: &str, radix: u32) -> Result<Self, NumericRuntimeError> {
        if !(2..=36).contains(&radix) {
            return Err(NumericRuntimeError::InvalidRadix);
        }
        if text.is_empty()
            || text.starts_with('_')
            || text.ends_with('_')
            || text.contains("__")
        {
            return Err(NumericRuntimeError::InvalidLiteral);
        }
        let clean = text.replace('_', "");
        InnerBigInt::parse_bytes(clean.as_bytes(), radix)
            .map(Self)
            .ok_or(NumericRuntimeError::InvalidLiteral)
    }

    pub fn from_i128(value: i128) -> Self {
        Self(InnerBigInt::from(value))
    }

    pub fn from_u128(value: u128) -> Self {
        Self(InnerBigInt::from(value))
    }

    pub fn as_inner(&self) -> &InnerBigInt {
        &self.0
    }

    pub fn into_inner(self) -> InnerBigInt {
        self.0
    }

    pub fn to_string_radix(&self, radix: u32) -> Result<String, NumericRuntimeError> {
        if !(2..=36).contains(&radix) {
            return Err(NumericRuntimeError::InvalidRadix);
        }
        Ok(self.0.to_str_radix(radix))
    }

    pub fn checked_add(&self, rhs: &Self) -> Self {
        Self(&self.0 + &rhs.0)
    }

    pub fn checked_sub(&self, rhs: &Self) -> Self {
        Self(&self.0 - &rhs.0)
    }

    pub fn checked_mul(&self, rhs: &Self) -> Self {
        Self(&self.0 * &rhs.0)
    }

    pub fn checked_div_rem(&self, rhs: &Self) -> Result<(Self, Self), NumericRuntimeError> {
        if rhs.0.is_zero() {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        let (q, r) = self.0.div_rem(&rhs.0);
        Ok((Self(q), Self(r)))
    }

    pub fn checked_pow(&self, exponent: u32) -> Self {
        Self(self.0.pow(exponent))
    }

    pub fn abs(&self) -> Self {
        Self(self.0.abs())
    }

    pub fn signum(&self) -> i8 {
        if self.0.is_zero() {
            0
        } else if self.0.is_negative() {
            -1
        } else {
            1
        }
    }

    pub fn gcd(&self, rhs: &Self) -> Self {
        Self(self.0.gcd(&rhs.0).abs())
    }

    pub fn is_zero(&self) -> bool {
        self.0.is_zero()
    }

    pub fn cmp_exact(&self, rhs: &Self) -> Ordering {
        self.0.cmp(&rhs.0)
    }
}

impl std::fmt::Display for BigInteger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl From<i128> for BigInteger {
    fn from(value: i128) -> Self {
        Self::from_i128(value)
    }
}

impl From<u128> for BigInteger {
    fn from(value: u128) -> Self {
        Self::from_u128(value)
    }
}

/// Arbitrary-precision rational. The denominator is always positive and nonzero;
/// numerator and denominator are reduced by their greatest common divisor.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Rational {
    numerator: InnerBigInt,
    denominator: InnerBigInt,
}

impl Rational {
    pub fn new(
        numerator: impl Into<InnerBigInt>,
        denominator: impl Into<InnerBigInt>,
    ) -> Result<Self, NumericRuntimeError> {
        let mut numerator = numerator.into();
        let mut denominator = denominator.into();
        if denominator.is_zero() {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        if denominator.is_negative() {
            numerator = -numerator;
            denominator = -denominator;
        }
        if numerator.is_zero() {
            return Ok(Self {
                numerator: InnerBigInt::zero(),
                denominator: InnerBigInt::one(),
            });
        }
        let gcd = numerator.gcd(&denominator);
        Ok(Self {
            numerator: numerator / &gcd,
            denominator: denominator / gcd,
        })
    }

    pub fn integer(value: impl Into<InnerBigInt>) -> Self {
        Self {
            numerator: value.into(),
            denominator: InnerBigInt::one(),
        }
    }

    pub fn numerator(&self) -> &InnerBigInt {
        &self.numerator
    }

    pub fn denominator(&self) -> &InnerBigInt {
        &self.denominator
    }

    pub fn checked_add(&self, rhs: &Self) -> Self {
        let gcd = self.denominator.gcd(&rhs.denominator);
        let left_scale = &rhs.denominator / &gcd;
        let right_scale = &self.denominator / &gcd;
        let numerator =
            &self.numerator * &left_scale + &rhs.numerator * &right_scale;
        let denominator = &self.denominator * left_scale;
        Self::new(numerator, denominator).expect("nonzero rational denominator")
    }

    pub fn checked_sub(&self, rhs: &Self) -> Self {
        let negated = Self {
            numerator: -&rhs.numerator,
            denominator: rhs.denominator.clone(),
        };
        self.checked_add(&negated)
    }

    pub fn checked_mul(&self, rhs: &Self) -> Self {
        let left_gcd = self.numerator.gcd(&rhs.denominator);
        let right_gcd = rhs.numerator.gcd(&self.denominator);
        let numerator = (&self.numerator / &left_gcd) * (&rhs.numerator / &right_gcd);
        let denominator =
            (&self.denominator / right_gcd) * (&rhs.denominator / left_gcd);
        Self::new(numerator, denominator).expect("nonzero rational denominator")
    }

    pub fn checked_div(&self, rhs: &Self) -> Result<Self, NumericRuntimeError> {
        if rhs.numerator.is_zero() {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        Self::new(
            &self.numerator * &rhs.denominator,
            &self.denominator * &rhs.numerator,
        )
    }

    pub fn cmp_exact(&self, rhs: &Self) -> Ordering {
        (&self.numerator * &rhs.denominator)
            .cmp(&(&rhs.numerator * &self.denominator))
    }

    pub fn is_integer(&self) -> bool {
        self.denominator.is_one()
    }

    pub fn reciprocal(&self) -> Result<Self, NumericRuntimeError> {
        if self.numerator.is_zero() {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        Self::new(self.denominator.clone(), self.numerator.clone())
    }

    pub fn checked_pow(&self, exponent: i32) -> Result<Self, NumericRuntimeError> {
        let power = exponent.unsigned_abs();
        if power > 100_000 {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        if exponent < 0 && self.numerator.is_zero() {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        if exponent >= 0 {
            Self::new(
                self.numerator.pow(power),
                self.denominator.pow(power),
            )
        } else {
            Self::new(
                self.denominator.pow(power),
                self.numerator.pow(power),
            )
        }
    }

    pub fn trunc(&self) -> InnerBigInt {
        &self.numerator / &self.denominator
    }

    pub fn floor(&self) -> InnerBigInt {
        self.numerator.div_floor(&self.denominator)
    }

    pub fn ceil(&self) -> InnerBigInt {
        -(-&self.numerator).div_floor(&self.denominator)
    }

    pub fn is_zero(&self) -> bool {
        self.numerator.is_zero()
    }

    pub fn abs(&self) -> Self {
        Self {
            numerator: self.numerator.abs(),
            denominator: self.denominator.clone(),
        }
    }

    pub fn to_f64(&self) -> Result<f64, NumericRuntimeError> {
        use num_traits::ToPrimitive;
        let numerator = self.numerator.to_f64().ok_or(NumericRuntimeError::Overflow)?;
        let denominator = self.denominator.to_f64().ok_or(NumericRuntimeError::Overflow)?;
        let value = numerator / denominator;
        if value.is_finite() {
            Ok(value)
        } else {
            Err(NumericRuntimeError::Overflow)
        }
    }
}

impl std::fmt::Display for Rational {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.denominator.is_one() {
            self.numerator.fmt(f)
        } else {
            write!(f, "{}/{}", self.numerator, self.denominator)
        }
    }
}

impl FromStr for Rational {
    type Err = NumericRuntimeError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let Some((numerator, denominator)) = text.split_once('/') else {
            return Err(NumericRuntimeError::InvalidLiteral);
        };
        let numerator = InnerBigInt::from_str(numerator.trim())
            .map_err(|_| NumericRuntimeError::InvalidLiteral)?;
        let denominator = InnerBigInt::from_str(denominator.trim())
            .map_err(|_| NumericRuntimeError::InvalidLiteral)?;
        Self::new(numerator, denominator)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bigint_supports_arbitrary_precision_and_radices() {
        let huge = BigInteger::parse(
            "340282366920938463463374607431768211456",
            10,
        )
        .unwrap();
        assert_eq!(
            huge.to_string_radix(10).unwrap(),
            "340282366920938463463374607431768211456"
        );
        assert_eq!(BigInteger::parse("ff", 16).unwrap().to_string(), "255");
        assert_eq!(
            huge.checked_mul(&BigInteger::from(2_i128)).to_string(),
            "680564733841876926926749214863536422912"
        );
    }

    #[test]
    fn bigint_division_is_exact_and_rejects_zero() {
        let left = BigInteger::parse("1000000000000000000000000000001", 10).unwrap();
        let right = BigInteger::from(3_i128);
        let (quotient, remainder) = left.checked_div_rem(&right).unwrap();
        assert_eq!(quotient.to_string(), "333333333333333333333333333333");
        assert_eq!(remainder.to_string(), "2");
        assert_eq!(
            left.checked_div_rem(&BigInteger::from(0_i128)),
            Err(NumericRuntimeError::DivisionByZero)
        );
    }

    #[test]
    fn rational_is_arbitrary_precision_normalized_and_exact() {
        let a = Rational::new(
            InnerBigInt::from_str("123456789012345678901234567890").unwrap(),
            InnerBigInt::from(30),
        )
        .unwrap();
        let b = Rational::new(InnerBigInt::from(1), InnerBigInt::from(3)).unwrap();
        let sum = a.checked_add(&b);
        assert_eq!(
            sum.to_string(),
            "12345678901234567890123456790/3"
        );
        assert_eq!(b.checked_mul(&b).to_string(), "1/9");
        assert_eq!(
            b.checked_div(&Rational::integer(0)),
            Err(NumericRuntimeError::DivisionByZero)
        );
    }

    #[test]
    fn rational_powers_and_integer_rounding_are_exact() {
        let two_thirds = Rational::new(InnerBigInt::from(2), InnerBigInt::from(3)).unwrap();
        assert_eq!(two_thirds.checked_pow(3).unwrap().to_string(), "8/27");
        assert_eq!(two_thirds.checked_pow(-2).unwrap().to_string(), "9/4");
        let negative = Rational::new(InnerBigInt::from(-1), InnerBigInt::from(3)).unwrap();
        assert_eq!(negative.floor(), InnerBigInt::from(-1));
        assert_eq!(negative.ceil(), InnerBigInt::from(0));
        assert_eq!(negative.trunc(), InnerBigInt::from(0));
        assert_eq!(
            Rational::integer(0).checked_pow(-1),
            Err(NumericRuntimeError::DivisionByZero)
        );
    }

    #[test]
    fn rational_comparison_never_uses_floating_point() {
        let a = Rational::new(InnerBigInt::from(1), InnerBigInt::from(10)).unwrap();
        let b = Rational::new(InnerBigInt::from(10000000000000001_i64),
                              InnerBigInt::from(100000000000000000_i64)).unwrap();
        assert_eq!(a.cmp_exact(&b), Ordering::Less);
    }
}
