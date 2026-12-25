//! Symbolic scalar algebra and differentiation.
//! Expressions are exact for rational constants; transcendental evaluation uses f64.

use std::collections::HashMap;
use crate::math::{MathError, Rational};

#[derive(Debug, Clone, PartialEq)]
pub enum SymbolicExpr {
    Constant(Rational),
    Variable(String),
    Add(Box<Self>, Box<Self>),
    Sub(Box<Self>, Box<Self>),
    Mul(Box<Self>, Box<Self>),
    Div(Box<Self>, Box<Self>),
    Pow(Box<Self>, u32),
    Neg(Box<Self>),
    Sin(Box<Self>),
    Cos(Box<Self>),
    Exp(Box<Self>),
    Ln(Box<Self>),
    Sqrt(Box<Self>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolicError { Math(MathError), DivisionByZero, DomainError }

impl From<MathError> for SymbolicError {
    fn from(value: MathError) -> Self { Self::Math(value) }
}

impl SymbolicExpr {
    pub fn integer(value: i128) -> Self { Self::Constant(Rational::integer(value)) }
    pub fn rational(numerator: i128, denominator: u128) -> Result<Self, SymbolicError> {
        Ok(Self::Constant(Rational::new(numerator, denominator)?))
    }
    pub fn variable(name: impl Into<String>) -> Self { Self::Variable(name.into()) }

    pub fn simplify(self) -> Result<Self, SymbolicError> {
        use SymbolicExpr::*;
        Ok(match self {
            Add(a,b) => {
                let (a,b) = (a.simplify()?, b.simplify()?);
                match (&a,&b) {
                    (Constant(x), _) if *x == Rational::integer(0) => b,
                    (_, Constant(y)) if *y == Rational::integer(0) => a,
                    (Constant(x), Constant(y)) => Constant(x.checked_add(*y)?),
                    _ => Add(Box::new(a),Box::new(b)),
                }
            }
            Sub(a,b) => {
                let (a,b) = (a.simplify()?, b.simplify()?);
                match (&a,&b) {
                    (_, Constant(y)) if *y == Rational::integer(0) => a,
                    (Constant(x), Constant(y)) => Constant(x.checked_sub(*y)?),
                    _ => Sub(Box::new(a),Box::new(b)),
                }
            }
            Mul(a,b) => {
                let (a,b) = (a.simplify()?, b.simplify()?);
                match (&a,&b) {
                    (Constant(x), _) if *x == Rational::integer(0) => Constant(Rational::integer(0)),
                    (_, Constant(y)) if *y == Rational::integer(0) => Constant(Rational::integer(0)),
                    (Constant(x), _) if *x == Rational::integer(1) => b,
                    (_, Constant(y)) if *y == Rational::integer(1) => a,
                    (Constant(x), Constant(y)) => Constant(x.checked_mul(*y)?),
                    _ => Mul(Box::new(a),Box::new(b)),
                }
            }
            Div(a,b) => {
                let (a,b) = (a.simplify()?, b.simplify()?);
                match (&a,&b) {
                    (_, Constant(y)) if *y == Rational::integer(0) => return Err(SymbolicError::DivisionByZero),
                    (_, Constant(y)) if *y == Rational::integer(1) => a,
                    (Constant(x), Constant(y)) => Constant(x.checked_div(*y)?),
                    _ => Div(Box::new(a),Box::new(b)),
                }
            }
            Pow(a,n) => {
                let a = a.simplify()?;
                if n == 0 { Constant(Rational::integer(1)) }
                else if n == 1 { a }
                else { Pow(Box::new(a),n) }
            }
            Neg(a) => match a.simplify()? {
                Constant(value) => Constant(value.checked_mul(Rational::integer(-1))?),
                inner => Neg(Box::new(inner)),
            },
            Sin(a) => Sin(Box::new(a.simplify()?)),
            Cos(a) => Cos(Box::new(a.simplify()?)),
            Exp(a) => Exp(Box::new(a.simplify()?)),
            Ln(a) => Ln(Box::new(a.simplify()?)),
            Sqrt(a) => Sqrt(Box::new(a.simplify()?)),
            leaf => leaf,
        })
    }

    pub fn differentiate(&self, variable: &str) -> Result<Self, SymbolicError> {
        use SymbolicExpr::*;
        let d = |expr: &Self| expr.differentiate(variable);
        let result = match self {
            Constant(_) => integer(0),
            Variable(name) => integer(i128::from(name == variable)),
            Add(a,b) => Add(Box::new(d(a)?),Box::new(d(b)?)),
            Sub(a,b) => Sub(Box::new(d(a)?),Box::new(d(b)?)),
            Mul(a,b) => Add(
                Box::new(Mul(Box::new(d(a)?),b.clone())),
                Box::new(Mul(a.clone(),Box::new(d(b)?))),
            ),
            Div(a,b) => Div(
                Box::new(Sub(
                    Box::new(Mul(Box::new(d(a)?),b.clone())),
                    Box::new(Mul(a.clone(),Box::new(d(b)?))),
                )),
                Box::new(Pow(b.clone(),2)),
            ),
            Pow(a,n) if *n == 0 => integer(0),
            Pow(a,n) => Mul(
                Box::new(Mul(Box::new(integer(i128::from(*n))),Box::new(Pow(a.clone(),n-1)))),
                Box::new(d(a)?),
            ),
            Neg(a) => Neg(Box::new(d(a)?)),
            Sin(a) => Mul(Box::new(Cos(a.clone())),Box::new(d(a)?)),
            Cos(a) => Neg(Box::new(Mul(Box::new(Sin(a.clone())),Box::new(d(a)?)))),
            Exp(a) => Mul(Box::new(Exp(a.clone())),Box::new(d(a)?)),
            Ln(a) => Div(Box::new(d(a)?),a.clone()),
            Sqrt(a) => Div(Box::new(d(a)?),Box::new(Mul(Box::new(integer(2)),Box::new(Sqrt(a.clone()))))),
        };
        result.simplify()
    }

    pub fn evaluate(&self, variables: &HashMap<String, f64>) -> Result<f64, SymbolicError> {
        use SymbolicExpr::*;
        let value = match self {
            Constant(r) => r.numerator() as f64 / r.denominator() as f64,
            Variable(name) => *variables.get(name).ok_or(SymbolicError::DomainError)?,
            Add(a,b) => a.evaluate(variables)? + b.evaluate(variables)?,
            Sub(a,b) => a.evaluate(variables)? - b.evaluate(variables)?,
            Mul(a,b) => a.evaluate(variables)? * b.evaluate(variables)?,
            Div(a,b) => {
                let denominator = b.evaluate(variables)?;
                if denominator == 0.0 { return Err(SymbolicError::DivisionByZero); }
                a.evaluate(variables)? / denominator
            }
            Pow(a,n) => a.evaluate(variables)?.powi(*n as i32),
            Neg(a) => -a.evaluate(variables)?,
            Sin(a) => a.evaluate(variables)?.sin(),
            Cos(a) => a.evaluate(variables)?.cos(),
            Exp(a) => a.evaluate(variables)?.exp(),
            Ln(a) => {
                let x = a.evaluate(variables)?;
                if x <= 0.0 { return Err(SymbolicError::DomainError); }
                x.ln()
            }
            Sqrt(a) => {
                let x = a.evaluate(variables)?;
                if x < 0.0 { return Err(SymbolicError::DomainError); }
                x.sqrt()
            }
        };
        if value.is_finite() { Ok(value) } else { Err(SymbolicError::DomainError) }
    }
}

#[cfg(test)]
mod tests {
    use super::{SymbolicError, SymbolicExpr};
    use std::collections::HashMap;

    #[test]
    fn exact_rational_algebra_simplifies_without_float_rounding() {
        let half = SymbolicExpr::rational(1,2).unwrap();
        let expression = SymbolicExpr::Add(Box::new(half.clone()),Box::new(half));
        assert_eq!(expression.simplify().unwrap(), SymbolicExpr::integer(1));
    }

    #[test]
    fn symbolic_derivative_combines_polynomial_and_trigonometric_rules() {
        use SymbolicExpr::*;
        let x = Box::new(SymbolicExpr::variable("x"));
        let expression = Add(Box::new(Pow(x.clone(),3)),Box::new(Sin(x.clone())));
        let derivative = expression.differentiate("x").unwrap();
        let mut values = HashMap::new();
        values.insert("x".into(),2.0);
        let actual = derivative.evaluate(&values).unwrap();
        assert!((actual - (12.0 + 2.0_f64.cos())).abs() < 1e-10);
    }

    #[test]
    fn symbolic_evaluation_respects_partial_function_domains() {
        let x = SymbolicExpr::variable("x");
        let logarithm = SymbolicExpr::Ln(Box::new(x.clone()));
        let mut values = HashMap::new();
        values.insert("x".into(),-1.0);
        assert_eq!(logarithm.evaluate(&values),Err(SymbolicError::DomainError));
        let quotient = SymbolicExpr::Div(Box::new(SymbolicExpr::integer(1)),Box::new(x));
        values.insert("x".into(),0.0);
        assert_eq!(quotient.evaluate(&values),Err(SymbolicError::DivisionByZero));
    }
}
