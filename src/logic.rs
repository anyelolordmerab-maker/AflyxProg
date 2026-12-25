//! Deterministic propositional logic and bounded SAT solving.
//!
//! This solver is a foundation for verification conditions. It is
//! propositional only; arithmetic and source contracts need a sound encoding.

use std::collections::BTreeMap;

use crate::parser::Expr;
use crate::symbols::Resolution;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Formula {
    Constant(bool),
    Variable(String),
    Not(Box<Formula>),
    And(Vec<Formula>),
    Or(Vec<Formula>),
    Implies(Box<Formula>, Box<Formula>),
    Iff(Box<Formula>, Box<Formula>),
}

impl Formula {
    pub fn variable(name: impl Into<String>) -> Self {
        Self::Variable(name.into())
    }

    pub fn negate(value: Self) -> Self {
        Self::Not(Box::new(value))
    }

    pub fn and(values: impl IntoIterator<Item = Self>) -> Self {
        Self::And(values.into_iter().collect())
    }

    pub fn or(values: impl IntoIterator<Item = Self>) -> Self {
        Self::Or(values.into_iter().collect())
    }

    pub fn implies(left: Self, right: Self) -> Self {
        Self::Implies(Box::new(left), Box::new(right))
    }

    pub fn iff(left: Self, right: Self) -> Self {
        Self::Iff(Box::new(left), Box::new(right))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SatResult {
    Sat(BTreeMap<String, bool>),
    Unsat,
    Unknown,
}

#[derive(Default)]
struct Cnf {
    clauses: Vec<Vec<i32>>,
    variables: usize,
    named: BTreeMap<String, usize>,
}

impl Cnf {
    fn fresh(&mut self) -> usize {
        self.variables += 1;
        self.variables
    }

    fn literal(variable: usize) -> i32 {
        i32::try_from(variable).expect("SAT variable count exceeds i32")
    }

    fn encode(&mut self, formula: &Formula) -> usize {
        match formula {
            Formula::Constant(value) => {
                let variable = self.fresh();
                let literal = Self::literal(variable);
                self.clauses
                    .push(vec![if *value { literal } else { -literal }]);
                variable
            }
            Formula::Variable(name) => {
                if let Some(variable) = self.named.get(name) {
                    return *variable;
                }
                let variable = self.fresh();
                self.named.insert(name.clone(), variable);
                variable
            }
            Formula::Not(value) => {
                let child = self.encode(value);
                let result = self.fresh();
                let a = Self::literal(child);
                let r = Self::literal(result);
                self.clauses.push(vec![-r, -a]);
                self.clauses.push(vec![r, a]);
                result
            }
            Formula::And(values) => {
                let children = values
                    .iter()
                    .map(|value| self.encode(value))
                    .collect::<Vec<_>>();
                let result = self.fresh();
                let r = Self::literal(result);
                let mut reverse = vec![r];
                for child in children {
                    let a = Self::literal(child);
                    self.clauses.push(vec![-r, a]);
                    reverse.push(-a);
                }
                self.clauses.push(reverse);
                result
            }
            Formula::Or(values) => {
                let children = values
                    .iter()
                    .map(|value| self.encode(value))
                    .collect::<Vec<_>>();
                let result = self.fresh();
                let r = Self::literal(result);
                let mut forward = vec![-r];
                for child in children {
                    let a = Self::literal(child);
                    self.clauses.push(vec![r, -a]);
                    forward.push(a);
                }
                self.clauses.push(forward);
                result
            }
            Formula::Implies(left, right) => {
                let left = self.encode(left);
                let right = self.encode(right);
                let result = self.fresh();
                let a = Self::literal(left);
                let b = Self::literal(right);
                let r = Self::literal(result);
                self.clauses.push(vec![-r, -a, b]);
                self.clauses.push(vec![r, a]);
                self.clauses.push(vec![r, -b]);
                result
            }
            Formula::Iff(left, right) => {
                let left = self.encode(left);
                let right = self.encode(right);
                let result = self.fresh();
                let a = Self::literal(left);
                let b = Self::literal(right);
                let r = Self::literal(result);
                self.clauses.push(vec![-r, -a, b]);
                self.clauses.push(vec![-r, a, -b]);
                self.clauses.push(vec![r, a, b]);
                self.clauses.push(vec![r, -a, -b]);
                result
            }
        }
    }
}

enum Search {
    Sat(Vec<i8>),
    Unsat,
    Unknown,
}

fn literal_value(literal: i32, assignment: &[i8]) -> i8 {
    let value = assignment[literal.unsigned_abs() as usize];
    if literal < 0 { -value } else { value }
}

fn propagate(clauses: &[Vec<i32>], assignment: &mut [i8]) -> bool {
    loop {
        let mut changed = false;
        for clause in clauses {
            let mut unassigned = 0;
            let mut last_literal = 0;
            let mut satisfied = false;
            for literal in clause {
                match literal_value(*literal, assignment) {
                    1 => {
                        satisfied = true;
                        break;
                    }
                    0 => {
                        unassigned += 1;
                        last_literal = *literal;
                    }
                    _ => {}
                }
            }
            if satisfied {
                continue;
            }
            if unassigned == 0 {
                return false;
            }
            if unassigned == 1 {
                let variable = last_literal.unsigned_abs() as usize;
                let value = if last_literal > 0 { 1 } else { -1 };
                if assignment[variable] != 0 && assignment[variable] != value {
                    return false;
                }
                if assignment[variable] == 0 {
                    assignment[variable] = value;
                    changed = true;
                }
            }
        }
        if !changed {
            return true;
        }
    }
}

fn search(
    clauses: &[Vec<i32>],
    assignment: Vec<i8>,
    budget: usize,
    decisions: &mut usize,
) -> Search {
    let mut assignment = assignment;
    if !propagate(clauses, &mut assignment) {
        return Search::Unsat;
    }

    let candidate = clauses
        .iter()
        .filter(|clause| {
            !clause
                .iter()
                .any(|literal| literal_value(*literal, &assignment) == 1)
        })
        .filter_map(|clause| {
            clause
                .iter()
                .filter(|literal| literal_value(**literal, &assignment) == 0)
                .min_by_key(|literal| literal.unsigned_abs())
                .copied()
        })
        .min_by_key(|literal| literal.unsigned_abs());

    let Some(literal) = candidate else {
        return Search::Sat(assignment);
    };
    *decisions += 1;
    if *decisions > budget {
        return Search::Unknown;
    }

    let variable = literal.unsigned_abs() as usize;
    let preferred = if literal > 0 { 1 } else { -1 };
    let mut positive = assignment.clone();
    positive[variable] = preferred;
    match search(clauses, positive, budget, decisions) {
        sat @ Search::Sat(_) => return sat,
        Search::Unknown => return Search::Unknown,
        Search::Unsat => {}
    }
    assignment[variable] = -preferred;
    search(clauses, assignment, budget, decisions)
}

/// Decide a propositional formula with a deterministic decision budget.
/// Unknown means the budget was exhausted; it must never be treated as proof.
pub fn solve(formula: &Formula, decision_budget: usize) -> SatResult {
    let mut cnf = Cnf::default();
    let root = cnf.encode(formula);
    cnf.clauses.push(vec![Cnf::literal(root)]);
    let mut decisions = 0;
    match search(
        &cnf.clauses,
        vec![0; cnf.variables + 1],
        decision_budget,
        &mut decisions,
    ) {
        Search::Unsat => SatResult::Unsat,
        Search::Unknown => SatResult::Unknown,
        Search::Sat(assignment) => SatResult::Sat(
            cnf.named
                .into_iter()
                .map(|(name, variable)| (name, assignment[variable] == 1))
                .collect(),
        ),
    }
}

/// Convert a pure Boolean source expression into a proposition.
///
/// Comparisons become atoms keyed by resolved SymbolId values. Calls are
/// rejected because their effects and stability are not modeled here.
pub fn from_expr(expression: &Expr, resolution: &Resolution) -> Option<Formula> {
    match expression {
        Expr::Bool(value, _) => Some(Formula::Constant(*value)),
        Expr::Name(_, span) => resolution
            .reference_at(span.start)
            .map(|id| Formula::variable(format!("bool:{}", id.0))),
        Expr::Unary {
            operator, operand, ..
        } if operator == "!" => Some(Formula::negate(from_expr(operand, resolution)?)),
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if operator == "y" => Some(Formula::and([
            from_expr(left, resolution)?,
            from_expr(right, resolution)?,
        ])),
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if operator == "o" => Some(Formula::or([
            from_expr(left, resolution)?,
            from_expr(right, resolution)?,
        ])),
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
            let left = expression_key(left, resolution)?;
            let right = expression_key(right, resolution)?;
            Some(Formula::variable(format!("cmp:{operator}:{left}:{right}")))
        }
        _ => None,
    }
}

fn expression_key(expression: &Expr, resolution: &Resolution) -> Option<String> {
    match expression {
        Expr::Number(value, _) => Some(format!("number:{value}")),
        Expr::String(value, _) => Some(format!("string:{value:?}")),
        Expr::Bool(value, _) => Some(format!("boolean:{value}")),
        Expr::Name(_, span) => resolution
            .reference_at(span.start)
            .map(|id| format!("symbol:{}", id.0)),
        Expr::Unary {
            operator, operand, ..
        } => Some(format!(
            "unary:{operator}({})",
            expression_key(operand, resolution)?
        )),
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } => Some(format!(
            "binary:{operator}({},{})",
            expression_key(left, resolution)?,
            expression_key(right, resolution)?
        )),
        Expr::Call { .. } => None,
    }
}

/// Prove a pure Boolean expression when propositional reasoning suffices.
/// Unsupported expressions and exhausted search budgets return None.
pub fn prove_expr_condition(expression: &Expr, resolution: &Resolution) -> Option<bool> {
    let formula = from_expr(expression, resolution)?;
    match solve(&formula, 128) {
        SatResult::Unsat => Some(false),
        SatResult::Sat(_) | SatResult::Unknown => match solve(&Formula::negate(formula), 128) {
            SatResult::Unsat => Some(true),
            SatResult::Sat(_) | SatResult::Unknown => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{Formula as F, SatResult, solve};
    use crate::Span;
    use crate::parser::Expr;
    use crate::symbols::{Resolution, SymbolId};

    fn var(name: &str) -> F {
        F::variable(name)
    }

    #[test]
    fn solves_satisfiable_formula_and_returns_model() {
        let formula = F::and([var("p"), F::or([var("q"), F::negate(var("r"))])]);
        let SatResult::Sat(model) = solve(&formula, 32) else {
            panic!("expected model");
        };
        assert!(model["p"]);
        assert!(model["q"] || !model["r"]);
    }

    #[test]
    fn detects_contradiction() {
        let formula = F::and([var("p"), F::negate(var("p"))]);
        assert_eq!(solve(&formula, 32), SatResult::Unsat);
    }

    #[test]
    fn proves_implication_by_unsatisfiability_of_counterexample() {
        let formula = F::and([var("p"), F::negate(F::implies(var("p"), var("p")))]);
        assert_eq!(solve(&formula, 32), SatResult::Unsat);
    }

    #[test]
    fn handles_biconditional() {
        let SatResult::Sat(model) = solve(&F::iff(var("p"), var("q")), 32) else {
            panic!("expected model");
        };
        assert_eq!(model["p"], model["q"]);
    }

    #[test]
    fn empty_conjunction_is_true_and_empty_disjunction_is_false() {
        assert!(matches!(solve(&F::and([]), 8), SatResult::Sat(_)));
        assert_eq!(solve(&F::or([]), 8), SatResult::Unsat);
    }

    #[test]
    fn constants_are_encoded_exactly() {
        assert!(matches!(solve(&F::Constant(true), 0), SatResult::Sat(_)));
        assert_eq!(solve(&F::Constant(false), 0), SatResult::Unsat);
    }

    #[test]
    fn zero_decision_budget_reports_unknown_when_branching_is_needed() {
        assert_eq!(solve(&F::or([var("p"), var("q")]), 0), SatResult::Unknown);
    }

    #[test]
    fn negated_tautology_is_proved_unsatisfiable_by_unit_propagation() {
        let tautology = F::or([var("p"), F::negate(var("p"))]);
        assert_eq!(solve(&F::negate(tautology), 0), SatResult::Unsat);
    }

    #[test]
    fn source_boolean_contradiction_uses_resolved_symbol_identity() {
        let span = Span::new(4, 5);
        let comparison = Expr::Binary {
            left: Box::new(Expr::Name("x".into(), span)),
            operator: "<".into(),
            right: Box::new(Expr::Number("0".into(), Span::new(8, 9))),
            span: Span::new(4, 9),
        };
        let expression = Expr::Binary {
            left: Box::new(comparison.clone()),
            operator: "y".into(),
            right: Box::new(Expr::Unary {
                operator: "!".into(),
                operand: Box::new(comparison),
                span: Span::new(3, 10),
            }),
            span: Span::new(3, 10),
        };
        let mut resolution = Resolution::default();
        resolution.references.insert(span.start, SymbolId(0));
        assert_eq!(
            super::prove_expr_condition(&expression, &resolution),
            Some(false)
        );
    }

    #[test]
    fn implication_truth_table_is_respected() {
        for (p, q, expected) in [
            (false, false, true),
            (false, true, true),
            (true, false, false),
            (true, true, true),
        ] {
            let assignment = F::and([
                if p { var("p") } else { F::negate(var("p")) },
                if q { var("q") } else { F::negate(var("q")) },
                F::negate(F::implies(var("p"), var("q"))),
            ]);
            assert_eq!(solve(&assignment, 16) == SatResult::Unsat, expected);
        }
    }
}
