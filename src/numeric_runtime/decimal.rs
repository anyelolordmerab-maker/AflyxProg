//! Decimal32/Decimal64 arithmetic with explicit precision, exponent range,
//! rounding, status flags and traps. Decimal values never pass through binary floats.
use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{One, Signed, ToPrimitive, Zero};
use std::cmp::Ordering;

use super::{NumericRuntimeError, Rational};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecimalFormat {
    Decimal32,
    Decimal64,
}

impl DecimalFormat {
    pub const fn precision(self) -> u32 {
        match self {
            Self::Decimal32 => 7,
            Self::Decimal64 => 16,
        }
    }

    pub const fn min_adjusted_exponent(self) -> i64 {
        match self {
            Self::Decimal32 => -95,
            Self::Decimal64 => -383,
        }
    }

    pub const fn max_adjusted_exponent(self) -> i64 {
        match self {
            Self::Decimal32 => 96,
            Self::Decimal64 => 384,
        }
    }

    const fn min_quantum(self) -> i64 {
        self.min_adjusted_exponent() - self.precision() as i64 + 1
    }

    const fn max_quantum(self) -> i64 {
        self.max_adjusted_exponent() - self.precision() as i64 + 1
    }

}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecimalRounding {
    TiesToEven,
    TiesAway,
    TowardZero,
    TowardPositive,
    TowardNegative,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DecimalStatus {
    pub invalid: bool,
    pub division_by_zero: bool,
    pub overflow: bool,
    pub underflow: bool,
    pub inexact: bool,
    pub rounded: bool,
    pub subnormal: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecimalTraps {
    pub invalid: bool,
    pub division_by_zero: bool,
    pub overflow: bool,
    pub underflow: bool,
    pub inexact: bool,
}

impl Default for DecimalTraps {
    fn default() -> Self {
        Self {
            invalid: true,
            division_by_zero: true,
            overflow: true,
            underflow: false,
            inexact: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecimalContext {
    pub format: DecimalFormat,
    pub precision: u32,
    pub rounding: DecimalRounding,
    pub traps: DecimalTraps,
}

impl DecimalContext {
    pub const fn min_quantum(self) -> i64 {
        self.format.min_adjusted_exponent() - self.precision as i64 + 1
    }

    pub const fn max_quantum(self) -> i64 {
        self.format.max_adjusted_exponent() - self.precision as i64 + 1
    }

    pub const fn decimal32() -> Self {
        Self {
            format: DecimalFormat::Decimal32,
            precision: DecimalFormat::Decimal32.precision(),
            rounding: DecimalRounding::TiesToEven,
            traps: DecimalTraps {
                invalid: true,
                division_by_zero: true,
                overflow: true,
                underflow: false,
                inexact: false,
            },
        }
    }

    pub const fn decimal64() -> Self {
        Self {
            format: DecimalFormat::Decimal64,
            ..Self::decimal32()
        }
    }

    fn trap(self, status: DecimalStatus) -> Result<(), NumericRuntimeError> {
        if (status.invalid && self.traps.invalid)
            || (status.division_by_zero && self.traps.division_by_zero)
            || (status.overflow && self.traps.overflow)
            || (status.underflow && self.traps.underflow)
            || (status.inexact && self.traps.inexact)
        {
            return Err(if status.division_by_zero {
                NumericRuntimeError::DivisionByZero
            } else if status.overflow {
                NumericRuntimeError::Overflow
            } else {
                NumericRuntimeError::InvalidDecimal
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DecimalSpecial {
    Finite,
    Infinity,
    NaN,
}

#[derive(Debug, Clone)]
pub struct DecimalValue {
    negative: bool,
    coefficient: BigInt,
    exponent: i64,
    special: DecimalSpecial,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DecimalResult {
    pub value: DecimalValue,
    pub status: DecimalStatus,
}

impl PartialEq for DecimalValue {
    fn eq(&self, other: &Self) -> bool {
        match (self.special, other.special) {
            (DecimalSpecial::NaN, _) | (_, DecimalSpecial::NaN) => false,
            (DecimalSpecial::Infinity, DecimalSpecial::Infinity) => self.negative == other.negative,
            (DecimalSpecial::Finite, DecimalSpecial::Finite) => {
                if self.coefficient.is_zero() && other.coefficient.is_zero() {
                    return true;
                }
                if self.negative != other.negative {
                    return false;
                }
                let normalize = |value: &Self| {
                    let mut coefficient = value.coefficient.clone();
                    let mut exponent = value.exponent;
                    let ten = BigInt::from(10_u8);
                    while !coefficient.is_zero() && (&coefficient % &ten).is_zero() {
                        coefficient /= &ten;
                        exponent += 1;
                    }
                    (coefficient, exponent)
                };
                normalize(self) == normalize(other)
            }
            _ => false,
        }
    }
}

impl DecimalValue {
    pub fn parse(
        text: &str,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        let text = text.trim();
        if text.eq_ignore_ascii_case("nan")
            || text.eq_ignore_ascii_case("+nan")
            || text.eq_ignore_ascii_case("-nan")
        {
            return Ok(DecimalResult {
                value: Self {
                    negative: text.starts_with('-'),
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::NaN,
                },
                status: DecimalStatus::default(),
            });
        }
        if text.eq_ignore_ascii_case("inf")
            || text.eq_ignore_ascii_case("+inf")
            || text.eq_ignore_ascii_case("infinity")
            || text.eq_ignore_ascii_case("+infinity")
        {
            return Ok(DecimalResult {
                value: Self {
                    negative: false,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::Infinity,
                },
                status: DecimalStatus::default(),
            });
        }
        if text.eq_ignore_ascii_case("-inf") || text.eq_ignore_ascii_case("-infinity") {
            return Ok(DecimalResult {
                value: Self {
                    negative: true,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::Infinity,
                },
                status: DecimalStatus::default(),
            });
        }

        let (negative, unsigned) = if let Some(rest) = text.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = text.strip_prefix('+') {
            (false, rest)
        } else {
            (false, text)
        };
        let (mantissa, explicit_exponent) = match unsigned.find(['e', 'E']) {
            Some(index) => {
                let exp = unsigned[index + 1..]
                    .parse::<i64>()
                    .map_err(|_| NumericRuntimeError::InvalidDecimal)?;
                (&unsigned[..index], exp)
            }
            None => (unsigned, 0),
        };
        let (whole, fractional) = match mantissa.split_once('.') {
            Some(parts) => parts,
            None => (mantissa, ""),
        };
        if whole.is_empty() && fractional.is_empty() {
            return Err(NumericRuntimeError::InvalidDecimal);
        }
        if !whole
            .chars()
            .chain(fractional.chars())
            .all(|ch| ch.is_ascii_digit() || ch == '_')
            || whole.starts_with('_')
            || whole.ends_with('_')
            || fractional.starts_with('_')
            || fractional.ends_with('_')
            || whole.contains("__")
            || fractional.contains("__")
        {
            return Err(NumericRuntimeError::InvalidDecimal);
        }
        let digits = format!("{}{}", whole.replace('_', ""), fractional.replace('_', ""));
        if digits.is_empty() {
            return Err(NumericRuntimeError::InvalidDecimal);
        }
        let coefficient = BigInt::parse_bytes(digits.as_bytes(), 10)
            .ok_or(NumericRuntimeError::InvalidDecimal)?;
        let exponent = explicit_exponent
            .checked_sub(fractional.replace('_', "").len() as i64)
            .ok_or(NumericRuntimeError::Overflow)?;
        Self::finish(negative, coefficient, exponent, context)
    }

    pub fn zero(negative: bool, context: DecimalContext) -> Self {
        let _ = context;
        Self {
            negative,
            coefficient: BigInt::zero(),
            exponent: 0,
            special: DecimalSpecial::Finite,
        }
    }

    /// Converts an exact integer ratio directly, without rounding either operand first.
    pub fn from_ratio(
        numerator: &BigInt,
        denominator: &BigInt,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        if denominator.is_zero() {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        let left = Self {
            negative: numerator.is_negative(),
            coefficient: numerator.abs(),
            exponent: 0,
            special: DecimalSpecial::Finite,
        };
        let right = Self {
            negative: denominator.is_negative(),
            coefficient: denominator.abs(),
            exponent: 0,
            special: DecimalSpecial::Finite,
        };
        left.checked_div(&right, context)
    }

    /// Rounds to the requested decimal quantum without changing that quantum.
    pub fn to_rational_exact(&self) -> Result<Rational, NumericRuntimeError> {
        if !self.is_finite() {
            return Err(NumericRuntimeError::NonFinite);
        }
        let mut numerator = self.signed_coefficient();
        if self.exponent >= 0 {
            if self.exponent > 100_000 {
                return Err(NumericRuntimeError::InvalidPrecision);
            }
            numerator *= BigInt::from(10_u8).pow(self.exponent as u32);
            Rational::new(numerator, BigInt::one())
        } else {
            let exponent = self
                .exponent
                .checked_neg()
                .ok_or(NumericRuntimeError::InvalidPrecision)?;
            if exponent > 100_000 {
                return Err(NumericRuntimeError::InvalidPrecision);
            }
            let denominator = BigInt::from(10_u8).pow(exponent as u32);
            Rational::new(numerator, denominator)
        }
    }

    pub fn checked_floor_div(
        &self,
        rhs: &Self,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        if rhs.is_zero() {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        let quotient = self
            .to_rational_exact()?
            .checked_div(&rhs.to_rational_exact()?)?
            .floor();
        Self::finish(quotient.is_negative(), quotient.abs(), 0, context)
    }

    pub fn checked_rem(
        &self,
        rhs: &Self,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        if rhs.is_zero() {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        let left = self.to_rational_exact()?;
        let right = rhs.to_rational_exact()?;
        let quotient = left.checked_div(&right)?.trunc();
        let remainder = left.checked_sub(&right.checked_mul(&Rational::integer(quotient)));
        Self::from_ratio(remainder.numerator(), remainder.denominator(), context)
    }

    pub fn checked_euclidean_rem(
        &self,
        rhs: &Self,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        if rhs.is_zero() {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        let left = self.to_rational_exact()?;
        let divisor = rhs.to_rational_exact()?.abs();
        let quotient = left.checked_div(&divisor)?.floor();
        let remainder = left.checked_sub(&divisor.checked_mul(&Rational::integer(quotient)));
        Self::from_ratio(remainder.numerator(), remainder.denominator(), context)
    }

    pub fn to_i32_exact(&self) -> Result<i32, NumericRuntimeError> {
        if !self.is_finite() {
            return Err(NumericRuntimeError::NonFinite);
        }
        let mut value = self.signed_coefficient();
        if self.exponent >= 0 {
            if self.exponent > 100 {
                return Err(NumericRuntimeError::Overflow);
            }
            value *= BigInt::from(10_u8).pow(self.exponent as u32);
        } else {
            let drop = usize::try_from(-self.exponent)
                .map_err(|_| NumericRuntimeError::InvalidPrecision)?;
            let digits = value.abs().to_str_radix(10).len();
            if drop > digits {
                return Err(NumericRuntimeError::InvalidPrecision);
            }
            let divisor = BigInt::from(10_u8)
                .pow(u32::try_from(drop).map_err(|_| NumericRuntimeError::InvalidPrecision)?);
            let (quotient, remainder) = value.div_rem(&divisor);
            if !remainder.is_zero() {
                return Err(NumericRuntimeError::InvalidPrecision);
            }
            value = quotient;
        }
        value.to_i32().ok_or(NumericRuntimeError::Overflow)
    }

    pub fn checked_pow(
        &self,
        exponent: i32,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        let power = exponent.unsigned_abs();
        if power > 1_000 {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        if exponent == 0 {
            return Ok(DecimalResult {
                value: Self {
                    negative: false,
                    coefficient: BigInt::one(),
                    exponent: 0,
                    special: DecimalSpecial::Finite,
                },
                status: DecimalStatus::default(),
            });
        }
        if self.is_nan() {
            return Ok(DecimalResult {
                value: self.clone(),
                status: DecimalStatus::default(),
            });
        }
        if self.is_infinite() {
            if exponent < 0 {
                return Ok(DecimalResult {
                    value: Self::zero(self.negative && power % 2 == 1, context),
                    status: DecimalStatus::default(),
                });
            }
            return Ok(DecimalResult {
                value: Self {
                    negative: self.negative && power % 2 == 1,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::Infinity,
                },
                status: DecimalStatus::default(),
            });
        }
        if self.is_zero() && exponent < 0 {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        let powered = Self {
            negative: self.negative && power % 2 == 1,
            coefficient: self.coefficient.pow(power),
            exponent: self
                .exponent
                .checked_mul(i64::from(power))
                .ok_or(NumericRuntimeError::Overflow)?,
            special: DecimalSpecial::Finite,
        };
        if exponent > 0 {
            Self::finish(
                powered.negative,
                powered.coefficient,
                powered.exponent,
                context,
            )
        } else {
            let one = Self {
                negative: false,
                coefficient: BigInt::one(),
                exponent: 0,
                special: DecimalSpecial::Finite,
            };
            one.checked_div(&powered, context)
        }
    }

    pub fn quantize(
        &self,
        exponent: i64,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        if exponent < context.min_quantum() || exponent > context.max_quantum() {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        if !self.is_finite() {
            let status = DecimalStatus {
                invalid: true,
                ..DecimalStatus::default()
            };
            context.trap(status)?;
            return Ok(DecimalResult {
                value: Self {
                    negative: false,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::NaN,
                },
                status,
            });
        }
        if self.is_zero() {
            return Ok(DecimalResult {
                value: Self {
                    negative: self.negative,
                    coefficient: BigInt::zero(),
                    exponent,
                    special: DecimalSpecial::Finite,
                },
                status: DecimalStatus::default(),
            });
        }

        let mut coefficient = self.coefficient.clone();
        let mut status = DecimalStatus::default();
        if exponent > self.exponent {
            let drop = usize::try_from(exponent - self.exponent)
                .map_err(|_| NumericRuntimeError::InvalidPrecision)?;
            let digits = coefficient.to_str_radix(10).len();
            status.rounded = true;
            if drop > digits {
                status.inexact = true;
                let increment = match context.rounding {
                    DecimalRounding::TowardPositive => !self.negative,
                    DecimalRounding::TowardNegative => self.negative,
                    _ => false,
                };
                coefficient = BigInt::from(u8::from(increment));
            } else {
                let divisor = BigInt::from(10_u8)
                    .pow(u32::try_from(drop).map_err(|_| NumericRuntimeError::InvalidPrecision)?);
                let (mut quotient, remainder) = coefficient.div_rem(&divisor);
                status.inexact = !remainder.is_zero();
                if should_increment(
                    &quotient,
                    &remainder,
                    &divisor,
                    self.negative,
                    context.rounding,
                ) {
                    quotient += 1;
                }
                coefficient = quotient;
            }
        } else if exponent < self.exponent {
            let append = usize::try_from(self.exponent - exponent)
                .map_err(|_| NumericRuntimeError::InvalidPrecision)?;
            let digits = coefficient.to_str_radix(10).len();
            if digits.saturating_add(append) > context.precision as usize {
                return Err(NumericRuntimeError::InvalidPrecision);
            }
            coefficient *= BigInt::from(10_u8)
                .pow(u32::try_from(append).map_err(|_| NumericRuntimeError::InvalidPrecision)?);
        }

        let mut result = Self::finish(self.negative, coefficient, exponent, context)?;
        result.status.inexact |= status.inexact;
        result.status.rounded |= status.rounded;
        if result.value.exponent != exponent {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        context.trap(result.status)?;
        Ok(result)
    }

    pub fn to_integral_value(
        &self,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        self.quantize(0, context)
    }

    pub fn negated(&self) -> Self {
        let mut value = self.clone();
        value.negative = !value.negative;
        value
    }

    pub fn abs(&self) -> Self {
        let mut value = self.clone();
        value.negative = false;
        value
    }

    pub fn is_finite(&self) -> bool {
        self.special == DecimalSpecial::Finite
    }

    pub fn is_nan(&self) -> bool {
        self.special == DecimalSpecial::NaN
    }

    pub fn is_infinite(&self) -> bool {
        self.special == DecimalSpecial::Infinity
    }

    pub fn is_zero(&self) -> bool {
        self.is_finite() && self.coefficient.is_zero()
    }

    pub fn sign_negative(&self) -> bool {
        self.negative
    }

    pub fn exponent(&self) -> i64 {
        self.exponent
    }

    pub fn coefficient(&self) -> &BigInt {
        &self.coefficient
    }

    fn finish(
        negative: bool,
        mut coefficient: BigInt,
        mut exponent: i64,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        let mut status = DecimalStatus::default();
        coefficient = coefficient.abs();
        if coefficient.is_zero() {
            return Ok(DecimalResult {
                value: Self {
                    negative,
                    coefficient,
                    exponent: exponent
                        .clamp(context.min_quantum(), context.max_quantum()),
                    special: DecimalSpecial::Finite,
                },
                status,
            });
        }

        let precision = context.precision as usize;
        let mut digits = coefficient.to_str_radix(10).len();
        if digits > precision {
            let drop = digits - precision;
            let divisor = BigInt::from(10_u8).pow(drop as u32);
            let (mut quotient, remainder) = coefficient.div_rem(&divisor);
            status.rounded = true;
            if !remainder.is_zero() {
                status.inexact = true;
            }
            if should_increment(&quotient, &remainder, &divisor, negative, context.rounding) {
                quotient += 1;
            }
            coefficient = quotient;
            exponent = exponent
                .checked_add(drop as i64)
                .ok_or(NumericRuntimeError::Overflow)?;
            digits = coefficient.to_str_radix(10).len();
            if digits > precision {
                coefficient /= 10_u8;
                exponent += 1;
                digits -= 1;
            }
        }

        let min_quantum = context.min_quantum();
        if exponent < min_quantum {
            let drop = usize::try_from(min_quantum - exponent)
                .map_err(|_| NumericRuntimeError::Overflow)?;
            status.rounded = true;
            if drop > digits {
                status.inexact = true;
                let increment = match context.rounding {
                    DecimalRounding::TowardPositive => !negative,
                    DecimalRounding::TowardNegative => negative,
                    _ => false,
                };
                coefficient = BigInt::from(u8::from(increment));
            } else {
                let divisor = BigInt::from(10_u8)
                    .pow(u32::try_from(drop).map_err(|_| NumericRuntimeError::Overflow)?);
                let (mut quotient, remainder) = coefficient.div_rem(&divisor);
                if !remainder.is_zero() {
                    status.inexact = true;
                }
                if should_increment(&quotient, &remainder, &divisor, negative, context.rounding) {
                    quotient += 1;
                }
                coefficient = quotient;
            }
            exponent = min_quantum;
            status.underflow = status.inexact;
        }

        if coefficient.is_zero() {
            return Ok(DecimalResult {
                value: Self {
                    negative,
                    coefficient,
                    exponent,
                    special: DecimalSpecial::Finite,
                },
                status,
            });
        }

        digits = coefficient.to_str_radix(10).len();
        let adjusted = exponent + digits as i64 - 1;
        if adjusted > context.format.max_adjusted_exponent() {
            status.overflow = true;
            status.inexact = true;
            status.rounded = true;
            let toward_finite = context.rounding == DecimalRounding::TowardZero
                || (negative && context.rounding == DecimalRounding::TowardPositive)
                || (!negative && context.rounding == DecimalRounding::TowardNegative);
            let value = if toward_finite {
                let max_coefficient = BigInt::from(10_u8).pow(precision as u32) - 1_u8;
                Self {
                    negative,
                    coefficient: max_coefficient,
                    exponent: context.max_quantum(),
                    special: DecimalSpecial::Finite,
                }
            } else {
                Self {
                    negative,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::Infinity,
                }
            };
            context.trap(status)?;
            return Ok(DecimalResult { value, status });
        }

        if adjusted < context.format.min_adjusted_exponent() {
            status.subnormal = true;
            status.underflow |= status.inexact;
        }

        let max_quantum = context.max_quantum();
        if exponent > max_quantum {
            let append = usize::try_from(exponent - max_quantum)
                .map_err(|_| NumericRuntimeError::Overflow)?;
            if digits + append <= precision {
                coefficient *= BigInt::from(10_u8).pow(append as u32);
                exponent = max_quantum;
            } else {
                status.overflow = true;
                status.inexact = true;
                context.trap(status)?;
                return Ok(DecimalResult {
                    value: Self {
                        negative,
                        coefficient: BigInt::zero(),
                        exponent: 0,
                        special: DecimalSpecial::Infinity,
                    },
                    status,
                });
            }
        }

        context.trap(status)?;
        Ok(DecimalResult {
            value: Self {
                negative,
                coefficient,
                exponent,
                special: DecimalSpecial::Finite,
            },
            status,
        })
    }

    fn signed_coefficient(&self) -> BigInt {
        if self.negative {
            -&self.coefficient
        } else {
            self.coefficient.clone()
        }
    }

    pub fn checked_add(
        &self,
        rhs: &Self,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        if self.is_nan() || rhs.is_nan() {
            return Ok(DecimalResult {
                value: Self {
                    negative: false,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::NaN,
                },
                status: DecimalStatus::default(),
            });
        }
        if self.is_infinite() || rhs.is_infinite() {
            if self.is_infinite() && rhs.is_infinite() && self.negative != rhs.negative {
                let status = DecimalStatus {
                    invalid: true,
                    ..DecimalStatus::default()
                };
                context.trap(status)?;
                return Ok(DecimalResult {
                    value: Self {
                        negative: false,
                        coefficient: BigInt::zero(),
                        exponent: 0,
                        special: DecimalSpecial::NaN,
                    },
                    status,
                });
            }
            return Ok(DecimalResult {
                value: if self.is_infinite() {
                    self.clone()
                } else {
                    rhs.clone()
                },
                status: DecimalStatus::default(),
            });
        }
        let exponent = self.exponent.min(rhs.exponent);
        let left_scale =
            usize::try_from(self.exponent - exponent).map_err(|_| NumericRuntimeError::Overflow)?;
        let right_scale =
            usize::try_from(rhs.exponent - exponent).map_err(|_| NumericRuntimeError::Overflow)?;
        if left_scale > 100_000 || right_scale > 100_000 {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        let left = self.signed_coefficient() * BigInt::from(10_u8).pow(left_scale as u32);
        let right = rhs.signed_coefficient() * BigInt::from(10_u8).pow(right_scale as u32);
        let sum = left + right;
        let negative = sum.is_negative();
        Self::finish(negative, sum.abs(), exponent, context)
    }

    pub fn checked_sub(
        &self,
        rhs: &Self,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        let mut negated = rhs.clone();
        negated.negative = !negated.negative;
        self.checked_add(&negated, context)
    }

    pub fn checked_mul(
        &self,
        rhs: &Self,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        if self.is_nan() || rhs.is_nan() {
            return Ok(DecimalResult {
                value: Self {
                    negative: false,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::NaN,
                },
                status: DecimalStatus::default(),
            });
        }
        if (self.is_zero() && rhs.is_infinite()) || (rhs.is_zero() && self.is_infinite()) {
            let status = DecimalStatus {
                invalid: true,
                ..DecimalStatus::default()
            };
            context.trap(status)?;
            return Ok(DecimalResult {
                value: Self {
                    negative: false,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::NaN,
                },
                status,
            });
        }
        if self.is_infinite() || rhs.is_infinite() {
            return Ok(DecimalResult {
                value: Self {
                    negative: self.negative ^ rhs.negative,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::Infinity,
                },
                status: DecimalStatus::default(),
            });
        }
        let coefficient = &self.coefficient * &rhs.coefficient;
        let exponent = self
            .exponent
            .checked_add(rhs.exponent)
            .ok_or(NumericRuntimeError::Overflow)?;
        Self::finish(self.negative ^ rhs.negative, coefficient, exponent, context)
    }

    pub fn checked_div(
        &self,
        rhs: &Self,
        context: DecimalContext,
    ) -> Result<DecimalResult, NumericRuntimeError> {
        if self.is_nan() || rhs.is_nan() {
            return Ok(DecimalResult {
                value: Self {
                    negative: false,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::NaN,
                },
                status: DecimalStatus::default(),
            });
        }
        if (self.is_zero() && rhs.is_zero()) || (self.is_infinite() && rhs.is_infinite()) {
            let status = DecimalStatus {
                invalid: true,
                ..DecimalStatus::default()
            };
            context.trap(status)?;
            return Ok(DecimalResult {
                value: Self {
                    negative: false,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::NaN,
                },
                status,
            });
        }
        if rhs.is_zero() {
            let status = DecimalStatus {
                division_by_zero: true,
                ..DecimalStatus::default()
            };
            context.trap(status)?;
            return Ok(DecimalResult {
                value: Self {
                    negative: self.negative ^ rhs.negative,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::Infinity,
                },
                status,
            });
        }
        if self.is_infinite() {
            return Ok(DecimalResult {
                value: Self {
                    negative: self.negative ^ rhs.negative,
                    coefficient: BigInt::zero(),
                    exponent: 0,
                    special: DecimalSpecial::Infinity,
                },
                status: DecimalStatus::default(),
            });
        }
        if rhs.is_infinite() {
            return Ok(DecimalResult {
                value: Self::zero(self.negative ^ rhs.negative, context),
                status: DecimalStatus::default(),
            });
        }
        if self.is_zero() {
            return Ok(DecimalResult {
                value: Self::zero(self.negative ^ rhs.negative, context),
                status: DecimalStatus::default(),
            });
        }

        let exponent_delta = self
            .exponent
            .checked_sub(rhs.exponent)
            .ok_or(NumericRuntimeError::Overflow)?;
        let left_digits = self.coefficient.to_str_radix(10).len() as i64;
        let right_digits = rhs.coefficient.to_str_radix(10).len() as i64;
        let mut ratio_order = left_digits - right_digits;
        if ratio_order.unsigned_abs() > 100_000 {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        if ratio_order >= 0 {
            let scaled_rhs = &rhs.coefficient * BigInt::from(10_u8).pow(ratio_order as u32);
            if self.coefficient < scaled_rhs {
                ratio_order -= 1;
            }
        } else {
            let scaled_left = &self.coefficient * BigInt::from(10_u8).pow((-ratio_order) as u32);
            if scaled_left < rhs.coefficient {
                ratio_order -= 1;
            }
        }
        let adjusted = exponent_delta
            .checked_add(ratio_order)
            .ok_or(NumericRuntimeError::Overflow)?;
        let preferred_quantum = adjusted
            .checked_sub(i64::from(context.precision))
            .and_then(|value| value.checked_add(1))
            .ok_or(NumericRuntimeError::Overflow)?;
        let quantum = preferred_quantum.max(context.min_quantum());
        let scale = exponent_delta
            .checked_sub(quantum)
            .ok_or(NumericRuntimeError::Overflow)?;
        if scale.unsigned_abs() > 100_000 {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        let (numerator, denominator) = if scale >= 0 {
            (
                &self.coefficient
                    * BigInt::from(10_u8).pow(
                        u32::try_from(scale).map_err(|_| NumericRuntimeError::InvalidPrecision)?,
                    ),
                rhs.coefficient.clone(),
            )
        } else {
            (
                self.coefficient.clone(),
                &rhs.coefficient
                    * BigInt::from(10_u8).pow(
                        u32::try_from(-scale).map_err(|_| NumericRuntimeError::InvalidPrecision)?,
                    ),
            )
        };
        let (mut quotient, remainder) = numerator.div_rem(&denominator);
        let inexact = !remainder.is_zero();
        if should_increment(
            &quotient,
            &remainder,
            &denominator,
            self.negative ^ rhs.negative,
            context.rounding,
        ) {
            quotient += 1;
        }
        if quotient.to_str_radix(10).len() > context.precision as usize {
            quotient /= 10_u8;
            let quantum = quantum
                .checked_add(1)
                .ok_or(NumericRuntimeError::Overflow)?;
            let mut result =
                Self::finish(self.negative ^ rhs.negative, quotient, quantum, context)?;
            result.status.inexact |= inexact;
            result.status.rounded |= inexact;
            context.trap(result.status)?;
            return Ok(result);
        }
        let mut result = Self::finish(self.negative ^ rhs.negative, quotient, quantum, context)?;
        result.status.inexact |= inexact;
        result.status.rounded |= inexact;
        context.trap(result.status)?;
        Ok(result)
    }

    pub fn partial_cmp_numeric(&self, rhs: &Self) -> Option<Ordering> {
        match (self.special, rhs.special) {
            (DecimalSpecial::NaN, _) | (_, DecimalSpecial::NaN) => None,
            (DecimalSpecial::Infinity, DecimalSpecial::Infinity) => {
                match (self.negative, rhs.negative) {
                    (true, false) => Some(Ordering::Less),
                    (false, true) => Some(Ordering::Greater),
                    _ => Some(Ordering::Equal),
                }
            }
            (DecimalSpecial::Infinity, DecimalSpecial::Finite) => Some(if self.negative {
                Ordering::Less
            } else {
                Ordering::Greater
            }),
            (DecimalSpecial::Finite, DecimalSpecial::Infinity) => Some(if rhs.negative {
                Ordering::Greater
            } else {
                Ordering::Less
            }),
            (DecimalSpecial::Finite, DecimalSpecial::Finite) => self.cmp_exact(rhs).ok(),
        }
    }

    pub fn cmp_exact(&self, rhs: &Self) -> Result<Ordering, NumericRuntimeError> {
        if !self.is_finite() || !rhs.is_finite() {
            return Err(NumericRuntimeError::NonFinite);
        }
        let exponent = self.exponent.min(rhs.exponent);
        let left_scale =
            usize::try_from(self.exponent - exponent).map_err(|_| NumericRuntimeError::Overflow)?;
        let right_scale =
            usize::try_from(rhs.exponent - exponent).map_err(|_| NumericRuntimeError::Overflow)?;
        if left_scale > 100_000 || right_scale > 100_000 {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        Ok(
            (self.signed_coefficient() * BigInt::from(10_u8).pow(left_scale as u32))
                .cmp(&(rhs.signed_coefficient() * BigInt::from(10_u8).pow(right_scale as u32))),
        )
    }
}

fn should_increment(
    quotient: &BigInt,
    remainder: &BigInt,
    divisor: &BigInt,
    negative: bool,
    rounding: DecimalRounding,
) -> bool {
    if remainder.is_zero() {
        return false;
    }
    match rounding {
        DecimalRounding::TowardZero => false,
        DecimalRounding::TowardPositive => !negative,
        DecimalRounding::TowardNegative => negative,
        DecimalRounding::TiesAway => (remainder * 2_u8).cmp(divisor) != Ordering::Less,
        DecimalRounding::TiesToEven => match (remainder * 2_u8).cmp(divisor) {
            Ordering::Greater => true,
            Ordering::Equal => quotient.is_odd(),
            Ordering::Less => false,
        },
    }
}

impl std::fmt::Display for DecimalValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.special == DecimalSpecial::NaN {
            return f.write_str("NaN");
        }
        if self.special == DecimalSpecial::Infinity {
            return f.write_str(if self.negative {
                "-Infinity"
            } else {
                "Infinity"
            });
        }
        if self.negative {
            f.write_str("-")?;
        }
        let digits = self.coefficient.to_str_radix(10);
        if self.coefficient.is_zero() {
            return f.write_str("0");
        }
        let point = digits.len() as i64 + self.exponent;
        if point == digits.len() as i64 {
            f.write_str(&digits)
        } else if point > 0 && point < digits.len() as i64 {
            let split = point as usize;
            write!(f, "{}.{}", &digits[..split], &digits[split..])
        } else if point <= 0 && point > -1000 {
            write!(f, "0.{}{}", "0".repeat((-point) as usize), digits)
        } else {
            write!(f, "{}e{}", digits, self.exponent)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal32_parses_exactly_and_rounds_to_seven_digits() {
        let context = DecimalContext::decimal32();
        let parsed = DecimalValue::parse("1.23456789", context).unwrap();
        assert_eq!(parsed.value.to_string(), "1.234568");
        assert!(parsed.status.rounded);
        assert!(parsed.status.inexact);
    }

    #[test]
    fn decimal_numeric_equality_ignores_quantum_but_preserves_display_scale() {
        let context = DecimalContext::decimal64();
        let short = DecimalValue::parse("1.5", context).unwrap().value;
        let long = DecimalValue::parse("1.500000", context).unwrap().value;
        assert_eq!(short, long);
        assert_eq!(short.to_string(), "1.5");
        assert_eq!(long.to_string(), "1.500000");
    }

    #[test]
    fn decimal_addition_preserves_decimal_exactness() {
        let context = DecimalContext::decimal64();
        let a = DecimalValue::parse("0.1", context).unwrap().value;
        let b = DecimalValue::parse("0.2", context).unwrap().value;
        let result = a.checked_add(&b, context).unwrap();
        assert_eq!(result.value.to_string(), "0.3");
        assert!(!result.status.inexact);
    }

    #[test]
    fn decimal_division_obeys_precision_and_traps() {
        let context = DecimalContext::decimal32();
        let a = DecimalValue::parse("1", context).unwrap().value;
        let b = DecimalValue::parse("3", context).unwrap().value;
        let result = a.checked_div(&b, context).unwrap();
        assert_eq!(result.value.to_string(), "0.3333333");
        assert!(result.status.inexact);
        assert_eq!(
            a.checked_div(&DecimalValue::zero(false, context), context),
            Err(NumericRuntimeError::DivisionByZero)
        );
    }

    #[test]
    fn extreme_decimal_exponents_do_not_trigger_unbounded_scaling() {
        let context = DecimalContext::decimal32();
        let tiny = DecimalValue::parse("1e-1000000000", context).unwrap();
        assert!(tiny.value.is_zero());
        assert!(tiny.status.underflow);
        assert!(tiny.status.inexact);
        assert_eq!(
            DecimalValue::parse("1e1000000000", context),
            Err(NumericRuntimeError::Overflow)
        );
    }

    #[test]
    fn decimal_division_uses_exact_remainder_for_directed_rounding() {
        let context = DecimalContext::decimal32();
        let one = DecimalValue::parse("1", context).unwrap().value;
        let six = DecimalValue::parse("6", context).unwrap().value;
        let nearest = one.checked_div(&six, context).unwrap();
        assert_eq!(nearest.value.to_string(), "0.1666667");
        assert!(nearest.status.inexact);

        let mut upward = context;
        upward.rounding = DecimalRounding::TowardPositive;
        assert_eq!(
            one.checked_div(&six, upward).unwrap().value.to_string(),
            "0.1666667"
        );
        let mut downward = context;
        downward.rounding = DecimalRounding::TowardNegative;
        assert_eq!(
            one.checked_div(&six, downward).unwrap().value.to_string(),
            "0.1666666"
        );
        let negative_one = DecimalValue::parse("-1", context).unwrap().value;
        assert_eq!(
            negative_one
                .checked_div(&six, downward)
                .unwrap()
                .value
                .to_string(),
            "-0.1666667"
        );
    }

    #[test]
    fn decimal_special_values_and_signed_zero_are_retained() {
        let context = DecimalContext::decimal64();
        let inf = DecimalValue::parse("-Infinity", context).unwrap().value;
        assert!(inf.is_infinite());
        assert!(inf.sign_negative());
        let zero = DecimalValue::parse("-0.000", context).unwrap().value;
        assert!(zero.is_zero());
        assert!(zero.sign_negative());
    }

    #[test]
    fn decimal_floor_and_remainder_follow_distinct_signed_rules() {
        let context = DecimalContext::decimal64();
        let left = DecimalValue::parse("-7.5", context).unwrap().value;
        let right = DecimalValue::parse("2", context).unwrap().value;
        assert_eq!(
            left.checked_floor_div(&right, context)
                .unwrap()
                .value
                .to_string(),
            "-4"
        );
        assert_eq!(
            left.checked_rem(&right, context)
                .unwrap()
                .value
                .to_rational_exact()
                .unwrap(),
            Rational::new(-3, 2).unwrap()
        );
        assert_eq!(
            left.checked_euclidean_rem(&right, context)
                .unwrap()
                .value
                .to_rational_exact()
                .unwrap(),
            Rational::new(1, 2).unwrap()
        );
    }

    #[test]
    fn decimal_integer_powers_round_once_in_the_selected_context() {
        let context = DecimalContext::decimal64();
        let two = DecimalValue::parse("2", context).unwrap().value;
        assert_eq!(
            two.checked_pow(10, context).unwrap().value.to_string(),
            "1024"
        );
        assert_eq!(
            two.checked_pow(-3, context).unwrap().value.to_string(),
            "0.1250000000000000"
        );
        assert_eq!(
            DecimalValue::parse("2.0", context)
                .unwrap()
                .value
                .to_i32_exact(),
            Ok(2)
        );
        assert_eq!(
            DecimalValue::parse("2.5", context)
                .unwrap()
                .value
                .to_i32_exact(),
            Err(NumericRuntimeError::InvalidPrecision)
        );
        assert_eq!(
            DecimalValue::parse("0.01", context)
                .unwrap()
                .value
                .to_i32_exact(),
            Err(NumericRuntimeError::InvalidPrecision)
        );
    }

    #[test]
    fn decimal_quantize_preserves_requested_quantum_and_rounding_mode() {
        let context = DecimalContext::decimal64();
        let value = DecimalValue::parse("1.2345", context).unwrap().value;
        let rounded = value.quantize(-2, context).unwrap();
        assert_eq!(rounded.value.to_string(), "1.23");
        assert!(rounded.status.inexact);
        assert!(rounded.status.rounded);

        let mut downward = context;
        downward.rounding = DecimalRounding::TowardNegative;
        let negative = DecimalValue::parse("-1.231", context).unwrap().value;
        assert_eq!(
            negative.quantize(-2, downward).unwrap().value.to_string(),
            "-1.24"
        );
        assert_eq!(
            value.quantize(-500, context),
            Err(NumericRuntimeError::InvalidPrecision)
        );
    }

    #[test]
    fn decimal_invalid_operations_obey_traps_but_quiet_nan_propagates() {
        let context = DecimalContext::decimal64();
        let zero = DecimalValue::zero(false, context);
        assert_eq!(
            zero.checked_div(&zero, context),
            Err(NumericRuntimeError::InvalidDecimal)
        );
        let nan = DecimalValue::parse("NaN", context).unwrap().value;
        let one = DecimalValue::parse("1", context).unwrap().value;
        let propagated = nan.checked_add(&one, context).unwrap();
        assert!(propagated.value.is_nan());
        assert!(!propagated.status.invalid);

        let mut untrapped = context;
        untrapped.traps.invalid = false;
        let invalid = zero.checked_div(&zero, untrapped).unwrap();
        assert!(invalid.value.is_nan());
        assert!(invalid.status.invalid);
    }

    #[test]
    fn decimal_comparison_is_exact() {
        let context = DecimalContext::decimal64();
        let a = DecimalValue::parse("0.1", context).unwrap().value;
        let b = DecimalValue::parse("0.1000000000000001", context)
            .unwrap()
            .value;
        assert_eq!(a.cmp_exact(&b), Ok(Ordering::Less));
    }
}
