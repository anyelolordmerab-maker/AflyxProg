//! Sound integer interval domain used by Aflyx's future contract verifier.
//!
//! Missing bounds represent infinity. Arithmetic that cannot be bounded safely
//! returns TOP rather than making an optimistic claim.

use std::collections::BTreeMap;

use crate::parser::Expr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interval {
    lower: Option<i128>,
    upper: Option<i128>,
    bottom: bool,
}

impl Interval {
    pub const fn top() -> Self {
        Self {
            lower: None,
            upper: None,
            bottom: false,
        }
    }

    pub const fn bottom() -> Self {
        Self {
            lower: None,
            upper: None,
            bottom: true,
        }
    }

    pub const fn constant(value: i128) -> Self {
        Self {
            lower: Some(value),
            upper: Some(value),
            bottom: false,
        }
    }

    pub fn new(lower: Option<i128>, upper: Option<i128>) -> Self {
        if matches!((lower, upper), (Some(low), Some(high)) if low > high) {
            Self::bottom()
        } else {
            Self {
                lower,
                upper,
                bottom: false,
            }
        }
    }

    pub const fn lower(self) -> Option<i128> {
        self.lower
    }

    pub const fn upper(self) -> Option<i128> {
        self.upper
    }

    pub const fn is_bottom(self) -> bool {
        self.bottom
    }

    pub const fn is_top(self) -> bool {
        !self.bottom && self.lower.is_none() && self.upper.is_none()
    }

    pub fn is_singleton(self) -> Option<i128> {
        match (self.bottom, self.lower, self.upper) {
            (false, Some(low), Some(high)) if low == high => Some(low),
            _ => None,
        }
    }

    pub fn contains(self, value: i128) -> bool {
        !self.bottom
            && self.lower.is_none_or(|lower| value >= lower)
            && self.upper.is_none_or(|upper| value <= upper)
    }

    /// Least upper bound: the smallest interval containing both operands.
    pub fn join(self, other: Self) -> Self {
        if self.bottom {
            return other;
        }
        if other.bottom {
            return self;
        }

        Self::new(
            match (self.lower, other.lower) {
                (Some(a), Some(b)) => Some(a.min(b)),
                _ => None,
            },
            match (self.upper, other.upper) {
                (Some(a), Some(b)) => Some(a.max(b)),
                _ => None,
            },
        )
    }

    /// Greatest lower bound: the intersection of both intervals.
    pub fn meet(self, other: Self) -> Self {
        if self.bottom || other.bottom {
            return Self::bottom();
        }

        Self::new(
            match (self.lower, other.lower) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (None, value) | (value, None) => value,
            },
            match (self.upper, other.upper) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (None, value) | (value, None) => value,
            },
        )
    }

    /// Widening guarantees convergence of ascending interval chains.
    pub fn widen(self, next: Self) -> Self {
        if self.bottom {
            return next;
        }
        if next.bottom {
            return self;
        }

        let lower = match (self.lower, next.lower) {
            (Some(old), Some(new)) if new < old => None,
            (Some(old), Some(_)) => Some(old),
            (Some(_), None) | (None, _) => None,
        };
        let upper = match (self.upper, next.upper) {
            (Some(old), Some(new)) if new > old => None,
            (Some(old), Some(_)) => Some(old),
            (Some(_), None) | (None, _) => None,
        };

        Self::new(lower, upper)
    }

    pub fn add(self, rhs: Self) -> Self {
        self.binary_bounds(rhs, i128::checked_add)
    }

    pub fn sub(self, rhs: Self) -> Self {
        if self.bottom || rhs.bottom {
            return Self::bottom();
        }

        let lower = match (self.lower, rhs.upper) {
            (Some(a), Some(b)) => a.checked_sub(b),
            _ => None,
        };
        let upper = match (self.upper, rhs.lower) {
            (Some(a), Some(b)) => a.checked_sub(b),
            _ => None,
        };

        if (self.lower.is_some() && rhs.upper.is_some() && lower.is_none())
            || (self.upper.is_some() && rhs.lower.is_some() && upper.is_none())
        {
            return Self::top();
        }

        Self::new(lower, upper)
    }

    pub fn mul(self, rhs: Self) -> Self {
        if self.bottom || rhs.bottom {
            return Self::bottom();
        }

        let (Some(a), Some(b), Some(c), Some(d)) = (self.lower, self.upper, rhs.lower, rhs.upper)
        else {
            if self.is_singleton() == Some(0) || rhs.is_singleton() == Some(0) {
                return Self::constant(0);
            }
            return Self::top();
        };

        let Some(values) = [
            a.checked_mul(c),
            a.checked_mul(d),
            b.checked_mul(c),
            b.checked_mul(d),
        ]
        .into_iter()
        .collect::<Option<Vec<_>>>() else {
            return Self::top();
        };

        Self::new(values.iter().min().copied(), values.iter().max().copied())
    }

    pub fn div(self, rhs: Self) -> Self {
        if self.bottom || rhs.bottom {
            return Self::bottom();
        }
        if rhs.contains(0) {
            return Self::top();
        }

        let (Some(a), Some(b), Some(c), Some(d)) = (self.lower, self.upper, rhs.lower, rhs.upper)
        else {
            return Self::top();
        };

        let Some(values) = [
            a.checked_div(c),
            a.checked_div(d),
            b.checked_div(c),
            b.checked_div(d),
        ]
        .into_iter()
        .collect::<Option<Vec<_>>>() else {
            return Self::top();
        };

        Self::new(values.iter().min().copied(), values.iter().max().copied())
    }

    pub fn rem(self, rhs: Self) -> Self {
        if self.bottom || rhs.bottom {
            return Self::bottom();
        }
        if rhs.contains(0) {
            return Self::top();
        }

        let max_abs = match (rhs.lower, rhs.upper) {
            (Some(a), Some(b)) => a.unsigned_abs().max(b.unsigned_abs()).checked_sub(1),
            _ => None,
        };
        let Some(max_abs) = max_abs else {
            return Self::top();
        };
        let Ok(bound) = i128::try_from(max_abs) else {
            return Self::top();
        };

        let lower = if self.lower.is_some_and(|value| value >= 0) {
            0
        } else {
            -bound
        };
        let upper = if self.upper.is_some_and(|value| value <= 0) {
            0
        } else {
            bound
        };

        Self::new(Some(lower), Some(upper))
    }

    fn binary_bounds(self, rhs: Self, operation: fn(i128, i128) -> Option<i128>) -> Self {
        if self.bottom || rhs.bottom {
            return Self::bottom();
        }

        let lower = match (self.lower, rhs.lower) {
            (Some(a), Some(b)) => operation(a, b),
            _ => None,
        };
        let upper = match (self.upper, rhs.upper) {
            (Some(a), Some(b)) => operation(a, b),
            _ => None,
        };

        if (self.lower.is_some() && rhs.lower.is_some() && lower.is_none())
            || (self.upper.is_some() && rhs.upper.is_some() && upper.is_none())
        {
            return Self::top();
        }

        Self::new(lower, upper)
    }
}

pub type Environment = BTreeMap<String, Interval>;

/// Evaluate the integer portion of an expression abstractly.
/// Unsupported expressions conservatively produce TOP.
pub fn evaluate(expr: &Expr, environment: &Environment) -> Interval {
    match expr {
        Expr::Number(value, _) => value
            .parse::<i128>()
            .map(Interval::constant)
            .unwrap_or_else(|_| Interval::top()),
        Expr::Name(name, _) => environment.get(name).copied().unwrap_or_else(Interval::top),
        Expr::Unary {
            operator, operand, ..
        } if operator == "-" => {
            let value = evaluate(operand, environment);
            if value.is_bottom() {
                return value;
            }

            let lower = value.upper().and_then(i128::checked_neg);
            let upper = value.lower().and_then(i128::checked_neg);
            if (value.upper().is_some() && lower.is_none())
                || (value.lower().is_some() && upper.is_none())
            {
                Interval::top()
            } else {
                Interval::new(lower, upper)
            }
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } => {
            let lhs = evaluate(left, environment);
            let rhs = evaluate(right, environment);
            match operator.as_str() {
                "+" => lhs.add(rhs),
                "-" => lhs.sub(rhs),
                "*" => lhs.mul(rhs),
                "/" => lhs.div(rhs),
                "%" => lhs.rem(rhs),
                _ => Interval::top(),
            }
        }
        Expr::String(..) | Expr::Bool(..) | Expr::Call { .. } | Expr::Unary { .. } => {
            Interval::top()
        }
    }
}


/// Returns a truth value only when interval bounds prove or refute a condition.
/// `None` means UNKNOWN; callers must preserve runtime checks in that case.
pub fn prove_condition(expr: &Expr, environment: &Environment) -> Option<bool> {
    match expr {
        Expr::Bool(value, _) => Some(*value),
        Expr::Unary {
            operator, operand, ..
        } if operator == "!" => prove_condition(operand, environment).map(|value| !value),
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if operator == "y" => {
            match (
                prove_condition(left, environment),
                prove_condition(right, environment),
            ) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            }
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if operator == "o" => {
            match (
                prove_condition(left, environment),
                prove_condition(right, environment),
            ) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            }
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
            let lhs = evaluate(left, environment);
            let rhs = evaluate(right, environment);
            // An empty abstract state represents an unreachable path; every
            // predicate is then vacuously true on that path.
            if lhs.is_bottom() || rhs.is_bottom() {
                return Some(true);
            }
            let definitely_true = match operator.as_str() {
                "==" => lhs
                    .is_singleton()
                    .is_some_and(|v| rhs.is_singleton() == Some(v)),
                "!=" => {
                    lhs.upper().zip(rhs.lower()).is_some_and(|(a, b)| a < b)
                        || rhs.upper().zip(lhs.lower()).is_some_and(|(a, b)| a < b)
                }
                "<" => lhs.upper().zip(rhs.lower()).is_some_and(|(a, b)| a < b),
                "<=" => lhs.upper().zip(rhs.lower()).is_some_and(|(a, b)| a <= b),
                ">" => lhs.lower().zip(rhs.upper()).is_some_and(|(a, b)| a > b),
                ">=" => lhs.lower().zip(rhs.upper()).is_some_and(|(a, b)| a >= b),
                _ => false,
            };
            if definitely_true {
                return Some(true);
            }
            let definitely_false = match operator.as_str() {
                "==" => {
                    lhs.upper().zip(rhs.lower()).is_some_and(|(a, b)| a < b)
                        || rhs.upper().zip(lhs.lower()).is_some_and(|(a, b)| a < b)
                }
                "!=" => lhs
                    .is_singleton()
                    .is_some_and(|v| rhs.is_singleton() == Some(v)),
                "<" => lhs.lower().zip(rhs.upper()).is_some_and(|(a, b)| a >= b),
                "<=" => lhs.lower().zip(rhs.upper()).is_some_and(|(a, b)| a > b),
                ">" => lhs.upper().zip(rhs.lower()).is_some_and(|(a, b)| a <= b),
                ">=" => lhs.upper().zip(rhs.lower()).is_some_and(|(a, b)| a < b),
                _ => false,
            };
            definitely_false.then_some(false)
        }
        _ => None,
    }
}

/// Refines a variable's interval under a supported true comparison.
/// Unsupported predicates leave the environment unchanged (sound but less precise).
pub fn assume_condition(expr: &Expr, environment: &mut Environment) {
    match expr {
        Expr::Bool(false, _) => {
            // The current environment does not carry an explicit reachability bit.
            // Keep existing facts rather than erasing them and pretending to model bottom.
        }
        Expr::Unary {
            operator, operand, ..
        } if operator == "!" => {
            // Negated predicates are deliberately not narrowed yet.
            let _ = operand;
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if operator == "y" => {
            assume_condition(left, environment);
            assume_condition(right, environment);
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } => {
            let (name, value, reversed) = match (&**left, &**right) {
                (Expr::Name(name, _), Expr::Number(value, _)) => (name, value, false),
                (Expr::Number(value, _), Expr::Name(name, _)) => (name, value, true),
                _ => return,
            };
            let Ok(value) = value.parse::<i128>() else {
                return;
            };
            let op = if reversed {
                match operator.as_str() {
                    "<" => ">",
                    "<=" => ">=",
                    ">" => "<",
                    ">=" => "<=",
                    other => other,
                }
            } else {
                operator.as_str()
            };
            let constraint = match op {
                ">" => value
                    .checked_add(1)
                    .map(|low| Interval::new(Some(low), None)),
                ">=" => Some(Interval::new(Some(value), None)),
                "<" => value
                    .checked_sub(1)
                    .map(|high| Interval::new(None, Some(high))),
                "<=" => Some(Interval::new(None, Some(value))),
                "==" => Some(Interval::constant(value)),
                _ => None,
            };
            if let Some(constraint) = constraint {
                let current = environment.get(name).copied().unwrap_or_else(Interval::top);
                environment.insert(name.clone(), current.meet(constraint));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn condition(source: &str) -> Expr {
        let (expr, errors) = crate::parser::parse_expression(source);
        assert!(errors.is_empty(), "{errors:?}");
        expr.expect("valid expression")
    }

    #[test]
    fn assumptions_narrow_intervals_and_prove_bounds() {
        let mut env = Environment::new();
        assume_condition(&condition("edad >= 18 y edad <= 65"), &mut env);
        assert_eq!(env.get("edad"), Some(&Interval::new(Some(18), Some(65))));
        assert_eq!(prove_condition(&condition("edad > 0"), &env), Some(true));
        assert_eq!(prove_condition(&condition("edad < 0"), &env), Some(false));
    }

    #[test]
    fn contradictory_assumptions_make_the_path_unreachable() {
        let mut env = Environment::new();
        assume_condition(&condition("x > 5 y x < 2"), &mut env);
        assert!(env.get("x").is_some_and(|interval| interval.is_bottom()));
        assert_eq!(prove_condition(&condition("x == 3"), &env), Some(true));
    }

    #[test]
    fn unknown_conditions_never_become_proofs() {
        let env = Environment::new();
        assert_eq!(prove_condition(&condition("valor > 0"), &env), None);
    }

    #[test]
    fn reversed_comparisons_refine_the_correct_bound() {
        let mut env = Environment::new();
        assume_condition(&condition("100 > edad"), &mut env);
        assert_eq!(env.get("edad"), Some(&Interval::new(None, Some(99))));
    }

    #[test]
    fn join_and_meet_form_expected_bounds() {
        let a = Interval::new(Some(1), Some(5));
        let b = Interval::new(Some(4), Some(9));
        assert_eq!(a.join(b), Interval::new(Some(1), Some(9)));
        assert_eq!(a.meet(b), Interval::new(Some(4), Some(5)));
    }

    #[test]
    fn disjoint_meet_is_bottom() {
        assert!(
            Interval::new(Some(1), Some(2))
                .meet(Interval::new(Some(3), Some(4)))
                .is_bottom()
        );
    }

    #[test]
    fn widening_forgets_expanding_upper_bound() {
        let old = Interval::new(Some(0), Some(10));
        let next = Interval::new(Some(0), Some(11));
        assert_eq!(old.widen(next), Interval::new(Some(0), None));
    }

    #[test]
    fn widening_preserves_soundness_when_bound_becomes_unbounded() {
        let old = Interval::new(Some(0), Some(10));
        let next = Interval::new(None, Some(10));
        assert_eq!(old.widen(next), Interval::new(None, Some(10)));
    }

    #[test]
    fn arithmetic_preserves_sound_bounds() {
        let a = Interval::new(Some(2), Some(4));
        let b = Interval::new(Some(3), Some(5));
        assert_eq!(a.add(b), Interval::new(Some(5), Some(9)));
        assert_eq!(a.sub(b), Interval::new(Some(-3), Some(1)));
        assert_eq!(a.mul(b), Interval::new(Some(6), Some(20)));
        assert_eq!(a.div(b), Interval::new(Some(0), Some(1)));
    }

    #[test]
    fn division_by_zero_is_unknown_not_a_proof() {
        let a = Interval::constant(12);
        let b = Interval::new(Some(-1), Some(1));
        assert!(a.div(b).is_top());
    }

    #[test]
    fn overflow_degrades_to_top() {
        let a = Interval::constant(i128::MAX);
        assert!(a.add(Interval::constant(1)).is_top());
    }

    #[test]
    fn zero_times_unbounded_interval_is_zero() {
        assert_eq!(
            Interval::constant(0).mul(Interval::top()),
            Interval::constant(0)
        );
    }

    #[test]
    fn remainder_respects_dividend_sign() {
        let positive = Interval::new(Some(10), Some(20));
        let negative_divisor = Interval::new(Some(-4), Some(-2));
        assert_eq!(
            positive.rem(negative_divisor),
            Interval::new(Some(0), Some(3))
        );
    }
}
