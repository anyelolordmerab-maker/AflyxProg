//! Outward-rounded interval arithmetic. Endpoints enclose every exact result.
use super::NumericRuntimeError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval32 {
    lower: f32,
    upper: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval64 {
    lower: f64,
    upper: f64,
}

fn next_up_f64(value: f64) -> f64 {
    if value.is_nan() || value == f64::INFINITY {
        return value;
    }
    if value == 0.0 {
        return f64::from_bits(1);
    }
    let bits = value.to_bits();
    f64::from_bits(if value > 0.0 { bits + 1 } else { bits - 1 })
}

fn next_down_f64(value: f64) -> f64 {
    if value.is_nan() || value == f64::NEG_INFINITY {
        return value;
    }
    if value == 0.0 {
        return -f64::from_bits(1);
    }
    let bits = value.to_bits();
    f64::from_bits(if value > 0.0 { bits - 1 } else { bits + 1 })
}

fn next_up_f32(value: f32) -> f32 {
    if value.is_nan() || value == f32::INFINITY {
        return value;
    }
    if value == 0.0 {
        return f32::from_bits(1);
    }
    let bits = value.to_bits();
    f32::from_bits(if value > 0.0 { bits + 1 } else { bits - 1 })
}

fn next_down_f32(value: f32) -> f32 {
    if value.is_nan() || value == f32::NEG_INFINITY {
        return value;
    }
    if value == 0.0 {
        return -f32::from_bits(1);
    }
    let bits = value.to_bits();
    f32::from_bits(if value > 0.0 { bits - 1 } else { bits + 1 })
}

impl Interval64 {
    pub fn new(lower: f64, upper: f64) -> Result<Self, NumericRuntimeError> {
        if lower.is_nan() || upper.is_nan() || lower > upper {
            return Err(NumericRuntimeError::InvalidInterval);
        }
        Ok(Self { lower, upper })
    }

    pub fn point(value: f64) -> Result<Self, NumericRuntimeError> {
        Self::new(value, value)
    }

    /// Encloses a real value that may have been rounded while converting to binary64.
    pub fn enclosing(value: f64) -> Result<Self, NumericRuntimeError> {
        if value.is_nan() {
            return Err(NumericRuntimeError::InvalidInterval);
        }
        if value.is_infinite() {
            return Self::point(value);
        }
        Self::new(next_down_f64(value), next_up_f64(value))
    }

    pub const fn lower(self) -> f64 {
        self.lower
    }

    pub const fn upper(self) -> f64 {
        self.upper
    }

    pub fn contains(self, value: f64) -> bool {
        self.lower <= value && value <= self.upper
    }

    pub fn contains_zero(self) -> bool {
        self.contains(0.0)
    }

    pub fn width(self) -> f64 {
        self.upper - self.lower
    }

    pub fn checked_powi(self, exponent: i32) -> Result<Self, NumericRuntimeError> {
        if exponent == 0 {
            return Self::point(1.0);
        }
        if exponent.unsigned_abs() > 100_000 {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        if exponent < 0 {
            if self.contains_zero() {
                return Err(NumericRuntimeError::IntervalContainsZero);
            }
            let positive = self.checked_powi(
                exponent
                    .checked_neg()
                    .ok_or(NumericRuntimeError::InvalidPrecision)?,
            )?;
            return Self::point(1.0)?.checked_div(positive);
        }
        if self.lower == 0.0 && self.upper == 0.0 {
            return Self::point(0.0);
        }
        let lower_power = self.lower.powi(exponent);
        let upper_power = self.upper.powi(exponent);
        let (lower, upper) = if exponent % 2 == 0 {
            (
                if self.contains_zero() {
                    0.0
                } else {
                    lower_power.min(upper_power)
                },
                lower_power.max(upper_power),
            )
        } else {
            (lower_power, upper_power)
        };
        Self::new(
            if lower == 0.0 {
                0.0
            } else {
                next_down_f64(lower)
            },
            next_up_f64(upper),
        )
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        Self::new(
            next_down_f64(self.lower + rhs.lower),
            next_up_f64(self.upper + rhs.upper),
        )
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        Self::new(
            next_down_f64(self.lower - rhs.upper),
            next_up_f64(self.upper - rhs.lower),
        )
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        let products = [
            self.lower * rhs.lower,
            self.lower * rhs.upper,
            self.upper * rhs.lower,
            self.upper * rhs.upper,
        ];
        let mut lower = products
            .iter()
            .copied()
            .filter(|value| !value.is_nan())
            .fold(f64::INFINITY, f64::min);
        let mut upper = products
            .iter()
            .copied()
            .filter(|value| !value.is_nan())
            .fold(f64::NEG_INFINITY, f64::max);
        if self.contains_zero() || rhs.contains_zero() {
            lower = lower.min(0.0);
            upper = upper.max(0.0);
        }
        if lower == f64::INFINITY && upper == f64::NEG_INFINITY {
            lower = 0.0;
            upper = 0.0;
        }
        Self::new(next_down_f64(lower), next_up_f64(upper))
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if rhs.contains_zero() {
            return Err(NumericRuntimeError::IntervalContainsZero);
        }
        let reciprocal = Self::new(next_down_f64(1.0 / rhs.upper), next_up_f64(1.0 / rhs.lower))?;
        self.checked_mul(reciprocal)
    }

    pub fn intersect(self, rhs: Self) -> Option<Self> {
        let lower = self.lower.max(rhs.lower);
        let upper = self.upper.min(rhs.upper);
        (lower <= upper).then_some(Self { lower, upper })
    }

    pub fn hull(self, rhs: Self) -> Self {
        Self {
            lower: self.lower.min(rhs.lower),
            upper: self.upper.max(rhs.upper),
        }
    }
}

impl Interval32 {
    pub fn new(lower: f32, upper: f32) -> Result<Self, NumericRuntimeError> {
        if lower.is_nan() || upper.is_nan() || lower > upper {
            return Err(NumericRuntimeError::InvalidInterval);
        }
        Ok(Self { lower, upper })
    }

    pub fn point(value: f32) -> Result<Self, NumericRuntimeError> {
        Self::new(value, value)
    }

    /// Outward conversion from binary64 to a binary32 interval.
    pub fn enclosing(value: f64) -> Result<Self, NumericRuntimeError> {
        if value.is_nan() {
            return Err(NumericRuntimeError::InvalidInterval);
        }
        if value > f64::from(f32::MAX) {
            return Self::new(f32::MAX, f32::INFINITY);
        }
        if value < -f64::from(f32::MAX) {
            return Self::new(f32::NEG_INFINITY, -f32::MAX);
        }
        let rounded = value as f32;
        if rounded.is_infinite() {
            return Self::new(
                if rounded.is_sign_positive() {
                    f32::MAX
                } else {
                    f32::NEG_INFINITY
                },
                if rounded.is_sign_positive() {
                    f32::INFINITY
                } else {
                    -f32::MAX
                },
            );
        }
        if f64::from(rounded) == value {
            return Self::point(rounded);
        }
        Self::new(next_down_f32(rounded), next_up_f32(rounded))
    }

    pub const fn lower(self) -> f32 {
        self.lower
    }

    pub const fn upper(self) -> f32 {
        self.upper
    }

    pub fn contains(self, value: f32) -> bool {
        self.lower <= value && value <= self.upper
    }

    pub fn contains_zero(self) -> bool {
        self.lower <= 0.0 && self.upper >= 0.0
    }

    pub fn width(self) -> f32 {
        self.upper - self.lower
    }

    pub fn intersect(self, rhs: Self) -> Option<Self> {
        let lower = self.lower.max(rhs.lower);
        let upper = self.upper.min(rhs.upper);
        (lower <= upper).then_some(Self { lower, upper })
    }

    pub fn hull(self, rhs: Self) -> Self {
        Self {
            lower: self.lower.min(rhs.lower),
            upper: self.upper.max(rhs.upper),
        }
    }

    pub fn checked_powi(self, exponent: i32) -> Result<Self, NumericRuntimeError> {
        if exponent == 0 {
            return Self::point(1.0);
        }
        if exponent.unsigned_abs() > 100_000 {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        if exponent < 0 {
            if self.contains_zero() {
                return Err(NumericRuntimeError::IntervalContainsZero);
            }
            let positive = self.checked_powi(
                exponent
                    .checked_neg()
                    .ok_or(NumericRuntimeError::InvalidPrecision)?,
            )?;
            return Self::point(1.0)?.checked_div(positive);
        }
        if self.lower == 0.0 && self.upper == 0.0 {
            return Self::point(0.0);
        }
        let lower_power = f64::from(self.lower).powi(exponent);
        let upper_power = f64::from(self.upper).powi(exponent);
        let (lower, upper) = if exponent % 2 == 0 {
            (
                if self.contains_zero() {
                    0.0
                } else {
                    lower_power.min(upper_power)
                },
                lower_power.max(upper_power),
            )
        } else {
            (lower_power, upper_power)
        };
        Self::new(
            if lower == 0.0 {
                0.0
            } else {
                next_down_f32(lower as f32)
            },
            next_up_f32(upper as f32),
        )
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        Self::new(
            next_down_f32((f64::from(self.lower) + f64::from(rhs.lower)) as f32),
            next_up_f32((f64::from(self.upper) + f64::from(rhs.upper)) as f32),
        )
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        Self::new(
            next_down_f32((f64::from(self.lower) - f64::from(rhs.upper)) as f32),
            next_up_f32((f64::from(self.upper) - f64::from(rhs.lower)) as f32),
        )
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        let products = [
            f64::from(self.lower) * f64::from(rhs.lower),
            f64::from(self.lower) * f64::from(rhs.upper),
            f64::from(self.upper) * f64::from(rhs.lower),
            f64::from(self.upper) * f64::from(rhs.upper),
        ];
        let mut lower = products
            .iter()
            .copied()
            .filter(|value| !value.is_nan())
            .fold(f64::INFINITY, f64::min);
        let mut upper = products
            .iter()
            .copied()
            .filter(|value| !value.is_nan())
            .fold(f64::NEG_INFINITY, f64::max);
        if self.contains_zero() || rhs.contains_zero() {
            lower = lower.min(0.0);
            upper = upper.max(0.0);
        }
        if lower == f64::INFINITY && upper == f64::NEG_INFINITY {
            lower = 0.0;
            upper = 0.0;
        }
        Self::new(next_down_f32(lower as f32), next_up_f32(upper as f32))
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if rhs.contains_zero() {
            return Err(NumericRuntimeError::IntervalContainsZero);
        }
        let reciprocal = Self::new(
            next_down_f32((1.0_f64 / f64::from(rhs.upper)) as f32),
            next_up_f32((1.0_f64 / f64::from(rhs.lower)) as f32),
        )?;
        self.checked_mul(reciprocal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_operations_enclose_point_results() {
        let a = Interval64::new(0.1, 0.2).unwrap();
        let b = Interval64::new(0.3, 0.4).unwrap();
        let sum = a.checked_add(b).unwrap();
        assert!(sum.contains(0.1_f64 + 0.3_f64));
        let product = a.checked_mul(b).unwrap();
        assert!(product.contains(0.1_f64 * 0.3_f64));
        assert!(product.contains(0.2_f64 * 0.4_f64));
    }

    #[test]
    fn zero_times_unbounded_interval_is_exactly_zero() {
        let zero = Interval64::point(0.0).unwrap();
        let unbounded = Interval64::new(f64::NEG_INFINITY, f64::INFINITY).unwrap();
        let product = zero.checked_mul(unbounded).unwrap();
        assert!(product.contains(0.0));
        assert_eq!(
            product,
            Interval64 {
                lower: -f64::from_bits(1),
                upper: f64::from_bits(1)
            }
        );
    }

    #[test]
    fn interval_integer_powers_are_outward_rounded_and_check_zero_reciprocals() {
        let crossing = Interval64::new(-2.0, 3.0).unwrap();
        let square = crossing.checked_powi(2).unwrap();
        assert_eq!(square.lower(), 0.0);
        assert!(square.contains(9.0));

        let negative = Interval64::new(-2.0, -1.0).unwrap();
        let cube = negative.checked_powi(3).unwrap();
        assert!(cube.contains(-8.0));
        assert!(cube.contains(-1.0));

        let positive = Interval64::new(1.0, 2.0).unwrap();
        let reciprocal = positive.checked_powi(-1).unwrap();
        assert!(reciprocal.contains(0.5));
        assert!(reciprocal.contains(1.0));
        assert_eq!(
            crossing.checked_powi(-1),
            Err(NumericRuntimeError::IntervalContainsZero)
        );
    }

    #[test]
    fn interval_multiplication_handles_zero_and_unbounded_endpoints() {
        let zero = Interval64::point(0.0).unwrap();
        let unbounded = Interval64::new(f64::NEG_INFINITY, f64::INFINITY).unwrap();
        assert_eq!(zero.checked_mul(unbounded), Ok(zero));
        let positive = Interval64::new(0.0, 1.0).unwrap();
        let half_line = Interval64::new(1.0, f64::INFINITY).unwrap();
        let product = positive.checked_mul(half_line).unwrap();
        assert_eq!(product.lower(), 0.0);
        assert_eq!(product.upper(), f64::INFINITY);
    }

    #[test]
    fn interval_division_rejects_zero_in_denominator() {
        let a = Interval64::new(1.0, 2.0).unwrap();
        let b = Interval64::new(-1.0, 1.0).unwrap();
        assert_eq!(
            a.checked_div(b),
            Err(NumericRuntimeError::IntervalContainsZero)
        );
    }

    #[test]
    fn interval_intersection_and_hull_are_well_defined() {
        let a = Interval64::new(-1.0, 2.0).unwrap();
        let b = Interval64::new(1.0, 3.0).unwrap();
        assert_eq!(
            a.intersect(b),
            Some(Interval64 {
                lower: 1.0,
                upper: 2.0
            })
        );
        assert_eq!(
            a.hull(b),
            Interval64 {
                lower: -1.0,
                upper: 3.0
            }
        );
    }

    #[test]
    fn invalid_and_nan_intervals_are_rejected() {
        assert_eq!(
            Interval32::new(2.0, 1.0),
            Err(NumericRuntimeError::InvalidInterval)
        );
        assert_eq!(
            Interval64::point(f64::NAN),
            Err(NumericRuntimeError::InvalidInterval)
        );
    }
}
