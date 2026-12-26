//! Relational integer abstract domain based on a Difference-Bound Matrix.
//!
//! A constraint (x, y, c) denotes x - y <= c. `None` is the distinguished
//! zero variable. Overflow while closing the matrix drops a derived path bound,
//! weakening the analysis rather than manufacturing a proof.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::symbols::SymbolId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DifferenceBounds {
    variables: Vec<SymbolId>,
    bounds: Vec<Vec<Option<i128>>>,
    bottom: bool,
}

impl Default for DifferenceBounds {
    fn default() -> Self {
        Self::new()
    }
}

impl DifferenceBounds {
    pub fn new() -> Self {
        Self {
            variables: Vec::new(),
            bounds: vec![vec![Some(0)]],
            bottom: false,
        }
    }

    pub fn bottom() -> Self {
        let mut value = Self::new();
        value.bottom = true;
        value
    }

    pub fn is_bottom(&self) -> bool {
        self.bottom
    }

    pub fn variables(&self) -> &[SymbolId] {
        &self.variables
    }

    fn index(&self, variable: Option<SymbolId>) -> Option<usize> {
        match variable {
            None => Some(0),
            Some(id) => self.variables.binary_search(&id).ok().map(|i| i + 1),
        }
    }

    fn ensure_variable(&mut self, id: SymbolId) -> usize {
        match self.variables.binary_search(&id) {
            Ok(index) => index + 1,
            Err(position) => {
                let matrix_index = position + 1;
                self.variables.insert(position, id);
                let size = self.bounds.len() + 1;
                for row in &mut self.bounds {
                    row.insert(matrix_index, None);
                }
                self.bounds.insert(matrix_index, vec![None; size]);
                for (i, row) in self.bounds.iter_mut().enumerate() {
                    row[i] = Some(0);
                }
                matrix_index
            }
        }
    }

    /// Adds x - y <= bound and closes the matrix transitively.
    pub fn constrain_difference(&mut self, x: Option<SymbolId>, y: Option<SymbolId>, bound: i128) {
        if self.bottom {
            return;
        }
        let xi = x.map(|id| self.ensure_variable(id)).unwrap_or(0);
        let yi = y.map(|id| self.ensure_variable(id)).unwrap_or(0);
        self.bounds[xi][yi] = Some(self.bounds[xi][yi].map_or(bound, |old| old.min(bound)));
        self.close();
    }

    /// Adds x == y + offset.
    ///
    /// If offset is i128::MIN, the reverse bound is not representable in i128;
    /// in that case this safely keeps only the representable half-constraint.
    pub fn constrain_equal(&mut self, x: Option<SymbolId>, y: Option<SymbolId>, offset: i128) {
        self.constrain_difference(x, y, offset);
        if let Some(negative) = offset.checked_neg() {
            self.constrain_difference(y, x, negative);
        }
    }

    /// Models an assignment that replaces x with its previous value plus an offset.
    /// Existing relations are shifted; unrepresentable bounds are safely discarded.
    pub fn assign_offset(&mut self, variable: SymbolId, offset: i128) {
        if self.bottom {
            return;
        }
        let variables = self.variables.clone();
        let others = std::iter::once(None).chain(
            variables
                .iter()
                .copied()
                .filter(|other| *other != variable)
                .map(Some),
        );
        let mut shifted = Vec::new();
        for other in others {
            if let Some(bound) = self.bound_for(Some(variable), other)
                && let Some(bound) = bound.checked_add(offset)
            {
                shifted.push((Some(variable), other, bound));
            }
            if let Some(bound) = self.bound_for(other, Some(variable))
                && let Some(bound) = bound.checked_sub(offset)
            {
                shifted.push((other, Some(variable), bound));
            }
        }

        self.forget(variable);
        self.ensure_variable(variable);
        for (x, y, bound) in shifted {
            self.constrain_difference(x, y, bound);
        }
        self.close();
    }

    /// Returns the strongest known upper bound for x - y.
    pub fn difference_bound(&self, x: Option<SymbolId>, y: Option<SymbolId>) -> Option<i128> {
        self.bound_for(x, y)
    }

    /// Returns the strongest known interval bounds for a variable.
    pub fn interval_bounds(&self, variable: SymbolId) -> (Option<i128>, Option<i128>) {
        let upper = self.bound_for(Some(variable), None);
        let lower = self
            .bound_for(None, Some(variable))
            .and_then(i128::checked_neg);
        (lower, upper)
    }

    /// Adds finite interval bounds using the distinguished zero node.
    pub fn constrain_interval(
        &mut self,
        variable: SymbolId,
        lower: Option<i128>,
        upper: Option<i128>,
    ) {
        if let Some(upper) = upper {
            self.constrain_difference(Some(variable), None, upper);
        }
        if let Some(lower) = lower.and_then(i128::checked_neg) {
            self.constrain_difference(None, Some(variable), lower);
        }
    }

    /// Widening retains only old constraints still entailed by the next state.
    /// Constraints can only be removed, so ascending loop iterations converge.
    pub fn widen(&self, next: &Self) -> Self {
        if self.bottom {
            return next.clone();
        }
        if next.bottom {
            return self.clone();
        }
        let variables = self.union_variables(next);
        let mut result = Self::with_variables(variables);
        for i in 0..result.bounds.len() {
            for j in 0..result.bounds.len() {
                let x = result.node(i);
                let y = result.node(j);
                result.bounds[i][j] = match (self.bound_for(x, y), next.bound_for(x, y)) {
                    (Some(old), Some(new)) if new <= old => Some(old),
                    _ => None,
                };
            }
        }
        result.close();
        result
    }

    /// Returns true only when the current state entails x - y <= bound.
    pub fn entails_difference(
        &self,
        x: Option<SymbolId>,
        y: Option<SymbolId>,
        bound: i128,
    ) -> bool {
        if self.bottom {
            return true;
        }
        let (Some(xi), Some(yi)) = (self.index(x), self.index(y)) else {
            return false;
        };
        self.bounds[xi][yi].is_some_and(|known| known <= bound)
    }

    /// Forgets every relation involving a variable (havoc/assignment).
    pub fn forget(&mut self, variable: SymbolId) {
        if self.bottom {
            return;
        }
        let Ok(position) = self.variables.binary_search(&variable) else {
            return;
        };
        let index = position + 1;
        self.variables.remove(position);
        self.bounds.remove(index);
        for row in &mut self.bounds {
            row.remove(index);
        }
    }

    /// Meet/intersection: retain constraints from either operand.
    pub fn meet(&self, other: &Self) -> Self {
        if self.bottom || other.bottom {
            return Self::bottom();
        }
        let variables = self.union_variables(other);
        let mut result = Self::with_variables(variables);
        for i in 0..result.bounds.len() {
            for j in 0..result.bounds.len() {
                let a = self.bound_for(result.node(i), result.node(j));
                let b = other.bound_for(result.node(i), result.node(j));
                result.bounds[i][j] = match (a, b) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
            }
        }
        result.close();
        result
    }

    /// Join/least upper bound: keep only bounds valid in both operands.
    pub fn join(&self, other: &Self) -> Self {
        if self.bottom {
            return other.clone();
        }
        if other.bottom {
            return self.clone();
        }
        let variables = self.union_variables(other);
        let mut result = Self::with_variables(variables);
        for i in 0..result.bounds.len() {
            for j in 0..result.bounds.len() {
                let a = self.bound_for(result.node(i), result.node(j));
                let b = other.bound_for(result.node(i), result.node(j));
                result.bounds[i][j] = match (a, b) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    _ => None,
                };
            }
        }
        result.close();
        result
    }

    fn union_variables(&self, other: &Self) -> Vec<SymbolId> {
        self.variables
            .iter()
            .chain(&other.variables)
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    fn with_variables(variables: Vec<SymbolId>) -> Self {
        let size = variables.len() + 1;
        let mut bounds = vec![vec![None; size]; size];
        for (i, row) in bounds.iter_mut().enumerate() {
            row[i] = Some(0);
        }
        Self {
            variables,
            bounds,
            bottom: false,
        }
    }

    fn node(&self, index: usize) -> Option<SymbolId> {
        index
            .checked_sub(1)
            .and_then(|i| self.variables.get(i).copied())
    }

    fn bound_for(&self, x: Option<SymbolId>, y: Option<SymbolId>) -> Option<i128> {
        if x == y {
            return Some(0);
        }
        let (Some(i), Some(j)) = (self.index(x), self.index(y)) else {
            return None;
        };
        self.bounds[i][j]
    }

    fn close(&mut self) {
        let size = self.bounds.len();
        for k in 0..size {
            for i in 0..size {
                let Some(ik) = self.bounds[i][k] else {
                    continue;
                };
                for j in 0..size {
                    let Some(kj) = self.bounds[k][j] else {
                        continue;
                    };
                    let Some(candidate) = ik.checked_add(kj) else {
                        continue;
                    };
                    if self.bounds[i][j].is_none_or(|old| candidate < old) {
                        self.bounds[i][j] = Some(candidate);
                    }
                }
            }
        }
        self.bottom = (0..size).any(|i| self.bounds[i][i].is_some_and(|v| v < 0));
    }
}

#[cfg(test)]
mod tests {
    use super::DifferenceBounds;
    use crate::symbols::SymbolId;

    const X: SymbolId = SymbolId(1);
    const Y: SymbolId = SymbolId(2);
    const Z: SymbolId = SymbolId(3);

    #[test]
    fn self_offset_assignment_shifts_variable_relations() {
        let mut dbm = DifferenceBounds::new();
        dbm.constrain_equal(Some(X), Some(Y), 3);
        dbm.assign_offset(X, 2);
        assert!(dbm.entails_difference(Some(X), Some(Y), 5));
        assert!(dbm.entails_difference(Some(Y), Some(X), -5));
    }

    #[test]
    fn interval_bounds_round_trip_through_zero_node() {
        let mut dbm = DifferenceBounds::new();
        dbm.constrain_interval(X, Some(-4), Some(9));
        assert_eq!(dbm.interval_bounds(X), (Some(-4), Some(9)));
    }

    #[test]
    fn widening_drops_expanding_bounds_and_keeps_stable_relations() {
        let mut old = DifferenceBounds::new();
        old.constrain_difference(Some(X), Some(Y), 4);
        old.constrain_difference(Some(Y), None, 10);

        let mut next = DifferenceBounds::new();
        next.constrain_difference(Some(X), Some(Y), 5);
        next.constrain_difference(Some(Y), None, 10);

        let widened = old.widen(&next);
        assert!(!widened.entails_difference(Some(X), Some(Y), 4));
        assert!(widened.entails_difference(Some(Y), None, 10));
    }

    #[test]
    fn derives_transitive_relations() {
        let mut dbm = DifferenceBounds::new();
        dbm.constrain_difference(Some(X), Some(Y), 3);
        dbm.constrain_difference(Some(Y), Some(Z), 4);
        assert!(dbm.entails_difference(Some(X), Some(Z), 7));
        assert!(!dbm.entails_difference(Some(X), Some(Z), 6));
    }

    #[test]
    fn detects_negative_cycles_as_inconsistent_states() {
        let mut dbm = DifferenceBounds::new();
        dbm.constrain_difference(Some(X), Some(Y), -1);
        dbm.constrain_difference(Some(Y), Some(X), -1);
        assert!(dbm.is_bottom());
    }

    #[test]
    fn encodes_lower_and_upper_bounds_against_zero() {
        let mut dbm = DifferenceBounds::new();
        dbm.constrain_difference(Some(X), None, 9);
        dbm.constrain_difference(None, Some(X), -2);
        assert!(dbm.entails_difference(Some(X), None, 9));
        assert!(dbm.entails_difference(None, Some(X), -2));
        assert!(!dbm.entails_difference(Some(X), None, 8));
    }

    #[test]
    fn equality_adds_both_directions() {
        let mut dbm = DifferenceBounds::new();
        dbm.constrain_equal(Some(X), Some(Y), 5);
        assert!(dbm.entails_difference(Some(X), Some(Y), 5));
        assert!(dbm.entails_difference(Some(Y), Some(X), -5));
    }

    #[test]
    fn join_drops_unshared_facts_and_meet_keeps_both() {
        let mut left = DifferenceBounds::new();
        left.constrain_difference(Some(X), Some(Y), 2);
        let mut right = DifferenceBounds::new();
        right.constrain_difference(Some(X), Some(Y), 7);
        assert!(left.join(&right).entails_difference(Some(X), Some(Y), 7));
        assert!(!left.join(&right).entails_difference(Some(X), Some(Y), 6));
        assert!(left.meet(&right).entails_difference(Some(X), Some(Y), 2));
    }

    #[test]
    fn forgetting_a_variable_removes_its_relations() {
        let mut dbm = DifferenceBounds::new();
        dbm.constrain_difference(Some(X), Some(Y), 1);
        dbm.forget(X);
        assert!(!dbm.entails_difference(Some(X), Some(Y), 1));
        assert!(dbm.entails_difference(Some(Y), Some(Y), 0));
    }

    #[test]
    fn join_with_missing_variable_preserves_reflexive_zero() {
        let mut left = DifferenceBounds::new();
        left.constrain_difference(Some(X), Some(Y), 2);
        let right = DifferenceBounds::new();
        let joined = left.join(&right);
        assert!(joined.entails_difference(Some(X), Some(X), 0));
        assert!(!joined.entails_difference(Some(X), Some(Y), i128::MAX));
    }

    #[test]
    fn overflow_never_creates_a_finite_derived_bound() {
        let mut dbm = DifferenceBounds::new();
        dbm.constrain_difference(Some(X), Some(Y), i128::MAX);
        dbm.constrain_difference(Some(Y), Some(Z), 1);
        assert!(!dbm.entails_difference(Some(X), Some(Z), i128::MAX));
        assert!(!dbm.is_bottom());
    }

    #[test]
    fn minimum_offset_is_a_safe_one_sided_equality_approximation() {
        let mut dbm = DifferenceBounds::new();
        dbm.constrain_equal(Some(X), Some(Y), i128::MIN);
        assert!(dbm.entails_difference(Some(X), Some(Y), i128::MIN));
        assert!(!dbm.entails_difference(Some(Y), Some(X), i128::MAX));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationalAnalysis {
    pub name: String,
    pub in_states: Vec<Option<DifferenceBounds>>,
    pub out_states: Vec<Option<DifferenceBounds>>,
    pub reachable: Vec<bool>,
    pub predecessors: Vec<Vec<usize>>,
}

#[derive(Debug, Clone, Copy)]
struct DifferenceForm {
    positive: Option<SymbolId>,
    negative: Option<SymbolId>,
    constant: i128,
}

impl DifferenceForm {
    fn constant(value: i128) -> Self {
        Self {
            positive: None,
            negative: None,
            constant: value,
        }
    }

    fn variable(value: SymbolId) -> Self {
        Self {
            positive: Some(value),
            negative: None,
            constant: 0,
        }
    }

    fn add(self, other: Self) -> Option<Self> {
        let positive = combine_coefficient(self.positive, other.positive)?;
        let negative = combine_coefficient(self.negative, other.negative)?;
        let constant = self.constant.checked_add(other.constant)?;
        if positive.is_some() && positive == negative {
            return Some(Self::constant(constant));
        }
        Some(Self {
            positive,
            negative,
            constant,
        })
    }

    fn negate(self) -> Option<Self> {
        Some(Self {
            positive: self.negative,
            negative: self.positive,
            constant: self.constant.checked_neg()?,
        })
    }
}

fn combine_coefficient(
    left: Option<SymbolId>,
    right: Option<SymbolId>,
) -> Option<Option<SymbolId>> {
    match (left, right) {
        (None, value) | (value, None) => Some(value),
        (Some(_), Some(_)) => None,
    }
}

fn difference_form(
    expression: &crate::parser::Expr,
    resolution: &crate::symbols::Resolution,
) -> Option<DifferenceForm> {
    use crate::parser::Expr;

    match expression {
        Expr::Number(value, _) => value
            .replace('_', "")
            .parse::<i128>()
            .ok()
            .map(DifferenceForm::constant),
        Expr::Name(_, span) => resolution
            .reference_at(span.start)
            .map(DifferenceForm::variable),
        Expr::Unary {
            operator, operand, ..
        } if operator == "-" => difference_form(operand, resolution)?.negate(),
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if operator == "+" => {
            difference_form(left, resolution)?.add(difference_form(right, resolution)?)
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if operator == "-" => {
            difference_form(left, resolution)?.add(difference_form(right, resolution)?.negate()?)
        }
        _ => None,
    }
}

fn condition_difference(
    left: &crate::parser::Expr,
    right: &crate::parser::Expr,
    resolution: &crate::symbols::Resolution,
) -> Option<DifferenceForm> {
    difference_form(left, resolution)?.add(difference_form(right, resolution)?.negate()?)
}

fn form_bound(form: DifferenceForm, strict: bool) -> Option<i128> {
    let bound = form.constant.checked_neg()?;
    if strict {
        bound.checked_sub(1)
    } else {
        Some(bound)
    }
}

fn constrain_form(state: &mut DifferenceBounds, form: DifferenceForm, strict: bool) {
    let Some(bound) = form_bound(form, strict) else {
        return;
    };
    if form.positive.is_none() && form.negative.is_none() {
        if bound < 0 {
            state.bottom = true;
        }
    } else {
        state.constrain_difference(form.positive, form.negative, bound);
    }
}

fn entails_form(state: &DifferenceBounds, form: DifferenceForm, strict: bool) -> bool {
    let Some(bound) = form_bound(form, strict) else {
        return false;
    };
    if form.positive.is_none() && form.negative.is_none() {
        return bound >= 0;
    }
    state.entails_difference(form.positive, form.negative, bound)
}

fn invert_comparison(operator: &str) -> Option<&'static str> {
    match operator {
        "==" => Some("!="),
        "!=" => Some("=="),
        "<" => Some(">="),
        "<=" => Some(">"),
        ">" => Some("<="),
        ">=" => Some("<"),
        _ => None,
    }
}

fn entails_operator(
    state: &DifferenceBounds,
    operator: &str,
    forward: DifferenceForm,
    reverse: DifferenceForm,
) -> bool {
    match operator {
        "<" => entails_form(state, forward, true),
        "<=" => entails_form(state, forward, false),
        ">" => entails_form(state, reverse, true),
        ">=" => entails_form(state, reverse, false),
        "==" => entails_form(state, forward, false) && entails_form(state, reverse, false),
        "!=" => entails_form(state, forward, true) || entails_form(state, reverse, true),
        _ => false,
    }
}

/// Proves integer comparisons using only difference constraints.
/// Unsupported expressions remain unknown.
pub fn prove_condition(
    expression: &crate::parser::Expr,
    resolution: &crate::symbols::Resolution,
    state: &DifferenceBounds,
) -> Option<bool> {
    use crate::parser::Expr;

    if state.is_bottom() {
        return Some(true);
    }
    match expression {
        Expr::Bool(value, _) => Some(*value),
        Expr::Unary {
            operator, operand, ..
        } if operator == "!" => prove_condition(operand, resolution, state).map(|value| !value),
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if operator == "y" => {
            match (
                prove_condition(left, resolution, state),
                prove_condition(right, resolution, state),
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
                prove_condition(left, resolution, state),
                prove_condition(right, resolution, state),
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
            let forward = condition_difference(left, right, resolution)?;
            let reverse = forward.negate()?;
            if entails_operator(state, operator, forward, reverse) {
                Some(true)
            } else if invert_comparison(operator)
                .is_some_and(|inverse| entails_operator(state, inverse, forward, reverse))
            {
                Some(false)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Refines a DBM state under a branch assumption when it is representable.
pub fn assume_condition(
    expression: &crate::parser::Expr,
    truth: bool,
    resolution: &crate::symbols::Resolution,
    state: &mut DifferenceBounds,
) {
    use crate::parser::Expr;

    match expression {
        Expr::Bool(..) => {}
        Expr::Unary {
            operator, operand, ..
        } if operator == "!" => {
            assume_condition(operand, !truth, resolution, state);
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if (operator == "y" && truth) || (operator == "o" && !truth) => {
            assume_condition(left, truth, resolution, state);
            assume_condition(right, truth, resolution, state);
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
            let Some(operator) = (if truth {
                Some(operator.as_str())
            } else {
                invert_comparison(operator)
            }) else {
                return;
            };
            let Some(forward) = condition_difference(left, right, resolution) else {
                return;
            };
            let Some(reverse) = forward.negate() else {
                return;
            };
            match operator {
                "<" => constrain_form(state, forward, true),
                "<=" => constrain_form(state, forward, false),
                ">" => constrain_form(state, reverse, true),
                ">=" => constrain_form(state, reverse, false),
                "==" => {
                    constrain_form(state, forward, false);
                    constrain_form(state, reverse, false);
                }
                // A disequality is a non-convex union; do not choose one side.
                "!=" => {}
                _ => {}
            }
        }
        _ => {}
    }
}

fn intersect_lower(left: Option<i128>, right: Option<i128>) -> Option<i128> {
    match (left, right) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

fn intersect_upper(left: Option<i128>, right: Option<i128>) -> Option<i128> {
    match (left, right) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

fn shift_bound(bound: Option<i128>, offset: i128) -> Option<Option<i128>> {
    match bound {
        Some(value) => Some(Some(value.checked_add(offset)?)),
        None => Some(None),
    }
}

fn fits_type(
    lower: Option<i128>,
    upper: Option<i128>,
    target: (Option<i128>, Option<i128>),
) -> bool {
    target
        .0
        .is_none_or(|minimum| lower.is_some_and(|value| value >= minimum))
        && target
            .1
            .is_none_or(|maximum| upper.is_some_and(|value| value <= maximum))
}

fn assign_expression(
    state: &mut DifferenceBounds,
    target: SymbolId,
    expression: &crate::parser::Expr,
    resolution: &crate::symbols::Resolution,
    ranges: &BTreeMap<SymbolId, (Option<i128>, Option<i128>)>,
) {
    let Some(form) = difference_form(expression, resolution) else {
        state.forget(target);
        return;
    };
    if form.negative.is_some() {
        state.forget(target);
        return;
    }

    let target_range = ranges.get(&target).copied().unwrap_or((None, None));
    if let Some(source) = form.positive {
        if source == target {
            if form.constant == 0 {
                return;
            }
            if target_range == (None, None) {
                state.forget(target);
                return;
            }
            let (state_lower, state_upper) = state.interval_bounds(source);
            let (declared_lower, declared_upper) =
                ranges.get(&source).copied().unwrap_or((None, None));
            let source_lower = intersect_lower(state_lower, declared_lower);
            let source_upper = intersect_upper(state_upper, declared_upper);
            let (Some(lower), Some(upper)) = (
                shift_bound(source_lower, form.constant),
                shift_bound(source_upper, form.constant),
            ) else {
                state.forget(target);
                return;
            };
            if !fits_type(lower, upper, target_range) {
                state.forget(target);
                return;
            }
            state.assign_offset(target, form.constant);
            return;
        }
        let (state_lower, state_upper) = state.interval_bounds(source);
        let (declared_lower, declared_upper) = ranges.get(&source).copied().unwrap_or((None, None));
        let source_lower = intersect_lower(state_lower, declared_lower);
        let source_upper = intersect_upper(state_upper, declared_upper);
        let (Some(lower), Some(upper)) = (
            shift_bound(source_lower, form.constant),
            shift_bound(source_upper, form.constant),
        ) else {
            state.forget(target);
            return;
        };
        if !fits_type(lower, upper, target_range) {
            // Checked arithmetic may fail; do not assume the mathematical result exists.
            state.forget(target);
            return;
        }
        state.forget(target);
        state.constrain_equal(Some(target), Some(source), form.constant);
    } else {
        if !fits_type(Some(form.constant), Some(form.constant), target_range) {
            state.forget(target);
            return;
        }
        state.forget(target);
        state.constrain_equal(Some(target), None, form.constant);
    }
}

fn transfer_statement(
    statement: &crate::program::Statement,
    resolution: &crate::symbols::Resolution,
    state: &mut DifferenceBounds,
    ranges: &BTreeMap<SymbolId, (Option<i128>, Option<i128>)>,
) {
    match statement {
        crate::program::Statement::Let { value, span, .. } => {
            if let Some(target) = resolution.declaration_at(span.start) {
                assign_expression(state, target, value, resolution, ranges);
            }
        }
        crate::program::Statement::Declare { span, .. } => {
            if let Some(target) = resolution.declaration_at(span.start) {
                state.forget(target);
                if let Some((lower, upper)) = ranges.get(&target).copied() {
                    state.constrain_interval(target, lower, upper);
                }
            }
        }
        crate::program::Statement::Assign { value, span, .. } => {
            if let Some(target) = resolution.reference_at(span.start) {
                assign_expression(state, target, value, resolution, ranges);
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)] // explicit CFG worklist state
fn propagate_state(
    source: usize,
    target: usize,
    incoming: DifferenceBounds,
    states: &mut [Option<DifferenceBounds>],
    updates: &mut [usize],
    queue: &mut VecDeque<usize>,
    queued: &mut [bool],
    predecessors: &mut [Vec<usize>],
) {
    if incoming.is_bottom() || target >= states.len() {
        return;
    }
    if !predecessors[target].contains(&source) {
        predecessors[target].push(source);
    }
    let next = match states[target].as_ref() {
        Some(current) if updates[target] >= 3 => current.widen(&incoming),
        Some(current) => current.join(&incoming),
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

fn analyze_cfg(
    cfg: &crate::cfg::ControlFlowGraph,
    resolution: &crate::symbols::Resolution,
    initial: DifferenceBounds,
    ranges: &BTreeMap<SymbolId, (Option<i128>, Option<i128>)>,
) -> RelationalAnalysis {
    let count = cfg.blocks.len();
    let mut in_states = vec![None; count];
    let mut out_states = vec![None; count];
    let mut updates = vec![0; count];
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
        if output.is_bottom() {
            continue;
        }
        let block = &cfg.blocks[block_id];
        for statement in &block.statements {
            transfer_statement(statement, resolution, &mut output, ranges);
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
                    assume_condition(condition, true, resolution, &mut then_state);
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
                    assume_condition(condition, false, resolution, &mut else_state);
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
                    propagate_state(
                        block_id,
                        target,
                        output.clone(),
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

    let reachable = in_states
        .iter()
        .map(|state| state.as_ref().is_some_and(|state| !state.is_bottom()))
        .collect();
    RelationalAnalysis {
        name: cfg.name.clone(),
        in_states,
        out_states,
        reachable,
        predecessors,
    }
}

fn type_bounds(name: &str) -> (Option<i128>, Option<i128>) {
    match name {
        "Entero8" => (Some(i8::MIN as i128), Some(i8::MAX as i128)),
        "Entero16" => (Some(i16::MIN as i128), Some(i16::MAX as i128)),
        "Entero32" => (Some(i32::MIN as i128), Some(i32::MAX as i128)),
        "Entero64" => (Some(i64::MIN as i128), Some(i64::MAX as i128)),
        "Entero128" => (Some(i128::MIN), Some(i128::MAX)),
        "Natural" => (Some(0), None),
        _ => (None, None),
    }
}

fn collect_type_bounds(
    block: &crate::program::Block,
    resolution: &crate::symbols::Resolution,
    bounds: &mut BTreeMap<SymbolId, (Option<i128>, Option<i128>)>,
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
                    bounds.insert(id, type_bounds(name));
                }
            }
            crate::program::Statement::If {
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                collect_type_bounds(then_branch, resolution, bounds);
                for (_, branch) in else_if_branches {
                    collect_type_bounds(branch, resolution, bounds);
                }
                if let Some(branch) = else_branch {
                    collect_type_bounds(branch, resolution, bounds);
                }
            }
            crate::program::Statement::While { body, .. } => {
                collect_type_bounds(body, resolution, bounds);
            }
            _ => {}
        }
    }
}

/// Runs DBM dataflow analysis over every function and the principal CFG.
pub fn analyze_program(
    program: &crate::program::Program,
    resolution: &crate::symbols::Resolution,
) -> Vec<RelationalAnalysis> {
    let mut ranges = BTreeMap::new();
    for item in &program.items {
        match item {
            crate::program::Item::Function(function) => {
                for parameter in &function.parameters {
                    if let Some(id) = resolution.declaration_at(parameter.span.start) {
                        ranges.insert(id, type_bounds(&parameter.type_name));
                    }
                }
                collect_type_bounds(&function.body, resolution, &mut ranges);
            }
            crate::program::Item::Principal(block) => {
                collect_type_bounds(block, resolution, &mut ranges);
            }
        }
    }

    crate::cfg::build_program(program)
        .into_iter()
        .map(|cfg| {
            let mut initial = DifferenceBounds::new();
            let parameters = cfg
                .declaration_start
                .and_then(|start| resolution.declaration_at(start))
                .map(|function| resolution.parameter_symbols(function))
                .unwrap_or_default();
            for id in parameters {
                if let Some((lower, upper)) = ranges.get(&id).copied() {
                    initial.constrain_interval(id, lower, upper);
                }
            }
            analyze_cfg(&cfg, resolution, initial, &ranges)
        })
        .collect()
}

#[cfg(test)]
mod analysis_tests {
    use super::*;
    use crate::cfg::Terminator;
    use crate::parser::Expr;
    use crate::program::parse_program;
    use crate::symbols::resolve;

    fn analyze(source: &str, name: &str) -> (crate::cfg::ControlFlowGraph, RelationalAnalysis) {
        let (program, diagnostics) = parse_program(source);
        assert!(
            diagnostics.is_empty(),
            "parse diagnostics: {diagnostics:#?}"
        );
        let resolution = resolve(&program);
        assert!(
            resolution.is_valid(),
            "resolution diagnostics: {:#?}",
            resolution.diagnostics
        );
        let cfg = crate::cfg::build_program(&program)
            .into_iter()
            .find(|cfg| cfg.name == name)
            .expect("CFG must exist");
        let analysis = analyze_program(&program, &resolution)
            .into_iter()
            .find(|analysis| analysis.name == name)
            .expect("relational analysis must exist");
        (cfg, analysis)
    }

    #[test]
    fn assignment_affine_relation_proves_comparison_and_prunes_branch() {
        let (cfg, analysis) = analyze(
            "modulo prueba\n\
             funcion ordenar(a: Entero64, b: Entero64) -> Entero64:\n\
             \x20   si b < 100:\n\
             \x20       var x: Entero64 = b + 3\n\
             \x20       si x <= b + 3:\n\
             \x20           retornar 1\n\
             \x20       retornar 0\n\
             \x20   retornar 0\n\
             principal:\n\
             \x20   let resultado = ordenar(1, 2)\n",
            "ordenar",
        );
        let (then_block, else_block) = cfg
            .blocks
            .iter()
            .find_map(|block| match &block.terminator {
                Terminator::Branch {
                    condition: Expr::Binary { operator, .. },
                    then_block,
                    else_block,
                } if operator == "<=" => Some((*then_block, *else_block)),
                _ => None,
            })
            .expect("comparison branch must exist");
        assert!(analysis.in_states[then_block].is_some());
        assert!(analysis.in_states[else_block].is_none());
    }

    #[test]
    fn nested_contradictory_order_branch_is_unreachable() {
        let (cfg, analysis) = analyze(
            "modulo prueba\n\
             funcion ordenar(x: Entero64, limite: Entero64) -> Entero64:\n\
             \x20   si x < limite:\n\
             \x20       si x >= limite:\n\
             \x20           retornar 1\n\
             \x20       retornar 2\n\
             \x20   retornar 3\n\
             principal:\n\
             \x20   let resultado = ordenar(1, 2)\n",
            "ordenar",
        );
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
        assert!(analysis.in_states[impossible].is_none());
        assert!(!analysis.reachable[impossible]);
    }

    #[test]
    fn checked_self_offset_assignment_preserves_relational_proof() {
        let (cfg, analysis) = analyze(
            "modulo prueba\n\
             funcion avanzar(x: Entero64) -> Entero64:\n\
             \x20   si x < 100:\n\
             \x20       var z: Entero64 = x\n\
             \x20       z = z + 2\n\
             \x20       si z <= x + 2:\n\
             \x20           retornar 1\n\
             \x20       retornar 0\n\
             \x20   retornar 0\n\
             principal:\n\
             \x20   let resultado = avanzar(1)\n",
            "avanzar",
        );
        let else_block = cfg
            .blocks
            .iter()
            .find_map(|block| match &block.terminator {
                crate::cfg::Terminator::Branch {
                    condition: crate::parser::Expr::Binary { operator, .. },
                    else_block,
                    ..
                } if operator == "<=" => Some(*else_block),
                _ => None,
            })
            .expect("relational comparison branch must exist");
        assert!(analysis.in_states[else_block].is_none());
    }
}
