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

    #[allow(clippy::should_implement_trait)] // checked interval transfer function
    pub fn add(self, rhs: Self) -> Self {
        self.binary_bounds(rhs, i128::checked_add)
    }

    #[allow(clippy::should_implement_trait)] // checked interval transfer function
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

    #[allow(clippy::should_implement_trait)] // checked interval transfer function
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

    #[allow(clippy::should_implement_trait)] // checked interval transfer function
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

    #[allow(clippy::should_implement_trait)] // checked interval transfer function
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
pub type SymbolEnvironment = BTreeMap<crate::symbols::SymbolId, Interval>;

fn evaluate_with<K, F>(
    expr: &Expr,
    environment: &BTreeMap<K, Interval>,
    resolve_name: F,
) -> Interval
where
    K: Ord + Clone,
    F: Fn(&str, crate::Span) -> Option<K> + Copy,
{
    match expr {
        Expr::Number(value, _) => value
            .parse::<i128>()
            .map(Interval::constant)
            .unwrap_or_else(|_| Interval::top()),
        Expr::Name(name, span) => resolve_name(name, *span)
            .and_then(|key| environment.get(&key).copied())
            .unwrap_or_else(Interval::top),
        Expr::Unary {
            operator, operand, ..
        } if operator == "-" => {
            let value = evaluate_with(operand, environment, resolve_name);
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
            if operator == "-"
                && let (Expr::Name(left_name, left_span), Expr::Name(right_name, right_span)) =
                    (&**left, &**right)
                && let Some(left_id) = resolve_name(left_name, *left_span)
                && Some(left_id) == resolve_name(right_name, *right_span)
            {
                return Interval::constant(0);
            }
            let lhs = evaluate_with(left, environment, resolve_name);
            let rhs = evaluate_with(right, environment, resolve_name);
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

/// Evaluate the integer portion of an expression abstractly.
/// Unsupported expressions conservatively produce TOP.
pub fn evaluate(expr: &Expr, environment: &Environment) -> Interval {
    evaluate_with(expr, environment, |name, _| Some(name.to_owned()))
}

/// Evaluate expressions using lexical SymbolId identity, preserving shadowed locals.
pub fn evaluate_with_symbols(
    expr: &Expr,
    resolution: &crate::symbols::Resolution,
    environment: &SymbolEnvironment,
) -> Interval {
    evaluate_with(expr, environment, |_, span| {
        resolution.reference_at(span.start)
    })
}

fn prove_condition_with<K, F>(
    expr: &Expr,
    environment: &BTreeMap<K, Interval>,
    resolve_name: F,
) -> Option<bool>
where
    K: Ord + Clone,
    F: Fn(&str, crate::Span) -> Option<K> + Copy,
{
    match expr {
        Expr::Bool(value, _) => Some(*value),
        Expr::Unary {
            operator, operand, ..
        } if operator == "!" => {
            prove_condition_with(operand, environment, resolve_name).map(|value| !value)
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if operator == "y" => {
            match (
                prove_condition_with(left, environment, resolve_name),
                prove_condition_with(right, environment, resolve_name),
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
                prove_condition_with(left, environment, resolve_name),
                prove_condition_with(right, environment, resolve_name),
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
            if let (Expr::Name(left_name, left_span), Expr::Name(right_name, right_span)) =
                (&**left, &**right)
            {
                let left_id = resolve_name(left_name, *left_span);
                let right_id = resolve_name(right_name, *right_span);
                if left_id.is_some() && left_id == right_id {
                    return Some(matches!(operator.as_str(), "==" | "<=" | ">="));
                }
            }
            let lhs = evaluate_with(left, environment, resolve_name);
            let rhs = evaluate_with(right, environment, resolve_name);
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

/// Returns true/false only when interval bounds establish the condition.
/// Unknown means callers must preserve runtime checks.
pub fn prove_condition(expr: &Expr, environment: &Environment) -> Option<bool> {
    prove_condition_with(expr, environment, |name, _| Some(name.to_owned()))
}

/// Prove a condition using resolved symbol identities rather than source names.
pub fn prove_condition_with_symbols(
    expr: &Expr,
    resolution: &crate::symbols::Resolution,
    environment: &SymbolEnvironment,
) -> Option<bool> {
    prove_condition_with(expr, environment, |_, span| {
        resolution.reference_at(span.start)
    })
    .or_else(|| crate::logic::prove_expr_condition(expr, resolution))
}

fn invert_comparison(operator: &str) -> Option<&'static str> {
    Some(match operator {
        "==" => "!=",
        "!=" => "==",
        "<" => ">=",
        "<=" => ">",
        ">" => "<=",
        ">=" => "<",
        _ => return None,
    })
}

fn reverse_comparison(operator: &str) -> Option<&'static str> {
    Some(match operator {
        "==" => "==",
        "!=" => "!=",
        "<" => ">",
        "<=" => ">=",
        ">" => "<",
        ">=" => "<=",
        _ => return None,
    })
}

fn assume_condition_with<K, F>(
    expr: &Expr,
    truth: bool,
    environment: &mut BTreeMap<K, Interval>,
    resolve_name: F,
) where
    K: Ord + Clone,
    F: Fn(&str, crate::Span) -> Option<K> + Copy,
{
    match expr {
        Expr::Bool(..) => {}
        Expr::Unary {
            operator, operand, ..
        } if operator == "!" => {
            assume_condition_with(operand, !truth, environment, resolve_name);
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if (operator == "y" && truth) || (operator == "o" && !truth) => {
            assume_condition_with(left, truth, environment, resolve_name);
            assume_condition_with(right, truth, environment, resolve_name);
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
            let (name, name_span, value, reversed) = match (&**left, &**right) {
                (Expr::Name(name, span), other) => (
                    name,
                    *span,
                    evaluate_with(other, environment, resolve_name).is_singleton(),
                    false,
                ),
                (other, Expr::Name(name, span)) => (
                    name,
                    *span,
                    evaluate_with(other, environment, resolve_name).is_singleton(),
                    true,
                ),
                _ => return,
            };
            let Some(value) = value else {
                return;
            };
            let Some(mut op) = (if truth {
                Some(operator.as_str())
            } else {
                invert_comparison(operator)
            }) else {
                return;
            };
            if reversed {
                let Some(reversed_op) = reverse_comparison(op) else {
                    return;
                };
                op = reversed_op;
            }
            let Some(key) = resolve_name(name, name_span) else {
                return;
            };
            let current = environment.get(&key).copied().unwrap_or_else(Interval::top);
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
                "!=" if current.is_singleton() == Some(value) => Some(Interval::bottom()),
                "!=" if current.lower() == Some(value) => value
                    .checked_add(1)
                    .map(|lower| Interval::new(Some(lower), current.upper())),
                "!=" if current.upper() == Some(value) => value
                    .checked_sub(1)
                    .map(|upper| Interval::new(current.lower(), Some(upper))),
                "!=" => None,
                _ => None,
            };
            if let Some(constraint) = constraint {
                environment.insert(key, current.meet(constraint));
            }
        }
        _ => {
            // A true disjunction or false conjunction is a union of states.
            // A single-interval environment cannot represent that union soundly.
        }
    }
}

/// Refine the environment under the assumption that expr is true.
pub fn assume_condition(expr: &Expr, environment: &mut Environment) {
    assume_condition_result(expr, true, environment);
}

/// Refine the environment under a known true or false branch condition.
/// Unsupported/disjunctive cases are left unchanged, never narrowed unsafely.
pub fn assume_condition_result(expr: &Expr, truth: bool, environment: &mut Environment) {
    assume_condition_with(expr, truth, environment, |name, _| Some(name.to_owned()));
}

/// Symbol-aware refinement; shadowed variables retain independent intervals.
pub fn assume_condition_with_symbols(
    expr: &Expr,
    resolution: &crate::symbols::Resolution,
    environment: &mut SymbolEnvironment,
) {
    assume_condition_result_with_symbols(expr, true, resolution, environment);
}

/// Refine a true or false branch using lexical SymbolId references.
pub fn assume_condition_result_with_symbols(
    expr: &Expr,
    truth: bool,
    resolution: &crate::symbols::Resolution,
    environment: &mut SymbolEnvironment,
) {
    assume_condition_with(expr, truth, environment, |_, span| {
        resolution.reference_at(span.start)
    });
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntervalAnalysis {
    pub name: String,
    /// None means the CFG block is unreachable.
    pub in_states: Vec<Option<SymbolEnvironment>>,
    pub out_states: Vec<Option<SymbolEnvironment>>,
    pub reachable: Vec<bool>,
    /// Feasible predecessor edges after constant and interval refinement.
    pub predecessors: Vec<Vec<usize>>,
}

fn type_interval(name: &str) -> Interval {
    match name {
        "Entero8" => Interval::new(Some(i8::MIN as i128), Some(i8::MAX as i128)),
        "Entero16" => Interval::new(Some(i16::MIN as i128), Some(i16::MAX as i128)),
        "Entero32" => Interval::new(Some(i32::MIN as i128), Some(i32::MAX as i128)),
        "Entero64" => Interval::new(Some(i64::MIN as i128), Some(i64::MAX as i128)),
        "Entero128" => Interval::new(Some(i128::MIN), Some(i128::MAX)),
        "Natural" => Interval::new(Some(0), None),
        _ => Interval::top(),
    }
}

fn collect_block_ranges(
    block: &crate::program::Block,
    resolution: &crate::symbols::Resolution,
    ranges: &mut SymbolEnvironment,
) {
    for statement in &block.statements {
        match statement {
            crate::program::Statement::Let {
                type_name: Some(name),
                span,
                ..
            }
            | crate::program::Statement::Declare {
                type_name: name,
                span,
                ..
            } => {
                if let Some(id) = resolution.declaration_at(span.start) {
                    ranges.insert(id, type_interval(name));
                }
            }
            crate::program::Statement::If {
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                collect_block_ranges(then_branch, resolution, ranges);
                for (_, branch) in else_if_branches {
                    collect_block_ranges(branch, resolution, ranges);
                }
                if let Some(branch) = else_branch {
                    collect_block_ranges(branch, resolution, ranges);
                }
            }
            crate::program::Statement::While { body, .. } => {
                collect_block_ranges(body, resolution, ranges);
            }
            _ => {}
        }
    }
}

fn declared_ranges(
    program: &crate::program::Program,
    resolution: &crate::symbols::Resolution,
) -> SymbolEnvironment {
    let mut ranges = SymbolEnvironment::new();
    for item in &program.items {
        match item {
            crate::program::Item::Function(function) => {
                for parameter in &function.parameters {
                    if let Some(id) = resolution.declaration_at(parameter.span.start) {
                        ranges.insert(id, type_interval(&parameter.type_name));
                    }
                }
                collect_block_ranges(&function.body, resolution, &mut ranges);
            }
            crate::program::Item::Principal(block) => {
                collect_block_ranges(block, resolution, &mut ranges);
            }
        }
    }
    ranges
}

fn environment_reachable(environment: &SymbolEnvironment) -> bool {
    !environment.values().any(|interval| interval.is_bottom())
}

fn merge_environments(
    current: &SymbolEnvironment,
    incoming: &SymbolEnvironment,
    widen: bool,
) -> SymbolEnvironment {
    let keys = current
        .keys()
        .chain(incoming.keys())
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    keys.into_iter()
        .map(|id| {
            let left = current.get(&id).copied().unwrap_or_else(Interval::top);
            let right = incoming.get(&id).copied().unwrap_or_else(Interval::top);
            (
                id,
                if widen {
                    left.widen(right)
                } else {
                    left.join(right)
                },
            )
        })
        .collect()
}

/// Keep a value precise only when its entire abstract range is representable
/// by the declared type. Intersecting with the type range would discard
/// overflowing executions and could falsely prove a path unreachable.
fn preserve_typed_range(value: Interval, range: Interval) -> Interval {
    if value.is_bottom() {
        return value;
    }

    let lower_is_representable = match (value.lower(), range.lower()) {
        (_, None) => true,
        (Some(value), Some(minimum)) => value >= minimum,
        (None, Some(_)) => false,
    };
    let upper_is_representable = match (value.upper(), range.upper()) {
        (_, None) => true,
        (Some(value), Some(maximum)) => value <= maximum,
        (None, Some(_)) => false,
    };

    if lower_is_representable && upper_is_representable {
        value
    } else {
        Interval::top()
    }
}

fn transfer_statement(
    statement: &crate::program::Statement,
    resolution: &crate::symbols::Resolution,
    ranges: &SymbolEnvironment,
    environment: &mut SymbolEnvironment,
) {
    match statement {
        crate::program::Statement::Let { value, span, .. } => {
            if let Some(id) = resolution.declaration_at(span.start) {
                let value = evaluate_with_symbols(value, resolution, environment);
                let value = ranges
                    .get(&id)
                    .map_or(value, |range| preserve_typed_range(value, *range));
                environment.insert(id, value);
            }
        }
        crate::program::Statement::Declare { span, .. } => {
            if let Some(id) = resolution.declaration_at(span.start) {
                environment.insert(id, ranges.get(&id).copied().unwrap_or_else(Interval::top));
            }
        }
        crate::program::Statement::Assign { value, span, .. } => {
            if let Some(id) = resolution.reference_at(span.start) {
                let value = evaluate_with_symbols(value, resolution, environment);
                let value = ranges
                    .get(&id)
                    .map_or(value, |range| preserve_typed_range(value, *range));
                environment.insert(id, value);
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)] // explicit fixed-point propagation state
fn propagate_state(
    source: usize,
    target: usize,
    incoming: SymbolEnvironment,
    states: &mut [Option<SymbolEnvironment>],
    updates: &mut [usize],
    queue: &mut std::collections::VecDeque<usize>,
    queued: &mut [bool],
    predecessors: &mut [Vec<usize>],
) {
    if !environment_reachable(&incoming) || target >= states.len() {
        return;
    }
    if !predecessors[target].contains(&source) {
        predecessors[target].push(source);
    }
    let next = match states[target].as_ref() {
        Some(current) => merge_environments(current, &incoming, updates[target] >= 3),
        None => incoming,
    };
    if states[target].as_ref() != Some(&next) {
        states[target] = Some(next);
        updates[target] += 1;
        if !queued[target] {
            queue.push_back(target);
            queued[target] = true;
        }
    }
}

fn combine_proofs(
    left: Option<bool>,
    relational: Option<bool>,
    congruence: Option<bool>,
) -> (Option<bool>, bool) {
    let mut result = None;
    for proof in [left, relational, congruence].into_iter().flatten() {
        if result.is_some_and(|previous| previous != proof) {
            return (None, true);
        }
        result = Some(proof);
    }
    (result, false)
}

fn refine_environment_with_dbm(
    environment: &mut SymbolEnvironment,
    relational: &crate::relational::DifferenceBounds,
) {
    for symbol in relational.variables() {
        let (lower, upper) = relational.interval_bounds(*symbol);
        if lower.is_none() && upper.is_none() {
            continue;
        }
        let current = environment
            .get(symbol)
            .copied()
            .unwrap_or_else(Interval::top);
        environment.insert(*symbol, current.meet(Interval::new(lower, upper)));
    }
}

fn refine_environment_with_congruence(
    environment: &mut SymbolEnvironment,
    congruence: &crate::congruence::CongruenceEnvironment,
) {
    for (symbol, value) in congruence {
        if value.is_constant() {
            let exact = Interval::new(Some(value.residue()), Some(value.residue()));
            let current = environment
                .get(symbol)
                .copied()
                .unwrap_or_else(Interval::top);
            environment.insert(*symbol, current.meet(exact));
        }
    }
}

fn reduce_dbm_congruence(
    relational: &mut crate::relational::DifferenceBounds,
    congruence: &mut crate::congruence::CongruenceEnvironment,
) -> bool {
    loop {
        let previous_relational = relational.clone();
        let previous_congruence = congruence.clone();
        let variables = relational.variables().to_vec();

        for symbol in &variables {
            let (lower, upper) = relational.interval_bounds(*symbol);
            if let (Some(lower), Some(upper)) = (lower, upper)
                && lower == upper
            {
                let current = congruence
                    .get(symbol)
                    .copied()
                    .unwrap_or_else(crate::congruence::Congruence::top);
                let Some(refined) = current.meet(crate::congruence::Congruence::constant(lower))
                else {
                    return false;
                };
                congruence.insert(*symbol, refined);
            }
        }

        for x in &variables {
            for y in &variables {
                if x == y {
                    continue;
                }
                let (Some(offset), Some(reverse)) = (
                    relational.difference_bound(Some(*x), Some(*y)),
                    relational.difference_bound(Some(*y), Some(*x)),
                ) else {
                    continue;
                };
                if reverse.checked_neg() != Some(offset) {
                    continue;
                }

                let y_value = congruence
                    .get(y)
                    .copied()
                    .unwrap_or_else(crate::congruence::Congruence::top);
                let implied_x = y_value.add(crate::congruence::Congruence::constant(offset));
                let current_x = congruence
                    .get(x)
                    .copied()
                    .unwrap_or_else(crate::congruence::Congruence::top);
                let Some(refined_x) = current_x.meet(implied_x) else {
                    return false;
                };
                congruence.insert(*x, refined_x);

                let x_value = congruence
                    .get(x)
                    .copied()
                    .unwrap_or_else(crate::congruence::Congruence::top);
                let implied_y = x_value.sub(crate::congruence::Congruence::constant(offset));
                let current_y = congruence
                    .get(y)
                    .copied()
                    .unwrap_or_else(crate::congruence::Congruence::top);
                let Some(refined_y) = current_y.meet(implied_y) else {
                    return false;
                };
                congruence.insert(*y, refined_y);
            }
        }

        for (symbol, value) in congruence.iter() {
            if value.is_constant() {
                relational.constrain_equal(Some(*symbol), None, value.residue());
            }
        }
        if relational.is_bottom() {
            return false;
        }
        if *relational == previous_relational && *congruence == previous_congruence {
            return true;
        }
    }
}

fn reduced_domain_states(
    relational: Option<&crate::relational::DifferenceBounds>,
    congruence: Option<&crate::congruence::CongruenceEnvironment>,
) -> (
    Option<crate::relational::DifferenceBounds>,
    Option<crate::congruence::CongruenceEnvironment>,
) {
    let mut relational = relational.cloned();
    let mut congruence = congruence.cloned();
    if let (Some(relational_state), Some(congruence_state)) = (&mut relational, &mut congruence)
        && !reduce_dbm_congruence(relational_state, congruence_state)
    {
        return (None, None);
    }
    (relational, congruence)
}

fn analyze_cfg(
    cfg: &crate::cfg::ControlFlowGraph,
    resolution: &crate::symbols::Resolution,
    ranges: &SymbolEnvironment,
    initial: SymbolEnvironment,
    relational: &crate::relational::RelationalAnalysis,
    congruence: &crate::congruence::CongruenceAnalysis,
) -> IntervalAnalysis {
    let count = cfg.blocks.len();
    let mut in_states = vec![None; count];
    let mut out_states = vec![None; count];
    let mut updates = vec![0; count];
    let mut queue = std::collections::VecDeque::new();
    let mut queued = vec![false; count];
    let mut predecessors = vec![Vec::new(); count];

    if cfg.entry < count {
        in_states[cfg.entry] = Some(initial);
        queue.push_back(cfg.entry);
        queued[cfg.entry] = true;
    }

    while let Some(block_id) = queue.pop_front() {
        queued[block_id] = false;
        let Some(mut output) = in_states[block_id].clone() else {
            continue;
        };
        let (relational_input, congruence_input) = reduced_domain_states(
            relational.in_states.get(block_id).and_then(Option::as_ref),
            congruence.in_states.get(block_id).and_then(Option::as_ref),
        );
        if let Some(relational_input) = relational_input.as_ref() {
            refine_environment_with_dbm(&mut output, relational_input);
        }
        if let Some(congruence_input) = congruence_input.as_ref() {
            refine_environment_with_congruence(&mut output, congruence_input);
        }
        if !environment_reachable(&output) {
            continue;
        }

        let block = &cfg.blocks[block_id];
        for statement in &block.statements {
            transfer_statement(statement, resolution, ranges, &mut output);
        }
        let (relational_output, congruence_output) = reduced_domain_states(
            relational.out_states.get(block_id).and_then(Option::as_ref),
            congruence.out_states.get(block_id).and_then(Option::as_ref),
        );
        if let Some(relational_output) = relational_output.as_ref() {
            refine_environment_with_dbm(&mut output, relational_output);
        }
        if let Some(congruence_output) = congruence_output.as_ref() {
            refine_environment_with_congruence(&mut output, congruence_output);
        }
        out_states[block_id] = Some(output.clone());

        match &block.terminator {
            crate::cfg::Terminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                let interval_proven = prove_condition_with_symbols(condition, resolution, &output);
                let relational_proven = relational_output.as_ref().and_then(|state| {
                    crate::relational::prove_condition(condition, resolution, state)
                });
                let congruence_proven = congruence_output.as_ref().and_then(|state| {
                    crate::congruence::prove_condition(condition, resolution, state)
                });
                let (proven, conflict) =
                    combine_proofs(interval_proven, relational_proven, congruence_proven);
                if proven != Some(false) {
                    let mut then_state = output.clone();
                    if !conflict {
                        assume_condition_result_with_symbols(
                            condition,
                            true,
                            resolution,
                            &mut then_state,
                        );
                        let (relational_then, congruence_then) = reduced_domain_states(
                            relational
                                .in_states
                                .get(*then_block)
                                .and_then(Option::as_ref),
                            congruence
                                .in_states
                                .get(*then_block)
                                .and_then(Option::as_ref),
                        );
                        if let Some(relational_then) = relational_then.as_ref() {
                            refine_environment_with_dbm(&mut then_state, relational_then);
                        }
                        if let Some(congruence_then) = congruence_then.as_ref() {
                            refine_environment_with_congruence(&mut then_state, congruence_then);
                        }
                    }
                    propagate_state(
                        block_id,
                        *then_block,
                        then_state,
                        &mut in_states,
                        &mut updates,
                        &mut queue,
                        &mut queued,
                        &mut predecessors,
                    );
                }
                if proven != Some(true) {
                    let mut else_state = output.clone();
                    if !conflict {
                        assume_condition_result_with_symbols(
                            condition,
                            false,
                            resolution,
                            &mut else_state,
                        );
                        let (relational_else, congruence_else) = reduced_domain_states(
                            relational
                                .in_states
                                .get(*else_block)
                                .and_then(Option::as_ref),
                            congruence
                                .in_states
                                .get(*else_block)
                                .and_then(Option::as_ref),
                        );
                        if let Some(relational_else) = relational_else.as_ref() {
                            refine_environment_with_dbm(&mut else_state, relational_else);
                        }
                        if let Some(congruence_else) = congruence_else.as_ref() {
                            refine_environment_with_congruence(&mut else_state, congruence_else);
                        }
                    }
                    propagate_state(
                        block_id,
                        *else_block,
                        else_state,
                        &mut in_states,
                        &mut updates,
                        &mut queue,
                        &mut queued,
                        &mut predecessors,
                    );
                }
            }
            terminator => {
                for target in terminator.successors() {
                    let mut next = output.clone();
                    let (relational_target, congruence_target) = reduced_domain_states(
                        relational.in_states.get(target).and_then(Option::as_ref),
                        congruence.in_states.get(target).and_then(Option::as_ref),
                    );
                    if let Some(relational_target) = relational_target.as_ref() {
                        refine_environment_with_dbm(&mut next, relational_target);
                    }
                    if let Some(congruence_target) = congruence_target.as_ref() {
                        refine_environment_with_congruence(&mut next, congruence_target);
                    }
                    propagate_state(
                        block_id,
                        target,
                        next,
                        &mut in_states,
                        &mut updates,
                        &mut queue,
                        &mut queued,
                        &mut predecessors,
                    );
                }
            }
        }
    }

    let reachable = in_states.iter().map(Option::is_some).collect();
    IntervalAnalysis {
        name: cfg.name.clone(),
        in_states,
        out_states,
        reachable,
        predecessors,
    }
}

/// Run interval abstract interpretation for every function and the principal block.
pub fn analyze_program(
    program: &crate::program::Program,
    resolution: &crate::symbols::Resolution,
) -> Vec<IntervalAnalysis> {
    let ranges = declared_ranges(program, resolution);
    let relational = crate::relational::analyze_program(program, resolution);
    let congruence = crate::congruence::analyze_program(program, resolution);
    crate::cfg::build_program(program)
        .into_iter()
        .zip(relational)
        .zip(congruence)
        .map(|((cfg, relational), congruence)| {
            let initial = cfg
                .declaration_start
                .and_then(|start| resolution.declaration_at(start))
                .map(|function| resolution.parameter_symbols(function))
                .unwrap_or_default()
                .into_iter()
                .map(|id| (id, ranges.get(&id).copied().unwrap_or_else(Interval::top)))
                .collect();
            analyze_cfg(&cfg, resolution, &ranges, initial, &relational, &congruence)
        })
        .collect()
}

fn check_expression_divisions(
    expression: &Expr,
    resolution: &crate::symbols::Resolution,
    environment: &SymbolEnvironment,
    diagnostics: &mut Vec<crate::Diagnostic>,
) {
    match expression {
        Expr::Binary {
            left,
            operator,
            right,
            span,
        } => {
            check_expression_divisions(left, resolution, environment, diagnostics);
            check_expression_divisions(right, resolution, environment, diagnostics);
            if matches!(operator.as_str(), "/" | "%")
                && evaluate_with_symbols(right, resolution, environment).is_singleton() == Some(0)
            {
                diagnostics.push(crate::Diagnostic {
                   code: None,

                    code: None,
                    message: if operator == "/" {
                        "División por cero demostrada por análisis de intervalos".into()
                    } else {
                        "Módulo por cero demostrado por análisis de intervalos".into()
                    },
                    span: *span,
                });
            }
        }
        Expr::Call {
            callee, arguments, ..
        } => {
            check_expression_divisions(callee, resolution, environment, diagnostics);
            for argument in arguments {
                check_expression_divisions(argument, resolution, environment, diagnostics);
            }
        }
        Expr::Unary { operand, .. } => {
            check_expression_divisions(operand, resolution, environment, diagnostics);
        }
        Expr::Number(..) | Expr::String(..) | Expr::Bool(..) | Expr::Name(..) => {}
    }
}

/// Diagnose divisions/moduli by zero only when interval facts prove the divisor is zero.
pub fn check_division_by_zero(
    program: &crate::program::Program,
    resolution: &crate::symbols::Resolution,
) -> Vec<crate::Diagnostic> {
    let analyses = analyze_program(program, resolution);
    check_division_by_zero_with_analyses(program, resolution, &analyses)
}

fn statement_source_span(statement: &crate::program::Statement) -> crate::Span {
    match statement {
        crate::program::Statement::Let { span, .. }
        | crate::program::Statement::Declare { span, .. }
        | crate::program::Statement::Return { span, .. }
        | crate::program::Statement::Break { span }
        | crate::program::Statement::Continue { span }
        | crate::program::Statement::Assign { span, .. }
        | crate::program::Statement::If { span, .. }
        | crate::program::Statement::While { span, .. } => *span,
    }
}

/// Report source statements made unreachable by proven interval constraints.
pub fn check_unreachable_blocks(
    program: &crate::program::Program,
    resolution: &crate::symbols::Resolution,
) -> Vec<crate::Diagnostic> {
    let analyses = analyze_program(program, resolution);
    check_unreachable_blocks_with_analyses(program, &analyses)
}

pub(crate) fn check_unreachable_blocks_with_analyses(
    program: &crate::program::Program,
    analyses: &[IntervalAnalysis],
) -> Vec<crate::Diagnostic> {
    let graphs = crate::cfg::build_program(program);
    let mut diagnostics = Vec::new();
    for (cfg, analysis) in graphs.iter().zip(analyses) {
        for (index, block) in cfg.blocks.iter().enumerate() {
            if analysis.reachable.get(index) == Some(&false) {
                let interval_proven = cfg.blocks.iter().enumerate().any(|(source, predecessor)| {
                    if analysis.reachable.get(source) != Some(&true)
                        || !analysis
                            .out_states
                            .get(source)
                            .and_then(Option::as_ref)
                            .is_some_and(environment_reachable)
                    {
                        return false;
                    }
                    match &predecessor.terminator {
                        crate::cfg::Terminator::Branch {
                            condition,
                            then_block,
                            else_block,
                        } if *then_block == index || *else_block == index => {
                            crate::semantic::constant_boolean(condition).is_none()
                        }
                        _ => false,
                    }
                });
                if interval_proven && let Some(statement) = block.statements.first() {
                    diagnostics.push(crate::Diagnostic {
                       code: None,

                        code: None,
                        message: "Código inalcanzable demostrado por análisis de intervalos".into(),
                        span: statement_source_span(statement),
                    });
                }
            }
        }
    }
    diagnostics
}

/// Check division operations using an already computed interval fixed point.
pub(crate) fn check_division_by_zero_with_analyses(
    program: &crate::program::Program,
    resolution: &crate::symbols::Resolution,
    analyses: &[IntervalAnalysis],
) -> Vec<crate::Diagnostic> {
    let ranges = declared_ranges(program, resolution);
    let graphs = crate::cfg::build_program(program);
    let mut diagnostics = Vec::new();

    for (cfg, analysis) in graphs.iter().zip(analyses) {
        for (block_id, block) in cfg.blocks.iter().enumerate() {
            let Some(mut environment) = analysis.in_states[block_id].clone() else {
                continue;
            };
            if !environment_reachable(&environment) {
                continue;
            }
            for statement in &block.statements {
                match statement {
                    crate::program::Statement::Let { value, .. }
                    | crate::program::Statement::Assign { value, .. }
                    | crate::program::Statement::Return {
                        value: Some(value), ..
                    } => {
                        check_expression_divisions(
                            value,
                            resolution,
                            &environment,
                            &mut diagnostics,
                        );
                    }
                    crate::program::Statement::If { condition, .. }
                    | crate::program::Statement::While { condition, .. } => {
                        check_expression_divisions(
                            condition,
                            resolution,
                            &environment,
                            &mut diagnostics,
                        );
                    }
                    _ => {}
                }
                transfer_statement(statement, resolution, &ranges, &mut environment);
                if !environment_reachable(&environment) {
                    break;
                }
            }

            if !environment_reachable(&environment) {
                continue;
            }
            match &block.terminator {
                crate::cfg::Terminator::Branch { condition, .. } => {
                    check_expression_divisions(
                        condition,
                        resolution,
                        &environment,
                        &mut diagnostics,
                    );
                }
                crate::cfg::Terminator::Return(Some(value)) => {
                    check_expression_divisions(value, resolution, &environment, &mut diagnostics);
                }
                _ => {}
            }
        }
    }

    diagnostics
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
    fn false_branch_refines_the_complement_of_a_comparison() {
        let mut env = Environment::new();
        assume_condition_result(&condition("edad < 18"), false, &mut env);
        assert_eq!(env.get("edad"), Some(&Interval::new(Some(18), None)));
    }

    #[test]
    fn negated_comparisons_refine_the_correct_interval() {
        let mut env = Environment::new();
        assume_condition(&condition("!(edad >= 18)"), &mut env);
        assert_eq!(env.get("edad"), Some(&Interval::new(None, Some(17))));
    }

    #[test]
    fn false_disjunction_refines_both_conjunctive_complements() {
        let mut env = Environment::new();
        assume_condition_result(&condition("x > 0 o x < -5"), false, &mut env);
        assert_eq!(env.get("x"), Some(&Interval::new(Some(-5), Some(0))));
    }

    #[test]
    fn true_disjunction_is_not_unsoundly_narrowed_to_one_branch() {
        let mut env = Environment::new();
        assume_condition(&condition("x > 10 o x < -10"), &mut env);
        assert_eq!(env.get("x"), None);
    }

    #[test]
    fn assumptions_accept_negative_and_computed_integer_bounds() {
        let mut env = Environment::new();
        assume_condition(&condition("x > -1"), &mut env);
        assume_condition(&condition("x < 2 + 3"), &mut env);
        assert_eq!(env.get("x"), Some(&Interval::new(Some(0), Some(4))));
    }

    #[test]
    fn not_equal_assumption_detects_a_contradictory_singleton() {
        let mut env = Environment::from([("x".to_owned(), Interval::constant(7))]);
        assume_condition(&condition("x != 7"), &mut env);
        assert!(env["x"].is_bottom());
    }

    #[test]
    fn not_equal_assumption_refines_a_boundary_without_losing_soundness() {
        let mut env = Environment::from([("x".to_owned(), Interval::new(Some(0), None))]);
        assume_condition(&condition("x != 0"), &mut env);
        assert_eq!(env["x"], Interval::new(Some(1), None));
    }

    #[test]
    fn symbol_aware_refinement_keeps_shadowed_variables_independent() {
        use crate::program::{Item, Statement, parse_program};
        use crate::symbols::resolve;

        let source = concat!(
            "principal:\n",
            "    var dato: Entero64\n",
            "    si dato > 25:\n",
            "        var dato: Entero64\n",
            "        si dato > 5:\n",
            "            let copia = dato\n",
        );
        let (program, errors) = parse_program(source);
        assert!(errors.is_empty(), "{errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);

        let Item::Principal(block) = &program.items[0] else {
            panic!("expected principal");
        };
        let Statement::If {
            condition: outer,
            then_branch,
            ..
        } = &block.statements[1]
        else {
            panic!("expected outer if");
        };
        let Statement::If {
            condition: inner, ..
        } = &then_branch.statements[1]
        else {
            panic!("expected inner if");
        };
        let outer_id = resolution.reference_at(outer.span().start).unwrap();
        let inner_id = resolution.reference_at(inner.span().start).unwrap();
        assert_ne!(outer_id, inner_id);

        let mut env = SymbolEnvironment::from([
            (outer_id, Interval::new(Some(0), Some(100))),
            (inner_id, Interval::new(Some(0), Some(10))),
        ]);
        assume_condition_with_symbols(inner, &resolution, &mut env);
        assert_eq!(env.get(&inner_id), Some(&Interval::new(Some(6), Some(10))));
        assert_eq!(env.get(&outer_id), Some(&Interval::new(Some(0), Some(100))));
    }

    #[test]
    fn identical_symbol_subtraction_is_exactly_zero() {
        let expression = condition("x - x");
        let environment = Environment::from([("x".to_owned(), Interval::top())]);
        assert_eq!(evaluate(&expression, &environment), Interval::constant(0));
    }

    #[test]
    fn identical_symbol_comparisons_are_proven() {
        let expression = condition("x == x");
        let environment = Environment::from([("x".to_owned(), Interval::top())]);
        assert_eq!(prove_condition(&expression, &environment), Some(true));
    }

    #[test]
    fn interval_cfg_analysis_refines_zero_divisor_branches() {
        use crate::program::parse_program;
        use crate::symbols::resolve;

        let source = concat!(
            "funcion dividir(divisor: Entero32) -> Entero32:\n",
            "    si divisor == 0:\n",
            "        retornar 10 / divisor\n",
            "    retornar 0\n",
        );
        let (program, errors) = parse_program(source);
        assert!(errors.is_empty(), "{errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);

        let analysis = analyze_program(&program, &resolution);
        assert_eq!(analysis.len(), 1);
        assert!(analysis[0].reachable.iter().any(|reachable| *reachable));
        let diagnostics = check_division_by_zero(&program, &resolution);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert!(
            diagnostics[0]
                .message
                .contains("demostrada por análisis de intervalos")
        );
    }

    #[test]
    fn interval_cfg_analysis_proves_positive_branch_divisors_nonzero() {
        use crate::program::parse_program;
        use crate::symbols::resolve;

        let source = concat!(
            "funcion dividir(divisor: Entero32) -> Entero32:\n",
            "    si divisor > 0:\n",
            "        retornar 10 / divisor\n",
            "    retornar 0\n",
        );
        let (program, errors) = parse_program(source);
        assert!(errors.is_empty(), "{errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
        assert!(check_division_by_zero(&program, &resolution).is_empty());
    }

    #[test]
    fn interval_cfg_analysis_converges_on_loop_back_edges() {
        use crate::program::parse_program;
        use crate::symbols::resolve;

        let source = concat!(
            "funcion contar() -> Entero32:\n",
            "    var valor: Entero32\n",
            "    valor = 0\n",
            "    mientras valor < 10:\n",
            "        valor = valor + 1\n",
            "    retornar valor\n",
        );
        let (program, errors) = parse_program(source);
        assert!(errors.is_empty(), "{errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
        let analysis = analyze_program(&program, &resolution);
        assert_eq!(analysis.len(), 1);
        let graphs = crate::cfg::build_program(&program);
        assert_eq!(graphs.len(), 1);
        let exit = graphs[0].exit;
        assert_eq!(analysis[0].reachable.len(), graphs[0].blocks.len());
        for (block, reachable) in analysis[0].reachable.iter().enumerate() {
            assert_eq!(
                *reachable,
                block != exit,
                "unexpected reachability for block {block}: {analysis:#?}"
            );
        }
    }

    #[test]
    fn typed_overflow_never_becomes_an_unreachable_state() {
        let signed_byte = type_interval("Entero8");

        assert_eq!(
            preserve_typed_range(Interval::constant(127), signed_byte),
            Interval::constant(127)
        );
        assert_eq!(
            preserve_typed_range(Interval::constant(128), signed_byte),
            Interval::top()
        );
        assert_eq!(
            preserve_typed_range(Interval::new(Some(-127), Some(128)), signed_byte),
            Interval::top()
        );
        assert_eq!(
            preserve_typed_range(Interval::bottom(), signed_byte),
            Interval::bottom()
        );
    }

    #[test]
    fn cfg_analysis_does_not_prune_paths_on_possible_integer_overflow() {
        use crate::program::{Item, Statement, parse_program};
        use crate::symbols::resolve;

        let source = concat!(
            "funcion puede_desbordar(valor: Entero8) -> Booleano:\n",
            "    var resultado: Entero8\n",
            "    resultado = valor + 1\n",
            "    retornar resultado == -128\n",
        );
        let (program, errors) = parse_program(source);
        assert!(errors.is_empty(), "{errors:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);

        let Item::Function(function) = &program.items[0] else {
            panic!("expected function");
        };
        let Statement::Declare { span, .. } = &function.body.statements[0] else {
            panic!("expected typed declaration");
        };
        let result_id = resolution
            .declaration_at(span.start)
            .expect("resolved local");
        let analysis = analyze_program(&program, &resolution);
        assert!(
            analysis
                .iter()
                .flat_map(|function| &function.out_states)
                .any(|state| state
                    .as_ref()
                    .and_then(|environment| environment.get(&result_id))
                    == Some(&Interval::top())),
            "possible overflow must become unknown, not bottom: {analysis:#?}"
        );
    }

    #[test]
    fn finite_interval_arithmetic_overapproximates_every_concrete_result() {
        for left_min in -3..=3 {
            for left_max in left_min..=3 {
                let left = Interval::new(Some(left_min), Some(left_max));
                for right_min in -3..=3 {
                    for right_max in right_min..=3 {
                        let right = Interval::new(Some(right_min), Some(right_max));
                        let abstract_results = [
                            left.add(right),
                            left.sub(right),
                            left.mul(right),
                            left.div(right),
                            left.rem(right),
                        ];

                        for lhs in left_min..=left_max {
                            for rhs in right_min..=right_max {
                                let concrete = [
                                    Some(lhs + rhs),
                                    Some(lhs - rhs),
                                    Some(lhs * rhs),
                                    (rhs != 0).then(|| lhs / rhs),
                                    (rhs != 0).then(|| lhs % rhs),
                                ];
                                for (index, result) in concrete.into_iter().enumerate() {
                                    if let Some(result) = result {
                                        assert!(
                                            abstract_results[index].contains(result),
                                            "abstract result {:?} omitted {lhs} op {rhs} = {result}",
                                            abstract_results[index]
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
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

    #[test]
    fn relational_cfg_analysis_prunes_nested_contradictory_branch() {
        use crate::cfg::Terminator;
        use crate::parser::Expr;
        use crate::program::parse_program;
        use crate::symbols::resolve;

        let source = concat!(
            "modulo prueba\n",
            "funcion ordenar(x: Entero64, limite: Entero64) -> Entero64:\n",
            "    si x < limite:\n",
            "        si x >= limite:\n",
            "            retornar 1\n",
            "        retornar 2\n",
            "    retornar 3\n",
            "principal:\n",
            "    let resultado = ordenar(1, 2)\n",
        );
        let (program, diagnostics) = parse_program(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);

        let cfg = crate::cfg::build_program(&program)
            .into_iter()
            .find(|cfg| cfg.name == "ordenar")
            .expect("function CFG must exist");
        let analysis = analyze_program(&program, &resolution)
            .into_iter()
            .find(|analysis| analysis.name == "ordenar")
            .expect("function interval analysis must exist");
        let impossible = cfg
            .blocks
            .iter()
            .find_map(|block| match &block.terminator {
                Terminator::Branch {
                    condition: Expr::Binary { operator, .. },
                    then_block,
                    ..
                } if operator == ">=" => Some(*then_block),
                _ => None,
            })
            .expect("nested comparison branch must exist");
        assert!(!analysis.reachable[impossible]);
        assert!(analysis.in_states[impossible].is_none());
    }

    #[test]
    fn interval_cfg_analysis_uses_congruence_to_prune_modulo_branch() {
        use crate::cfg::Terminator;
        use crate::parser::Expr;
        use crate::program::parse_program;
        use crate::symbols::resolve;

        let source = concat!(
            "modulo prueba\n",
            "funcion pares(n: Natural) -> Entero64:\n",
            "    var i: Natural = 0\n",
            "    mientras i < n:\n",
            "        i = i + 2\n",
            "    si i % 2 == 0:\n",
            "        retornar 1\n",
            "    sino:\n",
            "        retornar 0\n",
            "principal:\n",
            "    let resultado = pares(10)\n",
        );
        let (program, diagnostics) = parse_program(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
        let cfg = crate::cfg::build_program(&program)
            .into_iter()
            .find(|cfg| cfg.name == "pares")
            .expect("function CFG must exist");
        let analysis = analyze_program(&program, &resolution)
            .into_iter()
            .find(|analysis| analysis.name == "pares")
            .expect("interval analysis must exist");
        let else_block = cfg
            .blocks
            .iter()
            .find_map(|block| match &block.terminator {
                Terminator::Branch {
                    condition: Expr::Binary { left, operator, .. },
                    else_block,
                    ..
                } if operator == "=="
                    && matches!(
                        left.as_ref(),
                        Expr::Binary { operator, .. } if operator == "%"
                    ) =>
                {
                    Some(*else_block)
                }
                _ => None,
            })
            .expect("modulo comparison branch must exist");
        assert!(!analysis.reachable[else_block]);
    }
    #[test]
    fn conflicting_abstract_proofs_disable_branch_refinement() {
        assert_eq!(combine_proofs(Some(true), Some(false), None), (None, true));
        assert_eq!(
            combine_proofs(Some(true), None, Some(true)),
            (Some(true), false)
        );
    }

    #[test]
    fn dbm_equality_propagates_residues_between_congruence_classes() {
        let x = crate::symbols::SymbolId(1);
        let y = crate::symbols::SymbolId(2);
        let mut relational = crate::relational::DifferenceBounds::new();
        relational.constrain_equal(Some(x), Some(y), 1);
        let mut congruence = crate::congruence::CongruenceEnvironment::new();
        congruence.insert(y, crate::congruence::Congruence::new(0, 2));

        assert!(reduce_dbm_congruence(&mut relational, &mut congruence));
        assert_eq!(
            congruence.get(&x),
            Some(&crate::congruence::Congruence::new(1, 2))
        );
    }

    #[test]
    fn inconsistent_dbm_and_congruence_product_fails_open() {
        let x = crate::symbols::SymbolId(1);
        let y = crate::symbols::SymbolId(2);
        let mut relational = crate::relational::DifferenceBounds::new();
        relational.constrain_equal(Some(x), Some(y), 0);
        let mut congruence = crate::congruence::CongruenceEnvironment::new();
        congruence.insert(x, crate::congruence::Congruence::new(0, 2));
        congruence.insert(y, crate::congruence::Congruence::new(1, 2));

        assert!(!reduce_dbm_congruence(&mut relational, &mut congruence));
    }

    #[test]
    fn relational_equality_and_congruence_prune_cross_domain_parity_branch() {
        use crate::cfg::Terminator;
        use crate::parser::Expr;
        use crate::program::parse_program;
        use crate::symbols::resolve;

        let source = concat!(
            "modulo prueba\n",
            "funcion relacion(x: Entero64, limite: Entero64) -> Entero64:\n",
            "    si x == limite + 1:\n",
            "        si limite % 2 == 0:\n",
            "            si x % 2 == 0:\n",
            "                retornar 1\n",
            "            retornar 2\n",
            "        retornar 3\n",
            "    retornar 4\n",
            "principal:\n",
            "    let resultado = relacion(3, 2)\n",
        );
        let (program, diagnostics) = parse_program(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
        let cfg = crate::cfg::build_program(&program)
            .into_iter()
            .find(|cfg| cfg.name == "relacion")
            .expect("function CFG must exist");
        let analysis = analyze_program(&program, &resolution)
            .into_iter()
            .find(|analysis| analysis.name == "relacion")
            .expect("interval analysis must exist");
        let impossible = cfg
            .blocks
            .iter()
            .find_map(|block| match &block.terminator {
                Terminator::Branch {
                    condition: Expr::Binary { left, operator, .. },
                    then_block,
                    ..
                } if operator == "=="
                    && matches!(
                        left.as_ref(),
                        Expr::Binary {
                            left: modulo_left,
                            operator,
                            ..
                        } if operator == "%"
                            && matches!(
                                modulo_left.as_ref(),
                                Expr::Name(name, _) if name == "x"
                            )
                    ) =>
                {
                    Some(*then_block)
                }
                _ => None,
            })
            .expect("nested parity branch must exist");
        assert!(!analysis.reachable[impossible]);
    }
}
