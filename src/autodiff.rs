//! Reverse-mode automatic differentiation for scalar computation graphs.

use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TAPE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutodiffError {
    ForeignValue,
    InvalidValue,
    DivisionByZero,
    LogDomain,
    PowerDomain,
    NonFiniteValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Value {
    tape_id: u64,
    index: usize,
}

#[derive(Debug, Clone, Copy)]
enum Operation {
    Leaf,
    Add(usize, usize),
    Sub(usize, usize),
    Mul(usize, usize),
    Div(usize, usize),
    Neg(usize),
    Exp(usize),
    Ln(usize),
    Tanh(usize),
    Relu(usize),
    Powf(usize, f64),
}

#[derive(Debug, Clone, Copy)]
struct Node {
    value: f64,
    operation: Operation,
}

#[derive(Debug)]
pub struct Tape {
    id: u64,
    nodes: Vec<Node>,
}

impl Default for Tape {
    fn default() -> Self {
        Self::new()
    }
}

impl Tape {
    pub fn new() -> Self {
        let id = NEXT_TAPE_ID.fetch_add(1, Ordering::Relaxed);
        Self {
            id,
            nodes: Vec::new(),
        }
    }

    pub fn variable(&mut self, value: f64) -> Result<Value, AutodiffError> {
        self.push(value, Operation::Leaf)
    }

    pub fn constant(&mut self, value: f64) -> Result<Value, AutodiffError> {
        self.variable(value)
    }

    fn push(&mut self, value: f64, operation: Operation) -> Result<Value, AutodiffError> {
        if !value.is_finite() {
            return Err(AutodiffError::NonFiniteValue);
        }
        let index = self.nodes.len();
        self.nodes.push(Node { value, operation });
        Ok(Value {
            tape_id: self.id,
            index,
        })
    }

    fn node(&self, value: Value) -> Result<Node, AutodiffError> {
        if value.tape_id != self.id {
            return Err(AutodiffError::ForeignValue);
        }
        self.nodes
            .get(value.index)
            .copied()
            .ok_or(AutodiffError::InvalidValue)
    }

    pub fn value(&self, value: Value) -> Result<f64, AutodiffError> {
        Ok(self.node(value)?.value)
    }

    pub fn add(&mut self, left: Value, right: Value) -> Result<Value, AutodiffError> {
        let a = self.node(left)?.value;
        let b = self.node(right)?.value;
        self.push(a + b, Operation::Add(left.index, right.index))
    }

    pub fn sub(&mut self, left: Value, right: Value) -> Result<Value, AutodiffError> {
        let a = self.node(left)?.value;
        let b = self.node(right)?.value;
        self.push(a - b, Operation::Sub(left.index, right.index))
    }

    pub fn mul(&mut self, left: Value, right: Value) -> Result<Value, AutodiffError> {
        let a = self.node(left)?.value;
        let b = self.node(right)?.value;
        self.push(a * b, Operation::Mul(left.index, right.index))
    }

    pub fn div(&mut self, left: Value, right: Value) -> Result<Value, AutodiffError> {
        let a = self.node(left)?.value;
        let b = self.node(right)?.value;
        if b == 0.0 {
            return Err(AutodiffError::DivisionByZero);
        }
        self.push(a / b, Operation::Div(left.index, right.index))
    }

    pub fn neg(&mut self, input: Value) -> Result<Value, AutodiffError> {
        let value = self.node(input)?.value;
        self.push(-value, Operation::Neg(input.index))
    }

    pub fn exp(&mut self, input: Value) -> Result<Value, AutodiffError> {
        let value = self.node(input)?.value.exp();
        self.push(value, Operation::Exp(input.index))
    }

    pub fn ln(&mut self, input: Value) -> Result<Value, AutodiffError> {
        let value = self.node(input)?.value;
        if value <= 0.0 {
            return Err(AutodiffError::LogDomain);
        }
        self.push(value.ln(), Operation::Ln(input.index))
    }

    pub fn tanh(&mut self, input: Value) -> Result<Value, AutodiffError> {
        let value = self.node(input)?.value.tanh();
        self.push(value, Operation::Tanh(input.index))
    }

    pub fn relu(&mut self, input: Value) -> Result<Value, AutodiffError> {
        let value = self.node(input)?.value.max(0.0);
        self.push(value, Operation::Relu(input.index))
    }

    /// Real-valued power is restricted to positive bases for a well-defined derivative.
    pub fn powf(&mut self, input: Value, exponent: f64) -> Result<Value, AutodiffError> {
        let base = self.node(input)?.value;
        if !exponent.is_finite() {
            return Err(AutodiffError::NonFiniteValue);
        }
        if base <= 0.0 {
            return Err(AutodiffError::PowerDomain);
        }
        self.push(base.powf(exponent), Operation::Powf(input.index, exponent))
    }

    pub fn backward(&self, output: Value, seed: f64) -> Result<Vec<f64>, AutodiffError> {
        self.node(output)?;
        if !seed.is_finite() {
            return Err(AutodiffError::NonFiniteValue);
        }
        let mut gradients = vec![0.0; self.nodes.len()];
        gradients[output.index] = seed;
        for index in (0..self.nodes.len()).rev() {
            let upstream = gradients[index];
            if upstream == 0.0 {
                continue;
            }
            match self.nodes[index].operation {
                Operation::Leaf => {}
                Operation::Add(left, right) => {
                    accumulate(&mut gradients, left, upstream)?;
                    accumulate(&mut gradients, right, upstream)?;
                }
                Operation::Sub(left, right) => {
                    accumulate(&mut gradients, left, upstream)?;
                    accumulate(&mut gradients, right, -upstream)?;
                }
                Operation::Mul(left, right) => {
                    accumulate(&mut gradients, left, upstream * self.nodes[right].value)?;
                    accumulate(&mut gradients, right, upstream * self.nodes[left].value)?;
                }
                Operation::Div(left, right) => {
                    let denominator = self.nodes[right].value;
                    accumulate(&mut gradients, left, upstream / denominator)?;
                    accumulate(
                        &mut gradients,
                        right,
                        -upstream * self.nodes[left].value / (denominator * denominator),
                    )?;
                }
                Operation::Neg(input) => accumulate(&mut gradients, input, -upstream)?,
                Operation::Exp(input) => {
                    accumulate(&mut gradients, input, upstream * self.nodes[index].value)?
                }
                Operation::Ln(input) => {
                    accumulate(&mut gradients, input, upstream / self.nodes[input].value)?
                }
                Operation::Tanh(input) => {
                    let value = self.nodes[index].value;
                    accumulate(&mut gradients, input, upstream * (1.0 - value * value))?;
                }
                Operation::Relu(input) => {
                    let derivative = if self.nodes[input].value > 0.0 {
                        1.0
                    } else {
                        0.0
                    };
                    accumulate(&mut gradients, input, upstream * derivative)?;
                }
                Operation::Powf(input, exponent) => {
                    let base = self.nodes[input].value;
                    let derivative = exponent * base.powf(exponent - 1.0);
                    accumulate(&mut gradients, input, upstream * derivative)?;
                }
            }
        }
        Ok(gradients)
    }

    pub fn gradient(&self, output: Value, input: Value) -> Result<f64, AutodiffError> {
        self.node(input)?;
        self.backward(output, 1.0)?
            .get(input.index)
            .copied()
            .ok_or(AutodiffError::InvalidValue)
    }
}

fn accumulate(gradients: &mut [f64], index: usize, contribution: f64) -> Result<(), AutodiffError> {
    let gradient = gradients
        .get_mut(index)
        .ok_or(AutodiffError::InvalidValue)?;
    *gradient += contribution;
    if gradient.is_finite() {
        Ok(())
    } else {
        Err(AutodiffError::NonFiniteValue)
    }
}

#[cfg(test)]
mod tests {
    use super::{AutodiffError, Tape};

    #[test]
    fn reverse_mode_accumulates_shared_subexpressions() {
        let mut tape = Tape::new();
        let x = tape.variable(3.0).unwrap();
        let square = tape.mul(x, x).unwrap();
        let output = tape.add(square, x).unwrap();
        assert_eq!(tape.value(output).unwrap(), 12.0);
        assert_eq!(tape.gradient(output, x).unwrap(), 7.0);
    }

    #[test]
    fn chain_rule_handles_transcendental_and_power_operations() {
        let mut tape = Tape::new();
        let x = tape.variable(2.0).unwrap();
        let square = tape.powf(x, 2.0).unwrap();
        let exponential = tape.exp(square).unwrap();
        let output = tape.ln(exponential).unwrap();
        assert!((tape.gradient(output, x).unwrap() - 4.0).abs() < 1e-12);
    }

    #[test]
    fn activation_and_tanh_gradients_are_defined() {
        let mut tape = Tape::new();
        let x = tape.variable(0.5).unwrap();
        let t = tape.tanh(x).unwrap();
        let y = tape.relu(t).unwrap();
        let gradient = tape.gradient(y, x).unwrap();
        assert!((gradient - (1.0 - tape.value(t).unwrap().powi(2))).abs() < 1e-12);
    }

    #[test]
    fn domain_errors_and_foreign_handles_are_rejected() {
        let mut tape = Tape::new();
        let x = tape.variable(0.0).unwrap();
        assert_eq!(tape.ln(x), Err(AutodiffError::LogDomain));
        assert_eq!(tape.powf(x, 2.0), Err(AutodiffError::PowerDomain));
        let mut other = Tape::new();
        let foreign = other.variable(1.0).unwrap();
        assert_eq!(tape.value(foreign), Err(AutodiffError::ForeignValue));
    }

    #[test]
    fn backward_accepts_a_custom_seed() {
        let mut tape = Tape::new();
        let x = tape.variable(4.0).unwrap();
        let y = tape.mul(x, x).unwrap();
        assert_eq!(tape.backward(y, 3.0).unwrap()[x_index(x)], 24.0);
    }

    fn x_index(value: super::Value) -> usize {
        value.index
    }
}
