//! Relational integer abstract domain based on a Difference-Bound Matrix.
//!
//! A constraint (x, y, c) denotes x - y <= c. `None` is the distinguished
//! zero variable. Overflow while closing the matrix drops a derived path bound,
//! weakening the analysis rather than manufacturing a proof.

use std::collections::BTreeSet;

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
