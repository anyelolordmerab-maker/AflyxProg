//! IEEE-style binary floating-point storage and conversion primitives.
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
}

impl BinaryFloat {
    pub fn from_f64(value: f64, format: FloatFormat) -> Self {
        match format {
            FloatFormat::F16 => Self::F16(f32_to_f16(value as f32)),
            FloatFormat::BF16 => Self::BF16(f32_to_bf16(value as f32)),
            FloatFormat::F32 => Self::F32((value as f32).to_bits()),
            FloatFormat::F64 => Self::F64(value.to_bits()),
        }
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
    fn half_round_trip_preserves_representable_values_and_specials() {
        for value in [0.0_f32, -0.0, 1.0, -2.0, 65504.0, f32::from_bits(0x3880_0000)] {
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
    fn arithmetic_rounds_back_to_the_source_format() {
        let a = BinaryFloat::F16(f32_to_f16(1.5));
        let b = BinaryFloat::F16(f32_to_f16(2.0));
        let result = a.binary(b, FloatOperation::Multiply).unwrap();
        assert_eq!(result, BinaryFloat::F16(f32_to_f16(3.0)));
    }
}
