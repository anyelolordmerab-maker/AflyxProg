//! Cartesian complex arithmetic for single- and double-precision components.
use super::NumericRuntimeError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Complex64 {
    pub re: f32,
    pub im: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Complex128 {
    pub re: f64,
    pub im: f64,
}

impl Complex64 {
    pub const fn new(re: f32, im: f32) -> Self {
        Self { re, im }
    }

    pub fn checked_add(self, rhs: Self) -> Self {
        Self::new(self.re + rhs.re, self.im + rhs.im)
    }

    pub fn checked_sub(self, rhs: Self) -> Self {
        Self::new(self.re - rhs.re, self.im - rhs.im)
    }

    pub fn checked_mul(self, rhs: Self) -> Self {
        Self::new(
            self.re * rhs.re - self.im * rhs.im,
            self.re * rhs.im + self.im * rhs.re,
        )
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if rhs.re == 0.0 && rhs.im == 0.0 {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        let (re, im) = (f64::from(rhs.re), f64::from(rhs.im));
        let (a, b) = (f64::from(self.re), f64::from(self.im));
        let (real, imaginary) = stable_division(a, b, re, im);
        Ok(Self::new(real as f32, imaginary as f32))
    }

    pub fn abs(self) -> f32 {
        self.re.hypot(self.im)
    }

    pub fn conjugate(self) -> Self {
        Self::new(self.re, -self.im)
    }

    pub fn exp(self) -> Self {
        let scale = self.re.exp();
        Self::new(scale * self.im.cos(), scale * self.im.sin())
    }

    pub fn ln(self) -> Self {
        Self::new(self.abs().ln(), self.im.atan2(self.re))
    }

    pub fn sqrt(self) -> Self {
        if self.re == 0.0 && self.im == 0.0 {
            return Self::new(0.0, self.im);
        }
        let magnitude = self.abs();
        if self.re >= 0.0 {
            let re = (0.5 * magnitude + 0.5 * self.re).sqrt();
            Self::new(re, self.im / (2.0 * re))
        } else {
            let im = (0.5 * magnitude - 0.5 * self.re).sqrt();
            Self::new(self.im.abs() / (2.0 * im), im.copysign(self.im))
        }
    }

    pub fn tan(self) -> Result<Self, NumericRuntimeError> {
        self.sin().checked_div(self.cos())
    }

    pub fn sinh(self) -> Self {
        let negative = Self::new(-self.re, -self.im).exp();
        let positive = self.exp();
        Self::new(
            (positive.re - negative.re) / 2.0,
            (positive.im - negative.im) / 2.0,
        )
    }

    pub fn cosh(self) -> Self {
        let negative = Self::new(-self.re, -self.im).exp();
        let positive = self.exp();
        Self::new(
            (positive.re + negative.re) / 2.0,
            (positive.im + negative.im) / 2.0,
        )
    }

    pub fn tanh(self) -> Result<Self, NumericRuntimeError> {
        self.sinh().checked_div(self.cosh())
    }

    pub fn powf(self, exponent: f32) -> Self {
        let logarithm = self.ln();
        Self::new(logarithm.re * exponent, logarithm.im * exponent).exp()
    }

    pub fn powc(self, exponent: Self) -> Self {
        let logarithm = self.ln();
        exponent.checked_mul(logarithm).exp()
    }

    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }

    pub fn sin(self) -> Self {
        Self::new(
            self.re.sin() * self.im.cosh(),
            self.re.cos() * self.im.sinh(),
        )
    }

    pub fn cos(self) -> Self {
        Self::new(
            self.re.cos() * self.im.cosh(),
            -self.re.sin() * self.im.sinh(),
        )
    }
}

impl Complex128 {
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    pub fn checked_add(self, rhs: Self) -> Self {
        Self::new(self.re + rhs.re, self.im + rhs.im)
    }

    pub fn checked_sub(self, rhs: Self) -> Self {
        Self::new(self.re - rhs.re, self.im - rhs.im)
    }

    pub fn checked_mul(self, rhs: Self) -> Self {
        Self::new(
            self.re * rhs.re - self.im * rhs.im,
            self.re * rhs.im + self.im * rhs.re,
        )
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, NumericRuntimeError> {
        if rhs.re == 0.0 && rhs.im == 0.0 {
            return Err(NumericRuntimeError::DivisionByZero);
        }
        let (re, im) = stable_division(self.re, self.im, rhs.re, rhs.im);
        Ok(Self::new(re, im))
    }

    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }

    pub fn conjugate(self) -> Self {
        Self::new(self.re, -self.im)
    }

    pub fn exp(self) -> Self {
        let scale = self.re.exp();
        Self::new(scale * self.im.cos(), scale * self.im.sin())
    }

    pub fn ln(self) -> Self {
        Self::new(self.abs().ln(), self.im.atan2(self.re))
    }

    pub fn sqrt(self) -> Self {
        if self.re == 0.0 && self.im == 0.0 {
            return Self::new(0.0, self.im);
        }
        let magnitude = self.abs();
        if self.re >= 0.0 {
            let re = (0.5 * magnitude + 0.5 * self.re).sqrt();
            Self::new(re, self.im / (2.0 * re))
        } else {
            let im = (0.5 * magnitude - 0.5 * self.re).sqrt();
            Self::new(self.im.abs() / (2.0 * im), im.copysign(self.im))
        }
    }

    pub fn tan(self) -> Result<Self, NumericRuntimeError> {
        self.sin().checked_div(self.cos())
    }

    pub fn sinh(self) -> Self {
        let negative = Self::new(-self.re, -self.im).exp();
        let positive = self.exp();
        Self::new(
            (positive.re - negative.re) / 2.0,
            (positive.im - negative.im) / 2.0,
        )
    }

    pub fn cosh(self) -> Self {
        let negative = Self::new(-self.re, -self.im).exp();
        let positive = self.exp();
        Self::new(
            (positive.re + negative.re) / 2.0,
            (positive.im + negative.im) / 2.0,
        )
    }

    pub fn tanh(self) -> Result<Self, NumericRuntimeError> {
        self.sinh().checked_div(self.cosh())
    }

    pub fn powf(self, exponent: f64) -> Self {
        let logarithm = self.ln();
        Self::new(logarithm.re * exponent, logarithm.im * exponent).exp()
    }

    pub fn powc(self, exponent: Self) -> Self {
        let logarithm = self.ln();
        exponent.checked_mul(logarithm).exp()
    }

    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }

    pub fn sin(self) -> Self {
        Self::new(
            self.re.sin() * self.im.cosh(),
            self.re.cos() * self.im.sinh(),
        )
    }

    pub fn cos(self) -> Self {
        Self::new(
            self.re.cos() * self.im.cosh(),
            -self.re.sin() * self.im.sinh(),
        )
    }
}

fn stable_division(a: f64, b: f64, c: f64, d: f64) -> (f64, f64) {
    if c.abs() >= d.abs() {
        let ratio = d / c;
        let denominator = 1.0 + ratio * ratio;
        let a_scaled = a / c;
        let b_scaled = b / c;
        (
            (a_scaled + b_scaled * ratio) / denominator,
            (b_scaled - a_scaled * ratio) / denominator,
        )
    } else {
        let ratio = c / d;
        let denominator = 1.0 + ratio * ratio;
        let a_scaled = a / d;
        let b_scaled = b / d;
        (
            (a_scaled * ratio + b_scaled) / denominator,
            (b_scaled * ratio - a_scaled) / denominator,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complex_arithmetic_and_conjugation() {
        let a = Complex128::new(3.0, 2.0);
        let b = Complex128::new(1.0, -4.0);
        assert_eq!(a.checked_add(b), Complex128::new(4.0, -2.0));
        assert_eq!(a.checked_mul(b), Complex128::new(11.0, -10.0));
        assert_eq!(a.conjugate(), Complex128::new(3.0, -2.0));
    }

    #[test]
    fn complex_division_uses_stable_scaled_algorithm() {
        let a = Complex128::new(1.0e308, 1.0e308);
        let b = Complex128::new(1.0e308, -1.0e308);
        let result = a.checked_div(b).unwrap();
        assert!((result.re - 0.0).abs() < 1.0e-15);
        assert!((result.im - 1.0).abs() < 1.0e-15);
        assert_eq!(
            a.checked_div(Complex128::new(0.0, 0.0)),
            Err(NumericRuntimeError::DivisionByZero)
        );
    }

    #[test]
    fn complex_square_root_is_stable_for_large_values_and_branch_cuts() {
        let large = Complex128::new(1.0e308, 1.0e308).sqrt();
        assert!(large.is_finite());
        assert!((large.re - 1.09868411346781e154).abs() / large.re < 1.0e-14);
        assert!(Complex128::new(-4.0, 0.0).sqrt().im > 0.0);
        assert!(Complex128::new(-4.0, -0.0).sqrt().im.is_sign_negative());
    }

    #[test]
    fn complex_elementary_functions_cover_real_axis() {
        let z = Complex128::new(0.0, 0.0);
        assert_eq!(z.exp(), Complex128::new(1.0, 0.0));
        assert_eq!(z.sqrt(), Complex128::new(0.0, 0.0));
        assert_eq!(z.sin(), Complex128::new(0.0, 0.0));
    }
}
