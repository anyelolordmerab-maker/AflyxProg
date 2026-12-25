//! Reference CPU quantization semantics with explicit scale, zero-point and saturation.
use super::{NumericRuntimeError, Rational};
use crate::numeric::RoundingMode;
use num_bigint::BigInt;
use num_traits::{One, Signed, ToPrimitive, Zero};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantizedDType {
    QInt4,
    QInt8,
    QUInt8,
}

impl QuantizedDType {
    pub const fn bounds(self) -> (i16, i16) {
        match self {
            Self::QInt4 => (-8, 7),
            Self::QInt8 => (-128, 127),
            Self::QUInt8 => (0, 255),
        }
    }

    pub const fn from_numeric_type(ty: crate::numeric::NumericType) -> Option<Self> {
        match ty {
            crate::numeric::NumericType::QInt4 => Some(Self::QInt4),
            crate::numeric::NumericType::QInt8 => Some(Self::QInt8),
            crate::numeric::NumericType::QUInt8 => Some(Self::QUInt8),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantized {
    dtype: QuantizedDType,
    raw: i16,
    scale: f32,
    zero_point: i16,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuantizationResult {
    pub value: Quantized,
    pub saturated: bool,
    pub inexact: bool,
}

impl Quantized {
    pub fn new(
        dtype: QuantizedDType,
        raw: i16,
        scale: f32,
        zero_point: i16,
    ) -> Result<Self, NumericRuntimeError> {
        let (minimum, maximum) = dtype.bounds();
        if !scale.is_finite()
            || scale <= 0.0
            || raw < minimum
            || raw > maximum
            || zero_point < minimum
            || zero_point > maximum
        {
            return Err(NumericRuntimeError::InvalidQuantization);
        }
        Ok(Self {
            dtype,
            raw,
            scale,
            zero_point,
        })
    }

    pub const fn dtype(self) -> QuantizedDType {
        self.dtype
    }

    pub const fn raw(self) -> i16 {
        self.raw
    }

    pub const fn scale(self) -> f32 {
        self.scale
    }

    pub const fn zero_point(self) -> i16 {
        self.zero_point
    }

    pub fn dequantize(self) -> f64 {
        f64::from(self.raw - self.zero_point) * f64::from(self.scale)
    }

    pub fn quantize(
        real: f64,
        dtype: QuantizedDType,
        scale: f32,
        zero_point: i16,
        rounding: RoundingMode,
    ) -> Result<QuantizationResult, NumericRuntimeError> {
        if !real.is_finite() {
            return Err(NumericRuntimeError::InvalidQuantization);
        }
        let exact = rational_from_f64_exact(real)?;
        Self::quantize_rational(&exact, dtype, scale, zero_point, rounding)
    }

    pub(crate) fn quantize_rational(
        real: &Rational,
        dtype: QuantizedDType,
        scale: f32,
        zero_point: i16,
        rounding: RoundingMode,
    ) -> Result<QuantizationResult, NumericRuntimeError> {
        let (minimum, maximum) = dtype.bounds();
        if !scale.is_finite()
            || scale <= 0.0
            || zero_point < minimum
            || zero_point > maximum
        {
            return Err(NumericRuntimeError::InvalidQuantization);
        }
        let scale_value = scale;
        let scale_exact = rational_from_f32_exact(scale_value)?;
        let scaled = real
            .checked_div(&scale_exact)?
            .checked_add(&Rational::integer(BigInt::from(zero_point)));
        let inexact = scaled.denominator() != &BigInt::one();
        let rounded = round_rational_to_integer(&scaled, rounding)?;
        let lower = BigInt::from(minimum);
        let upper = BigInt::from(maximum);
        let saturated = rounded < lower || rounded > upper;
        let clamped = if rounded < lower {
            lower
        } else if rounded > upper {
            upper
        } else {
            rounded
        };
        let raw = clamped
            .to_i16()
            .ok_or(NumericRuntimeError::InvalidQuantization)?;
        Ok(QuantizationResult {
            value: Self::new(dtype, raw, scale_value, zero_point)?,
            saturated,
            inexact,
        })
    }

    fn dequantize_exact(self) -> Result<Rational, NumericRuntimeError> {
        let centered = BigInt::from(self.raw - self.zero_point);
        let scale = rational_from_f32_exact(self.scale)?;
        Ok(Rational::integer(centered).checked_mul(&scale))
    }

    pub fn checked_negate(
        self,
        rounding: RoundingMode,
    ) -> Result<QuantizationResult, NumericRuntimeError> {
        if self.dtype == QuantizedDType::QUInt8 {
            return Err(NumericRuntimeError::UnsupportedOperation);
        }
        let exact = self.dequantize_exact()?;
        let negated = Rational::new(-exact.numerator().clone(), exact.denominator().clone())?;
        Self::quantize_rational(&negated, self.dtype, self.scale, self.zero_point, rounding)
    }

    pub fn checked_abs(
        self,
        rounding: RoundingMode,
    ) -> Result<QuantizationResult, NumericRuntimeError> {
        Self::quantize_rational(
            &self.dequantize_exact()?.abs(),
            self.dtype,
            self.scale,
            self.zero_point,
            rounding,
        )
    }

    pub fn checked_add(
        self,
        rhs: Self,
        output_scale: f32,
        output_zero_point: i16,
        rounding: RoundingMode,
    ) -> Result<QuantizationResult, NumericRuntimeError> {
        if self.dtype != rhs.dtype {
            return Err(NumericRuntimeError::UnsupportedOperation);
        }
        let real = self
            .dequantize_exact()?
            .checked_add(&rhs.dequantize_exact()?);
        Self::quantize_rational(
            &real,
            self.dtype,
            output_scale,
            output_zero_point,
            rounding,
        )
    }

    pub fn checked_sub(
        self,
        rhs: Self,
        output_scale: f32,
        output_zero_point: i16,
        rounding: RoundingMode,
    ) -> Result<QuantizationResult, NumericRuntimeError> {
        if self.dtype != rhs.dtype {
            return Err(NumericRuntimeError::UnsupportedOperation);
        }
        let real = self
            .dequantize_exact()?
            .checked_sub(&rhs.dequantize_exact()?);
        Self::quantize_rational(
            &real,
            self.dtype,
            output_scale,
            output_zero_point,
            rounding,
        )
    }

    pub fn checked_div(
        self,
        rhs: Self,
        output_scale: f32,
        output_zero_point: i16,
        rounding: RoundingMode,
    ) -> Result<QuantizationResult, NumericRuntimeError> {
        if self.dtype != rhs.dtype {
            return Err(NumericRuntimeError::UnsupportedOperation);
        }
        let divisor = rhs.dequantize_exact()?;
        if divisor.is_zero() {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        let real = self.dequantize_exact()?.checked_div(&divisor)?;
        Self::quantize_rational(
            &real,
            self.dtype,
            output_scale,
            output_zero_point,
            rounding,
        )
    }

    pub fn requantize(
        self,
        dtype: QuantizedDType,
        scale: f32,
        zero_point: i16,
        rounding: RoundingMode,
    ) -> Result<QuantizationResult, NumericRuntimeError> {
        Self::quantize_rational(&self.dequantize_exact()?, dtype, scale, zero_point, rounding)
    }

    pub fn checked_mul(
        self,
        rhs: Self,
        output_scale: f32,
        output_zero_point: i16,
        rounding: RoundingMode,
    ) -> Result<QuantizationResult, NumericRuntimeError> {
        if self.dtype != rhs.dtype {
            return Err(NumericRuntimeError::UnsupportedOperation);
        }
        let real = self
            .dequantize_exact()?
            .checked_mul(&rhs.dequantize_exact()?);
        Self::quantize_rational(
            &real,
            self.dtype,
            output_scale,
            output_zero_point,
            rounding,
        )
    }
}

fn rational_from_f32_exact(value: f32) -> Result<Rational, NumericRuntimeError> {
    if !value.is_finite() {
        return Err(NumericRuntimeError::InvalidQuantization);
    }
    if value == 0.0 {
        return Ok(Rational::integer(0));
    }
    let bits = value.to_bits();
    let negative = bits >> 31 != 0;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let fraction = bits & 0x7f_ffff;
    let (significand, shift) = if exponent == 0 {
        (fraction, -149)
    } else {
        ((1 << 23) | fraction, exponent - 127 - 23)
    };
    let mut numerator = BigInt::from(significand);
    if negative {
        numerator = -numerator;
    }
    if shift >= 0 {
        Ok(Rational::integer(numerator << shift as usize))
    } else {
        Rational::new(numerator, BigInt::one() << (-shift) as usize)
    }
}

fn rational_from_f64_exact(value: f64) -> Result<Rational, NumericRuntimeError> {
    if !value.is_finite() {
        return Err(NumericRuntimeError::InvalidQuantization);
    }
    if value == 0.0 {
        return Ok(Rational::integer(0));
    }
    let bits = value.to_bits();
    let negative = bits >> 63 != 0;
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & 0x000f_ffff_ffff_ffff;
    let (significand, shift) = if exponent == 0 {
        (fraction, -1074)
    } else {
        ((1_u64 << 52) | fraction, exponent - 1023 - 52)
    };
    let mut numerator = BigInt::from(significand);
    if negative {
        numerator = -numerator;
    }
    if shift >= 0 {
        Ok(Rational::integer(numerator << shift as usize))
    } else {
        Rational::new(numerator, BigInt::one() << (-shift) as usize)
    }
}

fn round_rational_to_integer(
    value: &Rational,
    mode: RoundingMode,
) -> Result<BigInt, NumericRuntimeError> {
    let numerator = value.numerator();
    let denominator = value.denominator();
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    if remainder.is_zero() {
        return Ok(quotient);
    }
    let adjustment = if numerator.is_negative() {
        BigInt::from(-1)
    } else {
        BigInt::one()
    };
    let doubled_remainder = remainder.abs() << 1_usize;
    let adjust = match mode {
        RoundingMode::TiesToEven => match doubled_remainder.cmp(denominator) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Equal => (&quotient & BigInt::one()) != BigInt::zero(),
            std::cmp::Ordering::Less => false,
        },
        RoundingMode::TiesAway => doubled_remainder.cmp(denominator) != std::cmp::Ordering::Less,
        RoundingMode::TowardZero => false,
        RoundingMode::TowardPositive => !numerator.is_negative(),
        RoundingMode::TowardNegative => numerator.is_negative(),
        RoundingMode::Outward => return Err(NumericRuntimeError::UnsupportedOperation),
    };
    Ok(if adjust {
        quotient + adjustment
    } else {
        quotient
    })
}



/// Quantized dot product accumulator and its real-domain scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuantizedDotResult {
    pub accumulator: i64,
    /// None for the empty dot product, whose exact result is zero.
    pub scale: Option<f64>,
}

/// Validates per-tensor quantization metadata before a vector kernel runs.
fn validate_quantized_vector(values: &[Quantized]) -> Result<(), NumericRuntimeError> {
    let Some(first) = values.first() else {
        return Ok(());
    };
    Quantized::new(first.dtype, first.raw, first.scale, first.zero_point)?;
    if values.iter().any(|value| {
        value.dtype != first.dtype
            || value.scale.to_bits() != first.scale.to_bits()
            || value.zero_point != first.zero_point
            || Quantized::new(value.dtype, value.raw, value.scale, value.zero_point).is_err()
    }) {
        return Err(NumericRuntimeError::InvalidQuantization);
    }
    Ok(())
}

/// Checked per-tensor dot product with i64 accumulation and explicit output scale.
pub fn dot_accumulate(
    left: &[Quantized],
    right: &[Quantized],
) -> Result<QuantizedDotResult, NumericRuntimeError> {
    if left.len() != right.len() {
        return Err(NumericRuntimeError::InvalidQuantization);
    }
    validate_quantized_vector(left)?;
    validate_quantized_vector(right)?;
    let accumulator = left.iter().zip(right).try_fold(0_i64, |sum, (a, b)| {
        let av = i64::from(a.raw - a.zero_point);
        let bv = i64::from(b.raw - b.zero_point);
        sum.checked_add(av.checked_mul(bv).ok_or(NumericRuntimeError::Overflow)?)
            .ok_or(NumericRuntimeError::Overflow)
    })?;
    let scale = left
        .first()
        .zip(right.first())
        .map(|(a, b)| f64::from(a.scale) * f64::from(b.scale));
    Ok(QuantizedDotResult { accumulator, scale })
}

/// Computes a dot product and requantizes it into the requested output tensor format.
pub fn dot_requantize(
    left: &[Quantized],
    right: &[Quantized],
    output_dtype: QuantizedDType,
    output_scale: f32,
    output_zero_point: i16,
    rounding: RoundingMode,
) -> Result<QuantizationResult, NumericRuntimeError> {
    let accumulated = dot_accumulate(left, right)?;
    let real = match (left.first(), right.first()) {
        (Some(a), Some(b)) => {
            let left_scale = rational_from_f32_exact(a.scale)?;
            let right_scale = rational_from_f32_exact(b.scale)?;
            Rational::integer(BigInt::from(accumulated.accumulator))
                .checked_mul(&left_scale.checked_mul(&right_scale))
        }
        (None, None) => Rational::integer(0),
        _ => return Err(NumericRuntimeError::InvalidQuantization),
    };
    Quantized::quantize_rational(
        &real,
        output_dtype,
        output_scale,
        output_zero_point,
        rounding,
    )
}

/// Compatibility helper for callers that only need the raw accumulator.
pub fn dot_accumulate_i64(
    left: &[Quantized],
    right: &[Quantized],
) -> Result<i64, NumericRuntimeError> {
    Ok(dot_accumulate(left, right)?.accumulator)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantization_rounds_and_saturates_explicitly() {
        let rounded = Quantized::quantize(
            1.25,
            QuantizedDType::QInt8,
            0.5,
            0,
            RoundingMode::TiesToEven,
        )
        .unwrap();
        assert_eq!(rounded.value.raw, 2);
        assert!(!rounded.saturated);

        let saturated = Quantized::quantize(
            1000.0,
            QuantizedDType::QInt8,
            1.0,
            0,
            RoundingMode::TiesToEven,
        )
        .unwrap();
        assert_eq!(saturated.value.raw, 127);
        assert!(saturated.saturated);
    }

    #[test]
    fn quantized_values_dequantize_and_add() {
        let a = Quantized::new(QuantizedDType::QInt8, 12, 0.5, 2).unwrap();
        let b = Quantized::new(QuantizedDType::QInt8, 8, 0.25, 0).unwrap();
        assert_eq!(a.dequantize(), 5.0);
        assert_eq!(b.dequantize(), 2.0);
        let sum = a.checked_add(b, 0.5, 0, RoundingMode::TiesToEven).unwrap();
        assert_eq!(sum.value.raw, 14);
    }

    #[test]
    fn quantized_subtraction_division_and_zero_divisor_are_explicit() {
        let left = Quantized::new(QuantizedDType::QInt8, 6, 0.5, 0).unwrap();
        let right = Quantized::new(QuantizedDType::QInt8, 2, 0.5, 0).unwrap();
        let difference = left.checked_sub(right, 0.5, 0, RoundingMode::TiesToEven).unwrap();
        assert_eq!(difference.value.dequantize(), 2.0);
        let quotient = left.checked_div(right, 0.5, 0, RoundingMode::TiesToEven).unwrap();
        assert_eq!(quotient.value.dequantize(), 3.0);

        let zero = Quantized::new(QuantizedDType::QInt8, 0, 0.5, 0).unwrap();
        assert_eq!(
            left.checked_div(zero, 0.5, 0, RoundingMode::TiesToEven),
            Err(NumericRuntimeError::DivisionByZero)
        );
    }

    #[test]
    fn quantized_parameters_and_dot_accumulation_are_checked() {
        assert_eq!(
            Quantized::new(QuantizedDType::QInt4, 8, 1.0, 0),
            Err(NumericRuntimeError::InvalidQuantization)
        );
        let a = Quantized::new(QuantizedDType::QInt8, 3, 0.1, 0).unwrap();
        let b = Quantized::new(QuantizedDType::QInt8, 4, 0.1, 0).unwrap();
        assert_eq!(dot_accumulate_i64(&[a], &[b]), Ok(12));
        let result = dot_accumulate(&[a], &[b]).unwrap();
        assert_eq!(result.accumulator, 12);
        assert!((result.scale.unwrap() - 0.01).abs() < 1.0e-8);
        let inconsistent = Quantized::new(QuantizedDType::QInt8, 4, 0.2, 0).unwrap();
        assert_eq!(
            dot_accumulate(&[a, inconsistent], &[b, b]),
            Err(NumericRuntimeError::InvalidQuantization)
        );
        let output = dot_requantize(
            &[a],
            &[b],
            QuantizedDType::QInt8,
            0.01,
            0,
            RoundingMode::TiesToEven,
        )
        .unwrap();
        assert_eq!(output.value.raw(), 12);
    }
    #[test]
    fn quantized_addition_keeps_small_scale_contributions_before_rounding() {
        let large = Quantized::new(QuantizedDType::QInt8, 5, 0.5, 0).unwrap();
        let tiny = Quantized::new(QuantizedDType::QInt8, 1, 1.0e-30, 0).unwrap();
        let sum = large
            .checked_add(tiny, 1.0, 0, RoundingMode::TiesToEven)
            .unwrap();
        assert_eq!(sum.value.raw(), 3);
    }

    #[test]
    fn quantized_rounding_modes_are_applied_to_exact_ratios() {
        let tie = Quantized::quantize(
            2.5,
            QuantizedDType::QInt8,
            1.0,
            0,
            RoundingMode::TiesToEven,
        )
        .unwrap();
        let away = Quantized::quantize(
            2.5,
            QuantizedDType::QInt8,
            1.0,
            0,
            RoundingMode::TiesAway,
        )
        .unwrap();
        let toward_zero = Quantized::quantize(
            -2.5,
            QuantizedDType::QInt8,
            1.0,
            0,
            RoundingMode::TowardZero,
        )
        .unwrap();
        assert_eq!(tie.value.raw(), 2);
        assert_eq!(away.value.raw(), 3);
        assert_eq!(toward_zero.value.raw(), -2);
    }
}
