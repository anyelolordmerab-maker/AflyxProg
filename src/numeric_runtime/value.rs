//! Runtime values and arithmetic dispatch using the shared numeric catalog.
use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::numeric::{DivisionMode, NumericContract, NumericType, OverflowMode, RoundingMode};

use super::{
    BigInteger, NumericRuntimeError, Rational,
    complex::{Complex64, Complex128},
    decimal::{DecimalContext, DecimalFormat, DecimalRounding, DecimalValue},
    float::{BinaryFloat, FloatOperation},
    interval::{Interval32, Interval64},
    quantized::{QuantizationResult, Quantized, QuantizedDType},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FloatStatus {
    pub invalid: bool,
    pub division_by_zero: bool,
    pub overflow: bool,
    pub underflow: bool,
    pub inexact: bool,
    pub rounded: bool,
    pub subnormal: bool,
    pub uncertain: bool,
}

impl FloatStatus {
    pub fn merge(&mut self, other: Self) {
        self.invalid |= other.invalid;
        self.division_by_zero |= other.division_by_zero;
        self.overflow |= other.overflow;
        self.underflow |= other.underflow;
        self.inexact |= other.inexact;
        self.rounded |= other.rounded;
        self.subnormal |= other.subnormal;
        self.uncertain |= other.uncertain;
    }

    pub fn any(self) -> bool {
        self.invalid
            || self.division_by_zero
            || self.overflow
            || self.underflow
            || self.inexact
            || self.uncertain
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum NumericValue {
    Integer {
        ty: NumericType,
        value: BigInt,
    },
    BigInt(BigInteger),
    Rational(Rational),
    Decimal {
        format: DecimalFormat,
        value: DecimalValue,
    },
    Float(BinaryFloat),
    Complex64(Complex64),
    Complex128(Complex128),
    Interval32(Interval32),
    Interval64(Interval64),
    Quantized(Quantized),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    FloorDivide,
    Remainder,
    EuclideanRemainder,
    Power,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
}

impl NumericOperator {
    pub fn from_source(operator: &str) -> Option<Self> {
        Some(match operator {
            "+" => Self::Add,
            "-" => Self::Subtract,
            "*" => Self::Multiply,
            "/" => Self::Divide,
            "%" => Self::Remainder,
            "//" => Self::FloorDivide,
            "**" => Self::Power,
            "&" => Self::BitAnd,
            "|" => Self::BitOr,
            "^" => Self::BitXor,
            "<<" => Self::ShiftLeft,
            ">>" => Self::ShiftRight,
            _ => return None,
        })
    }
}

impl NumericValue {
    pub fn integer(ty: NumericType, value: BigInt) -> Result<Self, NumericRuntimeError> {
        if !ty.is_fixed_integer() {
            return Err(NumericRuntimeError::UnsupportedOperation);
        }
        let bits = ty
            .integer_bits()
            .ok_or(NumericRuntimeError::UnsupportedOperation)?;
        let signed = ty.is_signed_integer();
        let (minimum, maximum) = crate::numeric::integer_bounds(bits, signed)
            .ok_or(NumericRuntimeError::UnsupportedOperation)?;
        let minimum = BigInt::from(minimum);
        let maximum = BigInt::from(maximum);
        if value < minimum || value > maximum {
            return Err(NumericRuntimeError::Overflow);
        }
        Ok(Self::Integer { ty, value })
    }

    pub(crate) fn enforce_unary_error_bounds(
        &self,
        actual: &Self,
        operator: &str,
        contract: NumericContract,
    ) -> Result<(), NumericRuntimeError> {
        if contract.absolute_error.is_none() && contract.relative_error.is_none() {
            return Ok(());
        }
        let (real, imaginary) = exact_complex_components(self)?;
        let expected = match operator {
            "-" => (
                Rational::integer(-1).checked_mul(&real),
                Rational::integer(-1).checked_mul(&imaginary),
            ),
            "abs" if imaginary.is_zero() => (real.abs(), Rational::integer(0)),
            "cast" => (real, imaginary),
            "conjugado" | "conj" => (real, Rational::integer(-1).checked_mul(&imaginary)),
            _ => return Err(NumericRuntimeError::UnsupportedOperation),
        };
        enforce_exact_error_bounds(expected, actual, contract)
    }

    pub fn binary_with_status(
        &self,
        rhs: &Self,
        operator: NumericOperator,
        contract: NumericContract,
    ) -> Result<(Self, FloatStatus), NumericRuntimeError> {
        let mut relaxed = contract;
        if contract.result_type.is_float() || contract.result_type.is_complex() {
            relaxed.trap_fp_exceptions = false;
            relaxed.overflow = OverflowMode::Checked;
        }
        let result = self.binary(rhs, operator, relaxed)?;
        let mut status = FloatStatus::default();
        let target = result.numeric_type();
        if target.is_float() || target.is_complex() {
            match operation_is_inexact(self, rhs, &result, operator) {
                Ok(inexact) => {
                    status.inexact = inexact;
                    status.rounded = inexact;
                }
                Err(_) => {
                    status.uncertain = self.is_finite() && rhs.is_finite() && result.is_finite();
                }
            }
            status.invalid =
                numeric_is_nan(&result) && !numeric_is_nan(self) && !numeric_is_nan(rhs);
            status.division_by_zero = (matches!(
                operator,
                NumericOperator::Divide | NumericOperator::FloorDivide
            ) && numeric_is_zero(rhs)
                && !numeric_is_zero(self)
                && self.is_finite())
                || (operator == NumericOperator::Power
                    && numeric_is_zero(self)
                    && numeric_is_negative(rhs)
                    && self.is_finite());
            status.overflow = numeric_has_infinity(&result)
                && self.is_finite()
                && rhs.is_finite()
                && !status.division_by_zero
                && !status.invalid;
            if status.overflow {
                status.inexact = true;
                status.rounded = true;
            }
            status.subnormal = numeric_is_subnormal(&result);
            status.underflow =
                (numeric_is_zero(&result) || status.subnormal) && status.inexact && !status.invalid;
        }
        if contract.trap_fp_exceptions && status.any() {
            return Err(NumericRuntimeError::FloatingPointException);
        }
        Ok((result, status))
    }

    pub fn binary(
        &self,
        rhs: &Self,
        operator: NumericOperator,
        contract: NumericContract,
    ) -> Result<Self, NumericRuntimeError> {
        contract
            .validate()
            .map_err(|_| NumericRuntimeError::InvalidContract)?;
        if self.numeric_type() != contract.value_type || rhs.numeric_type() != contract.value_type {
            return Err(NumericRuntimeError::UnsupportedOperation);
        }
        if let Some(range) = contract.integer_range
            && (!integer_value_in_range(self, contract.value_type, range)
                || !integer_value_in_range(rhs, contract.value_type, range))
        {
            return Err(NumericRuntimeError::InvalidContract);
        }
        if contract.require_finite && (!self.is_finite() || !rhs.is_finite()) {
            return Err(NumericRuntimeError::NonFinite);
        }

        let result = if contract.accumulation_type != contract.value_type
            && !contract.value_type.is_fixed_integer()
            && contract.value_type != NumericType::BigInt
        {
            let left_accumulated = self.convert_to(
                contract.accumulation_type,
                contract.rounding,
                contract.overflow,
            )?;
            let right_accumulated = rhs.convert_to(
                contract.accumulation_type,
                contract.rounding,
                contract.overflow,
            )?;
            let mut accumulated_contract = NumericContract::checked(contract.accumulation_type);
            accumulated_contract.overflow = contract.overflow;
            accumulated_contract.rounding = contract.rounding;
            accumulated_contract.division = contract.division;
            accumulated_contract.require_finite = contract.require_finite;
            accumulated_contract.trap_fp_exceptions = contract.trap_fp_exceptions;
            accumulated_contract.decimal_precision = contract.decimal_precision;
            let accumulated_result =
                left_accumulated.binary(&right_accumulated, operator, accumulated_contract)?;
            accumulated_result.convert_to(
                contract.result_type,
                contract.rounding,
                contract.overflow,
            )?
        } else {
            match (self, rhs) {
                (Self::Integer { value: left, .. }, Self::Integer { value: right, .. }) => {
                    if contract.accumulation_type == NumericType::BigInt
                        || contract.accumulation_type.is_fixed_integer()
                    {
                        let raw = integer_operation(left, right, operator, contract.division)?;
                        let accumulated = if contract.accumulation_type == NumericType::BigInt {
                            raw
                        } else {
                            apply_overflow(raw, contract.accumulation_type, contract.overflow)?
                        };
                        if contract.accumulation_type == NumericType::BigInt {
                            Self::BigInt(BigInteger::parse(&accumulated.to_str_radix(10), 10)?)
                        } else {
                            Self::integer(contract.accumulation_type, accumulated)?
                        }
                    } else {
                        let left_accumulated = self.convert_to(
                            contract.accumulation_type,
                            contract.rounding,
                            contract.overflow,
                        )?;
                        let right_accumulated = rhs.convert_to(
                            contract.accumulation_type,
                            contract.rounding,
                            contract.overflow,
                        )?;
                        let mut accumulated_contract =
                            NumericContract::checked(contract.accumulation_type);
                        accumulated_contract.overflow = contract.overflow;
                        accumulated_contract.rounding = contract.rounding;
                        accumulated_contract.division = contract.division;
                        accumulated_contract.require_finite = contract.require_finite;
                        accumulated_contract.trap_fp_exceptions = contract.trap_fp_exceptions;
                        accumulated_contract.decimal_precision = contract.decimal_precision;
                        let accumulated_result = left_accumulated.binary(
                            &right_accumulated,
                            operator,
                            accumulated_contract,
                        )?;
                        accumulated_result.convert_to(
                            contract.result_type,
                            contract.rounding,
                            contract.overflow,
                        )?
                    }
                }
                (Self::BigInt(left), Self::BigInt(right))
                    if contract.accumulation_type == NumericType::BigInt =>
                {
                    let value = match operator {
                        NumericOperator::Add => left.checked_add(right),
                        NumericOperator::Subtract => left.checked_sub(right),
                        NumericOperator::Multiply => left.checked_mul(right),
                        NumericOperator::Divide
                        | NumericOperator::FloorDivide
                        | NumericOperator::Remainder
                        | NumericOperator::EuclideanRemainder => {
                            if right.is_zero() {
                                return Err(NumericRuntimeError::DivisionByZero);
                            }
                            let (quotient, remainder) = left.as_inner().div_rem(right.as_inner());
                            if operator == NumericOperator::FloorDivide {
                                BigInteger::parse(
                                    &left.as_inner().div_floor(right.as_inner()).to_str_radix(10),
                                    10,
                                )?
                            } else if operator == NumericOperator::Divide {
                                match contract.division {
                                    crate::numeric::DivisionMode::Truncating => {
                                        BigInteger::parse(&quotient.to_str_radix(10), 10)?
                                    }
                                    crate::numeric::DivisionMode::Euclidean => {
                                        let modulus = right.as_inner().abs();
                                        let euclidean_remainder =
                                            left.as_inner().mod_floor(&modulus);
                                        let euclidean_quotient = (left.as_inner()
                                            - euclidean_remainder)
                                            / right.as_inner();
                                        BigInteger::parse(&euclidean_quotient.to_str_radix(10), 10)?
                                    }
                                    crate::numeric::DivisionMode::Exact => {
                                        if !remainder.is_zero() {
                                            return Err(NumericRuntimeError::InexactDivision);
                                        }
                                        BigInteger::parse(&quotient.to_str_radix(10), 10)?
                                    }
                                    _ => return Err(NumericRuntimeError::UnsupportedOperation),
                                }
                            } else if operator == NumericOperator::EuclideanRemainder
                                || contract.division == crate::numeric::DivisionMode::Euclidean
                            {
                                let modulus = right.as_inner().abs();
                                let rem = left.as_inner().mod_floor(&modulus);
                                BigInteger::parse(&rem.to_str_radix(10), 10)?
                            } else {
                                BigInteger::parse(&remainder.to_str_radix(10), 10)?
                            }
                        }
                        NumericOperator::Power => {
                            let exponent = right
                                .as_inner()
                                .to_u32()
                                .filter(|value| *value <= 100_000)
                                .ok_or(NumericRuntimeError::InvalidPrecision)?;
                            left.checked_pow(exponent)
                        }
                        NumericOperator::BitAnd => BigInteger::parse(
                            &(left.as_inner() & right.as_inner()).to_str_radix(10),
                            10,
                        )?,
                        NumericOperator::BitOr => BigInteger::parse(
                            &(left.as_inner() | right.as_inner()).to_str_radix(10),
                            10,
                        )?,
                        NumericOperator::BitXor => BigInteger::parse(
                            &(left.as_inner() ^ right.as_inner()).to_str_radix(10),
                            10,
                        )?,
                        NumericOperator::ShiftLeft | NumericOperator::ShiftRight => {
                            let shift = right
                                .as_inner()
                                .to_usize()
                                .filter(|value| *value <= 1_000_000)
                                .ok_or(NumericRuntimeError::InvalidPrecision)?;
                            let value = if operator == NumericOperator::ShiftLeft {
                                left.as_inner() << shift
                            } else {
                                left.as_inner() >> shift
                            };
                            BigInteger::parse(&value.to_str_radix(10), 10)?
                        }
                    };
                    Self::BigInt(value)
                }
                (Self::BigInt(_), Self::BigInt(_)) => {
                    let left_accumulated = self.convert_to(
                        contract.accumulation_type,
                        contract.rounding,
                        contract.overflow,
                    )?;
                    let right_accumulated = rhs.convert_to(
                        contract.accumulation_type,
                        contract.rounding,
                        contract.overflow,
                    )?;
                    let mut accumulated_contract =
                        NumericContract::checked(contract.accumulation_type);
                    accumulated_contract.overflow = contract.overflow;
                    accumulated_contract.rounding = contract.rounding;
                    accumulated_contract.division = contract.division;
                    accumulated_contract.require_finite = contract.require_finite;
                    accumulated_contract.trap_fp_exceptions = contract.trap_fp_exceptions;
                    accumulated_contract.decimal_precision = contract.decimal_precision;
                    let accumulated_result = left_accumulated.binary(
                        &right_accumulated,
                        operator,
                        accumulated_contract,
                    )?;
                    accumulated_result.convert_to(
                        contract.result_type,
                        contract.rounding,
                        contract.overflow,
                    )?
                }
                (Self::Rational(left), Self::Rational(right)) => Self::Rational(match operator {
                    NumericOperator::Add => left.checked_add(right),
                    NumericOperator::Subtract => left.checked_sub(right),
                    NumericOperator::Multiply => left.checked_mul(right),
                    NumericOperator::Divide => left.checked_div(right)?,
                    NumericOperator::FloorDivide => {
                        Rational::integer(left.checked_div(right)?.floor())
                    }
                    NumericOperator::Remainder => {
                        let quotient = left.checked_div(right)?.trunc();
                        left.checked_sub(&right.checked_mul(&Rational::integer(quotient)))
                    }
                    NumericOperator::EuclideanRemainder => {
                        let divisor = right.abs();
                        let quotient = left.checked_div(&divisor)?.floor();
                        left.checked_sub(&divisor.checked_mul(&Rational::integer(quotient)))
                    }
                    NumericOperator::Power => {
                        if !right.is_integer() {
                            return Err(NumericRuntimeError::InvalidPrecision);
                        }
                        let exponent = right
                            .numerator()
                            .to_i32()
                            .ok_or(NumericRuntimeError::InvalidPrecision)?;
                        left.checked_pow(exponent)?
                    }
                    _ => return Err(NumericRuntimeError::UnsupportedOperation),
                }),
                (
                    Self::Decimal {
                        format,
                        value: left,
                    },
                    Self::Decimal {
                        format: rhs_format,
                        value: right,
                    },
                ) if format == rhs_format => {
                    let left_accumulated = Self::Decimal {
                        format: *format,
                        value: left.clone(),
                    }
                    .convert_to(
                        contract.accumulation_type,
                        contract.rounding,
                        contract.overflow,
                    )?;
                    let right_accumulated = Self::Decimal {
                        format: *rhs_format,
                        value: right.clone(),
                    }
                    .convert_to(
                        contract.accumulation_type,
                        contract.rounding,
                        contract.overflow,
                    )?;
                    let (accumulated_format, left, right) =
                        match (&left_accumulated, &right_accumulated) {
                            (
                                Self::Decimal {
                                    format,
                                    value: left,
                                },
                                Self::Decimal { value: right, .. },
                            ) => (*format, left, right),
                            _ => return Err(NumericRuntimeError::UnsupportedOperation),
                        };
                    let mut context = decimal_context(accumulated_format, contract.rounding)?;
                    context.precision = contract.decimal_precision.unwrap_or(context.precision);
                    if contract.trap_fp_exceptions {
                        context.traps.underflow = true;
                        context.traps.inexact = true;
                    }
                    let result = match operator {
                        NumericOperator::Add => left.checked_add(right, context)?,
                        NumericOperator::Subtract => left.checked_sub(right, context)?,
                        NumericOperator::Multiply => left.checked_mul(right, context)?,
                        NumericOperator::Divide => left.checked_div(right, context)?,
                        NumericOperator::FloorDivide => left.checked_floor_div(right, context)?,
                        NumericOperator::Remainder => left.checked_rem(right, context)?,
                        NumericOperator::EuclideanRemainder => {
                            left.checked_euclidean_rem(right, context)?
                        }
                        NumericOperator::Power => {
                            left.checked_pow(right.to_i32_exact()?, context)?
                        }
                        _ => return Err(NumericRuntimeError::UnsupportedOperation),
                    };
                    if operator == NumericOperator::Divide
                        && contract.division == DivisionMode::Exact
                        && result.status.inexact
                    {
                        return Err(NumericRuntimeError::InexactDivision);
                    }
                    if contract.overflow == OverflowMode::Trap && result.status.overflow {
                        return Err(NumericRuntimeError::Overflow);
                    }
                    Self::Decimal {
                        format: accumulated_format,
                        value: result.value,
                    }
                }
                (Self::Float(left), Self::Float(right)) if left.format() == right.format() => {
                    let left_accumulated = Self::Float(*left).convert_to(
                        contract.accumulation_type,
                        contract.rounding,
                        contract.overflow,
                    )?;
                    let right_accumulated = Self::Float(*right).convert_to(
                        contract.accumulation_type,
                        contract.rounding,
                        contract.overflow,
                    )?;
                    let (left, right) = match (&left_accumulated, &right_accumulated) {
                        (Self::Float(left), Self::Float(right)) => (left, right),
                        _ => return Err(NumericRuntimeError::UnsupportedOperation),
                    };
                    let operation = match operator {
                        NumericOperator::Add => FloatOperation::Add,
                        NumericOperator::Subtract => FloatOperation::Subtract,
                        NumericOperator::Multiply => FloatOperation::Multiply,
                        NumericOperator::Divide => FloatOperation::Divide,
                        NumericOperator::Remainder => FloatOperation::Remainder,
                        NumericOperator::EuclideanRemainder => FloatOperation::EuclideanRemainder,
                        NumericOperator::FloorDivide => FloatOperation::FloorDivide,
                        NumericOperator::Power => FloatOperation::Power,
                        _ => return Err(NumericRuntimeError::UnsupportedOperation),
                    };
                    Self::Float(binary_float_with_rounding(
                        *left,
                        *right,
                        operation,
                        contract.rounding,
                    )?)
                }
                (Self::Complex64(left), Self::Complex64(right)) => {
                    let left_accumulated = Self::Complex64(*left).convert_to(
                        contract.accumulation_type,
                        contract.rounding,
                        contract.overflow,
                    )?;
                    let right_accumulated = Self::Complex64(*right).convert_to(
                        contract.accumulation_type,
                        contract.rounding,
                        contract.overflow,
                    )?;
                    match (&left_accumulated, &right_accumulated) {
                        (Self::Complex64(left), Self::Complex64(right)) => {
                            Self::Complex64(match operator {
                                NumericOperator::Add => left.checked_add(*right),
                                NumericOperator::Subtract => left.checked_sub(*right),
                                NumericOperator::Multiply => left.checked_mul(*right),
                                NumericOperator::Divide => left.checked_div(*right)?,
                                NumericOperator::Power => left.powc(*right),
                                _ => return Err(NumericRuntimeError::UnsupportedOperation),
                            })
                        }
                        (Self::Complex128(left), Self::Complex128(right)) => {
                            Self::Complex128(match operator {
                                NumericOperator::Add => left.checked_add(*right),
                                NumericOperator::Subtract => left.checked_sub(*right),
                                NumericOperator::Multiply => left.checked_mul(*right),
                                NumericOperator::Divide => left.checked_div(*right)?,
                                NumericOperator::Power => left.powc(*right),
                                _ => return Err(NumericRuntimeError::UnsupportedOperation),
                            })
                        }
                        _ => return Err(NumericRuntimeError::UnsupportedOperation),
                    }
                }
                (Self::Complex128(left), Self::Complex128(right)) => {
                    Self::Complex128(match operator {
                        NumericOperator::Add => left.checked_add(*right),
                        NumericOperator::Subtract => left.checked_sub(*right),
                        NumericOperator::Multiply => left.checked_mul(*right),
                        NumericOperator::Divide => left.checked_div(*right)?,
                        NumericOperator::Power => left.powc(*right),
                        _ => return Err(NumericRuntimeError::UnsupportedOperation),
                    })
                }
                (Self::Interval32(left), Self::Interval32(right)) => {
                    let left_accumulated = Self::Interval32(*left).convert_to(
                        contract.accumulation_type,
                        contract.rounding,
                        contract.overflow,
                    )?;
                    let right_accumulated = Self::Interval32(*right).convert_to(
                        contract.accumulation_type,
                        contract.rounding,
                        contract.overflow,
                    )?;
                    match (&left_accumulated, &right_accumulated) {
                        (Self::Interval32(left), Self::Interval32(right)) => {
                            Self::Interval32(match operator {
                                NumericOperator::Add => left.checked_add(*right)?,
                                NumericOperator::Subtract => left.checked_sub(*right)?,
                                NumericOperator::Multiply => left.checked_mul(*right)?,
                                NumericOperator::Divide => left.checked_div(*right)?,
                                NumericOperator::Power => {
                                    let exponent = interval32_exponent(*right)?;
                                    left.checked_powi(exponent)?
                                }
                                _ => return Err(NumericRuntimeError::UnsupportedOperation),
                            })
                        }
                        (Self::Interval64(left), Self::Interval64(right)) => {
                            Self::Interval64(match operator {
                                NumericOperator::Add => left.checked_add(*right)?,
                                NumericOperator::Subtract => left.checked_sub(*right)?,
                                NumericOperator::Multiply => left.checked_mul(*right)?,
                                NumericOperator::Divide => left.checked_div(*right)?,
                                NumericOperator::Power => {
                                    let exponent = interval64_exponent(*right)?;
                                    left.checked_powi(exponent)?
                                }
                                _ => return Err(NumericRuntimeError::UnsupportedOperation),
                            })
                        }
                        _ => return Err(NumericRuntimeError::UnsupportedOperation),
                    }
                }
                (Self::Interval64(left), Self::Interval64(right)) => {
                    Self::Interval64(match operator {
                        NumericOperator::Add => left.checked_add(*right)?,
                        NumericOperator::Subtract => left.checked_sub(*right)?,
                        NumericOperator::Multiply => left.checked_mul(*right)?,
                        NumericOperator::Divide => left.checked_div(*right)?,
                        NumericOperator::Power => {
                            let exponent = interval64_exponent(*right)?;
                            left.checked_powi(exponent)?
                        }
                        _ => return Err(NumericRuntimeError::UnsupportedOperation),
                    })
                }
                (Self::Quantized(left), Self::Quantized(right))
                    if contract.result_type == contract.value_type =>
                {
                    let output_scale = contract
                        .quantized_output_scale
                        .map_or(left.scale(), |scale| scale.value());
                    let output_zero_point = contract
                        .quantized_output_zero_point
                        .unwrap_or(left.zero_point());
                    let result = match operator {
                        NumericOperator::Add => left.checked_add(
                            *right,
                            output_scale,
                            output_zero_point,
                            contract.rounding,
                        )?,
                        NumericOperator::Subtract => left.checked_sub(
                            *right,
                            output_scale,
                            output_zero_point,
                            contract.rounding,
                        )?,
                        NumericOperator::Multiply => left.checked_mul(
                            *right,
                            output_scale,
                            output_zero_point,
                            contract.rounding,
                        )?,
                        NumericOperator::Divide => left.checked_div(
                            *right,
                            output_scale,
                            output_zero_point,
                            contract.rounding,
                        )?,
                        _ => return Err(NumericRuntimeError::UnsupportedOperation),
                    };
                    if operator == NumericOperator::Divide
                        && contract.division == DivisionMode::Exact
                        && result.inexact
                    {
                        return Err(NumericRuntimeError::InexactDivision);
                    }
                    if result.saturated && contract.overflow != OverflowMode::Saturating {
                        return Err(NumericRuntimeError::Overflow);
                    }
                    Self::Quantized(result.value)
                }
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            }
        };

        let result = if result.numeric_type() == contract.result_type {
            result
        } else {
            result.convert_to(contract.result_type, contract.rounding, contract.overflow)?
        };
        if contract.require_finite && !result.is_finite() {
            return Err(NumericRuntimeError::NonFinite);
        }
        if contract.overflow == OverflowMode::Trap
            && (contract.result_type.is_float() || contract.result_type.is_complex())
        {
            let (_, status) = self.binary_with_status(rhs, operator, contract)?;
            if status.overflow {
                return Err(NumericRuntimeError::Overflow);
            }
        }
        if contract.trap_fp_exceptions {
            if contract.result_type.is_float() || contract.result_type.is_complex() {
                let (_, status) = self.binary_with_status(rhs, operator, contract)?;
                if status.any() {
                    return Err(NumericRuntimeError::FloatingPointException);
                }
            } else if !contract.result_type.is_interval()
                && operation_is_inexact(self, rhs, &result, operator)?
            {
                return Err(NumericRuntimeError::FloatingPointException);
            }
        }
        if contract.absolute_error.is_some() || contract.relative_error.is_some() {
            enforce_error_bounds(self, rhs, &result, operator, contract)?;
        }
        if let Some(range) = contract.integer_range
            && result.numeric_type() == contract.value_type
            && !integer_value_in_range(&result, contract.value_type, range)
        {
            return Err(NumericRuntimeError::InvalidContract);
        }
        Ok(result)
    }

    pub fn negate(&self, overflow: OverflowMode) -> Result<Self, NumericRuntimeError> {
        Ok(match self {
            Self::Integer { ty, value } => {
                if !ty.is_signed_integer() {
                    return Err(NumericRuntimeError::UnsupportedOperation);
                }
                Self::integer(*ty, apply_overflow(-value, *ty, overflow)?)?
            }
            Self::BigInt(value) => Self::BigInt(BigInteger::parse(
                &(-value.as_inner().clone()).to_str_radix(10),
                10,
            )?),
            Self::Rational(value) => Self::Rational(Rational::new(
                -value.numerator().clone(),
                value.denominator().clone(),
            )?),
            Self::Decimal { format, value } => Self::Decimal {
                format: *format,
                value: value.negated(),
            },
            Self::Float(value) => {
                Self::Float(BinaryFloat::from_f64(-value.to_f64(), value.format()))
            }
            Self::Complex64(value) => Self::Complex64(Complex64::new(-value.re, -value.im)),
            Self::Complex128(value) => Self::Complex128(Complex128::new(-value.re, -value.im)),
            Self::Interval32(value) => {
                if value.is_empty() {
                    Self::Interval32(Interval32::empty())
                } else {
                    Self::Interval32(
                        Interval32::new_with_bounds(
                            -value.upper(),
                            -value.lower(),
                            value.upper_open(),
                            value.lower_open(),
                        )?
                        .with_decoration(value.decoration()),
                    )
                }
            }
            Self::Interval64(value) => {
                if value.is_empty() {
                    Self::Interval64(Interval64::empty())
                } else {
                    Self::Interval64(
                        Interval64::new_with_bounds(
                            -value.upper(),
                            -value.lower(),
                            value.upper_open(),
                            value.lower_open(),
                        )?
                        .with_decoration(value.decoration()),
                    )
                }
            }
            Self::Quantized(value) if value.dtype() != QuantizedDType::QUInt8 => {
                let result = value.checked_negate(RoundingMode::TiesToEven)?;
                if result.saturated && overflow != OverflowMode::Saturating {
                    return Err(NumericRuntimeError::Overflow);
                }
                Self::Quantized(result.value)
            }
            Self::Quantized(_) => return Err(NumericRuntimeError::UnsupportedOperation),
        })
    }

    /// Performs an explicit, policy-controlled conversion between numeric domains.
    pub fn convert_to(
        &self,
        target: NumericType,
        rounding: RoundingMode,
        overflow: OverflowMode,
    ) -> Result<Self, NumericRuntimeError> {
        if self.numeric_type() == target {
            return Ok(self.clone());
        }
        if self.numeric_type().conversion_to(target) == crate::numeric::ConversionKind::Unsupported
        {
            return Err(NumericRuntimeError::UnsupportedOperation);
        }

        let source_integer = || -> Option<BigInt> {
            match self {
                Self::Integer { value, .. } => Some(value.clone()),
                Self::BigInt(value) => Some(value.as_inner().clone()),
                _ => None,
            }
        };
        let approximate = || -> Result<f64, NumericRuntimeError> {
            match self {
                Self::Integer { value, .. } => value.to_f64().ok_or(NumericRuntimeError::Overflow),
                Self::BigInt(value) => Ok(value.as_inner().to_f64().unwrap_or_else(|| {
                    if value.signum() < 0 {
                        f64::NEG_INFINITY
                    } else {
                        f64::INFINITY
                    }
                })),
                Self::Rational(value) => Ok(value.to_f64().unwrap_or_else(|_| {
                    if value.numerator().is_negative() {
                        f64::NEG_INFINITY
                    } else {
                        f64::INFINITY
                    }
                })),
                Self::Decimal { value, .. } => decimal_to_f64(value).or_else(|error| {
                    if error == NumericRuntimeError::Overflow && value.is_finite() {
                        Ok(if value.sign_negative() {
                            f64::NEG_INFINITY
                        } else {
                            f64::INFINITY
                        })
                    } else {
                        Err(error)
                    }
                }),
                Self::Float(value) => Ok(value.to_f64()),
                Self::Quantized(value) => Ok(value.dequantize()),
                _ => Err(NumericRuntimeError::UnsupportedOperation),
            }
        };

        if target.is_fixed_integer() || target == NumericType::BigInt {
            let integer = if let Some(value) = source_integer() {
                value
            } else {
                round_rational_to_integer(&self.exact_real_rational()?, rounding)?
            };
            if target == NumericType::BigInt {
                return Ok(Self::BigInt(BigInteger::parse(
                    &integer.to_str_radix(10),
                    10,
                )?));
            }
            return Self::integer(target, apply_overflow(integer, target, overflow)?);
        }

        if target == NumericType::Rational {
            let value = match self {
                Self::Integer { value, .. } => Rational::integer(value.clone()),
                Self::BigInt(value) => Rational::integer(value.as_inner().clone()),
                Self::Float(value) if value.is_finite() => rational_from_f64_exact(value.to_f64())?,
                Self::Float(_) => return Err(NumericRuntimeError::NonFinite),
                Self::Quantized(value) => {
                    let scale = rational_from_f64_exact(f64::from(value.scale()))?;
                    let centered =
                        Rational::integer(BigInt::from(value.raw() - value.zero_point()));
                    centered.checked_mul(&scale)
                }
                Self::Decimal { value, .. } if value.is_finite() => {
                    let mut numerator = value.coefficient().clone();
                    if value.sign_negative() {
                        numerator = -numerator;
                    }
                    if value.exponent() >= 0 {
                        numerator *= BigInt::from(10_u8).pow(
                            u32::try_from(value.exponent())
                                .map_err(|_| NumericRuntimeError::InvalidPrecision)?,
                        );
                        Rational::new(numerator, BigInt::one())?
                    } else {
                        let denominator = BigInt::from(10_u8).pow(
                            u32::try_from(-value.exponent())
                                .map_err(|_| NumericRuntimeError::InvalidPrecision)?,
                        );
                        Rational::new(numerator, denominator)?
                    }
                }
                Self::Decimal { .. } => return Err(NumericRuntimeError::NonFinite),
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            };
            return Ok(Self::Rational(value));
        }

        if matches!(target, NumericType::Decimal32 | NumericType::Decimal64) {
            let format = if target == NumericType::Decimal32 {
                DecimalFormat::Decimal32
            } else {
                DecimalFormat::Decimal64
            };
            let context = decimal_context(format, rounding)?;
            if let Self::Float(value) = self {
                let real = value.to_f64();
                if real == 0.0 {
                    return Ok(Self::Decimal {
                        format,
                        value: DecimalValue::zero(real.is_sign_negative(), context),
                    });
                }
            }
            let result = match self {
                Self::Rational(value) => {
                    DecimalValue::from_ratio(value.numerator(), value.denominator(), context)?
                }
                Self::Quantized(_) => {
                    let exact = self.exact_real_rational()?;
                    DecimalValue::from_ratio(exact.numerator(), exact.denominator(), context)?
                }
                Self::Float(value) if value.is_finite() => {
                    let exact = rational_from_f64_exact(value.to_f64())?;
                    DecimalValue::from_ratio(exact.numerator(), exact.denominator(), context)?
                }
                Self::Float(value) => DecimalValue::parse(&value.to_f64().to_string(), context)?,
                Self::Decimal { value, .. } => DecimalValue::parse(&value.to_string(), context)?,
                _ => DecimalValue::parse(&self.to_string_value()?, context)?,
            };
            if overflow == OverflowMode::Trap && result.status.overflow {
                return Err(NumericRuntimeError::Overflow);
            }
            return Ok(Self::Decimal {
                format,
                value: result.value,
            });
        }

        if target.is_float() {
            let format = match target {
                NumericType::F16 => crate::numeric_runtime::float::FloatFormat::F16,
                NumericType::BF16 => crate::numeric_runtime::float::FloatFormat::BF16,
                NumericType::F32 => crate::numeric_runtime::float::FloatFormat::F32,
                NumericType::F64 => crate::numeric_runtime::float::FloatFormat::F64,
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            };
            if let Self::Float(value) = self {
                let real = value.to_f64();
                if real == 0.0 || !real.is_finite() {
                    return Ok(Self::Float(BinaryFloat::from_f64(real, format)));
                }
            }
            if let Self::Decimal { value, .. } = self {
                if value.is_nan() {
                    return Ok(Self::Float(BinaryFloat::from_f64(f64::NAN, format)));
                }
                if value.is_infinite() {
                    let real = if value.sign_negative() {
                        f64::NEG_INFINITY
                    } else {
                        f64::INFINITY
                    };
                    return Ok(Self::Float(BinaryFloat::from_f64(real, format)));
                }
                if value.is_zero() {
                    let real = if value.sign_negative() { -0.0 } else { 0.0 };
                    return Ok(Self::Float(BinaryFloat::from_f64(real, format)));
                }
            }
            let exact = self.exact_real_rational()?;
            let converted = BinaryFloat::from_rational(&exact, format, rounding)?;
            if overflow == OverflowMode::Trap && converted.is_infinite() {
                return Err(NumericRuntimeError::Overflow);
            }
            return Ok(Self::Float(converted));
        }

        if target.is_complex() {
            let format = if target == NumericType::C64 {
                crate::numeric_runtime::float::FloatFormat::F32
            } else {
                crate::numeric_runtime::float::FloatFormat::F64
            };
            let convert_component = |component: f64| {
                if component == 0.0 || !component.is_finite() {
                    Ok(BinaryFloat::from_f64(component, format).to_f64())
                } else {
                    let exact = rational_from_f64_exact(component)?;
                    let converted = BinaryFloat::from_rational(&exact, format, rounding)?;
                    if overflow == OverflowMode::Trap && converted.is_infinite() {
                        return Err(NumericRuntimeError::Overflow);
                    }
                    Ok(converted.to_f64())
                }
            };
            let (re, im) = match self {
                Self::Complex64(value) => (
                    convert_component(f64::from(value.re))?,
                    convert_component(f64::from(value.im))?,
                ),
                Self::Complex128(value) => {
                    (convert_component(value.re)?, convert_component(value.im)?)
                }
                Self::Float(value) => (convert_component(value.to_f64())?, 0.0),
                Self::Decimal { value, .. } if value.is_nan() => (f64::NAN, 0.0),
                Self::Decimal { value, .. } if value.is_infinite() => (
                    if value.sign_negative() {
                        f64::NEG_INFINITY
                    } else {
                        f64::INFINITY
                    },
                    0.0,
                ),
                Self::Decimal { value, .. } if value.is_zero() => {
                    (if value.sign_negative() { -0.0 } else { 0.0 }, 0.0)
                }
                _ => {
                    let exact = self.exact_real_rational()?;
                    let converted = BinaryFloat::from_rational(&exact, format, rounding)?;
                    if overflow == OverflowMode::Trap && converted.is_infinite() {
                        return Err(NumericRuntimeError::Overflow);
                    }
                    (converted.to_f64(), 0.0)
                }
            };
            return Ok(if target == NumericType::C64 {
                Self::Complex64(Complex64::new(re as f32, im as f32))
            } else {
                Self::Complex128(Complex128::new(re, im))
            });
        }

        if target.is_interval() {
            match self {
                Self::Interval32(value)
                    if value.is_empty() && target == NumericType::Interval64 =>
                {
                    return Ok(Self::Interval64(
                        Interval64::empty().with_decoration(value.decoration()),
                    ));
                }
                Self::Interval64(value)
                    if value.is_empty() && target == NumericType::Interval32 =>
                {
                    return Ok(Self::Interval32(
                        Interval32::empty().with_decoration(value.decoration()),
                    ));
                }
                _ => {}
            }
            let (lower, upper) = match self {
                Self::Interval32(value) if target == NumericType::Interval64 => {
                    let interval = Interval64::new_with_bounds(
                        f64::from(value.lower()),
                        f64::from(value.upper()),
                        value.lower_open(),
                        value.upper_open(),
                    )?
                    .with_decoration(value.decoration());
                    return Ok(Self::Interval64(interval));
                }
                Self::Interval64(value) if target == NumericType::Interval32 => {
                    let lower = Interval32::enclosing(value.lower())?;
                    let upper = Interval32::enclosing(value.upper())?;
                    let lower_exact =
                        lower.lower() == lower.upper() && f64::from(lower.lower()) == value.lower();
                    let upper_exact =
                        upper.lower() == upper.upper() && f64::from(upper.upper()) == value.upper();
                    let interval = Interval32::new_with_bounds(
                        lower.lower(),
                        upper.upper(),
                        lower_exact && value.lower_open(),
                        upper_exact && value.upper_open(),
                    )?
                    .with_decoration(value.decoration());
                    return Ok(Self::Interval32(interval));
                }
                Self::Float(value) if target == NumericType::Interval64 => {
                    let point = Interval64::point(value.to_f64())?;
                    (point.lower(), point.upper())
                }
                Self::Float(value)
                    if target == NumericType::Interval32
                        && matches!(
                            value.format(),
                            crate::numeric_runtime::float::FloatFormat::F16
                                | crate::numeric_runtime::float::FloatFormat::BF16
                                | crate::numeric_runtime::float::FloatFormat::F32
                        ) =>
                {
                    let point = Interval32::point(value.to_f64() as f32)?;
                    (f64::from(point.lower()), f64::from(point.upper()))
                }
                _ => {
                    let value = approximate()?;
                    let finite_source = !matches!(self, Self::Float(_))
                        && !matches!(
                            self,
                            Self::Decimal { value, .. } if value.is_infinite()
                        );
                    if finite_source && value == f64::INFINITY {
                        return Ok(if target == NumericType::Interval32 {
                            Self::Interval32(Interval32::new(f32::MAX, f32::INFINITY)?)
                        } else {
                            Self::Interval64(Interval64::new(f64::MAX, f64::INFINITY)?)
                        });
                    }
                    if finite_source && value == f64::NEG_INFINITY {
                        return Ok(if target == NumericType::Interval32 {
                            Self::Interval32(Interval32::new(f32::NEG_INFINITY, -f32::MAX)?)
                        } else {
                            Self::Interval64(Interval64::new(f64::NEG_INFINITY, -f64::MAX)?)
                        });
                    }
                    if target == NumericType::Interval32 {
                        let interval = if let Self::Float(value) = self {
                            if value.format() == crate::numeric_runtime::float::FloatFormat::F32 {
                                Interval32::point(value.to_f64() as f32)?
                            } else {
                                Interval32::enclosing(value.to_f64())?
                            }
                        } else {
                            Interval32::enclosing(value)?
                        };
                        return Ok(Self::Interval32(interval));
                    }
                    let interval = if let Self::Float(value) = self {
                        Interval64::point(value.to_f64())?
                    } else {
                        Interval64::enclosing(value)?
                    };
                    return Ok(Self::Interval64(interval));
                }
            };
            return Ok(if target == NumericType::Interval32 {
                let interval = Interval32::new(lower as f32, upper as f32)?;
                let interval = match self {
                    Self::Interval64(value) => interval.with_decoration(value.decoration()),
                    _ => interval,
                };
                Self::Interval32(interval)
            } else {
                let interval = Interval64::new(lower, upper)?;
                let interval = match self {
                    Self::Interval32(value) => interval.with_decoration(value.decoration()),
                    _ => interval,
                };
                Self::Interval64(interval)
            });
        }

        Err(NumericRuntimeError::UnsupportedOperation)
    }

    /// Converts a real-valued numeric value into an explicitly parameterized quantized dtype.
    /// The returned saturation flag must not be discarded by callers that require exact range.
    pub fn quantize_to(
        &self,
        target: NumericType,
        scale: f32,
        zero_point: i16,
        rounding: RoundingMode,
    ) -> Result<QuantizationResult, NumericRuntimeError> {
        let dtype = QuantizedDType::from_numeric_type(target)
            .ok_or(NumericRuntimeError::UnsupportedOperation)?;
        let exact = self.exact_real_rational()?;
        Quantized::quantize_rational(&exact, dtype, scale, zero_point, rounding)
    }

    fn to_string_value(&self) -> Result<String, NumericRuntimeError> {
        Ok(match self {
            Self::Integer { value, .. } => value.to_str_radix(10),
            Self::BigInt(value) => value.to_string(),
            Self::Rational(value) => value.to_string(),
            Self::Decimal { value, .. } => value.to_string(),
            Self::Float(value) => value.to_f64().to_string(),
            Self::Complex64(value) => format_complex(f64::from(value.re), f64::from(value.im)),
            Self::Complex128(value) => format_complex(value.re, value.im),
            Self::Interval32(value) => format_interval(
                f64::from(value.lower()),
                f64::from(value.upper()),
                value.lower_open(),
                value.upper_open(),
                value.decoration(),
                value.is_empty(),
            ),
            Self::Interval64(value) => format_interval(
                value.lower(),
                value.upper(),
                value.lower_open(),
                value.upper_open(),
                value.decoration(),
                value.is_empty(),
            ),
            Self::Quantized(value) => format!(
                "{:?}(raw={}, scale={}, zero_point={}, value={})",
                value.dtype(),
                value.raw(),
                value.scale(),
                value.zero_point(),
                value.dequantize(),
            ),
        })
    }

    fn exact_real_rational(&self) -> Result<Rational, NumericRuntimeError> {
        match self {
            Self::Integer { value, .. } => Ok(Rational::integer(value.clone())),
            Self::BigInt(value) => Ok(Rational::integer(value.as_inner().clone())),
            Self::Rational(value) => Ok(value.clone()),
            Self::Decimal { value, .. } if value.is_finite() => {
                let mut numerator = value.coefficient().clone();
                if value.sign_negative() {
                    numerator = -numerator;
                }
                if value.exponent() >= 0 {
                    numerator *= BigInt::from(10_u8).pow(
                        u32::try_from(value.exponent())
                            .map_err(|_| NumericRuntimeError::InvalidPrecision)?,
                    );
                    Rational::new(numerator, BigInt::one())
                } else {
                    let denominator = BigInt::from(10_u8).pow(
                        u32::try_from(-value.exponent())
                            .map_err(|_| NumericRuntimeError::InvalidPrecision)?,
                    );
                    Rational::new(numerator, denominator)
                }
            }
            Self::Float(value) => rational_from_f64_exact(value.to_f64()),
            Self::Quantized(value) => {
                let scale = rational_from_f64_exact(f64::from(value.scale()))?;
                let centered = Rational::integer(BigInt::from(value.raw() - value.zero_point()));
                Ok(centered.checked_mul(&scale))
            }
            _ => Err(NumericRuntimeError::UnsupportedOperation),
        }
    }

    pub fn abs(
        &self,
        overflow: OverflowMode,
        rounding: RoundingMode,
    ) -> Result<Self, NumericRuntimeError> {
        Ok(match self {
            Self::Integer { ty, value } => {
                let magnitude = if value.is_negative() {
                    apply_overflow(-value, *ty, overflow)?
                } else {
                    value.clone()
                };
                Self::integer(*ty, magnitude)?
            }
            Self::BigInt(value) => Self::BigInt(BigInteger::parse(
                &value.as_inner().abs().to_str_radix(10),
                10,
            )?),
            Self::Rational(value) => Self::Rational(value.abs()),
            Self::Decimal { format, value } => Self::Decimal {
                format: *format,
                value: value.abs(),
            },
            Self::Float(value) => {
                Self::Float(BinaryFloat::from_f64(value.to_f64().abs(), value.format()))
            }
            Self::Complex64(value) => Self::Float(BinaryFloat::from_f64(
                f64::from(value.abs()),
                crate::numeric_runtime::float::FloatFormat::F32,
            )),
            Self::Complex128(value) => Self::Float(BinaryFloat::from_f64(
                value.abs(),
                crate::numeric_runtime::float::FloatFormat::F64,
            )),
            Self::Interval32(value) => {
                if value.is_empty() {
                    Self::Interval32(Interval32::empty())
                } else if value.contains_zero() {
                    let lower_abs = -value.lower();
                    let upper_abs = value.upper();
                    let (upper, upper_open) = if lower_abs > upper_abs {
                        (lower_abs, value.lower_open())
                    } else if upper_abs > lower_abs {
                        (upper_abs, value.upper_open())
                    } else {
                        (lower_abs, value.lower_open() && value.upper_open())
                    };
                    Self::Interval32(
                        Interval32::new_with_bounds(0.0, upper, false, upper_open)?
                            .with_decoration(value.decoration()),
                    )
                } else if value.upper() < 0.0 || (value.upper() == 0.0 && value.upper_open()) {
                    Self::Interval32(
                        Interval32::new_with_bounds(
                            -value.upper(),
                            -value.lower(),
                            value.upper_open(),
                            value.lower_open(),
                        )?
                        .with_decoration(value.decoration()),
                    )
                } else {
                    self.clone()
                }
            }
            Self::Interval64(value) => {
                if value.is_empty() {
                    Self::Interval64(Interval64::empty())
                } else if value.contains_zero() {
                    let lower_abs = -value.lower();
                    let upper_abs = value.upper();
                    let (upper, upper_open) = if lower_abs > upper_abs {
                        (lower_abs, value.lower_open())
                    } else if upper_abs > lower_abs {
                        (upper_abs, value.upper_open())
                    } else {
                        (lower_abs, value.lower_open() && value.upper_open())
                    };
                    Self::Interval64(
                        Interval64::new_with_bounds(0.0, upper, false, upper_open)?
                            .with_decoration(value.decoration()),
                    )
                } else if value.upper() < 0.0 || (value.upper() == 0.0 && value.upper_open()) {
                    Self::Interval64(
                        Interval64::new_with_bounds(
                            -value.upper(),
                            -value.lower(),
                            value.upper_open(),
                            value.lower_open(),
                        )?
                        .with_decoration(value.decoration()),
                    )
                } else {
                    self.clone()
                }
            }
            Self::Quantized(value) => {
                let result = value.checked_abs(rounding)?;
                if result.saturated && overflow != OverflowMode::Saturating {
                    return Err(NumericRuntimeError::Overflow);
                }
                Self::Quantized(result.value)
            }
        })
    }

    pub fn compare(&self, rhs: &Self) -> Result<Option<std::cmp::Ordering>, NumericRuntimeError> {
        use std::cmp::Ordering;
        Ok(match (self, rhs) {
            (Self::Integer { ty: a_ty, value: a }, Self::Integer { ty: b_ty, value: b })
                if a_ty == b_ty =>
            {
                Some(a.cmp(b))
            }
            (Self::BigInt(a), Self::BigInt(b)) => Some(a.cmp_exact(b)),
            (Self::Rational(a), Self::Rational(b)) => Some(a.cmp_exact(b)),
            (
                Self::Decimal {
                    format: a_format,
                    value: a,
                },
                Self::Decimal {
                    format: b_format,
                    value: b,
                },
            ) if a_format == b_format => a.partial_cmp_numeric(b),
            (Self::Float(a), Self::Float(b)) if a.format() == b.format() => {
                a.to_f64().partial_cmp(&b.to_f64())
            }
            (Self::Complex64(a), Self::Complex64(b)) => {
                if a == b {
                    Some(Ordering::Equal)
                } else {
                    None
                }
            }
            (Self::Complex128(a), Self::Complex128(b)) => {
                if a == b {
                    Some(Ordering::Equal)
                } else {
                    None
                }
            }
            (Self::Interval32(a), Self::Interval32(b)) => {
                if a == b {
                    Some(Ordering::Equal)
                } else {
                    None
                }
            }
            (Self::Interval64(a), Self::Interval64(b)) => {
                if a == b {
                    Some(Ordering::Equal)
                } else {
                    None
                }
            }
            (Self::Quantized(a), Self::Quantized(b)) if a.dtype() == b.dtype() => {
                a.dequantize().partial_cmp(&b.dequantize())
            }
            _ => return Err(NumericRuntimeError::UnsupportedOperation),
        })
    }

    pub fn is_finite(&self) -> bool {
        match self {
            Self::Decimal { value, .. } => value.is_finite(),
            Self::Float(value) => value.is_finite(),
            Self::Complex64(value) => value.re.is_finite() && value.im.is_finite(),
            Self::Complex128(value) => value.re.is_finite() && value.im.is_finite(),
            Self::Interval32(value) => value.is_finite(),
            Self::Interval64(value) => value.is_finite(),
            Self::Quantized(_) | Self::Integer { .. } | Self::BigInt(_) | Self::Rational(_) => true,
        }
    }

    /// Conservative storage-size estimate used by bounded interpreters.
    pub fn estimated_bits(&self) -> u64 {
        match self {
            Self::Integer { value, .. } => value.bits(),
            Self::BigInt(value) => value.as_inner().bits(),
            Self::Rational(value) => value
                .numerator()
                .bits()
                .saturating_add(value.denominator().bits()),
            Self::Decimal { value, .. } => value.coefficient().bits().saturating_add(64),
            Self::Float(_) => 64,
            Self::Complex64(_) => 64,
            Self::Complex128(_) => 128,
            Self::Interval32(_) => 64,
            Self::Interval64(_) => 128,
            Self::Quantized(_) => 32,
        }
    }

    pub fn numeric_type(&self) -> NumericType {
        match self {
            Self::Integer { ty, .. } => *ty,
            Self::BigInt(_) => NumericType::BigInt,
            Self::Rational(_) => NumericType::Rational,
            Self::Decimal {
                format: DecimalFormat::Decimal32,
                ..
            } => NumericType::Decimal32,
            Self::Decimal {
                format: DecimalFormat::Decimal64,
                ..
            } => NumericType::Decimal64,
            Self::Float(value) => match value.format() {
                crate::numeric_runtime::float::FloatFormat::F16 => NumericType::F16,
                crate::numeric_runtime::float::FloatFormat::BF16 => NumericType::BF16,
                crate::numeric_runtime::float::FloatFormat::F32 => NumericType::F32,
                crate::numeric_runtime::float::FloatFormat::F64 => NumericType::F64,
            },
            Self::Complex64(_) => NumericType::C64,
            Self::Complex128(_) => NumericType::C128,
            Self::Interval32(_) => NumericType::Interval32,
            Self::Interval64(_) => NumericType::Interval64,
            Self::Quantized(value) => match value.dtype() {
                QuantizedDType::QInt4 => NumericType::QInt4,
                QuantizedDType::QInt8 => NumericType::QInt8,
                QuantizedDType::QUInt8 => NumericType::QUInt8,
            },
        }
    }
}

fn round_rational_to_integer(
    value: &Rational,
    rounding: RoundingMode,
) -> Result<BigInt, NumericRuntimeError> {
    let numerator = value.numerator();
    let denominator = value.denominator();
    let (quotient, remainder) = numerator.div_rem(denominator);
    if remainder.is_zero() {
        return Ok(quotient);
    }
    let negative = numerator.is_negative();
    let direction = if negative { -1_i8 } else { 1_i8 };
    let adjust = match rounding {
        RoundingMode::TowardZero => false,
        RoundingMode::TowardPositive => !negative,
        RoundingMode::TowardNegative => negative,
        RoundingMode::TiesAway | RoundingMode::TiesToEven => {
            let doubled = remainder.abs() << 1_usize;
            match doubled.cmp(denominator) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Less => false,
                std::cmp::Ordering::Equal => {
                    rounding == RoundingMode::TiesAway || quotient.is_odd()
                }
            }
        }
        RoundingMode::Outward => return Err(NumericRuntimeError::UnsupportedOperation),
    };
    Ok(if adjust {
        quotient + BigInt::from(direction)
    } else {
        quotient
    })
}

fn numeric_is_nan(value: &NumericValue) -> bool {
    match value {
        NumericValue::Float(value) => value.to_f64().is_nan(),
        NumericValue::Complex64(value) => value.re.is_nan() || value.im.is_nan(),
        NumericValue::Complex128(value) => value.re.is_nan() || value.im.is_nan(),
        _ => false,
    }
}

fn numeric_is_negative(value: &NumericValue) -> bool {
    match value {
        NumericValue::Integer { value, .. } => value.is_negative(),
        NumericValue::BigInt(value) => value.signum() < 0,
        NumericValue::Rational(value) => value.numerator().is_negative(),
        NumericValue::Decimal { value, .. } => {
            value.is_finite() && value.sign_negative() && !value.is_zero()
        }
        NumericValue::Float(value) => value.to_f64() < 0.0,
        NumericValue::Quantized(value) => value.dequantize() < 0.0,
        NumericValue::Complex64(_)
        | NumericValue::Complex128(_)
        | NumericValue::Interval32(_)
        | NumericValue::Interval64(_) => false,
    }
}

fn numeric_is_zero(value: &NumericValue) -> bool {
    match value {
        NumericValue::Integer { value, .. } => value.is_zero(),
        NumericValue::BigInt(value) => value.is_zero(),
        NumericValue::Rational(value) => value.is_zero(),
        NumericValue::Decimal { value, .. } => value.is_zero(),
        NumericValue::Float(value) => value.to_f64() == 0.0,
        NumericValue::Complex64(value) => value.re == 0.0 && value.im == 0.0,
        NumericValue::Complex128(value) => value.re == 0.0 && value.im == 0.0,
        NumericValue::Quantized(value) => value.dequantize() == 0.0,
        NumericValue::Interval32(value) => {
            !value.is_empty() && value.lower() == 0.0 && value.upper() == 0.0
        }
        NumericValue::Interval64(value) => {
            !value.is_empty() && value.lower() == 0.0 && value.upper() == 0.0
        }
    }
}

fn numeric_has_infinity(value: &NumericValue) -> bool {
    match value {
        NumericValue::Float(value) => value.to_f64().is_infinite(),
        NumericValue::Complex64(value) => value.re.is_infinite() || value.im.is_infinite(),
        NumericValue::Complex128(value) => value.re.is_infinite() || value.im.is_infinite(),
        _ => false,
    }
}

fn numeric_is_subnormal(value: &NumericValue) -> bool {
    let subnormal = |value: f64, min_normal: f64| value != 0.0 && value.abs() < min_normal;
    match value {
        NumericValue::Float(value) => {
            let min_normal = match value.format() {
                crate::numeric_runtime::float::FloatFormat::F16 => 2.0_f64.powi(-14),
                crate::numeric_runtime::float::FloatFormat::BF16
                | crate::numeric_runtime::float::FloatFormat::F32 => 2.0_f64.powi(-126),
                crate::numeric_runtime::float::FloatFormat::F64 => 2.0_f64.powi(-1022),
            };
            subnormal(value.to_f64(), min_normal)
        }
        NumericValue::Complex64(value) => {
            subnormal(f64::from(value.re), 2.0_f64.powi(-126))
                || subnormal(f64::from(value.im), 2.0_f64.powi(-126))
        }
        NumericValue::Complex128(value) => {
            subnormal(value.re, 2.0_f64.powi(-1022)) || subnormal(value.im, 2.0_f64.powi(-1022))
        }
        _ => false,
    }
}

fn decimal_context(
    format: DecimalFormat,
    rounding: RoundingMode,
) -> Result<DecimalContext, NumericRuntimeError> {
    let rounding = match rounding {
        RoundingMode::TiesToEven => DecimalRounding::TiesToEven,
        RoundingMode::TiesAway => DecimalRounding::TiesAway,
        RoundingMode::TowardZero => DecimalRounding::TowardZero,
        RoundingMode::TowardPositive => DecimalRounding::TowardPositive,
        RoundingMode::TowardNegative => DecimalRounding::TowardNegative,
        RoundingMode::Outward => return Err(NumericRuntimeError::UnsupportedOperation),
    };
    let mut context = match format {
        DecimalFormat::Decimal32 => DecimalContext::decimal32(),
        DecimalFormat::Decimal64 => DecimalContext::decimal64(),
    };
    context.rounding = rounding;
    Ok(context)
}

fn exact_complex_components(
    value: &NumericValue,
) -> Result<(Rational, Rational), NumericRuntimeError> {
    match value {
        NumericValue::Complex64(value) => Ok((
            rational_from_f64_exact(f64::from(value.re))?,
            rational_from_f64_exact(f64::from(value.im))?,
        )),
        NumericValue::Complex128(value) => Ok((
            rational_from_f64_exact(value.re)?,
            rational_from_f64_exact(value.im)?,
        )),
        _ => Ok((value.exact_real_rational()?, Rational::integer(0))),
    }
}

fn format_complex(real: f64, imaginary: f64) -> String {
    if imaginary.is_sign_negative() {
        format!("{real} - {}i", imaginary.abs())
    } else {
        format!("{real} + {imaginary}i")
    }
}

fn format_interval(
    lower: f64,
    upper: f64,
    lower_open: bool,
    upper_open: bool,
    decoration: super::interval::Decoration,
    empty: bool,
) -> String {
    if empty {
        format!("∅_{decoration:?}")
    } else {
        let left = if lower_open { "(" } else { "[" };
        let right = if upper_open { ")" } else { "]" };
        format!("{left}{lower}, {upper}{right}_{decoration:?}")
    }
}

fn binary_float_with_rounding(
    left: BinaryFloat,
    right: BinaryFloat,
    operation: FloatOperation,
    rounding: RoundingMode,
) -> Result<BinaryFloat, NumericRuntimeError> {
    if !left.is_finite() || !right.is_finite() {
        return left.binary(right, operation);
    }
    if rounding == RoundingMode::TiesToEven
        && matches!(
            operation,
            FloatOperation::Add
                | FloatOperation::Subtract
                | FloatOperation::Multiply
                | FloatOperation::Divide
        )
    {
        return left.binary(right, operation);
    }

    let left_exact = rational_from_f64_exact(left.to_f64())?;
    let right_exact = rational_from_f64_exact(right.to_f64())?;
    let exact = match operation {
        FloatOperation::Add => left_exact.checked_add(&right_exact),
        FloatOperation::Subtract => left_exact.checked_sub(&right_exact),
        FloatOperation::Multiply => left_exact.checked_mul(&right_exact),
        FloatOperation::Divide => match left_exact.checked_div(&right_exact) {
            Ok(value) => value,
            Err(NumericRuntimeError::DivisionByZero) => return left.binary(right, operation),
            Err(error) => return Err(error),
        },
        FloatOperation::Remainder => {
            if right_exact.is_zero() {
                return left.binary(right, operation);
            }
            let quotient = left_exact.checked_div(&right_exact)?.trunc();
            left_exact.checked_sub(&right_exact.checked_mul(&Rational::integer(quotient)))
        }
        FloatOperation::EuclideanRemainder => {
            if right_exact.is_zero() {
                return left.binary(right, operation);
            }
            let divisor = right_exact.abs();
            let quotient = left_exact.checked_div(&divisor)?.floor();
            left_exact.checked_sub(&divisor.checked_mul(&Rational::integer(quotient)))
        }
        FloatOperation::FloorDivide => {
            if right_exact.is_zero() {
                return left.binary(right, operation);
            }
            Rational::integer(left_exact.checked_div(&right_exact)?.floor())
        }
        FloatOperation::Power => {
            if !right_exact.is_integer() {
                if rounding == RoundingMode::TiesToEven {
                    return left.binary(right, operation);
                }
                return Err(NumericRuntimeError::UnsupportedOperation);
            }
            let exponent = right_exact
                .numerator()
                .to_i32()
                .ok_or(NumericRuntimeError::InvalidPrecision)?;
            if exponent.unsigned_abs() > 1_024 {
                if rounding == RoundingMode::TiesToEven {
                    return left.binary(right, operation);
                }
                return Err(NumericRuntimeError::UnsupportedOperation);
            }
            match left_exact.checked_pow(exponent) {
                Ok(value) => value,
                Err(NumericRuntimeError::DivisionByZero) => return left.binary(right, operation),
                Err(error) => return Err(error),
            }
        }
    };

    if exact.is_zero() {
        let left_value = left.to_f64();
        let right_value = right.to_f64();
        if matches!(operation, FloatOperation::Add | FloatOperation::Subtract) {
            if left_value == 0.0 && right_value == 0.0 {
                let right_sign =
                    right_value.is_sign_negative() ^ (operation == FloatOperation::Subtract);
                let both_negative = left_value.is_sign_negative() && right_sign;
                let opposite_signs = left_value.is_sign_negative() != right_sign;
                let negative =
                    both_negative || (opposite_signs && rounding == RoundingMode::TowardNegative);
                return Ok(BinaryFloat::from_f64(
                    if negative { -0.0 } else { 0.0 },
                    left.format(),
                ));
            }
            if left_value != 0.0 && right_value != 0.0 {
                let zero = if rounding == RoundingMode::TowardNegative {
                    -0.0
                } else {
                    0.0
                };
                return Ok(BinaryFloat::from_f64(zero, left.format()));
            }
        }
        let negative = match operation {
            FloatOperation::Multiply | FloatOperation::Divide => {
                left_value.is_sign_negative() ^ right_value.is_sign_negative()
            }
            FloatOperation::Remainder => left_value.is_sign_negative(),
            FloatOperation::EuclideanRemainder => false,
            FloatOperation::Add
            | FloatOperation::Subtract
            | FloatOperation::FloorDivide
            | FloatOperation::Power => {
                return left.binary(right, operation);
            }
        };
        return Ok(BinaryFloat::from_f64(
            if negative { -0.0 } else { 0.0 },
            left.format(),
        ));
    }

    BinaryFloat::from_rational(&exact, left.format(), rounding)
}

fn operation_is_inexact(
    left: &NumericValue,
    right: &NumericValue,
    actual: &NumericValue,
    operator: NumericOperator,
) -> Result<bool, NumericRuntimeError> {
    let (a, b) = exact_complex_components(left)?;
    let (c, d) = exact_complex_components(right)?;
    let expected = match operator {
        NumericOperator::Add => (a.checked_add(&c), b.checked_add(&d)),
        NumericOperator::Subtract => (a.checked_sub(&c), b.checked_sub(&d)),
        NumericOperator::Multiply => (
            a.checked_mul(&c).checked_sub(&b.checked_mul(&d)),
            a.checked_mul(&d).checked_add(&b.checked_mul(&c)),
        ),
        NumericOperator::Divide => {
            let denominator = c.checked_mul(&c).checked_add(&d.checked_mul(&d));
            if denominator.is_zero() {
                return Err(NumericRuntimeError::DivisionByZero);
            }
            (
                a.checked_mul(&c)
                    .checked_add(&b.checked_mul(&d))
                    .checked_div(&denominator)?,
                b.checked_mul(&c)
                    .checked_sub(&a.checked_mul(&d))
                    .checked_div(&denominator)?,
            )
        }
        NumericOperator::FloorDivide if b.is_zero() && d.is_zero() => (
            Rational::integer(a.checked_div(&c)?.floor()),
            Rational::integer(0),
        ),
        NumericOperator::Remainder if b.is_zero() && d.is_zero() => {
            let quotient = a.checked_div(&c)?.trunc();
            (
                a.checked_sub(&c.checked_mul(&Rational::integer(quotient))),
                Rational::integer(0),
            )
        }
        NumericOperator::EuclideanRemainder if b.is_zero() && d.is_zero() => {
            let divisor = c.abs();
            let quotient = a.checked_div(&divisor)?.floor();
            (
                a.checked_sub(&divisor.checked_mul(&Rational::integer(quotient))),
                Rational::integer(0),
            )
        }
        NumericOperator::Power if b.is_zero() && d.is_zero() && c.is_integer() => {
            let exponent = c
                .numerator()
                .to_i32()
                .ok_or(NumericRuntimeError::InvalidPrecision)?;
            (a.checked_pow(exponent)?, Rational::integer(0))
        }
        _ => return Err(NumericRuntimeError::UnsupportedOperation),
    };
    let actual = exact_complex_components(actual)?;
    Ok(expected.0 != actual.0 || expected.1 != actual.1)
}

fn rational_from_f64_exact(value: f64) -> Result<Rational, NumericRuntimeError> {
    if !value.is_finite() {
        return Err(NumericRuntimeError::NonFinite);
    }
    let bits = value.to_bits();
    let negative = bits >> 63 != 0;
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & 0x000f_ffff_ffff_ffff;
    let (significand, binary_exponent) = if exponent == 0 {
        (fraction, -1074)
    } else {
        ((1_u64 << 52) | fraction, exponent - 1023 - 52)
    };
    let mut numerator = BigInt::from(significand);
    if negative {
        numerator = -numerator;
    }
    if binary_exponent >= 0 {
        numerator <<= binary_exponent as usize;
        Rational::new(numerator, BigInt::one())
    } else {
        let denominator = BigInt::one() << (-binary_exponent) as usize;
        Rational::new(numerator, denominator)
    }
}

fn enforce_error_bounds(
    left: &NumericValue,
    right: &NumericValue,
    actual: &NumericValue,
    operator: NumericOperator,
    contract: NumericContract,
) -> Result<(), NumericRuntimeError> {
    let (a, b) = exact_complex_components(left)?;
    let (c, d) = exact_complex_components(right)?;
    let expected = match operator {
        NumericOperator::Add => (a.checked_add(&c), b.checked_add(&d)),
        NumericOperator::Subtract => (a.checked_sub(&c), b.checked_sub(&d)),
        NumericOperator::Multiply => (
            a.checked_mul(&c).checked_sub(&b.checked_mul(&d)),
            a.checked_mul(&d).checked_add(&b.checked_mul(&c)),
        ),
        NumericOperator::Divide => {
            let denominator = c.checked_mul(&c).checked_add(&d.checked_mul(&d));
            if denominator.is_zero() {
                return Err(NumericRuntimeError::DivisionByZero);
            }
            (
                a.checked_mul(&c)
                    .checked_add(&b.checked_mul(&d))
                    .checked_div(&denominator)?,
                b.checked_mul(&c)
                    .checked_sub(&a.checked_mul(&d))
                    .checked_div(&denominator)?,
            )
        }
        NumericOperator::FloorDivide
        | NumericOperator::Remainder
        | NumericOperator::EuclideanRemainder
        | NumericOperator::Power
            if b.is_zero() && d.is_zero() =>
        {
            let real = match operator {
                NumericOperator::FloorDivide => Rational::integer(a.checked_div(&c)?.floor()),
                NumericOperator::Remainder => {
                    if c.is_zero() {
                        return Err(NumericRuntimeError::DivisionByZero);
                    }
                    if contract.division == crate::numeric::DivisionMode::Euclidean {
                        let divisor = c.abs();
                        let quotient = a.checked_div(&divisor)?.floor();
                        a.checked_sub(&divisor.checked_mul(&Rational::integer(quotient)))
                    } else {
                        let quotient = a.checked_div(&c)?.trunc();
                        a.checked_sub(&c.checked_mul(&Rational::integer(quotient)))
                    }
                }
                NumericOperator::EuclideanRemainder => {
                    if c.is_zero() {
                        return Err(NumericRuntimeError::DivisionByZero);
                    }
                    let divisor = c.abs();
                    let quotient = a.checked_div(&divisor)?.floor();
                    a.checked_sub(&divisor.checked_mul(&Rational::integer(quotient)))
                }
                NumericOperator::Power => {
                    if !c.is_integer() {
                        return Err(NumericRuntimeError::UnsupportedOperation);
                    }
                    let exponent = c
                        .numerator()
                        .to_i32()
                        .ok_or(NumericRuntimeError::InvalidPrecision)?;
                    a.checked_pow(exponent)?
                }
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            };
            (real, Rational::integer(0))
        }
        _ => return Err(NumericRuntimeError::UnsupportedOperation),
    };
    enforce_exact_error_bounds(expected, actual, contract)
}

fn enforce_exact_error_bounds(
    expected: (Rational, Rational),
    actual: &NumericValue,
    contract: NumericContract,
) -> Result<(), NumericRuntimeError> {
    let (actual_re, actual_im) = exact_complex_components(actual)?;
    let error_re = actual_re.checked_sub(&expected.0);
    let error_im = actual_im.checked_sub(&expected.1);
    let error_squared = error_re
        .checked_mul(&error_re)
        .checked_add(&error_im.checked_mul(&error_im));
    let expected_squared = expected
        .0
        .checked_mul(&expected.0)
        .checked_add(&expected.1.checked_mul(&expected.1));

    if let Some(tolerance) = contract.absolute_error {
        let maximum = Rational::new(
            BigInt::from(tolerance.numerator()),
            BigInt::from(tolerance.denominator()),
        )?;
        let maximum_squared = maximum.checked_mul(&maximum);
        if error_squared.cmp_exact(&maximum_squared).is_gt() {
            return Err(NumericRuntimeError::ErrorBoundExceeded);
        }
    }

    if let Some(tolerance) = contract.relative_error {
        if expected_squared.is_zero() {
            if !error_squared.is_zero() {
                return Err(NumericRuntimeError::ErrorBoundExceeded);
            }
        } else {
            let maximum = Rational::new(
                BigInt::from(tolerance.numerator()),
                BigInt::from(tolerance.denominator()),
            )?;
            let maximum_squared = maximum.checked_mul(&maximum).checked_mul(&expected_squared);
            if error_squared.cmp_exact(&maximum_squared).is_gt() {
                return Err(NumericRuntimeError::ErrorBoundExceeded);
            }
        }
    }
    Ok(())
}

fn interval32_exponent(value: Interval32) -> Result<i32, NumericRuntimeError> {
    let exponent = f64::from(value.lower());
    if value.is_empty()
        || value.lower() != value.upper()
        || !exponent.is_finite()
        || exponent.fract() != 0.0
        || exponent < f64::from(i32::MIN)
        || exponent > f64::from(i32::MAX)
    {
        return Err(NumericRuntimeError::InvalidPrecision);
    }
    Ok(exponent as i32)
}

fn interval64_exponent(value: Interval64) -> Result<i32, NumericRuntimeError> {
    let exponent = value.lower();
    if value.is_empty()
        || value.lower() != value.upper()
        || !exponent.is_finite()
        || exponent.fract() != 0.0
        || exponent < f64::from(i32::MIN)
        || exponent > f64::from(i32::MAX)
    {
        return Err(NumericRuntimeError::InvalidPrecision);
    }
    Ok(exponent as i32)
}

pub(crate) fn integer_value_in_range(
    value: &NumericValue,
    ty: NumericType,
    range: crate::numeric::IntegerRange,
) -> bool {
    let NumericValue::Integer {
        ty: value_type,
        value,
    } = value
    else {
        return false;
    };
    if *value_type != ty {
        return false;
    }
    if ty.is_signed_integer() {
        let (Some(minimum), Some(maximum), Some(value)) = (
            range.minimum.as_signed(),
            range.maximum.as_signed(),
            value.to_i128(),
        ) else {
            return false;
        };
        value >= minimum && value <= maximum
    } else {
        let (Some(minimum), Some(maximum), Some(value)) = (
            range.minimum.as_unsigned(),
            range.maximum.as_unsigned(),
            value.to_u128(),
        ) else {
            return false;
        };
        value >= minimum && value <= maximum
    }
}

fn decimal_to_f64(value: &DecimalValue) -> Result<f64, NumericRuntimeError> {
    if value.is_nan() {
        return Ok(f64::NAN);
    }
    if value.is_infinite() {
        return Ok(if value.sign_negative() {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        });
    }
    value
        .to_string()
        .parse::<f64>()
        .map_err(|_| NumericRuntimeError::Overflow)
}

fn integer_operation(
    left: &BigInt,
    right: &BigInt,
    operator: NumericOperator,
    division: crate::numeric::DivisionMode,
) -> Result<BigInt, NumericRuntimeError> {
    Ok(match operator {
        NumericOperator::Add => left + right,
        NumericOperator::Subtract => left - right,
        NumericOperator::Multiply => left * right,
        NumericOperator::FloorDivide => {
            if right.is_zero() {
                return Err(NumericRuntimeError::DivisionByZero);
            }
            left.div_floor(right)
        }
        NumericOperator::Divide => {
            if right.is_zero() {
                return Err(NumericRuntimeError::DivisionByZero);
            }
            match division {
                crate::numeric::DivisionMode::Truncating => left / right,
                crate::numeric::DivisionMode::Euclidean => {
                    let remainder = left.mod_floor(&right.abs());
                    (left - remainder) / right
                }
                crate::numeric::DivisionMode::Exact => {
                    let (quotient, remainder) = left.div_rem(right);
                    if !remainder.is_zero() {
                        return Err(NumericRuntimeError::InexactDivision);
                    }
                    quotient
                }
                _ => return Err(NumericRuntimeError::UnsupportedOperation),
            }
        }
        NumericOperator::Remainder | NumericOperator::EuclideanRemainder => {
            if right.is_zero() {
                return Err(NumericRuntimeError::DivisionByZero);
            }
            if operator == NumericOperator::EuclideanRemainder
                || division == crate::numeric::DivisionMode::Euclidean
            {
                left.mod_floor(&right.abs())
            } else {
                left % right
            }
        }
        NumericOperator::Power => {
            let exponent = right
                .to_u32()
                .filter(|value| *value <= 1_000_000)
                .ok_or(NumericRuntimeError::InvalidPrecision)?;
            left.pow(exponent)
        }
        NumericOperator::BitAnd => left & right,
        NumericOperator::BitOr => left | right,
        NumericOperator::BitXor => left ^ right,
        NumericOperator::ShiftLeft | NumericOperator::ShiftRight => {
            let shift = right
                .to_usize()
                .ok_or(NumericRuntimeError::InvalidPrecision)?;
            if shift > 1_000_000 {
                return Err(NumericRuntimeError::InvalidPrecision);
            }
            if operator == NumericOperator::ShiftLeft {
                left << shift
            } else {
                left >> shift
            }
        }
    })
}

fn apply_overflow(
    value: BigInt,
    ty: NumericType,
    mode: OverflowMode,
) -> Result<BigInt, NumericRuntimeError> {
    let bits = ty
        .integer_bits()
        .ok_or(NumericRuntimeError::UnsupportedOperation)?;
    let signed = ty.is_signed_integer();
    let (minimum, maximum) = crate::numeric::integer_bounds(bits, signed)
        .ok_or(NumericRuntimeError::UnsupportedOperation)?;
    let minimum = BigInt::from(minimum);
    let maximum = BigInt::from(maximum);
    if value >= minimum && value <= maximum {
        return Ok(value);
    }
    match mode {
        OverflowMode::Checked | OverflowMode::Trap => Err(NumericRuntimeError::Overflow),
        OverflowMode::Saturating => Ok(value.max(minimum).min(maximum)),
        OverflowMode::Wrapping => {
            let modulus = BigInt::one() << usize::from(bits);
            let mut wrapped = value.mod_floor(&modulus);
            if signed {
                let sign_bit = BigInt::one() << usize::from(bits - 1);
                if wrapped >= sign_bit {
                    wrapped -= modulus;
                }
            }
            Ok(wrapped)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contract(ty: NumericType) -> NumericContract {
        NumericContract::checked(ty)
    }

    #[test]
    fn absolute_value_obeys_each_numeric_domain() {
        let minimum = NumericValue::integer(NumericType::I8, BigInt::from(-128)).unwrap();
        assert_eq!(
            minimum.abs(OverflowMode::Checked, RoundingMode::TiesToEven),
            Err(NumericRuntimeError::Overflow)
        );
        assert_eq!(
            minimum.abs(OverflowMode::Saturating, RoundingMode::TiesToEven),
            Ok(NumericValue::Integer {
                ty: NumericType::I8,
                value: BigInt::from(127),
            })
        );
        let rational = NumericValue::Rational(Rational::new(-3, 2).unwrap());
        assert_eq!(
            rational.abs(OverflowMode::Checked, RoundingMode::TiesToEven),
            Ok(NumericValue::Rational(Rational::new(3, 2).unwrap()))
        );
        let complex = NumericValue::Complex128(Complex128::new(3.0, 4.0));
        let magnitude = complex
            .abs(OverflowMode::Checked, RoundingMode::TiesToEven)
            .unwrap();
        let NumericValue::Float(magnitude) = magnitude else {
            panic!("expected real magnitude");
        };
        assert_eq!(magnitude.to_f64(), 5.0);
    }

    #[test]
    fn fixed_integer_arithmetic_matches_bigint_reference_for_small_domains() {
        let types = [
            NumericType::I8,
            NumericType::I16,
            NumericType::I32,
            NumericType::I64,
            NumericType::I128,
            NumericType::U8,
            NumericType::U16,
            NumericType::U32,
            NumericType::U64,
            NumericType::U128,
        ];
        for ty in types {
            let (minimum, maximum) = crate::numeric::integer_bounds(
                ty.integer_bits().expect("fixed-width integer"),
                ty.is_signed_integer(),
            )
            .expect("integer bounds");
            let minimum = BigInt::from(minimum);
            let maximum = BigInt::from(maximum);
            let samples: Vec<i128> = if ty.is_signed_integer() {
                (-7..=7).collect()
            } else {
                (0..=7).collect()
            };
            for left in &samples {
                for right in &samples {
                    let left_value = NumericValue::integer(ty, BigInt::from(*left)).unwrap();
                    let right_value = NumericValue::integer(ty, BigInt::from(*right)).unwrap();
                    let expected = [
                        (
                            NumericOperator::Add,
                            BigInt::from(*left) + BigInt::from(*right),
                        ),
                        (
                            NumericOperator::Subtract,
                            BigInt::from(*left) - BigInt::from(*right),
                        ),
                        (
                            NumericOperator::Multiply,
                            BigInt::from(*left) * BigInt::from(*right),
                        ),
                    ];
                    for (operator, expected) in expected {
                        let expected_overflow = expected < minimum || expected > maximum;
                        let actual = left_value.binary_with_status(
                            &right_value,
                            operator,
                            contract(ty),
                        );
                        if expected_overflow {
                            assert_eq!(
                                actual,
                                Err(NumericRuntimeError::Overflow),
                                "{ty:?}: {left} {operator:?} {right}"
                            );
                            continue;
                        }
                        let (actual, status) = actual.unwrap_or_else(|error| {
                            panic!("{ty:?}: {left} {operator:?} {right}: {error:?}")
                        });
                        assert_eq!(
                            actual,
                            NumericValue::integer(ty, expected).unwrap(),
                            "{ty:?}: {left} {operator:?} {right}"
                        );
                        assert!(!status.overflow, "{ty:?}: {left} {operator:?} {right}");
                    }
                }
            }
        }
    }

    #[test]
    fn integer_range_contract_is_enforced_for_runtime_operands() {
        let mut bounded = contract(NumericType::I8);
        bounded.integer_range = Some(crate::numeric::IntegerRange::signed(0, 10));
        let four = NumericValue::integer(NumericType::I8, BigInt::from(4)).unwrap();
        let five = NumericValue::integer(NumericType::I8, BigInt::from(5)).unwrap();
        assert!(four.binary(&five, NumericOperator::Add, bounded).is_ok());
        let eleven = NumericValue::integer(NumericType::I8, BigInt::from(11)).unwrap();
        assert_eq!(
            eleven.binary(&five, NumericOperator::Add, bounded),
            Err(NumericRuntimeError::InvalidContract)
        );
        let eight = NumericValue::integer(NumericType::I8, BigInt::from(8)).unwrap();
        assert_eq!(
            eight.binary(&five, NumericOperator::Add, bounded),
            Err(NumericRuntimeError::InvalidContract)
        );
    }

    #[test]
    fn fixed_integer_overflow_policies_are_applied() {
        let max = NumericValue::integer(NumericType::I8, BigInt::from(127)).unwrap();
        let one = NumericValue::integer(NumericType::I8, BigInt::one()).unwrap();
        assert_eq!(
            max.binary(&one, NumericOperator::Add, contract(NumericType::I8)),
            Err(NumericRuntimeError::Overflow)
        );
        let mut wrapping = contract(NumericType::I8);
        wrapping.overflow = OverflowMode::Wrapping;
        assert_eq!(
            max.binary(&one, NumericOperator::Add, wrapping),
            Ok(NumericValue::Integer {
                ty: NumericType::I8,
                value: BigInt::from(-128)
            })
        );
        let mut saturating = contract(NumericType::I8);
        saturating.overflow = OverflowMode::Saturating;
        assert_eq!(max.binary(&one, NumericOperator::Add, saturating), Ok(max));

        let a = NumericValue::integer(NumericType::I8, BigInt::from(100)).unwrap();
        let b = NumericValue::integer(NumericType::I8, BigInt::from(100)).unwrap();
        let mut widened_saturating = contract(NumericType::I8);
        widened_saturating.accumulation_type = NumericType::I16;
        widened_saturating.overflow = OverflowMode::Saturating;
        assert_eq!(
            a.binary(&b, NumericOperator::Add, widened_saturating),
            Ok(NumericValue::Integer {
                ty: NumericType::I8,
                value: BigInt::from(127),
            })
        );
    }

    #[test]
    fn integer_accumulation_and_result_widths_follow_contract() {
        let left = NumericValue::integer(NumericType::I8, BigInt::from(100)).unwrap();
        let right = NumericValue::integer(NumericType::I8, BigInt::from(100)).unwrap();
        let mut wide = NumericContract::checked(NumericType::I8);
        wide.accumulation_type = NumericType::I16;
        wide.result_type = NumericType::I16;
        assert_eq!(
            left.binary(&right, NumericOperator::Add, wide),
            Ok(NumericValue::Integer {
                ty: NumericType::I16,
                value: BigInt::from(200),
            })
        );
        let mut arbitrary = NumericContract::checked(NumericType::I8);
        arbitrary.accumulation_type = NumericType::BigInt;
        arbitrary.result_type = NumericType::BigInt;
        assert_eq!(
            left.binary(&right, NumericOperator::Add, arbitrary),
            Ok(NumericValue::BigInt(BigInteger::from(200_i128)))
        );
    }

    #[test]
    fn numeric_accumulation_contract_selects_real_execution_precision() {
        let one = NumericValue::Float(BinaryFloat::from_f64(
            1.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let epsilon = NumericValue::Float(BinaryFloat::from_f64(
            2.0_f64.powi(-24),
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let mut wide = contract(NumericType::F32);
        wide.accumulation_type = NumericType::F64;
        wide.result_type = NumericType::F64;
        let result = one.binary(&epsilon, NumericOperator::Add, wide).unwrap();
        let NumericValue::Float(result) = result else {
            panic!("expected floating result");
        };
        assert_eq!(
            result.format(),
            crate::numeric_runtime::float::FloatFormat::F64
        );
        assert_eq!(result.to_f64(), 1.0 + 2.0_f64.powi(-24));

        let a = NumericValue::integer(NumericType::I8, BigInt::from(100)).unwrap();
        let b = NumericValue::integer(NumericType::I8, BigInt::from(100)).unwrap();
        let mut decimal_accumulator = contract(NumericType::I8);
        decimal_accumulator.accumulation_type = NumericType::Decimal32;
        decimal_accumulator.result_type = NumericType::Decimal32;
        decimal_accumulator.division = crate::numeric::DivisionMode::Rounded;
        let result = a
            .binary(&b, NumericOperator::Add, decimal_accumulator)
            .unwrap();
        let NumericValue::Decimal { value, .. } = result else {
            panic!("expected decimal result");
        };
        assert_eq!(value.to_string(), "200");
    }

    #[test]
    fn integer_operands_divide_in_the_declared_exact_or_decimal_domain() {
        let one = NumericValue::integer(NumericType::I8, BigInt::from(1)).unwrap();
        let two = NumericValue::integer(NumericType::I8, BigInt::from(2)).unwrap();

        let mut rational = contract(NumericType::I8);
        rational.accumulation_type = NumericType::Rational;
        rational.result_type = NumericType::Rational;
        rational.division = crate::numeric::DivisionMode::Exact;
        assert_eq!(
            one.binary(&two, NumericOperator::Divide, rational),
            Ok(NumericValue::Rational(Rational::new(1, 2).unwrap()))
        );

        let mut decimal = contract(NumericType::I8);
        decimal.accumulation_type = NumericType::Decimal32;
        decimal.result_type = NumericType::Decimal32;
        decimal.division = crate::numeric::DivisionMode::Rounded;
        let result = one.binary(&two, NumericOperator::Divide, decimal).unwrap();
        let NumericValue::Decimal { value, .. } = result else {
            panic!("expected decimal result");
        };
        assert_eq!(value.to_string(), "0.5000000");
    }

    #[test]
    fn runtime_enforces_finiteness_and_contract_type() {
        let infinity = NumericValue::Float(BinaryFloat::from_f64(
            f64::INFINITY,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let one = NumericValue::Float(BinaryFloat::from_f64(
            1.0,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let mut finite = NumericContract::checked(NumericType::F64);
        finite.require_finite = true;
        assert_eq!(
            infinity.binary(&one, NumericOperator::Add, finite),
            Err(NumericRuntimeError::NonFinite)
        );
        assert_eq!(
            one.binary(&one, NumericOperator::Add, contract(NumericType::F32)),
            Err(NumericRuntimeError::UnsupportedOperation)
        );
    }

    #[test]
    fn big_integer_and_rational_operators_execute() {
        let big = NumericValue::BigInt(BigInteger::from(1_i128).checked_pow(200));
        let two = NumericValue::BigInt(BigInteger::from(2_i128));
        let result = big
            .binary(
                &two,
                NumericOperator::Multiply,
                contract(NumericType::BigInt),
            )
            .unwrap();
        assert_eq!(result.numeric_type(), NumericType::BigInt);

        let half = NumericValue::Rational(Rational::new(1, 2).unwrap());
        let third = NumericValue::Rational(Rational::new(1, 3).unwrap());
        let sum = half
            .binary(
                &third,
                NumericOperator::Add,
                contract(NumericType::Rational),
            )
            .unwrap();
        assert_eq!(sum, NumericValue::Rational(Rational::new(5, 6).unwrap()));
    }

    #[test]
    fn integer_division_modes_are_distinct_and_checked() {
        let minus_seven = NumericValue::integer(NumericType::I32, BigInt::from(-7)).unwrap();
        let three = NumericValue::integer(NumericType::I32, BigInt::from(3)).unwrap();
        let euclidean = minus_seven
            .binary(&three, NumericOperator::Divide, contract(NumericType::I32))
            .unwrap();
        assert_eq!(
            euclidean,
            NumericValue::Integer {
                ty: NumericType::I32,
                value: BigInt::from(-3),
            }
        );
        let mut truncating = contract(NumericType::I32);
        truncating.division = crate::numeric::DivisionMode::Truncating;
        let truncated = minus_seven
            .binary(&three, NumericOperator::Divide, truncating)
            .unwrap();
        assert_eq!(
            truncated,
            NumericValue::Integer {
                ty: NumericType::I32,
                value: BigInt::from(-2),
            }
        );
        let mut exact = contract(NumericType::I32);
        exact.division = crate::numeric::DivisionMode::Exact;
        assert_eq!(
            minus_seven.binary(&three, NumericOperator::Divide, exact),
            Err(NumericRuntimeError::InexactDivision)
        );
    }

    #[test]
    fn bigint_division_modes_and_zero_division_are_checked() {
        let left = NumericValue::BigInt(BigInteger::from(-7_i128));
        let right = NumericValue::BigInt(BigInteger::from(3_i128));
        assert_eq!(
            left.binary(
                &right,
                NumericOperator::Divide,
                contract(NumericType::BigInt)
            ),
            Ok(NumericValue::BigInt(BigInteger::from(-3_i128)))
        );
        let mut truncating = contract(NumericType::BigInt);
        truncating.division = crate::numeric::DivisionMode::Truncating;
        assert_eq!(
            left.binary(&right, NumericOperator::Divide, truncating),
            Ok(NumericValue::BigInt(BigInteger::from(-2_i128)))
        );
        let mut exact = contract(NumericType::BigInt);
        exact.division = crate::numeric::DivisionMode::Exact;
        assert_eq!(
            left.binary(&right, NumericOperator::Divide, exact),
            Err(NumericRuntimeError::InexactDivision)
        );
        assert_eq!(
            left.binary(
                &NumericValue::BigInt(BigInteger::from(0_i128)),
                NumericOperator::Divide,
                contract(NumericType::BigInt),
            ),
            Err(NumericRuntimeError::DivisionByZero)
        );
    }

    #[test]
    fn explicit_conversions_preserve_exact_domains_and_round_approximate_ones() {
        let integer = NumericValue::integer(NumericType::I16, BigInt::from(123)).unwrap();
        let decimal = integer
            .convert_to(
                NumericType::Decimal32,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        assert_eq!(decimal.numeric_type(), NumericType::Decimal32);
        let rational = decimal
            .convert_to(
                NumericType::Rational,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        assert_eq!(rational, NumericValue::Rational(Rational::integer(123)));

        let third = NumericValue::Rational(Rational::new(1, 3).unwrap());
        let decimal_third = third
            .convert_to(
                NumericType::Decimal32,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        assert_eq!(
            decimal_third,
            NumericValue::Decimal {
                format: DecimalFormat::Decimal32,
                value: DecimalValue::parse("0.3333333", DecimalContext::decimal32())
                    .unwrap()
                    .value,
            }
        );

        let binary_tenth = NumericValue::Float(BinaryFloat::from_f64(
            0.1,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let decimal64 = binary_tenth
            .convert_to(
                NumericType::Decimal64,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        assert_eq!(
            decimal64,
            NumericValue::Decimal {
                format: DecimalFormat::Decimal64,
                value: DecimalValue::parse("0.1000000000000000", DecimalContext::decimal64(),)
                    .unwrap()
                    .value,
            }
        );

        let real = NumericValue::Float(BinaryFloat::from_f64(
            1.6,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let integer = real
            .convert_to(
                NumericType::I8,
                RoundingMode::TiesAway,
                OverflowMode::Checked,
            )
            .unwrap();
        assert_eq!(
            integer,
            NumericValue::Integer {
                ty: NumericType::I8,
                value: BigInt::from(2),
            }
        );
    }

    #[test]
    fn floating_exception_traps_detect_inexact_and_exact_operations() {
        let left = NumericValue::Float(BinaryFloat::from_f64(
            0.1,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let right = NumericValue::Float(BinaryFloat::from_f64(
            0.2,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let mut trapped = contract(NumericType::F32);
        trapped.trap_fp_exceptions = true;
        assert_eq!(
            left.binary(&right, NumericOperator::Add, trapped),
            Err(NumericRuntimeError::FloatingPointException)
        );

        let one = NumericValue::Float(BinaryFloat::from_f64(
            1.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let two = NumericValue::Float(BinaryFloat::from_f64(
            2.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        assert!(one.binary(&two, NumericOperator::Add, trapped).is_ok());
    }

    #[test]
    fn absolute_and_relative_error_contracts_are_checked_exactly() {
        let left = NumericValue::Float(BinaryFloat::from_f64(
            0.1,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let right = NumericValue::Float(BinaryFloat::from_f64(
            0.2,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let mut strict = contract(NumericType::F32);
        strict.absolute_error = Some(crate::numeric::RationalTolerance::new(0, 1).unwrap());
        assert_eq!(
            left.binary(&right, NumericOperator::Add, strict),
            Err(NumericRuntimeError::ErrorBoundExceeded)
        );
        let mut tolerant = contract(NumericType::F32);
        tolerant.absolute_error =
            Some(crate::numeric::RationalTolerance::new(1, 1_000_000).unwrap());
        assert!(left.binary(&right, NumericOperator::Add, tolerant).is_ok());
    }

    #[test]
    fn floating_to_interval_conversion_encloses_the_source_value() {
        let source = 0.1_f64;
        let real = NumericValue::Float(BinaryFloat::from_f64(
            source,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let interval = real
            .convert_to(
                NumericType::Interval32,
                RoundingMode::Outward,
                OverflowMode::Checked,
            )
            .unwrap();
        let NumericValue::Interval32(interval) = interval else {
            panic!("expected binary32 interval");
        };
        assert!(interval.contains(source as f32));
    }

    #[test]
    fn floor_division_and_remainder_have_distinct_source_semantics() {
        assert_eq!(
            NumericOperator::from_source("//"),
            Some(NumericOperator::FloorDivide)
        );
        let left = NumericValue::integer(NumericType::I32, BigInt::from(-7)).unwrap();
        let right = NumericValue::integer(NumericType::I32, BigInt::from(3)).unwrap();
        assert_eq!(
            left.binary(
                &right,
                NumericOperator::FloorDivide,
                contract(NumericType::I32)
            ),
            Ok(NumericValue::Integer {
                ty: NumericType::I32,
                value: BigInt::from(-3),
            })
        );
        let negative_divisor = NumericValue::integer(NumericType::I32, BigInt::from(-3)).unwrap();
        assert_eq!(
            left.binary(
                &negative_divisor,
                NumericOperator::FloorDivide,
                contract(NumericType::I32),
            ),
            Ok(NumericValue::Integer {
                ty: NumericType::I32,
                value: BigInt::from(2),
            })
        );
    }

    #[test]
    fn bigint_bitwise_and_shift_operators_execute() {
        let left = NumericValue::BigInt(BigInteger::from(0b1100_i128));
        let right = NumericValue::BigInt(BigInteger::from(0b1010_i128));
        assert_eq!(
            left.binary(
                &right,
                NumericOperator::BitAnd,
                contract(NumericType::BigInt)
            ),
            Ok(NumericValue::BigInt(BigInteger::from(0b1000_i128)))
        );
        assert_eq!(
            left.binary(
                &right,
                NumericOperator::BitXor,
                contract(NumericType::BigInt)
            ),
            Ok(NumericValue::BigInt(BigInteger::from(0b0110_i128)))
        );
        let shift = NumericValue::BigInt(BigInteger::from(2_i128));
        assert_eq!(
            left.binary(
                &shift,
                NumericOperator::ShiftLeft,
                contract(NumericType::BigInt)
            ),
            Ok(NumericValue::BigInt(BigInteger::from(48_i128)))
        );
    }

    #[test]
    fn bigint_division_modes_distinguish_truncation_euclidean_and_exactness() {
        let left = NumericValue::BigInt(BigInteger::from(-7_i128));
        let right = NumericValue::BigInt(BigInteger::from(-3_i128));
        let mut truncating = contract(NumericType::BigInt);
        truncating.division = crate::numeric::DivisionMode::Truncating;
        assert_eq!(
            left.binary(&right, NumericOperator::Divide, truncating),
            Ok(NumericValue::BigInt(BigInteger::from(2_i128)))
        );
        let mut euclidean = contract(NumericType::BigInt);
        euclidean.division = crate::numeric::DivisionMode::Euclidean;
        assert_eq!(
            left.binary(&right, NumericOperator::Divide, euclidean),
            Ok(NumericValue::BigInt(BigInteger::from(3_i128)))
        );
        assert_eq!(
            left.binary(&right, NumericOperator::EuclideanRemainder, euclidean),
            Ok(NumericValue::BigInt(BigInteger::from(2_i128)))
        );
        let mut exact = contract(NumericType::BigInt);
        exact.division = crate::numeric::DivisionMode::Exact;
        assert_eq!(
            left.binary(&right, NumericOperator::Divide, exact),
            Err(NumericRuntimeError::InexactDivision)
        );
    }

    #[test]
    fn rational_floor_and_remainder_operations_are_exact() {
        let left = NumericValue::Rational(Rational::new(-7, 2).unwrap());
        let right = NumericValue::Rational(Rational::new(2, 3).unwrap());
        let numeric = contract(NumericType::Rational);
        assert_eq!(
            left.binary(&right, NumericOperator::FloorDivide, numeric),
            Ok(NumericValue::Rational(Rational::integer(-6)))
        );
        assert_eq!(
            left.binary(&right, NumericOperator::Remainder, numeric),
            Ok(NumericValue::Rational(Rational::new(-1, 6).unwrap()))
        );
        assert_eq!(
            left.binary(&right, NumericOperator::EuclideanRemainder, numeric),
            Ok(NumericValue::Rational(Rational::new(1, 2).unwrap()))
        );
    }

    #[test]
    fn rational_power_is_available_through_numeric_dispatch() {
        let base = NumericValue::Rational(Rational::new(2, 3).unwrap());
        let exponent = NumericValue::Rational(Rational::integer(-2));
        assert_eq!(
            base.binary(
                &exponent,
                NumericOperator::Power,
                contract(NumericType::Rational)
            ),
            Ok(NumericValue::Rational(Rational::new(9, 4).unwrap()))
        );
    }

    #[test]
    fn promoted_float_accumulators_execute_at_the_declared_precision() {
        let left = NumericValue::Float(BinaryFloat::from_f64(
            16_777_216.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let right = NumericValue::Float(BinaryFloat::from_f64(
            1.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let mut contract = contract(NumericType::F32);
        contract.accumulation_type = NumericType::F64;
        contract.result_type = NumericType::F64;
        let result = left.binary(&right, NumericOperator::Add, contract).unwrap();
        let NumericValue::Float(result) = result else {
            panic!("expected float result");
        };
        assert_eq!(
            result.format(),
            crate::numeric_runtime::float::FloatFormat::F64
        );
        assert_eq!(result.to_f64(), 16_777_217.0);
    }

    #[test]
    fn floating_remainder_floor_and_euclidean_remainder_are_distinct() {
        let left = NumericValue::Float(BinaryFloat::from_f64(
            -7.5,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let right = NumericValue::Float(BinaryFloat::from_f64(
            2.0,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let ordinary = left
            .binary(
                &right,
                NumericOperator::Remainder,
                contract(NumericType::F64),
            )
            .unwrap();
        let euclidean = left
            .binary(
                &right,
                NumericOperator::EuclideanRemainder,
                contract(NumericType::F64),
            )
            .unwrap();
        let floor = left
            .binary(
                &right,
                NumericOperator::FloorDivide,
                contract(NumericType::F64),
            )
            .unwrap();
        let NumericValue::Float(ordinary) = ordinary else {
            panic!("expected float remainder");
        };
        let NumericValue::Float(euclidean) = euclidean else {
            panic!("expected Euclidean float remainder");
        };
        let NumericValue::Float(floor) = floor else {
            panic!("expected float floor quotient");
        };
        assert_eq!(ordinary.to_f64(), -1.5);
        assert_eq!(euclidean.to_f64(), 0.5);
        assert_eq!(floor.to_f64(), -4.0);
    }

    #[test]
    fn floating_and_complex_power_operations_execute() {
        let two = NumericValue::Float(BinaryFloat::from_f64(
            2.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let three = NumericValue::Float(BinaryFloat::from_f64(
            3.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let result = two
            .binary(&three, NumericOperator::Power, contract(NumericType::F32))
            .unwrap();
        let NumericValue::Float(result) = result else {
            panic!("expected float result");
        };
        assert_eq!(result.to_f64(), 8.0);

        let imaginary = NumericValue::Complex128(Complex128::new(0.0, 1.0));
        let exponent = NumericValue::Complex128(Complex128::new(2.0, 0.0));
        let squared = imaginary
            .binary(
                &exponent,
                NumericOperator::Power,
                contract(NumericType::C128),
            )
            .unwrap();
        let NumericValue::Complex128(squared) = squared else {
            panic!("expected complex result");
        };
        assert!((squared.re + 1.0).abs() < 1.0e-14);
        assert!(squared.im.abs() < 1.0e-14);
    }

    #[test]
    fn rational_to_complex_conversion_uses_exact_component_rounding() {
        let rational = NumericValue::Rational(Rational::new(1, 10).unwrap());
        assert!(matches!(
            rational.convert_to(
                NumericType::C64,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            ).unwrap(),
            NumericValue::Complex64(value)
                if value.re.to_bits() == 0.1_f32.to_bits() && value.im == 0.0
        ));
        assert!(matches!(
            rational.convert_to(
                NumericType::C128,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            ).unwrap(),
            NumericValue::Complex128(value)
                if value.re.to_bits() == 0.1_f64.to_bits() && value.im == 0.0
        ));

        let source = NumericValue::Complex128(Complex128::new(
            1.0000000596046448 + 1.0e-12,
            -1.0000000596046448 - 1.0e-12,
        ));
        assert!(matches!(
            source.convert_to(
                NumericType::C64,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            ).unwrap(),
            NumericValue::Complex64(value)
                if value.re.to_bits() == 1.000_000_1_f32.to_bits()
                    && value.im.to_bits() == (-1.000_000_1_f32).to_bits()
        ));
    }

    #[test]
    fn quantized_saturation_is_an_explicit_contract_policy() {
        use crate::numeric::ContractError;

        let maximum =
            NumericValue::Quantized(Quantized::new(QuantizedDType::QInt8, 127, 1.0, 0).unwrap());
        let one =
            NumericValue::Quantized(Quantized::new(QuantizedDType::QInt8, 1, 1.0, 0).unwrap());
        let mut saturating = contract(NumericType::QInt8);
        saturating.overflow = OverflowMode::Saturating;
        let sum = maximum
            .binary(&one, NumericOperator::Add, saturating)
            .unwrap();
        assert!(matches!(sum, NumericValue::Quantized(value) if value.raw() == 127));

        let minimum =
            NumericValue::Quantized(Quantized::new(QuantizedDType::QInt8, -128, 1.0, 0).unwrap());
        let offset_negative =
            NumericValue::Quantized(Quantized::new(QuantizedDType::QInt8, 8, 1.0, 10).unwrap());
        assert!(matches!(
            offset_negative.abs(OverflowMode::Checked, RoundingMode::TiesToEven).unwrap(),
            NumericValue::Quantized(value) if value.raw() == 12 && value.zero_point() == 10
        ));
        assert!(matches!(
            minimum.negate(OverflowMode::Saturating).unwrap(),
            NumericValue::Quantized(value) if value.raw() == 127
        ));
        assert!(matches!(
            minimum.abs(OverflowMode::Saturating, RoundingMode::TiesToEven).unwrap(),
            NumericValue::Quantized(value) if value.raw() == 127
        ));

        let mut wrapping = contract(NumericType::QInt8);
        wrapping.overflow = OverflowMode::Wrapping;
        assert_eq!(
            wrapping.validate(),
            Err(ContractError::OverflowPolicyNotApplicable)
        );
    }

    #[test]
    fn interval_power_is_dispatched_through_numeric_contracts() {
        let base = NumericValue::Interval64(Interval64::new(-2.0, 3.0).unwrap());
        let exponent = NumericValue::Interval64(Interval64::point(2.0).unwrap());
        let result = base
            .binary(
                &exponent,
                NumericOperator::Power,
                contract(NumericType::Interval64),
            )
            .unwrap();
        let NumericValue::Interval64(result) = result else {
            panic!("expected interval result");
        };
        assert_eq!(result.lower(), 0.0);
        assert!(result.contains(9.0));
    }

    #[test]
    fn integer_euclidean_remainder_is_nonnegative() {
        let left = NumericValue::integer(NumericType::I32, BigInt::from(-7)).unwrap();
        let right = NumericValue::integer(NumericType::I32, BigInt::from(3)).unwrap();
        let result = left
            .binary(
                &right,
                NumericOperator::EuclideanRemainder,
                contract(NumericType::I32),
            )
            .unwrap();
        assert_eq!(
            result,
            NumericValue::Integer {
                ty: NumericType::I32,
                value: BigInt::from(2)
            }
        );

        let negative_divisor = NumericValue::integer(NumericType::I32, BigInt::from(-3)).unwrap();
        let result = left
            .binary(
                &negative_divisor,
                NumericOperator::EuclideanRemainder,
                contract(NumericType::I32),
            )
            .unwrap();
        assert_eq!(
            result,
            NumericValue::Integer {
                ty: NumericType::I32,
                value: BigInt::from(2)
            }
        );
    }
    #[test]
    fn scalar_integer_rational_and_decimal_conversions_to_complex_execute() {
        let integer = NumericValue::integer(NumericType::I16, BigInt::from(42)).unwrap();
        assert_eq!(
            integer
                .convert_to(
                    NumericType::C64,
                    RoundingMode::TiesToEven,
                    OverflowMode::Checked
                )
                .unwrap(),
            NumericValue::Complex64(Complex64::new(42.0, 0.0))
        );

        let rational = NumericValue::Rational(Rational::new(1, 3).unwrap());
        let converted = rational
            .convert_to(
                NumericType::C128,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        assert!(matches!(
            converted,
            NumericValue::Complex128(value)
                if (value.re - (1.0 / 3.0)).abs() <= f64::EPSILON && value.im == 0.0
        ));

        let decimal = NumericValue::Decimal {
            format: DecimalFormat::Decimal64,
            value: DecimalValue::parse("1.25", DecimalContext::decimal64())
                .unwrap()
                .value,
        };
        assert_eq!(
            decimal
                .convert_to(
                    NumericType::C128,
                    RoundingMode::TiesToEven,
                    OverflowMode::Checked
                )
                .unwrap(),
            NumericValue::Complex128(Complex128::new(1.25, 0.0))
        );
    }

    fn representative_numeric_value(ty: NumericType) -> NumericValue {
        match ty {
            NumericType::I8
            | NumericType::I16
            | NumericType::I32
            | NumericType::I64
            | NumericType::I128
            | NumericType::U8
            | NumericType::U16
            | NumericType::U32
            | NumericType::U64
            | NumericType::U128 => NumericValue::integer(ty, BigInt::one()).unwrap(),
            NumericType::BigInt => NumericValue::BigInt(BigInteger::parse("1", 10).unwrap()),
            NumericType::Rational => NumericValue::Rational(Rational::new(3, 2).unwrap()),
            NumericType::Decimal32 => NumericValue::Decimal {
                format: DecimalFormat::Decimal32,
                value: DecimalValue::parse("1.5", DecimalContext::decimal32())
                    .unwrap()
                    .value,
            },
            NumericType::Decimal64 => NumericValue::Decimal {
                format: DecimalFormat::Decimal64,
                value: DecimalValue::parse("1.5", DecimalContext::decimal64())
                    .unwrap()
                    .value,
            },
            NumericType::F16 | NumericType::BF16 | NumericType::F32 | NumericType::F64 => {
                let format = match ty {
                    NumericType::F16 => crate::numeric_runtime::float::FloatFormat::F16,
                    NumericType::BF16 => crate::numeric_runtime::float::FloatFormat::BF16,
                    NumericType::F32 => crate::numeric_runtime::float::FloatFormat::F32,
                    NumericType::F64 => crate::numeric_runtime::float::FloatFormat::F64,
                    _ => unreachable!(),
                };
                NumericValue::Float(BinaryFloat::from_f64(1.5, format))
            }
            NumericType::C64 => NumericValue::Complex64(Complex64::new(1.5, 0.5)),
            NumericType::C128 => NumericValue::Complex128(Complex128::new(1.5, 0.5)),
            NumericType::Interval32 => NumericValue::Interval32(Interval32::point(1.5).unwrap()),
            NumericType::Interval64 => NumericValue::Interval64(Interval64::point(1.5).unwrap()),
            NumericType::QInt4 | NumericType::QInt8 | NumericType::QUInt8 => {
                let dtype = match ty {
                    NumericType::QInt4 => QuantizedDType::QInt4,
                    NumericType::QInt8 => QuantizedDType::QInt8,
                    NumericType::QUInt8 => QuantizedDType::QUInt8,
                    _ => unreachable!(),
                };
                NumericValue::Quantized(
                    Quantized::quantize(1.5, dtype, 0.5, 0, RoundingMode::TiesToEven)
                        .unwrap()
                        .value,
                )
            }
            NumericType::Bool => unreachable!("Bool is not a NumericValue domain"),
        }
    }

    #[test]
    fn conversion_classifier_matches_executable_numeric_conversion_matrix() {
        let types = [
            NumericType::I8,
            NumericType::I16,
            NumericType::I32,
            NumericType::I64,
            NumericType::I128,
            NumericType::U8,
            NumericType::U16,
            NumericType::U32,
            NumericType::U64,
            NumericType::U128,
            NumericType::BigInt,
            NumericType::Rational,
            NumericType::Decimal32,
            NumericType::Decimal64,
            NumericType::F16,
            NumericType::BF16,
            NumericType::F32,
            NumericType::F64,
            NumericType::C64,
            NumericType::C128,
            NumericType::Interval32,
            NumericType::Interval64,
            NumericType::QInt4,
            NumericType::QInt8,
            NumericType::QUInt8,
        ];

        for source_type in types {
            let source = representative_numeric_value(source_type);
            for target_type in types {
                let result =
                    source.convert_to(target_type, RoundingMode::TiesToEven, OverflowMode::Checked);
                let classification = source_type.conversion_to(target_type);
                if classification == crate::numeric::ConversionKind::Unsupported {
                    assert_eq!(
                        result,
                        Err(NumericRuntimeError::UnsupportedOperation),
                        "{source_type:?} -> {target_type:?} was classified unsupported"
                    );
                } else {
                    assert!(
                        result.is_ok(),
                        "{source_type:?} -> {target_type:?} classified {classification:?} but failed: {result:?}"
                    );
                }
            }
        }
    }

    fn representative_power_exponent(ty: NumericType) -> NumericValue {
        match ty {
            NumericType::I8
            | NumericType::I16
            | NumericType::I32
            | NumericType::I64
            | NumericType::I128
            | NumericType::U8
            | NumericType::U16
            | NumericType::U32
            | NumericType::U64
            | NumericType::U128 => NumericValue::integer(ty, BigInt::from(2)).unwrap(),
            NumericType::BigInt => NumericValue::BigInt(BigInteger::from(2_i128)),
            NumericType::Rational => NumericValue::Rational(Rational::integer(2)),
            NumericType::Decimal32 => NumericValue::Decimal {
                format: DecimalFormat::Decimal32,
                value: DecimalValue::parse("2", DecimalContext::decimal32())
                    .unwrap()
                    .value,
            },
            NumericType::Decimal64 => NumericValue::Decimal {
                format: DecimalFormat::Decimal64,
                value: DecimalValue::parse("2", DecimalContext::decimal64())
                    .unwrap()
                    .value,
            },
            NumericType::F16 | NumericType::BF16 | NumericType::F32 | NumericType::F64 => {
                let format = match ty {
                    NumericType::F16 => crate::numeric_runtime::float::FloatFormat::F16,
                    NumericType::BF16 => crate::numeric_runtime::float::FloatFormat::BF16,
                    NumericType::F32 => crate::numeric_runtime::float::FloatFormat::F32,
                    NumericType::F64 => crate::numeric_runtime::float::FloatFormat::F64,
                    _ => unreachable!(),
                };
                NumericValue::Float(BinaryFloat::from_f64(2.0, format))
            }
            NumericType::C64 => NumericValue::Complex64(Complex64::new(2.0, 0.0)),
            NumericType::C128 => NumericValue::Complex128(Complex128::new(2.0, 0.0)),
            NumericType::Interval32 => NumericValue::Interval32(Interval32::point(2.0).unwrap()),
            NumericType::Interval64 => NumericValue::Interval64(Interval64::point(2.0).unwrap()),
            NumericType::QInt4 | NumericType::QInt8 | NumericType::QUInt8 | NumericType::Bool => {
                unreachable!("this numeric domain does not support power")
            }
        }
    }

    #[test]
    fn numeric_operator_support_matrix_matches_runtime_dispatch() {
        let types = [
            NumericType::I8,
            NumericType::I16,
            NumericType::I32,
            NumericType::I64,
            NumericType::I128,
            NumericType::U8,
            NumericType::U16,
            NumericType::U32,
            NumericType::U64,
            NumericType::U128,
            NumericType::BigInt,
            NumericType::Rational,
            NumericType::Decimal32,
            NumericType::Decimal64,
            NumericType::F16,
            NumericType::BF16,
            NumericType::F32,
            NumericType::F64,
            NumericType::C64,
            NumericType::C128,
            NumericType::Interval32,
            NumericType::Interval64,
            NumericType::QInt4,
            NumericType::QInt8,
            NumericType::QUInt8,
        ];
        let operators = [
            ("+", NumericOperator::Add),
            ("-", NumericOperator::Subtract),
            ("*", NumericOperator::Multiply),
            ("/", NumericOperator::Divide),
            ("//", NumericOperator::FloorDivide),
            ("%", NumericOperator::Remainder),
            ("**", NumericOperator::Power),
            ("&", NumericOperator::BitAnd),
            ("|", NumericOperator::BitOr),
            ("^", NumericOperator::BitXor),
            ("<<", NumericOperator::ShiftLeft),
            (">>", NumericOperator::ShiftRight),
        ];

        for ty in types {
            let left = representative_numeric_value(ty);
            for (source_operator, operator) in operators {
                let supported = ty.supports_binary_operator(source_operator);
                let right = if operator == NumericOperator::Power && supported {
                    representative_power_exponent(ty)
                } else {
                    representative_numeric_value(ty)
                };
                let result = left.binary(&right, operator, NumericContract::checked(ty));
                if supported {
                    assert!(
                        result.is_ok(),
                        "{ty:?} supports {source_operator}, but runtime returned {result:?}"
                    );
                } else {
                    assert_eq!(
                        result,
                        Err(NumericRuntimeError::UnsupportedOperation),
                        "{ty:?} does not support {source_operator}"
                    );
                }
            }
        }
    }

    #[test]
    fn exhaustive_i8_addition_obeys_checked_wrapping_and_saturating_policies() {
        for left_raw in -128_i16..=127 {
            for right_raw in -128_i16..=127 {
                let left = NumericValue::integer(NumericType::I8, BigInt::from(left_raw)).unwrap();
                let right =
                    NumericValue::integer(NumericType::I8, BigInt::from(right_raw)).unwrap();
                let mathematical = left_raw + right_raw;
                let checked = left.binary(&right, NumericOperator::Add, contract(NumericType::I8));
                if (-128..=127).contains(&mathematical) {
                    assert_eq!(
                        checked,
                        Ok(
                            NumericValue::integer(NumericType::I8, BigInt::from(mathematical),)
                                .unwrap()
                        )
                    );
                } else {
                    assert_eq!(checked, Err(NumericRuntimeError::Overflow));
                }

                let mut wrapping = contract(NumericType::I8);
                wrapping.overflow = OverflowMode::Wrapping;
                let wrapped = (mathematical + 128).rem_euclid(256) - 128;
                assert_eq!(
                    left.binary(&right, NumericOperator::Add, wrapping),
                    Ok(NumericValue::integer(NumericType::I8, BigInt::from(wrapped),).unwrap())
                );

                let mut saturating = contract(NumericType::I8);
                saturating.overflow = OverflowMode::Saturating;
                assert_eq!(
                    left.binary(&right, NumericOperator::Add, saturating),
                    Ok(NumericValue::integer(
                        NumericType::I8,
                        BigInt::from(mathematical.clamp(-128, 127)),
                    )
                    .unwrap())
                );
            }
        }
    }

    #[test]
    fn floating_binary_operations_honor_directed_rounding_modes() {
        let one = NumericValue::Float(BinaryFloat::from_f64(
            1.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let ten = NumericValue::Float(BinaryFloat::from_f64(
            10.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));

        let mut toward_zero = contract(NumericType::F32);
        toward_zero.rounding = RoundingMode::TowardZero;
        let rounded_down = one
            .binary(&ten, NumericOperator::Divide, toward_zero)
            .unwrap();

        let mut toward_positive = contract(NumericType::F32);
        toward_positive.rounding = RoundingMode::TowardPositive;
        let rounded_up = one
            .binary(&ten, NumericOperator::Divide, toward_positive)
            .unwrap();

        let (NumericValue::Float(rounded_down), NumericValue::Float(rounded_up)) =
            (rounded_down, rounded_up)
        else {
            panic!("expected F32 results");
        };
        assert!(rounded_down.to_f64() < 0.1);
        assert!(rounded_up.to_f64() > 0.1);
        assert!(rounded_down.to_f64() < rounded_up.to_f64());

        let positive_one = NumericValue::Float(BinaryFloat::from_f64(
            1.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let negative_one = NumericValue::Float(BinaryFloat::from_f64(
            -1.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let mut toward_negative = contract(NumericType::F32);
        toward_negative.rounding = RoundingMode::TowardNegative;
        let zero = positive_one
            .binary(&negative_one, NumericOperator::Add, toward_negative)
            .unwrap();
        assert!(matches!(
            zero,
            NumericValue::Float(value) if value.to_f64().is_sign_negative()
        ));
    }

    #[test]
    fn directed_rounding_is_applied_for_every_ieee_storage_format() {
        let formats = [
            (
                NumericType::F16,
                crate::numeric_runtime::float::FloatFormat::F16,
            ),
            (
                NumericType::BF16,
                crate::numeric_runtime::float::FloatFormat::BF16,
            ),
            (
                NumericType::F32,
                crate::numeric_runtime::float::FloatFormat::F32,
            ),
            (
                NumericType::F64,
                crate::numeric_runtime::float::FloatFormat::F64,
            ),
        ];
        for (ty, format) in formats {
            let one = NumericValue::Float(BinaryFloat::from_f64(1.0, format));
            let ten = NumericValue::Float(BinaryFloat::from_f64(10.0, format));
            let mut down = contract(ty);
            down.rounding = RoundingMode::TowardZero;
            let mut up = contract(ty);
            up.rounding = RoundingMode::TowardPositive;
            let NumericValue::Float(down) =
                one.binary(&ten, NumericOperator::Divide, down).unwrap()
            else {
                panic!("expected floating result");
            };
            let NumericValue::Float(up) = one.binary(&ten, NumericOperator::Divide, up).unwrap()
            else {
                panic!("expected floating result");
            };
            // Compare against the exact rational 1/10, not the nearest f64
            // literal: for F64, nearest is already above the exact real value.
            let exact = Rational::new(1, 10).unwrap();
            let down_exact = NumericValue::Float(down).exact_real_rational().unwrap();
            let up_exact = NumericValue::Float(up).exact_real_rational().unwrap();
            let down_error = down_exact.checked_sub(&exact);
            let up_error = exact.checked_sub(&up_exact);
            assert!(
                down_error.numerator().is_negative() || down_error.is_zero(),
                "{ty:?}: downward result {down:?} exceeded exact 1/10"
            );
            assert!(
                up_error.numerator().is_negative() || up_error.is_zero(),
                "{ty:?}: upward result {up:?} fell below exact 1/10"
            );
            assert!(down.to_f64() < up.to_f64(), "{ty:?}");
        }
    }

    #[test]
    fn unsupported_directed_rounding_is_rejected_instead_of_ignored() {
        let base = NumericValue::Float(BinaryFloat::from_f64(
            2.0,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let exponent = NumericValue::Float(BinaryFloat::from_f64(
            0.5,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let mut directed = contract(NumericType::F64);
        directed.rounding = RoundingMode::TowardPositive;
        assert_eq!(
            base.binary(&exponent, NumericOperator::Power, directed),
            Err(NumericRuntimeError::UnsupportedOperation)
        );

        let complex = NumericValue::Complex128(Complex128::new(1.0, 2.0));
        let mut complex_directed = contract(NumericType::C128);
        complex_directed.rounding = RoundingMode::TowardNegative;
        assert_eq!(
            complex.binary(&complex, NumericOperator::Add, complex_directed),
            Err(NumericRuntimeError::InvalidContract)
        );
    }

    #[test]
    fn non_finite_binary_float_cannot_be_converted_to_exact_rational() {
        let value = NumericValue::Float(BinaryFloat::from_f64(
            f64::INFINITY,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        assert_eq!(
            NumericType::F64.conversion_to(NumericType::Rational),
            crate::numeric::ConversionKind::Checked
        );
        assert_eq!(
            value.convert_to(
                NumericType::Rational,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            ),
            Err(NumericRuntimeError::NonFinite)
        );
    }

    #[test]
    fn nan_to_interval_is_a_checked_conversion_not_an_exact_one() {
        let nan = NumericValue::Float(BinaryFloat::from_f64(
            f64::NAN,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        assert_eq!(
            NumericType::F64.conversion_to(NumericType::Interval64),
            crate::numeric::ConversionKind::Checked
        );
        assert_eq!(
            nan.convert_to(
                NumericType::Interval64,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            ),
            Err(NumericRuntimeError::InvalidInterval)
        );
    }

    #[test]
    fn directed_rounding_handles_float_overflow_and_underflow() {
        let huge = NumericValue::Float(BinaryFloat::from_f64(
            1.0e308,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let tiny = NumericValue::Float(BinaryFloat::from_f64(
            1.0e-300,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let one = NumericValue::Float(BinaryFloat::from_f64(
            1.0e-100,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));

        let mut toward_zero = contract(NumericType::F64);
        toward_zero.rounding = RoundingMode::TowardZero;
        let NumericValue::Float(overflow_down) = huge
            .binary(&huge, NumericOperator::Multiply, toward_zero)
            .unwrap()
        else {
            panic!("expected F64 overflow result");
        };
        assert_eq!(overflow_down.to_f64(), f64::MAX);

        let mut toward_positive = contract(NumericType::F64);
        toward_positive.rounding = RoundingMode::TowardPositive;
        let NumericValue::Float(overflow_up) = huge
            .binary(&huge, NumericOperator::Multiply, toward_positive)
            .unwrap()
        else {
            panic!("expected F64 overflow result");
        };
        assert_eq!(overflow_up.to_f64(), f64::INFINITY);

        let NumericValue::Float(underflow_down) = tiny
            .binary(&one, NumericOperator::Multiply, toward_zero)
            .unwrap()
        else {
            panic!("expected F64 underflow result");
        };
        assert_eq!(underflow_down.to_f64(), 0.0);

        let NumericValue::Float(underflow_up) = tiny
            .binary(&one, NumericOperator::Multiply, toward_positive)
            .unwrap()
        else {
            panic!("expected F64 underflow result");
        };
        assert_eq!(underflow_up.to_f64(), f64::from_bits(1));
    }

    #[test]
    fn exact_binary_float_to_interval_conversions_preserve_point_values() {
        let f64_value = NumericValue::Float(BinaryFloat::from_f64(
            1.5,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let f64_interval = f64_value
            .convert_to(
                NumericType::Interval64,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        assert_eq!(
            f64_interval,
            NumericValue::Interval64(Interval64::point(1.5).unwrap())
        );

        let f32_value = NumericValue::Float(BinaryFloat::from_f64(
            1.5,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let f32_interval = f32_value
            .convert_to(
                NumericType::Interval32,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        assert_eq!(
            f32_interval,
            NumericValue::Interval32(Interval32::point(1.5).unwrap())
        );
    }

    #[test]
    fn ieee_division_by_zero_flags_cover_floor_division_and_zero_power() {
        let zero = NumericValue::Float(BinaryFloat::from_f64(
            0.0,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let one = NumericValue::Float(BinaryFloat::from_f64(
            1.0,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let negative_one = NumericValue::Float(BinaryFloat::from_f64(
            -1.0,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));

        let (_, power_status) = zero
            .binary_with_status(
                &negative_one,
                NumericOperator::Power,
                contract(NumericType::F64),
            )
            .unwrap();
        assert!(power_status.division_by_zero);
        assert!(!power_status.overflow);

        let (_, floor_status) = one
            .binary_with_status(
                &zero,
                NumericOperator::FloorDivide,
                contract(NumericType::F64),
            )
            .unwrap();
        assert!(floor_status.division_by_zero);
        assert!(!floor_status.overflow);
    }

    #[test]
    fn decimal_nan_and_infinity_conversion_failures_are_explicit() {
        for text in ["NaN", "Infinity", "-Infinity"] {
            let decimal = NumericValue::Decimal {
                format: DecimalFormat::Decimal64,
                value: DecimalValue::parse(text, DecimalContext::decimal64())
                    .unwrap()
                    .value,
            };
            assert_eq!(
                decimal.convert_to(
                    NumericType::Rational,
                    RoundingMode::TiesToEven,
                    OverflowMode::Checked,
                ),
                Err(NumericRuntimeError::NonFinite),
                "{text}"
            );
        }

        let decimal_nan = NumericValue::Decimal {
            format: DecimalFormat::Decimal64,
            value: DecimalValue::parse("NaN", DecimalContext::decimal64())
                .unwrap()
                .value,
        };
        assert_eq!(
            decimal_nan.convert_to(
                NumericType::Interval64,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            ),
            Err(NumericRuntimeError::InvalidInterval)
        );
    }

    #[test]
    fn interval_precision_conversions_preserve_empty_intervals() {
        let empty64 = NumericValue::Interval64(Interval64::empty());
        assert_eq!(
            empty64
                .convert_to(
                    NumericType::Interval32,
                    RoundingMode::TiesToEven,
                    OverflowMode::Checked,
                )
                .unwrap(),
            NumericValue::Interval32(Interval32::empty())
        );

        let empty32 = NumericValue::Interval32(Interval32::empty());
        assert_eq!(
            empty32
                .convert_to(
                    NumericType::Interval64,
                    RoundingMode::TiesToEven,
                    OverflowMode::Checked,
                )
                .unwrap(),
            NumericValue::Interval64(Interval64::empty())
        );
    }

    #[test]
    fn float_to_decimal_conversion_preserves_negative_zero() {
        let negative_zero = NumericValue::Float(BinaryFloat::from_f64(
            -0.0,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let decimal = negative_zero
            .convert_to(
                NumericType::Decimal64,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            )
            .unwrap();
        assert!(matches!(
            decimal,
            NumericValue::Decimal { value, .. } if value.is_zero() && value.sign_negative()
        ));
    }

    #[test]
    fn float_and_decimal_to_complex_preserve_negative_zero_component() {
        let float_negative_zero = NumericValue::Float(BinaryFloat::from_f64(
            -0.0,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let decimal_negative_zero = NumericValue::Decimal {
            format: DecimalFormat::Decimal64,
            value: DecimalValue::parse("-0", DecimalContext::decimal64())
                .unwrap()
                .value,
        };
        for source in [float_negative_zero, decimal_negative_zero] {
            let converted = source
                .convert_to(
                    NumericType::C128,
                    RoundingMode::TiesToEven,
                    OverflowMode::Checked,
                )
                .unwrap();
            assert!(matches!(
                converted,
                NumericValue::Complex128(value) if value.re.is_sign_negative()
            ));
        }
    }

    #[test]
    fn floating_ties_away_rounding_differs_from_ties_to_even() {
        let one = NumericValue::Float(BinaryFloat::from_f64(
            1.0,
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let half_ulp = NumericValue::Float(BinaryFloat::from_f64(
            2.0_f64.powi(-24),
            crate::numeric_runtime::float::FloatFormat::F32,
        ));
        let nearest = one
            .binary(&half_ulp, NumericOperator::Add, contract(NumericType::F32))
            .unwrap();
        let mut ties_away_contract = contract(NumericType::F32);
        ties_away_contract.rounding = RoundingMode::TiesAway;
        let ties_away = one
            .binary(&half_ulp, NumericOperator::Add, ties_away_contract)
            .unwrap();
        let NumericValue::Float(nearest) = nearest else {
            panic!("expected F32 result");
        };
        let NumericValue::Float(ties_away) = ties_away else {
            panic!("expected F32 result");
        };
        assert_eq!(nearest.to_f64(), 1.0);
        assert_eq!(ties_away.to_f64(), 1.0 + 2.0_f64.powi(-23));
    }

    #[test]
    fn quantize_to_uses_exact_rational_input_and_returns_saturation() {
        let half = Rational::new(5, 2).unwrap();
        let tiny = Rational::new(1, BigInt::from(10_u8).pow(30)).unwrap();
        let above_half = NumericValue::Rational(half.checked_add(&tiny));
        let quantized = above_half
            .quantize_to(NumericType::QInt8, 1.0, 0, RoundingMode::TiesToEven)
            .unwrap();
        assert_eq!(quantized.value.raw(), 3);
        assert!(!quantized.saturated);
        assert!(quantized.inexact);

        let large = NumericValue::BigInt(BigInteger::parse("1000", 10).unwrap());
        let saturated = large
            .quantize_to(NumericType::QInt8, 1.0, 0, RoundingMode::TiesToEven)
            .unwrap();
        assert_eq!(saturated.value.raw(), 127);
        assert!(saturated.saturated);
        assert!(!saturated.inexact);
    }

    #[test]
    fn string_conversion_covers_complex_interval_and_quantized_domains() {
        let complex = NumericValue::Complex128(Complex128::new(3.0, -4.0));
        assert_eq!(complex.to_string_value().unwrap(), "3 - 4i");

        let interval = NumericValue::Interval64(Interval64::new(1.0, 2.0).unwrap());
        assert!(interval.to_string_value().unwrap().starts_with("[1, 2]_"));

        let quantized =
            NumericValue::Quantized(Quantized::new(QuantizedDType::QInt8, 12, 0.5, 0).unwrap());
        let display = quantized.to_string_value().unwrap();
        assert!(display.contains("raw=12"));
        assert!(display.contains("value=6"));
    }

    #[test]
    fn overflow_trap_policy_is_applied_to_ieee_and_decimal_arithmetic() {
        let huge = NumericValue::Float(BinaryFloat::from_f64(
            1.0e308,
            crate::numeric_runtime::float::FloatFormat::F64,
        ));
        let mut float_contract = contract(NumericType::F64);
        float_contract.overflow = OverflowMode::Trap;
        assert_eq!(
            huge.binary(&huge, NumericOperator::Multiply, float_contract),
            Err(NumericRuntimeError::Overflow)
        );

        let max_decimal = NumericValue::Decimal {
            format: DecimalFormat::Decimal64,
            value: DecimalValue::parse("9.999999999999999e384", DecimalContext::decimal64())
                .unwrap()
                .value,
        };
        let ten = NumericValue::Decimal {
            format: DecimalFormat::Decimal64,
            value: DecimalValue::parse("10", DecimalContext::decimal64())
                .unwrap()
                .value,
        };
        let mut decimal_contract = contract(NumericType::Decimal64);
        decimal_contract.overflow = OverflowMode::Trap;
        assert_eq!(
            max_decimal.binary(&ten, NumericOperator::Multiply, decimal_contract),
            Err(NumericRuntimeError::Overflow)
        );
    }

    #[test]
    fn overflow_trap_applies_to_explicit_float_decimal_and_complex_conversions() {
        let literal = format!("1{}", "0".repeat(1_000));
        let huge = NumericValue::BigInt(BigInteger::parse(&literal, 10).unwrap());
        for target in [NumericType::F32, NumericType::Decimal32, NumericType::C64] {
            assert_eq!(
                huge.convert_to(target, RoundingMode::TiesToEven, OverflowMode::Trap,),
                Err(NumericRuntimeError::Overflow),
                "{target:?}"
            );
        }

        assert!(matches!(
            huge.convert_to(
                NumericType::F32,
                RoundingMode::TiesToEven,
                OverflowMode::Checked,
            ),
            Ok(NumericValue::Float(value)) if value.is_infinite()
        ));
    }

    #[test]
    fn decimal_inexact_trap_policy_is_applied_by_the_runtime_context() {
        let one = NumericValue::Decimal {
            format: DecimalFormat::Decimal64,
            value: DecimalValue::parse("1", DecimalContext::decimal64())
                .unwrap()
                .value,
        };
        let three = NumericValue::Decimal {
            format: DecimalFormat::Decimal64,
            value: DecimalValue::parse("3", DecimalContext::decimal64())
                .unwrap()
                .value,
        };
        let mut contract = contract(NumericType::Decimal64);
        contract.trap_fp_exceptions = true;
        assert!(
            one.binary(&three, NumericOperator::Divide, contract)
                .is_err()
        );
    }

    #[test]
    fn huge_finite_integer_to_interval_produces_a_sound_unbounded_enclosure() {
        let positive_literal = format!("1{}", "0".repeat(1_000));
        let negative_literal = format!("-{positive_literal}");
        let positive = NumericValue::BigInt(BigInteger::parse(&positive_literal, 10).unwrap());
        let negative = NumericValue::BigInt(BigInteger::parse(&negative_literal, 10).unwrap());

        let positive_interval = positive
            .convert_to(
                NumericType::Interval64,
                RoundingMode::Outward,
                OverflowMode::Checked,
            )
            .unwrap();
        assert!(matches!(
            positive_interval,
            NumericValue::Interval64(value)
                if value.lower() == f64::MAX && value.upper() == f64::INFINITY
        ));

        let negative_interval = negative
            .convert_to(
                NumericType::Interval64,
                RoundingMode::Outward,
                OverflowMode::Checked,
            )
            .unwrap();
        assert!(matches!(
            negative_interval,
            NumericValue::Interval64(value)
                if value.lower() == f64::NEG_INFINITY && value.upper() == -f64::MAX
        ));
    }
    #[test]
    fn interval_endpoint_openness_survives_conversion_and_unary_operations() {
        let open =
            NumericValue::Interval64(Interval64::new_with_bounds(-2.0, 0.0, true, true).unwrap());
        let negated = open.negate(OverflowMode::Checked).unwrap();
        assert!(matches!(
            negated,
            NumericValue::Interval64(value) if value.lower_open() && value.upper_open()
        ));
        let absolute = open
            .abs(OverflowMode::Checked, RoundingMode::Outward)
            .unwrap();
        assert!(matches!(
            absolute,
            NumericValue::Interval64(value)
                if value.lower() == 0.0
                    && value.upper() == 2.0
                    && value.lower_open()
                    && value.upper_open()
        ));

        let narrow =
            NumericValue::Interval32(Interval32::new_with_bounds(0.0, 1.0, true, false).unwrap());
        let wide = narrow
            .convert_to(
                NumericType::Interval64,
                RoundingMode::Outward,
                OverflowMode::Checked,
            )
            .unwrap();
        assert!(matches!(
            &wide,
            NumericValue::Interval64(value) if value.lower_open() && !value.upper_open()
        ));
        let back = wide
            .convert_to(
                NumericType::Interval32,
                RoundingMode::Outward,
                OverflowMode::Checked,
            )
            .unwrap();
        assert!(matches!(
            back,
            NumericValue::Interval32(value) if value.lower_open() && !value.upper_open()
        ));
        assert!(narrow.to_string_value().unwrap().starts_with("(0, 1]"));
    }

    #[test]
    fn exact_division_policy_rejects_decimal_and_quantized_rounding() {
        let one = NumericValue::Decimal {
            format: DecimalFormat::Decimal64,
            value: DecimalValue::parse("1", DecimalContext::decimal64())
                .unwrap()
                .value,
        };
        let two = NumericValue::Decimal {
            format: DecimalFormat::Decimal64,
            value: DecimalValue::parse("2", DecimalContext::decimal64())
                .unwrap()
                .value,
        };
        let three = NumericValue::Decimal {
            format: DecimalFormat::Decimal64,
            value: DecimalValue::parse("3", DecimalContext::decimal64())
                .unwrap()
                .value,
        };
        let mut decimal_contract = contract(NumericType::Decimal64);
        decimal_contract.division = DivisionMode::Exact;
        assert!(matches!(
            one.binary(&three, NumericOperator::Divide, decimal_contract),
            Err(NumericRuntimeError::InexactDivision)
        ));
        assert!(
            one.binary(&two, NumericOperator::Divide, decimal_contract)
                .is_ok()
        );

        let quantized = |raw| {
            NumericValue::Quantized(Quantized::new(QuantizedDType::QInt8, raw, 1.0, 0).unwrap())
        };
        let mut quantized_contract = contract(NumericType::QInt8);
        quantized_contract.division = DivisionMode::Exact;
        assert!(matches!(
            quantized(3).binary(&quantized(2), NumericOperator::Divide, quantized_contract,),
            Err(NumericRuntimeError::InexactDivision)
        ));
        assert!(matches!(
            quantized(4).binary(
                &quantized(2),
                NumericOperator::Divide,
                quantized_contract,
            ),
            Ok(NumericValue::Quantized(value)) if value.raw() == 2
        ));
        quantized_contract.quantized_output_scale =
            Some(crate::numeric::QuantizedOutputScale::new(0.5).unwrap());
        assert!(matches!(
            quantized(3).binary(
                &quantized(2),
                NumericOperator::Divide,
                quantized_contract,
            ),
            Ok(NumericValue::Quantized(value))
                if value.raw() == 3 && value.scale() == 0.5
        ));
    }

    #[test]
    fn floating_exception_trap_covers_rational_to_float_result_conversion() {
        let third = NumericValue::Rational(Rational::new(1, 3).unwrap());
        let mut contract = contract(NumericType::Rational);
        contract.result_type = NumericType::F32;
        contract.trap_fp_exceptions = true;
        assert!(matches!(
            third.binary(&third, NumericOperator::Add, contract),
            Err(NumericRuntimeError::FloatingPointException)
        ));
    }

    #[test]
    fn quantized_contract_selects_explicit_output_scale_and_zero_point() {
        let left =
            NumericValue::Quantized(Quantized::new(QuantizedDType::QInt8, 4, 0.5, 0).unwrap());
        let right =
            NumericValue::Quantized(Quantized::new(QuantizedDType::QInt8, 2, 0.5, 0).unwrap());
        let mut contract = contract(NumericType::QInt8);
        contract.quantized_output_scale =
            Some(crate::numeric::QuantizedOutputScale::new(0.25).unwrap());
        contract.quantized_output_zero_point = Some(10);

        let result = left.binary(&right, NumericOperator::Add, contract).unwrap();
        let NumericValue::Quantized(result) = result else {
            panic!("expected quantized result");
        };
        assert_eq!(result.raw(), 22);
        assert_eq!(result.zero_point(), 10);
        assert_eq!(result.scale(), 0.25);
        assert_eq!(result.dequantize(), 3.0);
    }

    #[test]
    fn quantized_output_policy_rejects_invalid_scale_zero_point_and_domain() {
        assert!(crate::numeric::QuantizedOutputScale::new(0.0).is_err());
        assert!(crate::numeric::QuantizedOutputScale::new(f32::INFINITY).is_err());

        let mut invalid_zero_point = contract(NumericType::QInt8);
        invalid_zero_point.quantized_output_zero_point = Some(128);
        assert_eq!(
            invalid_zero_point.validate(),
            Err(crate::numeric::ContractError::InvalidQuantizedOutputZeroPoint)
        );

        let mut non_quantized = contract(NumericType::F64);
        non_quantized.quantized_output_scale =
            Some(crate::numeric::QuantizedOutputScale::new(1.0).unwrap());
        assert_eq!(
            non_quantized.validate(),
            Err(crate::numeric::ContractError::QuantizationPolicyNotApplicable)
        );
    }
}
