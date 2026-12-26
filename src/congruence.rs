//! Congruence abstract domain for integer divisibility and residue analysis.
//!
//! A value represents { residue + k * modulus | k ∈ Z }.
//! Modulus 0 denotes one exact constant; modulus 1 denotes TOP.
//! Arithmetic is conservative: host-integer overflow widens to TOP.

use std::collections::{HashMap, VecDeque};

use crate::symbols::SymbolId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Congruence {
    residue: i128,
    modulus: i128,
}

impl Congruence {
    /// The unconstrained set of all integers.
    pub const fn top() -> Self {
        Self {
            residue: 0,
            modulus: 1,
        }
    }

    /// The singleton set containing exactly `value`.
    pub const fn constant(value: i128) -> Self {
        Self {
            residue: value,
            modulus: 0,
        }
    }

    /// Construct a normalized congruence. A negative modulus is invalid and
    /// conservatively produces TOP; zero denotes an exact constant.
    pub fn new(residue: i128, modulus: i128) -> Self {
        if modulus < 0 {
            return Self::top();
        }
        if modulus == 0 {
            return Self::constant(residue);
        }
        Self {
            residue: residue.rem_euclid(modulus),
            modulus,
        }
    }

    pub const fn residue(self) -> i128 {
        self.residue
    }

    pub const fn modulus(self) -> i128 {
        self.modulus
    }

    pub const fn is_top(self) -> bool {
        self.modulus == 1
    }

    pub const fn is_constant(self) -> bool {
        self.modulus == 0
    }

    pub fn contains(self, value: i128) -> bool {
        if self.modulus == 0 {
            value == self.residue
        } else {
            value.rem_euclid(self.modulus) == self.residue
        }
    }

    /// Least upper bound: the least congruence containing both operands.
    pub fn join(self, other: Self) -> Self {
        let Some(delta) = self
            .residue
            .checked_sub(other.residue)
            .and_then(i128::checked_abs)
        else {
            return Self::top();
        };
        Self::new(self.residue, gcd(gcd(self.modulus, other.modulus), delta))
    }

    /// Abstract negation; host-integer overflow widens to TOP.
    pub fn negate(self) -> Self {
        match self.residue.checked_neg() {
            Some(residue) => Self::new(residue, self.modulus),
            None => Self::top(),
        }
    }

    /// Intersects two congruence classes using the generalized Chinese remainder theorem.
    /// None denotes an empty intersection; arithmetic overflow conservatively yields TOP.
    pub fn meet(self, other: Self) -> Option<Self> {
        if self.modulus == 0 {
            return other.contains(self.residue).then_some(self);
        }
        if other.modulus == 0 {
            return self.contains(other.residue).then_some(other);
        }

        let gcd = gcd(self.modulus, other.modulus);
        let difference = other.residue.checked_sub(self.residue)?;
        if difference % gcd != 0 {
            return None;
        }
        let left_reduced = self.modulus / gcd;
        let right_reduced = other.modulus / gcd;
        let Some(modulus) = left_reduced.checked_mul(other.modulus) else {
            return Some(Self::top());
        };
        if right_reduced == 1 {
            return Some(Self::new(self.residue, modulus));
        }

        let Some((1, inverse, _)) = extended_gcd(left_reduced, right_reduced) else {
            return Some(Self::top());
        };
        let Some(step) = (difference / gcd)
            .checked_mul(inverse)
            .map(|value| value.rem_euclid(right_reduced))
        else {
            return Some(Self::top());
        };
        let Some(offset) = self.modulus.checked_mul(step) else {
            return Some(Self::top());
        };
        let Some(residue) = self.residue.checked_add(offset) else {
            return Some(Self::top());
        };
        Some(Self::new(residue, modulus))
    }

    /// Proves whether every represented value is divisible by a positive divisor.
    pub fn is_multiple_of(self, divisor: i128) -> Option<bool> {
        let divisor = divisor.checked_abs()?;
        if divisor == 0 {
            return None;
        }
        if self.modulus == 0 || self.modulus % divisor == 0 {
            Some(self.residue % divisor == 0)
        } else {
            None
        }
    }

    /// Abstract addition; contains every concrete pairwise sum.
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, other: Self) -> Self {
        let Some(residue) = self.residue.checked_add(other.residue) else {
            return Self::top();
        };
        Self::new(residue, gcd(self.modulus, other.modulus))
    }

    /// Abstract subtraction; contains every concrete pairwise difference.
    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, other: Self) -> Self {
        let Some(residue) = self.residue.checked_sub(other.residue) else {
            return Self::top();
        };
        Self::new(residue, gcd(self.modulus, other.modulus))
    }

    /// Abstract multiplication using the subgroup generated by a*n, b*m,
    /// and m*n for (a + mZ) * (b + nZ).
    #[allow(clippy::should_implement_trait)]
    pub fn mul(self, other: Self) -> Self {
        let Some(residue) = self.residue.checked_mul(other.residue) else {
            return Self::top();
        };
        let Some(first) = self
            .residue
            .checked_mul(other.modulus)
            .and_then(i128::checked_abs)
        else {
            return Self::top();
        };
        let Some(second) = other
            .residue
            .checked_mul(self.modulus)
            .and_then(i128::checked_abs)
        else {
            return Self::top();
        };
        let Some(third) = self.modulus.checked_mul(other.modulus) else {
            return Self::top();
        };
        Self::new(residue, gcd(gcd(first, second), third))
    }
}

fn extended_gcd(mut left: i128, mut right: i128) -> Option<(i128, i128, i128)> {
    let (mut old_left, mut left_coefficient) = (1_i128, 0_i128);
    let (mut old_right, mut right_coefficient) = (0_i128, 1_i128);
    while right != 0 {
        let quotient = left / right;
        (left, right) = (right, left.checked_sub(quotient.checked_mul(right)?)?);
        (old_left, left_coefficient) = (
            left_coefficient,
            old_left.checked_sub(quotient.checked_mul(left_coefficient)?)?,
        );
        (old_right, right_coefficient) = (
            right_coefficient,
            old_right.checked_sub(quotient.checked_mul(right_coefficient)?)?,
        );
    }
    Some((left, old_left, old_right))
}

fn gcd(mut left: i128, mut right: i128) -> i128 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left
}

pub type CongruenceEnvironment = HashMap<SymbolId, Congruence>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CongruenceAnalysis {
    pub name: String,
    pub in_states: Vec<Option<CongruenceEnvironment>>,
    pub out_states: Vec<Option<CongruenceEnvironment>>,
    pub reachable: Vec<bool>,
    pub predecessors: Vec<Vec<usize>>,
}

fn integer_constant(expression: &crate::parser::Expr) -> Option<i128> {
    use crate::parser::Expr;

    match expression {
        Expr::Number(value, _) => value.replace('_', "").parse().ok(),
        Expr::Unary {
            operator, operand, ..
        } if operator == "-" => integer_constant(operand)?.checked_neg(),
        _ => None,
    }
}

fn variable_symbol(
    expression: &crate::parser::Expr,
    resolution: &crate::symbols::Resolution,
) -> Option<SymbolId> {
    match expression {
        crate::parser::Expr::Name(_, span) => resolution.reference_at(span.start),
        _ => None,
    }
}

fn modulo_divisor(expression: &crate::parser::Expr) -> Option<i128> {
    use crate::parser::Expr;

    let Expr::Binary {
        left,
        operator,
        right,
        ..
    } = expression
    else {
        return None;
    };
    if operator != "%" || !matches!(left.as_ref(), Expr::Name(..)) {
        return None;
    }
    let divisor = integer_constant(right)?.checked_abs()?;
    (divisor > 0).then_some(divisor)
}

fn evaluate(
    expression: &crate::parser::Expr,
    resolution: &crate::symbols::Resolution,
    environment: &CongruenceEnvironment,
) -> Congruence {
    use crate::parser::Expr;

    match expression {
        Expr::Number(value, _) => value
            .replace('_', "")
            .parse::<i128>()
            .map_or_else(|_| Congruence::top(), Congruence::constant),
        Expr::Name(_, span) => resolution
            .reference_at(span.start)
            .and_then(|symbol| environment.get(&symbol).copied())
            .unwrap_or_else(Congruence::top),
        Expr::Unary {
            operator, operand, ..
        } if operator == "-" => evaluate(operand, resolution, environment).negate(),
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } => {
            let left = evaluate(left, resolution, environment);
            match operator.as_str() {
                "+" => left.add(evaluate(right, resolution, environment)),
                "-" => left.sub(evaluate(right, resolution, environment)),
                "*" => left.mul(evaluate(right, resolution, environment)),
                "%" => {
                    let Some(divisor) = integer_constant(right).and_then(i128::checked_abs) else {
                        return Congruence::top();
                    };
                    if divisor == 0 {
                        return Congruence::top();
                    }
                    if left.is_constant() {
                        Congruence::constant(left.residue() % divisor)
                    } else if let Some(true) = left.is_multiple_of(divisor) {
                        Congruence::constant(0)
                    } else if left.modulus() > 0 && left.modulus() % divisor == 0 {
                        Congruence::new(left.residue(), divisor)
                    } else {
                        Congruence::top()
                    }
                }
                _ => Congruence::top(),
            }
        }
        _ => Congruence::top(),
    }
}

fn prove_equality(
    left: &crate::parser::Expr,
    right: &crate::parser::Expr,
    resolution: &crate::symbols::Resolution,
    environment: &CongruenceEnvironment,
) -> Option<bool> {
    if let Some(divisor) = modulo_divisor(left) {
        let crate::parser::Expr::Binary { left, .. } = left else {
            return None;
        };
        let symbol = variable_symbol(left, resolution)?;
        if integer_constant(right)? != 0 {
            return None;
        }
        return environment
            .get(&symbol)
            .copied()
            .unwrap_or_else(Congruence::top)
            .is_multiple_of(divisor);
    }
    if let Some(divisor) = modulo_divisor(right) {
        let crate::parser::Expr::Binary {
            left: modulo_left, ..
        } = right
        else {
            return None;
        };
        let symbol = variable_symbol(modulo_left, resolution)?;
        if integer_constant(left)? != 0 {
            return None;
        }
        return environment
            .get(&symbol)
            .copied()
            .unwrap_or_else(Congruence::top)
            .is_multiple_of(divisor);
    }

    if let (Some(symbol), Some(constant)) =
        (variable_symbol(left, resolution), integer_constant(right))
    {
        let value = environment
            .get(&symbol)
            .copied()
            .unwrap_or_else(Congruence::top);
        if value.is_constant() {
            return Some(value.residue() == constant);
        }
        return (!value.contains(constant)).then_some(false);
    }
    if let (Some(constant), Some(symbol)) =
        (integer_constant(left), variable_symbol(right, resolution))
    {
        let value = environment
            .get(&symbol)
            .copied()
            .unwrap_or_else(Congruence::top);
        if value.is_constant() {
            return Some(value.residue() == constant);
        }
        return (!value.contains(constant)).then_some(false);
    }

    let left = evaluate(left, resolution, environment);
    let right = evaluate(right, resolution, environment);
    if left.is_constant() && right.is_constant() {
        Some(left.residue() == right.residue())
    } else {
        None
    }
}

pub fn prove_condition(
    expression: &crate::parser::Expr,
    resolution: &crate::symbols::Resolution,
    environment: &CongruenceEnvironment,
) -> Option<bool> {
    use crate::parser::Expr;

    match expression {
        Expr::Bool(value, _) => Some(*value),
        Expr::Unary {
            operator, operand, ..
        } if operator == "!" => {
            prove_condition(operand, resolution, environment).map(|value| !value)
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if operator == "y" => {
            match (
                prove_condition(left, resolution, environment),
                prove_condition(right, resolution, environment),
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
                prove_condition(left, resolution, environment),
                prove_condition(right, resolution, environment),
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
        } if operator == "==" || operator == "!=" => {
            let equality = prove_equality(left, right, resolution, environment);
            if operator == "==" {
                equality
            } else {
                equality.map(|value| !value)
            }
        }
        _ => None,
    }
}

fn assume_condition(
    expression: &crate::parser::Expr,
    truth: bool,
    resolution: &crate::symbols::Resolution,
    environment: &mut CongruenceEnvironment,
) -> bool {
    use crate::parser::Expr;

    match expression {
        Expr::Bool(value, _) => *value == truth,
        Expr::Unary {
            operator, operand, ..
        } if operator == "!" => assume_condition(operand, !truth, resolution, environment),
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if (operator == "y" && truth) || (operator == "o" && !truth) => {
            assume_condition(left, truth, resolution, environment)
                && assume_condition(right, truth, resolution, environment)
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if operator == "==" || operator == "!=" => {
            let equality_truth = if operator == "==" { truth } else { !truth };
            if let Some(divisor) = modulo_divisor(left) {
                let Some(symbol) = (match left.as_ref() {
                    Expr::Binary { left, .. } => variable_symbol(left, resolution),
                    _ => None,
                }) else {
                    return true;
                };
                if integer_constant(right) != Some(0) {
                    return true;
                }
                let current = environment
                    .get(&symbol)
                    .copied()
                    .unwrap_or_else(Congruence::top);
                if equality_truth {
                    let Some(refined) = current.meet(Congruence::new(0, divisor)) else {
                        return false;
                    };
                    environment.insert(symbol, refined);
                } else if current.is_multiple_of(divisor) == Some(true) {
                    return false;
                }
                return true;
            }
            if let Some(divisor) = modulo_divisor(right) {
                let Some(symbol) = (match right.as_ref() {
                    Expr::Binary { left, .. } => variable_symbol(left, resolution),
                    _ => None,
                }) else {
                    return true;
                };
                if integer_constant(left) != Some(0) {
                    return true;
                }
                let current = environment
                    .get(&symbol)
                    .copied()
                    .unwrap_or_else(Congruence::top);
                if equality_truth {
                    let Some(refined) = current.meet(Congruence::new(0, divisor)) else {
                        return false;
                    };
                    environment.insert(symbol, refined);
                } else if current.is_multiple_of(divisor) == Some(true) {
                    return false;
                }
                return true;
            }
            if let Some((symbol, constant)) =
                variable_symbol(left, resolution).zip(integer_constant(right))
            {
                if equality_truth {
                    let current = environment
                        .get(&symbol)
                        .copied()
                        .unwrap_or_else(Congruence::top);
                    let Some(refined) = current.meet(Congruence::constant(constant)) else {
                        return false;
                    };
                    environment.insert(symbol, refined);
                } else {
                    let current = environment
                        .get(&symbol)
                        .copied()
                        .unwrap_or_else(Congruence::top);
                    if current.is_constant() && current.residue() == constant {
                        return false;
                    }
                }
                return true;
            }
            if let Some((constant, symbol)) =
                integer_constant(left).zip(variable_symbol(right, resolution))
            {
                if equality_truth {
                    let current = environment
                        .get(&symbol)
                        .copied()
                        .unwrap_or_else(Congruence::top);
                    let Some(refined) = current.meet(Congruence::constant(constant)) else {
                        return false;
                    };
                    environment.insert(symbol, refined);
                } else {
                    let current = environment
                        .get(&symbol)
                        .copied()
                        .unwrap_or_else(Congruence::top);
                    if current.is_constant() && current.residue() == constant {
                        return false;
                    }
                }
            }
            true
        }
        _ => true,
    }
}

fn join_environments(
    left: &CongruenceEnvironment,
    right: &CongruenceEnvironment,
) -> CongruenceEnvironment {
    let mut result = HashMap::new();
    for symbol in left.keys().chain(right.keys()) {
        let a = left.get(symbol).copied().unwrap_or_else(Congruence::top);
        let b = right.get(symbol).copied().unwrap_or_else(Congruence::top);
        result.insert(*symbol, a.join(b));
    }
    result
}

fn transfer_statement(
    statement: &crate::program::Statement,
    resolution: &crate::symbols::Resolution,
    environment: &mut CongruenceEnvironment,
) {
    match statement {
        crate::program::Statement::Let { value, span, .. } => {
            if let Some(target) = resolution.declaration_at(span.start) {
                environment.insert(target, evaluate(value, resolution, environment));
            }
        }
        crate::program::Statement::Declare { span, .. } => {
            if let Some(target) = resolution.declaration_at(span.start) {
                environment.insert(target, Congruence::top());
            }
        }
        crate::program::Statement::Assign { value, span, .. } => {
            if let Some(target) = resolution.reference_at(span.start) {
                environment.insert(target, evaluate(value, resolution, environment));
            }
        }
        _ => {}
    }
}

fn propagate_state(
    source: usize,
    target: usize,
    incoming: CongruenceEnvironment,
    states: &mut [Option<CongruenceEnvironment>],
    queue: &mut VecDeque<usize>,
    queued: &mut [bool],
    predecessors: &mut [Vec<usize>],
) {
    if target >= states.len() {
        return;
    }
    if !predecessors[target].contains(&source) {
        predecessors[target].push(source);
    }
    let next = match states[target].as_ref() {
        Some(current) => join_environments(current, &incoming),
        None => incoming,
    };
    if states[target].as_ref() != Some(&next) {
        states[target] = Some(next);
        if !queued[target] {
            queue.push_back(target);
            queued[target] = true;
        }
    }
}

#[allow(clippy::too_many_arguments)] // explicit CFG worklist state
fn analyze_cfg(
    cfg: &crate::cfg::ControlFlowGraph,
    resolution: &crate::symbols::Resolution,
    initial: CongruenceEnvironment,
) -> CongruenceAnalysis {
    let count = cfg.blocks.len();
    let mut in_states = vec![None; count];
    let mut out_states = vec![None; count];
    let mut queue = VecDeque::new();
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
        let block = &cfg.blocks[block_id];
        for statement in &block.statements {
            transfer_statement(statement, resolution, &mut output);
        }
        out_states[block_id] = Some(output.clone());

        match &block.terminator {
            crate::cfg::Terminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                let proven = prove_condition(condition, resolution, &output);
                if proven != Some(false) {
                    let mut then_state = output.clone();
                    if assume_condition(condition, true, resolution, &mut then_state) {
                        propagate_state(
                            block_id,
                            *then_block,
                            then_state,
                            &mut in_states,
                            &mut queue,
                            &mut queued,
                            &mut predecessors,
                        );
                    }
                }
                if proven != Some(true) {
                    let mut else_state = output.clone();
                    if assume_condition(condition, false, resolution, &mut else_state) {
                        propagate_state(
                            block_id,
                            *else_block,
                            else_state,
                            &mut in_states,
                            &mut queue,
                            &mut queued,
                            &mut predecessors,
                        );
                    }
                }
            }
            terminator => {
                for target in terminator.successors() {
                    propagate_state(
                        block_id,
                        target,
                        output.clone(),
                        &mut in_states,
                        &mut queue,
                        &mut queued,
                        &mut predecessors,
                    );
                }
            }
        }
    }

    let reachable = in_states.iter().map(Option::is_some).collect();
    CongruenceAnalysis {
        name: cfg.name.clone(),
        in_states,
        out_states,
        reachable,
        predecessors,
    }
}

/// Runs congruence dataflow analysis over every function and the principal CFG.
pub fn analyze_program(
    program: &crate::program::Program,
    resolution: &crate::symbols::Resolution,
) -> Vec<CongruenceAnalysis> {
    crate::cfg::build_program(program)
        .into_iter()
        .map(|cfg| {
            let mut initial = CongruenceEnvironment::new();
            let parameters = cfg
                .declaration_start
                .and_then(|start| resolution.declaration_at(start))
                .map(|function| resolution.parameter_symbols(function))
                .unwrap_or_default();
            for symbol in parameters {
                initial.insert(symbol, Congruence::top());
            }
            analyze_cfg(&cfg, resolution, initial)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Congruence;

    fn assert_binary_sound(
        left: Congruence,
        right: Congruence,
        abstract_result: Congruence,
        operation: fn(i128, i128) -> i128,
    ) {
        for a in -32..=32 {
            if !left.contains(a) {
                continue;
            }
            for b in -32..=32 {
                if right.contains(b) {
                    assert!(
                        abstract_result.contains(operation(a, b)),
                        "{left:?} op {right:?} excluded {a} op {b}"
                    );
                }
            }
        }
    }

    #[test]
    fn normalizes_negative_residues() {
        let value = Congruence::new(-1, 4);
        assert_eq!(value.residue(), 3);
        assert_eq!(value.modulus(), 4);
        assert!(value.contains(-5));
        assert!(value.contains(7));
        assert!(!value.contains(8));
    }

    #[test]
    fn constants_and_top_have_distinct_meanings() {
        assert!(Congruence::constant(7).contains(7));
        assert!(!Congruence::constant(7).contains(8));
        assert!(Congruence::top().contains(i128::MIN));
        assert!(Congruence::top().contains(i128::MAX));
    }

    #[test]
    fn join_contains_both_sampled_sets() {
        let pairs = [
            (Congruence::constant(2), Congruence::constant(8)),
            (Congruence::new(1, 4), Congruence::new(3, 6)),
            (Congruence::new(2, 8), Congruence::new(6, 8)),
            (Congruence::top(), Congruence::constant(9)),
        ];
        for (left, right) in pairs {
            let joined = left.join(right);
            for value in -64..=64 {
                if left.contains(value) || right.contains(value) {
                    assert!(joined.contains(value));
                }
            }
        }
    }

    #[test]
    fn addition_is_sound_for_finite_samples() {
        let left = Congruence::new(1, 4);
        let right = Congruence::new(2, 6);
        assert_binary_sound(left, right, left.add(right), i128::wrapping_add);
    }

    #[test]
    fn subtraction_is_sound_for_finite_samples() {
        let left = Congruence::new(1, 4);
        let right = Congruence::new(2, 6);
        assert_binary_sound(left, right, left.sub(right), i128::wrapping_sub);
    }

    #[test]
    fn multiplication_is_sound_for_finite_samples() {
        let pairs = [
            (Congruence::new(1, 4), Congruence::new(2, 6)),
            (Congruence::constant(-3), Congruence::new(1, 5)),
            (Congruence::constant(0), Congruence::top()),
            (Congruence::constant(7), Congruence::constant(-9)),
        ];
        for (left, right) in pairs {
            assert_binary_sound(left, right, left.mul(right), i128::wrapping_mul);
        }
    }

    #[test]
    fn meet_solves_compatible_and_incompatible_congruences() {
        let left = Congruence::new(1, 4);
        let right = Congruence::new(3, 6);
        assert_eq!(left.meet(right), Some(Congruence::new(9, 12)));
        assert_eq!(Congruence::new(0, 2).meet(Congruence::new(1, 2)), None);
    }

    #[test]
    fn congruence_proves_divisibility() {
        assert_eq!(Congruence::new(4, 6).is_multiple_of(2), Some(true));
        assert_eq!(Congruence::new(3, 6).is_multiple_of(2), Some(false));
        assert_eq!(Congruence::new(1, 3).is_multiple_of(2), None);
    }

    #[test]
    fn arithmetic_overflow_widens_to_top() {
        assert!(
            Congruence::constant(i128::MAX)
                .add(Congruence::constant(1))
                .is_top()
        );
        assert!(
            Congruence::constant(i128::MIN)
                .sub(Congruence::constant(1))
                .is_top()
        );
        assert!(
            Congruence::constant(i128::MAX)
                .mul(Congruence::constant(2))
                .is_top()
        );
    }

    #[test]
    fn multiplying_by_zero_proves_exact_zero() {
        assert_eq!(
            Congruence::constant(0).mul(Congruence::top()),
            Congruence::constant(0)
        );
    }

    #[test]
    fn cfg_loop_preserves_even_congruence_and_prunes_odd_branch() {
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
        let analysis = crate::congruence::analyze_program(&program, &resolution)
            .into_iter()
            .find(|analysis| analysis.name == "pares")
            .expect("congruence analysis must exist");
        let (then_block, else_block) = cfg
            .blocks
            .iter()
            .find_map(|block| match &block.terminator {
                Terminator::Branch {
                    condition: Expr::Binary { left, operator, .. },
                    then_block,
                    else_block,
                } if operator == "=="
                    && matches!(
                        left.as_ref(),
                        Expr::Binary { operator, .. } if operator == "%"
                    ) =>
                {
                    Some((*then_block, *else_block))
                }
                _ => None,
            })
            .expect("modulo comparison branch must exist");
        assert!(analysis.in_states[then_block].is_some());
        assert!(analysis.in_states[else_block].is_none());
    }

    #[test]
    fn multiplication_congruence_rejects_impossible_constant_branch() {
        use crate::cfg::Terminator;
        use crate::parser::Expr;
        use crate::program::parse_program;
        use crate::symbols::resolve;

        let source = concat!(
            "modulo prueba\n",
            "funcion doble(x: Entero64) -> Entero64:\n",
            "    var resultado: Entero64 = x * 2\n",
            "    si resultado == 3:\n",
            "        retornar 1\n",
            "    sino:\n",
            "        retornar 0\n",
            "principal:\n",
            "    let salida = doble(4)\n",
        );
        let (program, diagnostics) = parse_program(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let resolution = resolve(&program);
        assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
        let cfg = crate::cfg::build_program(&program)
            .into_iter()
            .find(|cfg| cfg.name == "doble")
            .expect("function CFG must exist");
        let analysis = crate::congruence::analyze_program(&program, &resolution)
            .into_iter()
            .find(|analysis| analysis.name == "doble")
            .expect("congruence analysis must exist");
        let impossible = cfg
            .blocks
            .iter()
            .find_map(|block| match &block.terminator {
                Terminator::Branch {
                    condition: Expr::Binary { operator, .. },
                    then_block,
                    ..
                } if operator == "==" => Some(*then_block),
                _ => None,
            })
            .expect("equality branch must exist");
        assert!(analysis.in_states[impossible].is_none());
    }
}
