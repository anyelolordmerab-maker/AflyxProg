//! IEEE-style binary floating-point storage and conversion primitives.
use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::numeric::RoundingMode;

use super::{NumericRuntimeError, Rational};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryFloat {
    F16(u16),
    BF16(u16),
    F32(u32),
    F64(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatOperation {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    EuclideanRemainder,
    FloorDivide,
    Power,
}

impl BinaryFloat {
    pub fn from_f64(value: f64, format: FloatFormat) -> Self {
        match format {
            FloatFormat::F16 => Self::F16(f64_to_f16(value)),
            FloatFormat::BF16 => Self::BF16(f64_to_bf16(value)),
            FloatFormat::F32 => Self::F32((value as f32).to_bits()),
            FloatFormat::F64 => Self::F64(value.to_bits()),
        }
    }

    pub fn from_rational(
        value: &Rational,
        format: FloatFormat,
        rounding: RoundingMode,
    ) -> Result<Self, NumericRuntimeError> {
        let bits = rational_to_binary_bits(value, format, rounding)?;
        Ok(match format {
            FloatFormat::F16 => Self::F16(bits as u16),
            FloatFormat::BF16 => Self::BF16(bits as u16),
            FloatFormat::F32 => Self::F32(bits as u32),
            FloatFormat::F64 => Self::F64(bits),
        })
    }

    pub fn format(self) -> FloatFormat {
        match self {
            Self::F16(_) => FloatFormat::F16,
            Self::BF16(_) => FloatFormat::BF16,
            Self::F32(_) => FloatFormat::F32,
            Self::F64(_) => FloatFormat::F64,
        }
    }

    pub fn to_f64(self) -> f64 {
        match self {
            Self::F16(bits) => f64::from(f16_to_f32(bits)),
            Self::BF16(bits) => f64::from(bf16_to_f32(bits)),
            Self::F32(bits) => f64::from(f32::from_bits(bits)),
            Self::F64(bits) => f64::from_bits(bits),
        }
    }

    pub fn is_finite(self) -> bool {
        self.to_f64().is_finite()
    }

    pub fn is_nan(self) -> bool {
        self.to_f64().is_nan()
    }

    pub fn is_infinite(self) -> bool {
        self.to_f64().is_infinite()
    }

    pub fn sign_negative(self) -> bool {
        self.to_f64().is_sign_negative()
    }

    pub fn binary(
        self,
        rhs: Self,
        operation: FloatOperation,
    ) -> Result<Self, super::NumericRuntimeError> {
        if self.format() != rhs.format() {
            return Err(super::NumericRuntimeError::UnsupportedOperation);
        }
        let result = match (self, rhs) {
            (Self::F64(a), Self::F64(b)) => {
                let (a, b) = (f64::from_bits(a), f64::from_bits(b));
                let value = match operation {
                    FloatOperation::Add => a + b,
                    FloatOperation::Subtract => a - b,
                    FloatOperation::Multiply => a * b,
                    FloatOperation::Divide => a / b,
                    FloatOperation::Remainder => a % b,
                    FloatOperation::EuclideanRemainder => a.rem_euclid(b),
                    FloatOperation::FloorDivide => (a / b).floor(),
                    FloatOperation::Power => a.powf(b),
                };
                Self::F64(value.to_bits())
            }
            (Self::F32(a), Self::F32(b)) => {
                let (a, b) = (f32::from_bits(a), f32::from_bits(b));
                let value = match operation {
                    FloatOperation::Add => a + b,
                    FloatOperation::Subtract => a - b,
                    FloatOperation::Multiply => a * b,
                    FloatOperation::Divide => a / b,
                    FloatOperation::Remainder => a % b,
                    FloatOperation::EuclideanRemainder => a.rem_euclid(b),
                    FloatOperation::FloorDivide => (a / b).floor(),
                    FloatOperation::Power => a.powf(b),
                };
                Self::F32(value.to_bits())
            }
            (Self::F16(_) | Self::BF16(_), _) => {
                let (a, b) = (self.to_f64(), rhs.to_f64());
                let value = match operation {
                    FloatOperation::Add => a + b,
                    FloatOperation::Subtract => a - b,
                    FloatOperation::Multiply => a * b,
                    FloatOperation::Divide => a / b,
                    FloatOperation::Remainder => a % b,
                    FloatOperation::EuclideanRemainder => a.rem_euclid(b),
                    FloatOperation::FloorDivide => (a / b).floor(),
                    FloatOperation::Power => a.powf(b),
                };
                Self::from_f64(value, self.format())
            }
            _ => return Err(super::NumericRuntimeError::UnsupportedOperation),
        };
        Ok(result)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatFormat {
    F16,
    BF16,
    F32,
    F64,
}

fn rational_to_binary_bits(
    value: &Rational,
    format: FloatFormat,
    rounding: RoundingMode,
) -> Result<u64, NumericRuntimeError> {
    let numerator = value.numerator().abs();
    let denominator = value.denominator().clone();
    if numerator.is_zero() {
        return Ok(0);
    }
    let negative = value.numerator().is_negative();
    let (precision, exponent_bits, bias, minimum_exponent, maximum_exponent) = match format {
        FloatFormat::F16 => (11_i64, 5_i64, 15_i64, -14_i64, 15_i64),
        FloatFormat::BF16 => (8, 8, 127, -126, 127),
        FloatFormat::F32 => (24, 8, 127, -126, 127),
        FloatFormat::F64 => (53, 11, 1023, -1022, 1023),
    };
    let fraction_bits = precision - 1;
    let sign_bit = if negative {
        1_u64 << (exponent_bits + fraction_bits)
    } else {
        0
    };
    let infinity_exponent = (1_u64 << exponent_bits) - 1;
    let fraction_mask = (1_u64 << fraction_bits) - 1;

    let mut exponent = numerator.bits() as i64 - denominator.bits() as i64;
    let comparison = if exponent >= 0 {
        numerator.cmp(&(&denominator << exponent as usize))
    } else {
        (&numerator << (-exponent) as usize).cmp(&denominator)
    };
    if comparison == std::cmp::Ordering::Less {
        exponent -= 1;
    }

    if exponent > maximum_exponent {
        return Ok(overflow_binary_bits(
            sign_bit,
            infinity_exponent,
            fraction_bits,
            fraction_mask,
            negative,
            rounding,
        ));
    }

    if exponent >= minimum_exponent {
        let shift = fraction_bits - exponent;
        let (scaled_numerator, scaled_denominator) = if shift >= 0 {
            (&numerator << shift as usize, denominator.clone())
        } else {
            (numerator.clone(), &denominator << (-shift) as usize)
        };
        let (quotient, remainder) = scaled_numerator.div_rem(&scaled_denominator);
        let mut significand =
            round_rational_quotient(quotient, remainder, &scaled_denominator, negative, rounding);
        let carry = BigInt::one() << precision as usize;
        if significand >= carry {
            significand >>= 1_usize;
            exponent += 1;
        }
        if exponent > maximum_exponent {
            return Ok(overflow_binary_bits(
                sign_bit,
                infinity_exponent,
                fraction_bits,
                fraction_mask,
                negative,
                rounding,
            ));
        }
        let hidden_bit = BigInt::one() << fraction_bits as usize;
        let fraction = (significand - hidden_bit)
            .to_u64()
            .ok_or(NumericRuntimeError::InvalidPrecision)?;
        let exponent_field = (exponent + bias) as u64;
        return Ok(sign_bit | (exponent_field << fraction_bits) | (fraction & fraction_mask));
    }

    let shift = fraction_bits - minimum_exponent;
    let scaled_numerator = &numerator << shift as usize;
    let (quotient, remainder) = scaled_numerator.div_rem(&denominator);
    let significand =
        round_rational_quotient(quotient, remainder, &denominator, negative, rounding);
    let normal_threshold = BigInt::one() << fraction_bits as usize;
    if significand >= normal_threshold {
        Ok(sign_bit | (1_u64 << fraction_bits))
    } else {
        let fraction = significand
            .to_u64()
            .ok_or(NumericRuntimeError::InvalidPrecision)?;
        Ok(sign_bit | (fraction & fraction_mask))
    }
}

fn round_rational_quotient(
    quotient: BigInt,
    remainder: BigInt,
    denominator: &BigInt,
    negative: bool,
    rounding: RoundingMode,
) -> BigInt {
    if remainder.is_zero() {
        return quotient;
    }
    let comparison = (&remainder << 1_usize).cmp(denominator);
    let increment = match rounding {
        RoundingMode::TiesToEven => {
            comparison == std::cmp::Ordering::Greater
                || (comparison == std::cmp::Ordering::Equal && quotient.is_odd())
        }
        RoundingMode::TiesAway => comparison != std::cmp::Ordering::Less,
        RoundingMode::TowardZero => false,
        RoundingMode::TowardPositive => !negative,
        RoundingMode::TowardNegative => negative,
        RoundingMode::Outward => true,
    };
    if increment {
        quotient + BigInt::one()
    } else {
        quotient
    }
}

fn overflow_binary_bits(
    sign_bit: u64,
    infinity_exponent: u64,
    fraction_bits: i64,
    fraction_mask: u64,
    negative: bool,
    rounding: RoundingMode,
) -> u64 {
    let to_infinity = match rounding {
        RoundingMode::TowardZero => false,
        RoundingMode::TowardPositive => !negative,
        RoundingMode::TowardNegative => negative,
        RoundingMode::Outward | RoundingMode::TiesToEven | RoundingMode::TiesAway => true,
    };
    if to_infinity {
        sign_bit | (infinity_exponent << fraction_bits)
    } else {
        sign_bit | ((infinity_exponent - 1) << fraction_bits) | fraction_mask
    }
}

/// Converts binary64 directly to IEEE binary16 with one ties-to-even rounding.
pub fn f64_to_f16(value: f64) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 48) & 0x8000) as u16;
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & 0x000f_ffff_ffff_ffff;
    if exponent == 0x7ff {
        if fraction == 0 {
            return sign | 0x7c00;
        }
        let payload = ((fraction >> 42) as u16).max(1) | 0x0200;
        return sign | 0x7c00 | payload;
    }
    if exponent == 0 {
        return sign;
    }
    let unbiased = exponent - 1023;
    let significand = (1_u128 << 52) | u128::from(fraction);
    let half_exponent = unbiased + 15;
    if half_exponent >= 31 {
        return sign | 0x7c00;
    }
    if half_exponent <= 0 {
        let shift = 28 - unbiased;
        if shift > 53 {
            return sign;
        }
        let truncated = significand >> shift;
        let mask = (1_u128 << shift) - 1;
        let remainder = significand & mask;
        let halfway = 1_u128 << (shift - 1);
        let rounded = truncated
            + u128::from(remainder > halfway || (remainder == halfway && truncated & 1 != 0));
        return sign | (rounded as u16);
    }

    let truncated = significand >> 42;
    let remainder = significand & ((1_u128 << 42) - 1);
    let halfway = 1_u128 << 41;
    let mut fraction = (truncated - 1024) as u16;
    if remainder > halfway || (remainder == halfway && fraction & 1 != 0) {
        fraction += 1;
    }
    let mut result_exponent = half_exponent as u16;
    if fraction == 0x0400 {
        fraction = 0;
        result_exponent += 1;
        if result_exponent >= 31 {
            return sign | 0x7c00;
        }
    }
    sign | (result_exponent << 10) | fraction
}

/// Converts binary64 directly to bfloat16 with one ties-to-even rounding.
pub fn f64_to_bf16(value: f64) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 48) & 0x8000) as u16;
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & 0x000f_ffff_ffff_ffff;
    if exponent == 0x7ff {
        if fraction == 0 {
            return sign | 0x7f80;
        }
        let payload = ((fraction >> 45) as u16).max(1) | 0x0040;
        return sign | 0x7f80 | payload;
    }
    if exponent == 0 {
        return sign;
    }
    let unbiased = exponent - 1023;
    let significand = (1_u128 << 52) | u128::from(fraction);
    let target_exponent = unbiased + 127;
    if target_exponent >= 255 {
        return sign | 0x7f80;
    }
    if target_exponent <= 0 {
        let shift = -81 - unbiased;
        if shift > 53 {
            return sign;
        }
        let truncated = significand >> shift;
        let mask = (1_u128 << shift) - 1;
        let remainder = significand & mask;
        let halfway = 1_u128 << (shift - 1);
        let rounded = truncated
            + u128::from(remainder > halfway || (remainder == halfway && truncated & 1 != 0));
        return sign | (rounded as u16);
    }

    let truncated = significand >> 45;
    let remainder = significand & ((1_u128 << 45) - 1);
    let halfway = 1_u128 << 44;
    let mut fraction = (truncated - 128) as u16;
    if remainder > halfway || (remainder == halfway && fraction & 1 != 0) {
        fraction += 1;
    }
    let mut result_exponent = target_exponent as u16;
    if fraction == 0x0080 {
        fraction = 0;
        result_exponent += 1;
        if result_exponent >= 255 {
            return sign | 0x7f80;
        }
    }
    sign | (result_exponent << 7) | fraction
}

pub fn f32_to_bf16(value: f32) -> u16 {
    let bits = value.to_bits();
    let exponent = bits & 0x7f80_0000;
    let fraction = bits & 0x007f_ffff;
    if exponent == 0x7f80_0000 && fraction != 0 {
        return ((bits >> 16) as u16) | 0x0040;
    }
    let tie = (bits >> 16) & 1;
    ((bits.wrapping_add(0x7fff + tie)) >> 16) as u16
}

pub fn bf16_to_f32(bits: u16) -> f32 {
    f32::from_bits(u32::from(bits) << 16)
}

/// Converts binary32 to IEEE binary16 using round-to-nearest, ties-to-even.
pub fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let fraction = bits & 0x007f_ffff;

    if exponent == 0xff {
        if fraction == 0 {
            return sign | 0x7c00;
        }
        let payload = ((fraction >> 13) as u16).max(1) | 0x0200;
        return sign | 0x7c00 | payload;
    }

    let half_exp = exponent - 127 + 15;
    if half_exp >= 31 {
        return sign | 0x7c00;
    }

    if half_exp <= 0 {
        if half_exp < -10 {
            return sign;
        }
        let significand = fraction | 0x0080_0000;
        let shift = (14 - half_exp) as u32;
        let truncated = significand >> shift;
        let remainder_mask = (1_u32 << shift) - 1;
        let remainder = significand & remainder_mask;
        let halfway = 1_u32 << (shift - 1);
        let rounded = truncated
            + u32::from(remainder > halfway || (remainder == halfway && truncated & 1 != 0));
        return sign | rounded as u16;
    }

    let mut half_fraction = fraction >> 13;
    let remainder = fraction & 0x1fff;
    if remainder > 0x1000 || (remainder == 0x1000 && half_fraction & 1 != 0) {
        half_fraction += 1;
    }
    let mut result_exp = half_exp as u16;
    if half_fraction == 0x0400 {
        half_fraction = 0;
        result_exp += 1;
        if result_exp >= 31 {
            return sign | 0x7c00;
        }
    }
    sign | (result_exp << 10) | half_fraction as u16
}

pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits & 0x8000) << 16;
    let exponent = (bits >> 10) & 0x1f;
    let fraction = u32::from(bits & 0x03ff);
    let result = match exponent {
        0 if fraction == 0 => sign,
        0 => {
            let mut mantissa = fraction;
            let mut shift = 0_u32;
            while mantissa & 0x0400 == 0 {
                mantissa <<= 1;
                shift += 1;
            }
            mantissa &= 0x03ff;
            let exp = 127_u32 - 14 - shift;
            sign | (exp << 23) | (mantissa << 13)
        }
        0x1f => sign | 0x7f80_0000 | (fraction << 13),
        _ => {
            let exp = u32::from(exponent) + 112;
            sign | (exp << 23) | (fraction << 13)
        }
    };
    f32::from_bits(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_rational_conversion_obeys_binary_format_rounding_without_double_rounding() {
        let half_value = Rational::integer(1)
            .checked_add(&Rational::new(1, 2048).unwrap())
            .checked_add(&Rational::new(1, 10_000_000_000_i64).unwrap());
        assert_eq!(
            BinaryFloat::from_rational(
                &half_value,
                FloatFormat::F16,
                RoundingMode::TiesToEven,
            )
            .unwrap(),
            BinaryFloat::F16(0x3c01),
        );
        assert_eq!(
            BinaryFloat::from_rational(
                &half_value,
                FloatFormat::F16,
                RoundingMode::TowardZero,
            )
            .unwrap(),
            BinaryFloat::F16(0x3c00),
        );

        let bfloat_value = Rational::integer(1)
            .checked_add(&Rational::new(1, 256).unwrap())
            .checked_add(&Rational::new(1, 1_000_000_000_i64).unwrap());
        assert_eq!(
            BinaryFloat::from_rational(
                &bfloat_value,
                FloatFormat::BF16,
                RoundingMode::TiesToEven,
            )
            .unwrap(),
            BinaryFloat::BF16(0x3f81),
        );

        let tenth = Rational::new(1, 10).unwrap();
        assert_eq!(
            BinaryFloat::from_rational(
                &tenth,
                FloatFormat::F64,
                RoundingMode::TiesToEven,
            )
            .unwrap(),
            BinaryFloat::from_f64(0.1, FloatFormat::F64),
        );
    }

    #[test]
    fn half_round_trip_preserves_representable_values_and_specials() {
        for value in [
            0.0_f32,
            -0.0,
            1.0,
            -2.0,
            65504.0,
            f32::from_bits(0x3880_0000),
        ] {
            let round_trip = f16_to_f32(f32_to_f16(value));
            assert_eq!(round_trip.to_bits(), value.to_bits());
        }
        assert!(f16_to_f32(f32_to_f16(f32::INFINITY)).is_infinite());
        assert!(f16_to_f32(f32_to_f16(f32::NAN)).is_nan());
    }

    #[test]
    fn all_half_subnormals_decode_without_integer_underflow() {
        for bits in 1_u16..=0x03ff {
            let value = f16_to_f32(bits);
            assert!(value.is_finite() && value > 0.0);
            assert_eq!(f32_to_f16(value), bits);
        }
    }

    #[test]
    fn every_finite_binary16_encoding_round_trips() {
        for bits in 0_u16..=u16::MAX {
            let exponent = bits & 0x7c00;
            let fraction = bits & 0x03ff;
            if exponent == 0x7c00 && fraction != 0 {
                continue;
            }
            assert_eq!(f32_to_f16(f16_to_f32(bits)), bits);
        }
    }

    #[test]
    fn every_finite_bfloat16_encoding_round_trips() {
        for bits in 0_u16..=u16::MAX {
            let exponent = bits & 0x7f80;
            let fraction = bits & 0x007f;
            if exponent == 0x7f80 && fraction != 0 {
                continue;
            }
            assert_eq!(f32_to_bf16(bf16_to_f32(bits)), bits);
        }
    }

    #[test]
    fn bfloat_rounding_is_ties_to_even() {
        assert_eq!(bf16_to_f32(f32_to_bf16(1.0)), 1.0);
        assert_eq!(bf16_to_f32(f32_to_bf16(-2.0)), -2.0);
        assert!(bf16_to_f32(f32_to_bf16(f32::INFINITY)).is_infinite());
    }

    #[test]
    fn binary64_reduced_precision_conversions_round_directly() {
        assert_eq!(f64_to_f16(1.0), f32_to_f16(1.0));
        assert_eq!(f64_to_bf16(1.0), f32_to_bf16(1.0));
        assert_eq!(f64_to_f16(f64::INFINITY), 0x7c00);
        assert_eq!(f64_to_bf16(f64::NEG_INFINITY), 0xff80);
        assert_eq!(f64_to_f16(1.0 + 2.0_f64.powi(-11)), f32_to_f16(1.0));
    }

    #[test]
    fn arithmetic_rounds_back_to_the_source_format() {
        let a = BinaryFloat::F16(f32_to_f16(1.5));
        let b = BinaryFloat::F16(f32_to_f16(2.0));
        let result = a.binary(b, FloatOperation::Multiply).unwrap();
        assert_eq!(result, BinaryFloat::F16(f32_to_f16(3.0)));
    }
}
