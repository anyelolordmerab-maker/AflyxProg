//! Reference CPU quantization semantics with explicit scale, zero-point and saturation.
use super::NumericRuntimeError;
use crate::numeric::RoundingMode;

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
        let (minimum, maximum) = dtype.bounds();
        if !real.is_finite()
            || !scale.is_finite()
            || scale <= 0.0
            || zero_point < minimum
            || zero_point > maximum
        {
            return Err(NumericRuntimeError::InvalidQuantization);
        }
        let scaled = real / f64::from(scale) + f64::from(zero_point);
        let rounded = round_value(scaled, rounding)?;
        let clamped = rounded.clamp(f64::from(minimum), f64::from(maximum));
        let saturated = clamped != rounded;
        let raw = clamped as i16;
        Ok(QuantizationResult {
            value: Self::new(dtype, raw, scale, zero_point)?,
            saturated,
        })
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
        Self::quantize(
            self.dequantize() + rhs.dequantize(),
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
        Self::quantize(
            self.dequantize() - rhs.dequantize(),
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
        let divisor = rhs.dequantize();
        if divisor == 0.0 {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        Self::quantize(
            self.dequantize() / divisor,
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
        Self::quantize(self.dequantize(), dtype, scale, zero_point, rounding)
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
        Self::quantize(
            self.dequantize() * rhs.dequantize(),
            self.dtype,
            output_scale,
            output_zero_point,
            rounding,
        )
    }
}

fn round_value(value: f64, mode: RoundingMode) -> Result<f64, NumericRuntimeError> {
    Ok(match mode {
        RoundingMode::TiesToEven => value.round_ties_even(),
        RoundingMode::TiesAway => value.round(),
        RoundingMode::TowardZero => value.trunc(),
        RoundingMode::TowardPositive => value.ceil(),
        RoundingMode::TowardNegative => value.floor(),
        RoundingMode::Outward => return Err(NumericRuntimeError::UnsupportedOperation),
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
    let real = accumulated
        .scale
        .map_or(0.0, |scale| accumulated.accumulator as f64 * scale);
    Quantized::quantize(
        real,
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
}
