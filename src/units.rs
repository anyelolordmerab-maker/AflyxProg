//! Dimensional analysis for physical/scientific computations.
//! Temperature is represented as a linear interval in kelvin; affine Celsius/Fahrenheit
//! point conversions are intentionally not modeled by this first implementation.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Dimension {
    /// SI base exponents: length, mass, time, electric current, temperature,
    /// amount of substance, luminous intensity.
    pub exponents: [i8; 7],
}

impl Dimension {
    pub const DIMENSIONLESS: Self = Self { exponents: [0; 7] };
    pub const LENGTH: Self = Self {
        exponents: [1, 0, 0, 0, 0, 0, 0],
    };
    pub const MASS: Self = Self {
        exponents: [0, 1, 0, 0, 0, 0, 0],
    };
    pub const TIME: Self = Self {
        exponents: [0, 0, 1, 0, 0, 0, 0],
    };
    pub const CURRENT: Self = Self {
        exponents: [0, 0, 0, 1, 0, 0, 0],
    };
    pub const TEMPERATURE: Self = Self {
        exponents: [0, 0, 0, 0, 1, 0, 0],
    };
    pub const AMOUNT: Self = Self {
        exponents: [0, 0, 0, 0, 0, 1, 0],
    };
    pub const LUMINOUS_INTENSITY: Self = Self {
        exponents: [0, 0, 0, 0, 0, 0, 1],
    };

    pub fn checked_mul(self, rhs: Self) -> Result<Self, UnitError> {
        let mut exponents = [0; 7];
        for (index, exponent) in exponents.iter_mut().enumerate() {
            *exponent = self.exponents[index]
                .checked_add(rhs.exponents[index])
                .ok_or(UnitError::ExponentOverflow)?;
        }
        Ok(Self { exponents })
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, UnitError> {
        let mut exponents = [0; 7];
        for (index, exponent) in exponents.iter_mut().enumerate() {
            *exponent = self.exponents[index]
                .checked_sub(rhs.exponents[index])
                .ok_or(UnitError::ExponentOverflow)?;
        }
        Ok(Self { exponents })
    }

    pub fn checked_pow(self, power: i8) -> Result<Self, UnitError> {
        let mut exponents = [0; 7];
        for (index, exponent) in exponents.iter_mut().enumerate() {
            *exponent = self.exponents[index]
                .checked_mul(power)
                .ok_or(UnitError::ExponentOverflow)?;
        }
        Ok(Self { exponents })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub symbol: String,
    pub dimension: Dimension,
    /// Multiplicative conversion factor to SI base units.
    pub scale_to_base: f64,
}

impl Unit {
    pub fn new(
        symbol: impl Into<String>,
        dimension: Dimension,
        scale_to_base: f64,
    ) -> Result<Self, UnitError> {
        if !scale_to_base.is_finite() || scale_to_base <= 0.0 {
            return Err(UnitError::InvalidScale);
        }
        Ok(Self {
            symbol: symbol.into(),
            dimension,
            scale_to_base,
        })
    }

    pub fn meter() -> Self {
        Self {
            symbol: "m".into(),
            dimension: Dimension::LENGTH,
            scale_to_base: 1.0,
        }
    }
    pub fn kilometer() -> Self {
        Self {
            symbol: "km".into(),
            dimension: Dimension::LENGTH,
            scale_to_base: 1_000.0,
        }
    }
    pub fn second() -> Self {
        Self {
            symbol: "s".into(),
            dimension: Dimension::TIME,
            scale_to_base: 1.0,
        }
    }
    pub fn hour() -> Self {
        Self {
            symbol: "h".into(),
            dimension: Dimension::TIME,
            scale_to_base: 3_600.0,
        }
    }
    pub fn kilogram() -> Self {
        Self {
            symbol: "kg".into(),
            dimension: Dimension::MASS,
            scale_to_base: 1.0,
        }
    }
    pub fn gram() -> Self {
        Self {
            symbol: "g".into(),
            dimension: Dimension::MASS,
            scale_to_base: 0.001,
        }
    }
    pub fn kelvin() -> Self {
        Self {
            symbol: "K".into(),
            dimension: Dimension::TEMPERATURE,
            scale_to_base: 1.0,
        }
    }
    pub fn newton() -> Self {
        Self {
            symbol: "N".into(),
            dimension: Dimension {
                exponents: [1, 1, -2, 0, 0, 0, 0],
            },
            scale_to_base: 1.0,
        }
    }
    pub fn pascal() -> Self {
        Self {
            symbol: "Pa".into(),
            dimension: Dimension {
                exponents: [-1, 1, -2, 0, 0, 0, 0],
            },
            scale_to_base: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity {
    /// Stored in SI base units.
    pub value: f64,
    pub dimension: Dimension,
}

impl Quantity {
    pub fn new(value: f64, unit: &Unit) -> Self {
        Self {
            value: value * unit.scale_to_base,
            dimension: unit.dimension,
        }
    }

    pub fn to(self, unit: &Unit) -> Result<f64, UnitError> {
        if self.dimension != unit.dimension {
            return Err(UnitError::DimensionMismatch);
        }
        Ok(self.value / unit.scale_to_base)
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, UnitError> {
        if self.dimension != rhs.dimension {
            return Err(UnitError::DimensionMismatch);
        }
        Ok(Self {
            value: self.value + rhs.value,
            dimension: self.dimension,
        })
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, UnitError> {
        if self.dimension != rhs.dimension {
            return Err(UnitError::DimensionMismatch);
        }
        Ok(Self {
            value: self.value - rhs.value,
            dimension: self.dimension,
        })
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, UnitError> {
        Ok(Self {
            value: self.value * rhs.value,
            dimension: self.dimension.checked_mul(rhs.dimension)?,
        })
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, UnitError> {
        if rhs.value == 0.0 {
            return Err(UnitError::DivisionByZero);
        }
        Ok(Self {
            value: self.value / rhs.value,
            dimension: self.dimension.checked_div(rhs.dimension)?,
        })
    }

    pub fn checked_pow(self, power: i8) -> Result<Self, UnitError> {
        Ok(Self {
            value: self.value.powi(power as i32),
            dimension: self.dimension.checked_pow(power)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitError {
    InvalidScale,
    DimensionMismatch,
    ExponentOverflow,
    DivisionByZero,
}

#[cfg(test)]
mod tests {
    use super::{Dimension, Quantity, Unit, UnitError};

    #[test]
    fn converts_units_with_same_dimension() {
        let distance = Quantity::new(2.5, &Unit::kilometer());
        assert!((distance.to(&Unit::meter()).unwrap() - 2_500.0).abs() < 1e-12);
        assert_eq!(
            distance.to(&Unit::second()),
            Err(UnitError::DimensionMismatch)
        );
    }

    #[test]
    fn derives_force_and_pressure_dimensions() {
        let force = Unit::newton();
        assert_eq!(force.dimension.exponents, [1, 1, -2, 0, 0, 0, 0]);
        assert_eq!(Unit::pascal().dimension.exponents, [-1, 1, -2, 0, 0, 0, 0]);
    }

    #[test]
    fn quantity_products_derive_dimensions() {
        let distance = Quantity::new(100.0, &Unit::meter());
        let duration = Quantity::new(10.0, &Unit::second());
        let speed = distance.checked_div(duration).unwrap();
        assert_eq!(speed.dimension.exponents, [1, 0, -1, 0, 0, 0, 0]);
        assert!((speed.value - 10.0).abs() < 1e-12);
    }

    #[test]
    fn incompatible_addition_and_zero_division_are_rejected() {
        let distance = Quantity::new(1.0, &Unit::meter());
        let time = Quantity::new(1.0, &Unit::second());
        assert_eq!(
            distance.checked_add(time),
            Err(UnitError::DimensionMismatch)
        );
        assert_eq!(
            distance.checked_div(Quantity {
                value: 0.0,
                dimension: Dimension::DIMENSIONLESS
            }),
            Err(UnitError::DivisionByZero)
        );
    }
}
