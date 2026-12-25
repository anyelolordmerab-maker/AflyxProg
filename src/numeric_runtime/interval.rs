//! Outward-rounded interval arithmetic with open and closed endpoints.
//! Arithmetic tracks whether extrema are attained; transcendental functions without a
//! certified libm error bound use deliberately broad enclosures.
use super::NumericRuntimeError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Decoration {
    Ill,
    Trv,
    Def,
    Dac,
    Com,
}

impl Decoration {
    fn combine(self, other: Self) -> Self {
        self.min(other)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval32 {
    lower: f32,
    upper: f32,
    lower_open: bool,
    upper_open: bool,
    decoration: Decoration,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval64 {
    lower: f64,
    upper: f64,
    lower_open: bool,
    upper_open: bool,
    decoration: Decoration,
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

fn outward_lower_f64(value: f64, exact_open: bool) -> (f64, bool) {
    if value == 0.0 || value == f64::NEG_INFINITY {
        (value, exact_open)
    } else {
        let rounded = next_down_f64(value);
        (rounded, rounded != value || exact_open)
    }
}

fn outward_upper_f64(value: f64, exact_open: bool) -> (f64, bool) {
    if value == 0.0 || value == f64::INFINITY {
        (value, exact_open)
    } else {
        let rounded = next_up_f64(value);
        (rounded, rounded != value || exact_open)
    }
}

fn outward_lower_f32(value: f64, exact_open: bool) -> (f32, bool) {
    if value == 0.0 || value == f64::NEG_INFINITY {
        (value as f32, exact_open)
    } else {
        let rounded = value as f32;
        let lower = next_down_f32(rounded);
        (lower, lower != rounded || exact_open)
    }
}

fn outward_upper_f32(value: f64, exact_open: bool) -> (f32, bool) {
    if value == 0.0 || value == f64::INFINITY {
        (value as f32, exact_open)
    } else {
        let rounded = value as f32;
        let upper = next_up_f32(rounded);
        (upper, upper != rounded || exact_open)
    }
}

impl Interval64 {
    pub fn new(lower: f64, upper: f64) -> Result<Self, NumericRuntimeError> {
        Self::new_with_bounds(lower, upper, false, false)
    }

    /// Constructs an interval with explicit open or closed endpoints.
    pub fn new_with_bounds(
        lower: f64,
        upper: f64,
        lower_open: bool,
        upper_open: bool,
    ) -> Result<Self, NumericRuntimeError> {
        if lower.is_nan() || upper.is_nan() || lower > upper {
            return Err(NumericRuntimeError::InvalidInterval);
        }
        if lower == upper && (lower_open || upper_open) {
            return Ok(Self::empty());
        }
        let decoration = if lower.is_infinite() || upper.is_infinite() {
            Decoration::Dac
        } else {
            Decoration::Com
        };
        Ok(Self {
            lower,
            upper,
            lower_open,
            upper_open,
            decoration,
        })
    }

    pub const fn empty() -> Self {
        Self {
            lower: f64::INFINITY,
            upper: f64::NEG_INFINITY,
            lower_open: false,
            upper_open: false,
            decoration: Decoration::Ill,
        }
    }

    pub fn is_empty(self) -> bool {
        self.lower > self.upper
            || (self.lower == self.upper && (self.lower_open || self.upper_open))
    }

    pub const fn decoration(self) -> Decoration {
        self.decoration
    }

    pub fn with_decoration(mut self, decoration: Decoration) -> Self {
        self.decoration = self.decoration.combine(decoration);
        self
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
        Self::new_with_bounds(next_down_f64(value), next_up_f64(value), true, true)
    }

    pub const fn lower(self) -> f64 {
        self.lower
    }

    pub const fn upper(self) -> f64 {
        self.upper
    }

    pub const fn lower_open(self) -> bool {
        self.lower_open
    }

    pub const fn upper_open(self) -> bool {
        self.upper_open
    }

    pub fn contains(self, value: f64) -> bool {
        !self.is_empty()
            && (value > self.lower || (value == self.lower && !self.lower_open))
            && (value < self.upper || (value == self.upper && !self.upper_open))
    }

    pub fn contains_zero(self) -> bool {
        self.contains(0.0)
    }

    pub fn width(self) -> f64 {
        if self.is_empty() {
            0.0
        } else {
            self.upper - self.lower
        }
    }

    pub fn is_finite(self) -> bool {
        self.is_empty() || (self.lower.is_finite() && self.upper.is_finite())
    }

    pub fn checked_powi(self, exponent: i32) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() {
            return Ok(Self::empty());
        }
        if exponent.unsigned_abs() > 100_000 {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        if exponent == 0 {
            return Ok(Self::point(1.0)?.with_decoration(self.decoration));
        }
        if exponent < 0 {
            if self.contains_zero() {
                return Err(NumericRuntimeError::IntervalContainsZero);
            }
            return Self::point(1.0)?.checked_div(self)?.checked_powi(-exponent);
        }
        let mut power = exponent as u32;
        let mut base = self;
        let mut result = Self::point(1.0)?.with_decoration(self.decoration);
        while power > 0 {
            if power & 1 == 1 {
                result = result.checked_mul(base)?;
            }
            power >>= 1;
            if power > 0 {
                base = base.checked_mul(base)?;
            }
        }
        if exponent % 2 == 0 && self.contains_zero() {
            result = Self::new_with_bounds(0.0, result.upper, false, result.upper_open)?
                .with_decoration(result.decoration);
        }
        Ok(result)
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() || rhs.is_empty() {
            return Ok(Self::empty());
        }
        let lower_exact = self.lower + rhs.lower;
        let upper_exact = self.upper + rhs.upper;
        if lower_exact.is_nan() || upper_exact.is_nan() {
            return Ok(
                Self::new_with_bounds(f64::NEG_INFINITY, f64::INFINITY, true, true)?
                    .with_decoration(
                        self.decoration
                            .combine(rhs.decoration)
                            .combine(Decoration::Trv),
                    ),
            );
        }
        let (lower, lower_open) =
            outward_lower_f64(lower_exact, self.lower_open || rhs.lower_open);
        let (upper, upper_open) =
            outward_upper_f64(upper_exact, self.upper_open || rhs.upper_open);
        Ok(Self::new_with_bounds(lower, upper, lower_open, upper_open)?
            .with_decoration(self.decoration.combine(rhs.decoration)))
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() || rhs.is_empty() {
            return Ok(Self::empty());
        }
        let lower_exact = self.lower - rhs.upper;
        let upper_exact = self.upper - rhs.lower;
        if lower_exact.is_nan() || upper_exact.is_nan() {
            return Ok(
                Self::new_with_bounds(f64::NEG_INFINITY, f64::INFINITY, true, true)?
                    .with_decoration(
                        self.decoration
                            .combine(rhs.decoration)
                            .combine(Decoration::Trv),
                    ),
            );
        }
        let (lower, lower_open) =
            outward_lower_f64(lower_exact, self.lower_open || rhs.upper_open);
        let (upper, upper_open) =
            outward_upper_f64(upper_exact, self.upper_open || rhs.lower_open);
        Ok(Self::new_with_bounds(lower, upper, lower_open, upper_open)?
            .with_decoration(self.decoration.combine(rhs.decoration)))
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() || rhs.is_empty() {
            return Ok(Self::empty());
        }
        if (self.lower == 0.0 && self.upper == 0.0) || (rhs.lower == 0.0 && rhs.upper == 0.0) {
            return Ok(Self::point(0.0)?.with_decoration(self.decoration.combine(rhs.decoration)));
        }
        let endpoint_products = [
            (self.lower, rhs.lower, self.lower_open || rhs.lower_open),
            (self.lower, rhs.upper, self.lower_open || rhs.upper_open),
            (self.upper, rhs.lower, self.upper_open || rhs.lower_open),
            (self.upper, rhs.upper, self.upper_open || rhs.upper_open),
        ];
        let mut products = Vec::with_capacity(8);
        for (left, right, open) in endpoint_products {
            let product = left * right;
            if product.is_nan() {
                continue;
            }
            if product == 0.0 && left != 0.0 && right != 0.0 {
                let smallest = f64::from_bits(1);
                if product.is_sign_negative() {
                    products.push((-smallest, true));
                    products.push((0.0, true));
                } else {
                    products.push((0.0, true));
                    products.push((smallest, true));
                }
            } else {
                products.push((product, open));
            }
        }
        let mut lower = f64::INFINITY;
        let mut upper = f64::NEG_INFINITY;
        let mut lower_attained = false;
        let mut upper_attained = false;
        for (value, open) in products {
            if value < lower {
                lower = value;
                lower_attained = !open;
            } else if value == lower && !open {
                lower_attained = true;
            }
            if value > upper {
                upper = value;
                upper_attained = !open;
            } else if value == upper && !open {
                upper_attained = true;
            }
        }
        let zero_attained = self.contains_zero() || rhs.contains_zero();
        if zero_attained {
            if lower > 0.0 {
                lower = 0.0;
                lower_attained = true;
            } else if lower == 0.0 {
                lower_attained = true;
            }
            if upper < 0.0 {
                upper = 0.0;
                upper_attained = true;
            } else if upper == 0.0 {
                upper_attained = true;
            }
        }
        if lower == f64::INFINITY && upper == f64::NEG_INFINITY {
            return Err(NumericRuntimeError::InvalidInterval);
        }
        let (lower, lower_open) = if lower == 0.0 {
            (0.0, !lower_attained)
        } else {
            outward_lower_f64(lower, !lower_attained)
        };
        let (upper, upper_open) = if upper == 0.0 {
            (0.0, !upper_attained)
        } else {
            outward_upper_f64(upper, !upper_attained)
        };
        Ok(Self::new_with_bounds(lower, upper, lower_open, upper_open)?
            .with_decoration(self.decoration.combine(rhs.decoration)))
    }

    pub fn checked_sqrt(self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty()
            || self.upper < 0.0
            || (self.upper == 0.0 && self.upper_open)
        {
            return Ok(Self::empty());
        }
        let (lower, lower_open, decoration) = if self.lower < 0.0 {
            (0.0, false, self.decoration.combine(Decoration::Trv))
        } else if self.lower == 0.0 {
            (0.0, self.lower_open, self.decoration)
        } else {
            let (lower, lower_open) = outward_lower_f64(self.lower.sqrt(), self.lower_open);
            (lower, lower_open, self.decoration)
        };
        let (upper, upper_open) = outward_upper_f64(self.upper.sqrt(), self.upper_open);
        Ok(Self::new_with_bounds(lower, upper, lower_open, upper_open)?
            .with_decoration(decoration))
    }

    pub fn checked_exp(self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() {
            return Ok(Self::empty());
        }
        let lower_open = !(self.lower == f64::NEG_INFINITY && !self.lower_open);
        let upper_open = !(self.upper == f64::INFINITY && !self.upper_open);
        Ok(Self::new_with_bounds(0.0, f64::INFINITY, lower_open, upper_open)?
            .with_decoration(self.decoration))
    }

    pub fn checked_ln(self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() || self.upper <= 0.0 {
            return Ok(Self::empty());
        }
        // Platform libm does not promise correctly rounded logarithms.
        // Keep a conservative enclosure instead of claiming a one-ULP bound.
        let decoration = if self.lower < 0.0 || (self.lower == 0.0 && !self.lower_open) {
            self.decoration.combine(Decoration::Trv)
        } else {
            self.decoration.combine(Decoration::Dac)
        };
        Ok(Self::new_with_bounds(
            f64::NEG_INFINITY,
            f64::INFINITY,
            true,
            true,
        )?
        .with_decoration(decoration))
    }

    /// Conservative enclosure valid for every real interval, including unbounded inputs.
    pub fn checked_sin(self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() {
            return Ok(Self::empty());
        }
        Ok(Self::new(-1.0, 1.0)?.with_decoration(self.decoration))
    }

    /// Conservative enclosure valid for every real interval, including unbounded inputs.
    pub fn checked_cos(self) -> Result<Self, NumericRuntimeError> {
        self.checked_sin()
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() || rhs.is_empty() {
            return Ok(Self::empty());
        }
        if rhs.contains_zero() {
            return Err(NumericRuntimeError::IntervalContainsZero);
        }
        let reciprocal_lower = if rhs.upper == 0.0 && rhs.upper_open && rhs.lower < 0.0 {
            f64::NEG_INFINITY
        } else {
            1.0 / rhs.upper
        };
        let reciprocal_upper = if rhs.lower == 0.0 && rhs.lower_open && rhs.upper > 0.0 {
            f64::INFINITY
        } else {
            1.0 / rhs.lower
        };
        let (lower, lower_open) = outward_lower_f64(reciprocal_lower, rhs.upper_open);
        let (upper, upper_open) = outward_upper_f64(reciprocal_upper, rhs.lower_open);
        let reciprocal = Self::new_with_bounds(lower, upper, lower_open, upper_open)?
            .with_decoration(rhs.decoration);
        self.checked_mul(reciprocal)
    }

    pub fn intersect(self, rhs: Self) -> Option<Self> {
        if self.is_empty() || rhs.is_empty() {
            return None;
        }
        let (lower, lower_open) = if self.lower > rhs.lower {
            (self.lower, self.lower_open)
        } else if rhs.lower > self.lower {
            (rhs.lower, rhs.lower_open)
        } else {
            (self.lower, self.lower_open || rhs.lower_open)
        };
        let (upper, upper_open) = if self.upper < rhs.upper {
            (self.upper, self.upper_open)
        } else if rhs.upper < self.upper {
            (rhs.upper, rhs.upper_open)
        } else {
            (self.upper, self.upper_open || rhs.upper_open)
        };
        if lower > upper || (lower == upper && (lower_open || upper_open)) {
            return None;
        }
        Some(Self {
            lower,
            upper,
            lower_open,
            upper_open,
            decoration: self.decoration.combine(rhs.decoration),
        })
    }

    pub fn hull(self, rhs: Self) -> Self {
        if self.is_empty() {
            return rhs;
        }
        if rhs.is_empty() {
            return self;
        }
        let (lower, lower_open) = if self.lower < rhs.lower {
            (self.lower, self.lower_open)
        } else if rhs.lower < self.lower {
            (rhs.lower, rhs.lower_open)
        } else {
            (self.lower, self.lower_open && rhs.lower_open)
        };
        let (upper, upper_open) = if self.upper > rhs.upper {
            (self.upper, self.upper_open)
        } else if rhs.upper > self.upper {
            (rhs.upper, rhs.upper_open)
        } else {
            (self.upper, self.upper_open && rhs.upper_open)
        };
        Self {
            lower,
            upper,
            lower_open,
            upper_open,
            decoration: self.decoration.combine(rhs.decoration),
        }
    }
}

impl Interval32 {
    pub fn new(lower: f32, upper: f32) -> Result<Self, NumericRuntimeError> {
        Self::new_with_bounds(lower, upper, false, false)
    }

    /// Constructs an interval with explicit open or closed endpoints.
    pub fn new_with_bounds(
        lower: f32,
        upper: f32,
        lower_open: bool,
        upper_open: bool,
    ) -> Result<Self, NumericRuntimeError> {
        if lower.is_nan() || upper.is_nan() || lower > upper {
            return Err(NumericRuntimeError::InvalidInterval);
        }
        if lower == upper && (lower_open || upper_open) {
            return Ok(Self::empty());
        }
        let decoration = if lower.is_infinite() || upper.is_infinite() {
            Decoration::Dac
        } else {
            Decoration::Com
        };
        Ok(Self {
            lower,
            upper,
            lower_open,
            upper_open,
            decoration,
        })
    }

    pub const fn empty() -> Self {
        Self {
            lower: f32::INFINITY,
            upper: f32::NEG_INFINITY,
            lower_open: false,
            upper_open: false,
            decoration: Decoration::Ill,
        }
    }

    pub fn is_empty(self) -> bool {
        self.lower > self.upper
            || (self.lower == self.upper && (self.lower_open || self.upper_open))
    }

    pub const fn decoration(self) -> Decoration {
        self.decoration
    }

    pub fn with_decoration(mut self, decoration: Decoration) -> Self {
        self.decoration = self.decoration.combine(decoration);
        self
    }

    pub fn point(value: f32) -> Result<Self, NumericRuntimeError> {
        Self::new(value, value)
    }

    /// Outward conversion from binary64 to a binary32 interval.
    pub fn enclosing(value: f64) -> Result<Self, NumericRuntimeError> {
        if value.is_nan() {
            return Err(NumericRuntimeError::InvalidInterval);
        }
        if value.is_infinite() {
            return Self::point(value as f32);
        }
        if value > f64::from(f32::MAX) {
            return Self::new_with_bounds(f32::MAX, f32::INFINITY, true, true);
        }
        if value < -f64::from(f32::MAX) {
            return Self::new_with_bounds(f32::NEG_INFINITY, -f32::MAX, true, true);
        }
        let rounded = value as f32;
        if rounded.is_infinite() {
            return Self::new_with_bounds(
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
                true,
                true,
            );
        }
        if f64::from(rounded) == value {
            return Self::point(rounded);
        }
        Self::new_with_bounds(next_down_f32(rounded), next_up_f32(rounded), true, true)
    }

    pub const fn lower(self) -> f32 {
        self.lower
    }

    pub const fn upper(self) -> f32 {
        self.upper
    }

    pub const fn lower_open(self) -> bool {
        self.lower_open
    }

    pub const fn upper_open(self) -> bool {
        self.upper_open
    }

    pub fn contains(self, value: f32) -> bool {
        !self.is_empty()
            && (value > self.lower || (value == self.lower && !self.lower_open))
            && (value < self.upper || (value == self.upper && !self.upper_open))
    }

    pub fn contains_zero(self) -> bool {
        self.contains(0.0)
    }

    pub fn width(self) -> f32 {
        if self.is_empty() {
            0.0
        } else {
            self.upper - self.lower
        }
    }

    pub fn is_finite(self) -> bool {
        self.is_empty() || (self.lower.is_finite() && self.upper.is_finite())
    }

    pub fn intersect(self, rhs: Self) -> Option<Self> {
        if self.is_empty() || rhs.is_empty() {
            return None;
        }
        let (lower, lower_open) = if self.lower > rhs.lower {
            (self.lower, self.lower_open)
        } else if rhs.lower > self.lower {
            (rhs.lower, rhs.lower_open)
        } else {
            (self.lower, self.lower_open || rhs.lower_open)
        };
        let (upper, upper_open) = if self.upper < rhs.upper {
            (self.upper, self.upper_open)
        } else if rhs.upper < self.upper {
            (rhs.upper, rhs.upper_open)
        } else {
            (self.upper, self.upper_open || rhs.upper_open)
        };
        if lower > upper || (lower == upper && (lower_open || upper_open)) {
            return None;
        }
        Some(Self {
            lower,
            upper,
            lower_open,
            upper_open,
            decoration: self.decoration.combine(rhs.decoration),
        })
    }

    pub fn hull(self, rhs: Self) -> Self {
        if self.is_empty() {
            return rhs;
        }
        if rhs.is_empty() {
            return self;
        }
        let (lower, lower_open) = if self.lower < rhs.lower {
            (self.lower, self.lower_open)
        } else if rhs.lower < self.lower {
            (rhs.lower, rhs.lower_open)
        } else {
            (self.lower, self.lower_open && rhs.lower_open)
        };
        let (upper, upper_open) = if self.upper > rhs.upper {
            (self.upper, self.upper_open)
        } else if rhs.upper > self.upper {
            (rhs.upper, rhs.upper_open)
        } else {
            (self.upper, self.upper_open && rhs.upper_open)
        };
        Self {
            lower,
            upper,
            lower_open,
            upper_open,
            decoration: self.decoration.combine(rhs.decoration),
        }
    }

    pub fn checked_powi(self, exponent: i32) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() {
            return Ok(Self::empty());
        }
        if exponent.unsigned_abs() > 100_000 {
            return Err(NumericRuntimeError::InvalidPrecision);
        }
        if exponent == 0 {
            return Ok(Self::point(1.0)?.with_decoration(self.decoration));
        }
        if exponent < 0 {
            if self.contains_zero() {
                return Err(NumericRuntimeError::IntervalContainsZero);
            }
            return Self::point(1.0)?.checked_div(self)?.checked_powi(-exponent);
        }
        let mut power = exponent as u32;
        let mut base = self;
        let mut result = Self::point(1.0)?.with_decoration(self.decoration);
        while power > 0 {
            if power & 1 == 1 {
                result = result.checked_mul(base)?;
            }
            power >>= 1;
            if power > 0 {
                base = base.checked_mul(base)?;
            }
        }
        if exponent % 2 == 0 && self.contains_zero() {
            result = Self::new(0.0, result.upper)?.with_decoration(result.decoration);
        }
        Ok(result)
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() || rhs.is_empty() {
            return Ok(Self::empty());
        }
        let lower_exact = f64::from(self.lower) + f64::from(rhs.lower);
        let upper_exact = f64::from(self.upper) + f64::from(rhs.upper);
        if lower_exact.is_nan() || upper_exact.is_nan() {
            return Ok(
                Self::new_with_bounds(f32::NEG_INFINITY, f32::INFINITY, true, true)?
                    .with_decoration(
                        self.decoration
                            .combine(rhs.decoration)
                            .combine(Decoration::Trv),
                    ),
            );
        }
        let (lower, lower_open) =
            outward_lower_f32(lower_exact, self.lower_open || rhs.lower_open);
        let (upper, upper_open) =
            outward_upper_f32(upper_exact, self.upper_open || rhs.upper_open);
        Ok(Self::new_with_bounds(lower, upper, lower_open, upper_open)?
            .with_decoration(self.decoration.combine(rhs.decoration)))
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() || rhs.is_empty() {
            return Ok(Self::empty());
        }
        let lower_exact = f64::from(self.lower) - f64::from(rhs.upper);
        let upper_exact = f64::from(self.upper) - f64::from(rhs.lower);
        if lower_exact.is_nan() || upper_exact.is_nan() {
            return Ok(
                Self::new_with_bounds(f32::NEG_INFINITY, f32::INFINITY, true, true)?
                    .with_decoration(
                        self.decoration
                            .combine(rhs.decoration)
                            .combine(Decoration::Trv),
                    ),
            );
        }
        let (lower, lower_open) =
            outward_lower_f32(lower_exact, self.lower_open || rhs.upper_open);
        let (upper, upper_open) =
            outward_upper_f32(upper_exact, self.upper_open || rhs.lower_open);
        Ok(Self::new_with_bounds(lower, upper, lower_open, upper_open)?
            .with_decoration(self.decoration.combine(rhs.decoration)))
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() || rhs.is_empty() {
            return Ok(Self::empty());
        }
        if (self.lower == 0.0 && self.upper == 0.0) || (rhs.lower == 0.0 && rhs.upper == 0.0) {
            return Ok(Self::point(0.0)?.with_decoration(self.decoration.combine(rhs.decoration)));
        }
        let products = [
            (
                f64::from(self.lower) * f64::from(rhs.lower),
                self.lower_open || rhs.lower_open,
            ),
            (
                f64::from(self.lower) * f64::from(rhs.upper),
                self.lower_open || rhs.upper_open,
            ),
            (
                f64::from(self.upper) * f64::from(rhs.lower),
                self.upper_open || rhs.lower_open,
            ),
            (
                f64::from(self.upper) * f64::from(rhs.upper),
                self.upper_open || rhs.upper_open,
            ),
        ];
        let mut lower = f64::INFINITY;
        let mut upper = f64::NEG_INFINITY;
        let mut lower_attained = false;
        let mut upper_attained = false;
        for (value, open) in products {
            if value.is_nan() {
                continue;
            }
            if value < lower {
                lower = value;
                lower_attained = !open;
            } else if value == lower && !open {
                lower_attained = true;
            }
            if value > upper {
                upper = value;
                upper_attained = !open;
            } else if value == upper && !open {
                upper_attained = true;
            }
        }
        let zero_attained = self.contains_zero() || rhs.contains_zero();
        if zero_attained {
            if lower > 0.0 {
                lower = 0.0;
                lower_attained = true;
            } else if lower == 0.0 {
                lower_attained = true;
            }
            if upper < 0.0 {
                upper = 0.0;
                upper_attained = true;
            } else if upper == 0.0 {
                upper_attained = true;
            }
        }
        if lower == f64::INFINITY && upper == f64::NEG_INFINITY {
            return Err(NumericRuntimeError::InvalidInterval);
        }
        let (lower, lower_open) = if lower == 0.0 {
            (0.0, !lower_attained)
        } else {
            outward_lower_f32(lower, !lower_attained)
        };
        let (upper, upper_open) = if upper == 0.0 {
            (0.0, !upper_attained)
        } else {
            outward_upper_f32(upper, !upper_attained)
        };
        Ok(Self::new_with_bounds(lower, upper, lower_open, upper_open)?
            .with_decoration(self.decoration.combine(rhs.decoration)))
    }

    pub fn checked_sqrt(self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty()
            || self.upper < 0.0
            || (self.upper == 0.0 && self.upper_open)
        {
            return Ok(Self::empty());
        }
        let (lower, lower_open, decoration) = if self.lower < 0.0 {
            (0.0, false, self.decoration.combine(Decoration::Trv))
        } else if self.lower == 0.0 {
            (0.0, self.lower_open, self.decoration)
        } else {
            let (lower, lower_open) =
                outward_lower_f32(f64::from(self.lower.sqrt()), self.lower_open);
            (lower, lower_open, self.decoration)
        };
        let (upper, upper_open) =
            outward_upper_f32(f64::from(self.upper.sqrt()), self.upper_open);
        Ok(Self::new_with_bounds(lower, upper, lower_open, upper_open)?
            .with_decoration(decoration))
    }

    pub fn checked_exp(self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() {
            return Ok(Self::empty());
        }
        let lower_open = !(self.lower == f32::NEG_INFINITY && !self.lower_open);
        let upper_open = !(self.upper == f32::INFINITY && !self.upper_open);
        Ok(Self::new_with_bounds(0.0, f32::INFINITY, lower_open, upper_open)?
            .with_decoration(self.decoration))
    }

    pub fn checked_ln(self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() || self.upper <= 0.0 {
            return Ok(Self::empty());
        }
        // Platform libm does not promise correctly rounded logarithms.
        // Keep a conservative enclosure instead of claiming a one-ULP bound.
        let decoration = if self.lower < 0.0 || (self.lower == 0.0 && !self.lower_open) {
            self.decoration.combine(Decoration::Trv)
        } else {
            self.decoration.combine(Decoration::Dac)
        };
        Ok(Self::new_with_bounds(
            f32::NEG_INFINITY,
            f32::INFINITY,
            true,
            true,
        )?
        .with_decoration(decoration))
    }

    pub fn checked_sin(self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() {
            return Ok(Self::empty());
        }
        Ok(Self::new(-1.0, 1.0)?.with_decoration(self.decoration))
    }

    pub fn checked_cos(self) -> Result<Self, NumericRuntimeError> {
        self.checked_sin()
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if self.is_empty() || rhs.is_empty() {
            return Ok(Self::empty());
        }
        if rhs.contains_zero() {
            return Err(NumericRuntimeError::IntervalContainsZero);
        }
        let reciprocal_lower = if rhs.upper == 0.0 && rhs.upper_open && rhs.lower < 0.0 {
            f64::NEG_INFINITY
        } else {
            1.0_f64 / f64::from(rhs.upper)
        };
        let reciprocal_upper = if rhs.lower == 0.0 && rhs.lower_open && rhs.upper > 0.0 {
            f64::INFINITY
        } else {
            1.0_f64 / f64::from(rhs.lower)
        };
        let (lower, lower_open) = outward_lower_f32(reciprocal_lower, rhs.upper_open);
        let (upper, upper_open) = outward_upper_f32(reciprocal_upper, rhs.lower_open);
        let reciprocal = Self::new_with_bounds(lower, upper, lower_open, upper_open)?
            .with_decoration(rhs.decoration);
        self.checked_mul(reciprocal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_intervals_and_decorations_propagate_conservatively() {
        let empty = Interval64::empty();
        assert!(empty.is_empty());
        assert_eq!(empty.decoration(), Decoration::Ill);
        let point = Interval64::point(2.0).unwrap();
        assert!(empty.checked_add(point).unwrap().is_empty());
        assert_eq!(empty.hull(point), point);
        assert_eq!(point.intersect(empty), None);

        let degraded = Interval64::new(-1.0, 4.0)
            .unwrap()
            .with_decoration(Decoration::Def)
            .checked_sqrt()
            .unwrap();
        assert_eq!(degraded.lower(), 0.0);
        assert!(degraded.upper() >= 2.0);
        assert_eq!(degraded.decoration(), Decoration::Trv);
    }

    #[test]
    fn enclosing_marks_outward_bounds_open_and_exact_values_closed() {
        let enclosed64 = Interval64::enclosing(1.0).unwrap();
        assert!(enclosed64.lower_open() && enclosed64.upper_open());

        let exact32 = Interval32::enclosing(1.0).unwrap();
        assert!(!exact32.lower_open() && !exact32.upper_open());

        let rounded32 = Interval32::enclosing(1.1).unwrap();
        assert!(rounded32.lower_open() && rounded32.upper_open());

        let infinite32 = Interval32::enclosing(f64::INFINITY).unwrap();
        assert_eq!(infinite32.lower(), f32::INFINITY);
        assert_eq!(infinite32.upper(), f32::INFINITY);
        assert!(!infinite32.lower_open() && !infinite32.upper_open());
    }

    #[test]
    fn interval_elementary_functions_are_enclosing() {
        let positive = Interval64::new(1.0, 4.0).unwrap();
        let sqrt = positive.checked_sqrt().unwrap();
        assert!(sqrt.contains(1.0) && sqrt.contains(2.0));
        let exp = positive.checked_exp().unwrap();
        assert!(exp.contains(1.0_f64.exp()) && exp.contains(4.0_f64.exp()));
        let ln = positive.checked_ln().unwrap();
        assert!(ln.contains(0.0) && ln.contains(4.0_f64.ln()));
        let sine = positive.checked_sin().unwrap();
        assert!(sine.contains(1.0_f64.sin()));
        assert!(sine.contains(4.0_f64.sin()));
    }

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
        assert_eq!(product.lower(), 0.0);
        assert_eq!(product.upper(), 0.0);
        assert_eq!(product.decoration(), Decoration::Dac);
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
    fn interval32_zero_times_unbounded_interval_is_exact_zero() {
        let zero = Interval32::point(0.0).unwrap();
        let unbounded = Interval32::new(f32::NEG_INFINITY, f32::INFINITY).unwrap();
        let product = zero.checked_mul(unbounded).unwrap();
        assert_eq!(product.lower(), 0.0);
        assert_eq!(product.upper(), 0.0);
        assert_eq!(product.decoration(), Decoration::Dac);
    }

    #[test]
    fn interval_multiplication_handles_zero_and_unbounded_endpoints() {
        let zero = Interval64::point(0.0).unwrap();
        let unbounded = Interval64::new(f64::NEG_INFINITY, f64::INFINITY).unwrap();
        let zero_product = zero.checked_mul(unbounded).unwrap();
        assert_eq!(zero_product.lower(), 0.0);
        assert_eq!(zero_product.upper(), 0.0);
        assert_eq!(zero_product.decoration(), Decoration::Dac);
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
                upper: 2.0,
                lower_open: false,
                upper_open: false,
                decoration: Decoration::Com,
            })
        );
        assert_eq!(
            a.hull(b),
            Interval64 {
                lower: -1.0,
                upper: 3.0,
                lower_open: false,
                upper_open: false,
                decoration: Decoration::Com,
            }
        );
    }

    #[test]
    fn open_and_closed_endpoints_control_membership_intersection_and_hull() {
        let open = Interval64::new_with_bounds(0.0, 1.0, true, false).unwrap();
        assert!(!open.contains(0.0));
        assert!(open.contains(1.0));
        assert!(!open.contains_zero());

        let clipped = open
            .intersect(Interval64::new(0.0, 0.5).unwrap())
            .unwrap();
        assert!(clipped.lower_open());
        assert!(!clipped.upper_open());

        let touching = Interval64::new_with_bounds(1.0, 2.0, true, false).unwrap();
        assert!(open.intersect(touching).is_none());

        let hull = open.hull(Interval64::point(0.0).unwrap());
        assert!(!hull.lower_open());
        assert!(!hull.upper_open());

        assert!(
            Interval64::new_with_bounds(1.0, 1.0, true, false)
                .unwrap()
                .is_empty()
        );

        let open32 = Interval32::new_with_bounds(0.0, 1.0, true, false).unwrap();
        assert!(!open32.contains(0.0));
        assert!(open32.contains(1.0));
        assert!(!open32.contains_zero());
    }

    #[test]
    fn open_zero_boundary_allows_reciprocal_and_negative_power() {
        let positive64 = Interval64::new_with_bounds(0.0, 1.0, true, false).unwrap();
        let reciprocal64 = Interval64::point(1.0)
            .unwrap()
            .checked_div(positive64)
            .unwrap();
        assert!(reciprocal64.upper().is_infinite());
        assert!(!reciprocal64.contains_zero());
        let inverse_power64 = positive64.checked_powi(-1).unwrap();
        assert!(inverse_power64.upper().is_infinite());
        assert!(!inverse_power64.contains_zero());
        let square_root64 = positive64.checked_sqrt().unwrap();
        assert!(square_root64.lower_open());
        let logarithm64 = positive64.checked_ln().unwrap();
        assert!(!logarithm64.is_empty());
        assert_eq!(logarithm64.decoration(), Decoration::Dac);
        assert!(logarithm64.lower().is_infinite() && logarithm64.lower().is_sign_negative());
        assert!(logarithm64.upper().is_infinite() && logarithm64.upper().is_sign_positive());
        assert!(logarithm64.lower_open() && logarithm64.upper_open());

        let positive32 = Interval32::new_with_bounds(0.0, 1.0, true, false).unwrap();
        let inverse_power32 = positive32.checked_powi(-1).unwrap();
        assert!(inverse_power32.upper().is_infinite());
        assert!(!inverse_power32.contains_zero());
        let square_root32 = positive32.checked_sqrt().unwrap();
        assert!(square_root32.lower_open());
        let logarithm32 = positive32.checked_ln().unwrap();
        assert!(!logarithm32.is_empty());
        assert_eq!(logarithm32.decoration(), Decoration::Dac);
        assert!(logarithm32.lower().is_infinite() && logarithm32.lower().is_sign_negative());
        assert!(logarithm32.upper().is_infinite() && logarithm32.upper().is_sign_positive());
        assert!(logarithm32.lower_open() && logarithm32.upper_open());
    }

    #[test]
    fn outward_arithmetic_keeps_open_bounds_sound() {
        let open64 = Interval64::new_with_bounds(0.0, 1.0, true, false).unwrap();
        let one64 = Interval64::point(1.0).unwrap();
        let sum64 = open64.checked_add(one64).unwrap();
        assert!(sum64.lower_open() && sum64.upper_open());
        assert!(sum64.contains(1.0) && sum64.contains(2.0));

        let product64 = open64.checked_mul(one64).unwrap();
        assert!(product64.lower_open());
        assert!(!product64.contains(0.0));
        assert!(product64.contains(1.0));

        let quotient64 = open64.checked_div(one64).unwrap();
        assert!(!quotient64.contains(0.0));
        assert!(quotient64.contains(1.0));

        let open32 = Interval32::new_with_bounds(0.0, 1.0, true, false).unwrap();
        let one32 = Interval32::point(1.0).unwrap();
        let product32 = open32.checked_mul(one32).unwrap();
        assert!(product32.lower_open());
        assert!(!product32.contains(0.0));
        assert!(product32.contains(1.0));
    }

    #[test]
    fn reciprocal_of_negative_open_zero_boundary_stays_negative() {
        let negative64 = Interval64::new_with_bounds(-1.0, 0.0, false, true).unwrap();
        let reciprocal64 = Interval64::point(1.0)
            .unwrap()
            .checked_div(negative64)
            .unwrap();
        assert!(reciprocal64.lower().is_infinite());
        assert!(reciprocal64.lower().is_sign_negative());
        assert!(reciprocal64.upper() < 0.0);
        assert!(reciprocal64.lower_open());
        assert!(!reciprocal64.contains_zero());
        assert!(negative64.checked_powi(-1).unwrap().upper() < 0.0);

        let negative32 = Interval32::new_with_bounds(-1.0, 0.0, false, true).unwrap();
        let reciprocal32 = Interval32::point(1.0)
            .unwrap()
            .checked_div(negative32)
            .unwrap();
        assert!(reciprocal32.lower().is_infinite());
        assert!(reciprocal32.lower().is_sign_negative());
        assert!(reciprocal32.upper() < 0.0);
        assert!(!reciprocal32.contains_zero());
        assert!(negative32.checked_powi(-1).unwrap().upper() < 0.0);
    }

    #[test]
    fn interval_multiplication_encloses_positive_and_negative_underflow() {
        let smallest = f64::from_bits(1);
        let tiny = Interval64::point(smallest).unwrap();
        let positive = tiny.checked_mul(tiny).unwrap();
        assert_eq!(positive.lower(), 0.0);
        assert!(positive.lower_open());
        assert!(positive.upper() > 0.0);
        assert!(positive.upper_open());
        assert!(!positive.contains(0.0));

        let negative_tiny = Interval64::point(-smallest).unwrap();
        let negative = negative_tiny.checked_mul(tiny).unwrap();
        assert!(negative.lower() < 0.0);
        assert!(negative.lower_open());
        assert_eq!(negative.upper(), 0.0);
        assert!(negative.upper_open());
        assert!(!negative.contains(0.0));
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

    #[test]
    fn arithmetic_preserves_open_interval_boundaries_for_f64() {
        let open = Interval64::new_with_bounds(0.0, 1.0, true, false).unwrap();
        let zero = Interval64::point(0.0).unwrap();
        let one = Interval64::point(1.0).unwrap();

        let sum = open.checked_add(zero).unwrap();
        assert!(sum.lower_open());
        assert!(sum.upper_open());
        assert!(!sum.contains_zero());

        let difference = open.checked_sub(zero).unwrap();
        assert!(difference.lower_open());
        assert!(difference.upper_open());
        assert!(!difference.contains_zero());

        let product = open.checked_mul(one).unwrap();
        assert!(product.lower_open());
        assert!(product.upper_open());
        assert!(!product.contains_zero());

        let zero_product = zero.checked_mul(open).unwrap();
        assert_eq!(zero_product.lower(), 0.0);
        assert_eq!(zero_product.upper(), 0.0);
        assert!(!zero_product.lower_open());
        assert!(!zero_product.upper_open());

        let negative_to_zero =
            Interval64::new_with_bounds(-1.0, 0.0, false, true).unwrap();
        let negative_product = negative_to_zero.checked_mul(one).unwrap();
        assert!(negative_product.upper_open());
        assert!(!negative_product.contains(0.0));

        let quotient = one.checked_div(open).unwrap();
        assert!(quotient.upper().is_infinite());
        assert!(!quotient.contains_zero());

        let square_root = open.checked_sqrt().unwrap();
        assert!(square_root.lower_open());
        assert!(square_root.upper_open());
        assert!(!square_root.contains_zero());

        let empty_square_root = negative_to_zero.checked_sqrt().unwrap();
        assert!(empty_square_root.is_empty());

        let exponential = zero.checked_exp().unwrap();
        assert!(exponential.lower_open());
        assert!(exponential.upper_open());
        assert!(!exponential.contains_zero());

        let logarithm = open.checked_ln().unwrap();
        assert!(logarithm.lower_open());
        assert!(logarithm.upper_open());
        assert!(logarithm.contains(0.0));

        let exact_zero = one
            .checked_add(Interval64::point(-1.0).unwrap())
            .unwrap();
        assert_eq!(exact_zero.lower(), 0.0);
        assert_eq!(exact_zero.upper(), 0.0);
        assert!(!exact_zero.lower_open());
        assert!(!exact_zero.upper_open());
    }

    #[test]
    fn arithmetic_preserves_open_interval_boundaries_for_f32() {
        let open = Interval32::new_with_bounds(0.0, 1.0, true, false).unwrap();
        let zero = Interval32::point(0.0).unwrap();
        let one = Interval32::point(1.0).unwrap();

        let sum = open.checked_add(zero).unwrap();
        assert!(sum.lower_open());
        assert!(sum.upper_open());
        assert!(!sum.contains_zero());

        let difference = open.checked_sub(zero).unwrap();
        assert!(difference.lower_open());
        assert!(difference.upper_open());
        assert!(!difference.contains_zero());

        let product = open.checked_mul(one).unwrap();
        assert!(product.lower_open());
        assert!(product.upper_open());
        assert!(!product.contains_zero());

        let zero_product = zero.checked_mul(open).unwrap();
        assert_eq!(zero_product.lower(), 0.0);
        assert_eq!(zero_product.upper(), 0.0);
        assert!(!zero_product.lower_open());
        assert!(!zero_product.upper_open());

        let negative_to_zero =
            Interval32::new_with_bounds(-1.0, 0.0, false, true).unwrap();
        let negative_product = negative_to_zero.checked_mul(one).unwrap();
        assert!(negative_product.upper_open());
        assert!(!negative_product.contains(0.0));

        let quotient = one.checked_div(open).unwrap();
        assert!(quotient.upper().is_infinite());
        assert!(!quotient.contains_zero());

        let square_root = open.checked_sqrt().unwrap();
        assert!(square_root.lower_open());
        assert!(square_root.upper_open());
        assert!(!square_root.contains_zero());

        let empty_square_root = negative_to_zero.checked_sqrt().unwrap();
        assert!(empty_square_root.is_empty());

        let exponential = zero.checked_exp().unwrap();
        assert!(exponential.lower_open());
        assert!(exponential.upper_open());
        assert!(!exponential.contains_zero());

        let logarithm = open.checked_ln().unwrap();
        assert!(logarithm.lower_open());
        assert!(logarithm.upper_open());
        assert!(logarithm.contains(0.0));

        let exact_zero = one
            .checked_add(Interval32::point(-1.0).unwrap())
            .unwrap();
        assert_eq!(exact_zero.lower(), 0.0);
        assert_eq!(exact_zero.upper(), 0.0);
        assert!(!exact_zero.lower_open());
        assert!(!exact_zero.upper_open());
    }
}
