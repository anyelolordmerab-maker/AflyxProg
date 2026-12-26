//! Conservative contract checking for the currently supported HIR subset.
//!
//! Only structural identities and type-bounded constant expressions are proved.
//! Unsupported symbolic reasoning and path-sensitive cases remain UNKNOWN.

use std::collections::HashMap;

use crate::Span;
use crate::hir::{
    HirBinaryOp, HirBlock, HirExpr, HirExprKind, HirFunction, HirProgram, HirStatement, HirType,
    HirUnaryOp,
};
use crate::relational::DifferenceBounds;
use crate::symbols::SymbolId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractStatus {
    Proven,
    Refuted,
    Unknown,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractObligationKind {
    Postcondition,
    CallPrecondition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractObligation {
    pub function: String,
    pub caller: Option<String>,
    pub kind: ContractObligationKind,
    pub clause_index: usize,
    /// Call site for call preconditions; contract span for postconditions.
    pub span: Span,
    pub clause_span: Span,
    pub status: ContractStatus,
    pub explanation: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractReport {
    pub valid_hir: bool,
    pub obligations: Vec<ContractObligation>,
}

impl ContractReport {
    pub fn all_proven(&self) -> bool {
        self.valid_hir
            && self
                .obligations
                .iter()
                .all(|obligation| obligation.status == ContractStatus::Proven)
    }
}

#[derive(Debug, Clone)]
struct CallSite {
    expression: HirExpr,
    guarded: bool,
}

fn equivalent(left: &HirExpr, right: &HirExpr) -> bool {
    if left.ty != right.ty {
        return false;
    }
    match (&left.kind, &right.kind) {
        (HirExprKind::Integer(a), HirExprKind::Integer(b)) => {
            a.replace('_', "").parse::<i128>().ok() == b.replace('_', "").parse::<i128>().ok()
        }
        (HirExprKind::Text(a), HirExprKind::Text(b)) => a == b,
        (HirExprKind::Bool(a), HirExprKind::Bool(b)) => a == b,
        (HirExprKind::Local(a), HirExprKind::Local(b)) => a == b,
        (
            HirExprKind::Unary {
                operator: left_operator,
                operand: left_operand,
            },
            HirExprKind::Unary {
                operator: right_operator,
                operand: right_operand,
            },
        ) => left_operator == right_operator && equivalent(left_operand, right_operand),
        (
            HirExprKind::Binary {
                left: left_left,
                operator: left_operator,
                right: left_right,
            },
            HirExprKind::Binary {
                left: right_left,
                operator: right_operator,
                right: right_right,
            },
        ) => {
            left_operator == right_operator
                && equivalent(left_left, right_left)
                && equivalent(left_right, right_right)
        }
        _ => false,
    }
}

fn integer_fits(value: i128, ty: HirType) -> bool {
    match ty {
        HirType::Integer { bits, signed } if (1..=128).contains(&bits) => {
            if signed {
                if bits == 128 {
                    true
                } else {
                    let limit = 1_i128 << (bits - 1);
                    value >= -limit && value < limit
                }
            } else if value < 0 {
                false
            } else if bits >= 127 {
                true
            } else {
                value < (1_i128 << bits)
            }
        }
        _ => false,
    }
}

fn integer_value(expression: &HirExpr) -> Option<i128> {
    let value = match &expression.kind {
        HirExprKind::Integer(value) => value.replace('_', "").parse().ok()?,
        HirExprKind::Unary { operator, operand } if operator == &HirUnaryOp::Negate => {
            integer_value(operand)?.checked_neg()?
        }
        HirExprKind::Unary { operator, operand } if operator == &HirUnaryOp::Positive => {
            integer_value(operand)?
        },
        HirExprKind::Binary {
            left,
            operator,
            right,
        } => {
            let left = integer_value(left)?;
            let right = integer_value(right)?;
            match operator.as_str() {
                "+" => left.checked_add(right)?,
                "-" => left.checked_sub(right)?,
                "*" => left.checked_mul(right)?,
                "/" => left.checked_div(right)?,
                "%" => left.checked_rem(right)?,
                _ => return None,
            }
        }
        _ => return None,
    };
    integer_fits(value, expression.ty).then_some(value)
}

fn boolean_value(expression: &HirExpr) -> Option<bool> {
    match &expression.kind {
        HirExprKind::Bool(value) => Some(*value),
        HirExprKind::Unary { operator, operand } if operator == &HirUnaryOp::LogicalNot => {
            boolean_value(operand).map(|value| !value)
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if operator == &HirBinaryOp::LogicalAnd => {
            match (boolean_value(left), boolean_value(right)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            }
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if operator == &HirBinaryOp::LogicalOr => {
            match (boolean_value(left), boolean_value(right)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            }
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
            if equivalent(left, right) {
                return match operator.as_str() {
                    "==" | "<=" | ">=" => Some(true),
                    "!=" | "<" | ">" => Some(false),
                    _ => None,
                };
            }
            if let (Some(left), Some(right)) = (integer_value(left), integer_value(right)) {
                return match operator.as_str() {
                    "==" => Some(left == right),
                    "!=" => Some(left != right),
                    "<" => Some(left < right),
                    "<=" => Some(left <= right),
                    ">" => Some(left > right),
                    ">=" => Some(left >= right),
                    _ => None,
                };
            }
            if let (HirExprKind::Text(left), HirExprKind::Text(right)) = (&left.kind, &right.kind) {
                return match operator.as_str() {
                    "==" => Some(left == right),
                    "!=" => Some(left != right),
                    _ => None,
                };
            }
            None
        }
        _ => None,
    }
}

fn substitute(
    expression: &HirExpr,
    locals: &HashMap<SymbolId, HirExpr>,
    result: Option<&HirExpr>,
) -> HirExpr {
    let kind = match &expression.kind {
        HirExprKind::Local(symbol) => {
            return locals
                .get(symbol)
                .cloned()
                .unwrap_or_else(|| expression.clone());
        }
        HirExprKind::Result => return result.cloned().unwrap_or_else(|| expression.clone()),
        HirExprKind::Call {
            function,
            arguments,
        } => HirExprKind::Call {
            function: *function,
            arguments: arguments
                .iter()
                .map(|argument| substitute(argument, locals, result))
                .collect(),
        },
        HirExprKind::Unary { operator, operand } => HirExprKind::Unary {
            operator: operator.clone(),
            operand: Box::new(substitute(operand, locals, result)),
        },
        HirExprKind::Binary {
            left,
            operator,
            right,
        } => HirExprKind::Binary {
            left: Box::new(substitute(left, locals, result)),
            operator: operator.clone(),
            right: Box::new(substitute(right, locals, result)),
        },
        _ => return expression.clone(),
    };
    HirExpr {
        kind,
        ty: expression.ty,
        span: expression.span,
    }
}

fn single_return(function: &HirFunction) -> Option<&HirExpr> {
    match function.body.statements.as_slice() {
        [
            HirStatement::Return {
                value: Some(value), ..
            },
        ] => Some(value),
        _ => None,
    }
}

fn collect_expression_calls(expression: &HirExpr, guarded: bool, calls: &mut Vec<CallSite>) {
    match &expression.kind {
        HirExprKind::Call { arguments, .. } => {
            calls.push(CallSite {
                expression: expression.clone(),
                guarded,
            });
            for argument in arguments {
                collect_expression_calls(argument, guarded, calls);
            }
        }
        HirExprKind::Unary { operand, .. } => {
            collect_expression_calls(operand, guarded, calls);
        }
        HirExprKind::Binary { left, right, .. } => {
            collect_expression_calls(left, guarded, calls);
            collect_expression_calls(right, guarded, calls);
        }
        _ => {}
    }
}

fn collect_block_calls(block: &HirBlock, initially_guarded: bool, calls: &mut Vec<CallSite>) {
    let mut guarded = initially_guarded;
    for statement in &block.statements {
        match statement {
            HirStatement::Let { value, .. } | HirStatement::Assign { value, .. } => {
                collect_expression_calls(value, guarded, calls);
            }
            HirStatement::Return {
                value: Some(value), ..
            } => {
                collect_expression_calls(value, guarded, calls);
                guarded = true;
            }
            HirStatement::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                collect_expression_calls(condition, guarded, calls);
                collect_block_calls(then_branch, true, calls);
                for (condition, branch) in else_if_branches {
                    collect_expression_calls(condition, true, calls);
                    collect_block_calls(branch, true, calls);
                }
                if let Some(branch) = else_branch {
                    collect_block_calls(branch, true, calls);
                }
                guarded = true;
            }
            HirStatement::While {
                condition, body, ..
            } => {
                collect_expression_calls(condition, guarded, calls);
                collect_block_calls(body, true, calls);
                guarded = true;
            }
            HirStatement::Declare { .. } => {}
            HirStatement::Return { value: None, .. }
            | HirStatement::Break { .. }
            | HirStatement::Continue { .. } => guarded = true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Affine {
    base: Option<SymbolId>,
    base_type: Option<HirType>,
    offset: i128,
}

fn affine_atom(expression: &HirExpr) -> Option<Affine> {
    match &expression.kind {
        HirExprKind::Local(symbol) => Some(Affine {
            base: Some(*symbol),
            base_type: Some(expression.ty),
            offset: 0,
        }),
        HirExprKind::Integer(_) => Some(Affine {
            base: None,
            base_type: None,
            offset: integer_value(expression)?,
        }),
        _ => None,
    }
}

fn affine_return(expression: &HirExpr) -> Option<Affine> {
    if let Some(atom) = affine_atom(expression) {
        return Some(atom);
    }
    let HirExprKind::Binary {
        left,
        operator,
        right,
    } = &expression.kind
    else {
        return None;
    };
    let constant = integer_value(right);
    if let Some(mut left) = affine_return(left)
        && let Some(constant) = constant
    {
        left.offset = match operator.as_str() {
            "+" => left.offset.checked_add(constant)?,
            "-" => left.offset.checked_sub(constant)?,
            _ => return None,
        };
        return Some(left);
    }
    if operator == &HirBinaryOp::Add
        && let Some(mut right) = affine_return(right)
        && let Some(constant) = integer_value(left)
    {
        right.offset = right.offset.checked_add(constant)?;
        return Some(right);
    }
    None
}

fn integer_type_bounds(ty: HirType) -> Option<(i128, i128)> {
    match ty {
        HirType::Integer { bits, signed } if (1..=128).contains(&bits) => {
            if signed {
                if bits == 128 {
                    Some((i128::MIN, i128::MAX))
                } else {
                    let limit = 1_i128 << (bits - 1);
                    Some((-limit, limit - 1))
                }
            } else if bits == 128 {
                None
            } else if bits == 127 {
                Some((0, i128::MAX))
            } else {
                Some((0, (1_i128 << bits) - 1))
            }
        }
        _ => None,
    }
}

fn refine_parameter_bounds(
    expression: &HirExpr,
    symbol: SymbolId,
    lower: &mut i128,
    upper: &mut i128,
) {
    let HirExprKind::Binary {
        left,
        operator,
        right,
    } = &expression.kind
    else {
        return;
    };
    if operator == &HirBinaryOp::LogicalAnd {
        refine_parameter_bounds(left, symbol, lower, upper);
        refine_parameter_bounds(right, symbol, lower, upper);
        return;
    }

    let (operator, value) = match (&left.kind, integer_value(right)) {
        (HirExprKind::Local(found), Some(value)) if *found == symbol => (operator.as_str(), value),
        (_, Some(_)) => match (&right.kind, integer_value(left)) {
            (HirExprKind::Local(found), Some(constant)) if *found == symbol => {
                let reversed = match operator.as_str() {
                    "<" => ">",
                    "<=" => ">=",
                    ">" => "<",
                    ">=" => "<=",
                    other => other,
                };
                (reversed, constant)
            }
            _ => return,
        },
        _ => return,
    };
    match operator {
        "<" => {
            if let Some(bound) = value.checked_sub(1) {
                *upper = (*upper).min(bound);
            }
        }
        "<=" => *upper = (*upper).min(value),
        ">" => {
            if let Some(bound) = value.checked_add(1) {
                *lower = (*lower).max(bound);
            }
        }
        ">=" => *lower = (*lower).max(value),
        "==" => {
            *lower = (*lower).max(value);
            *upper = (*upper).min(value);
        }
        _ => {}
    }
}

fn affine_return_is_safe(return_value: &HirExpr, preconditions: &[HirExpr]) -> bool {
    let Some(affine) = affine_return(return_value) else {
        return false;
    };
    let Some(symbol) = affine.base else {
        return true;
    };
    let Some(base_type) = affine.base_type else {
        return false;
    };
    if base_type != return_value.ty {
        return false;
    }
    let Some((type_lower, type_upper)) = integer_type_bounds(base_type) else {
        return false;
    };
    let mut lower = type_lower;
    let mut upper = type_upper;
    for precondition in preconditions {
        refine_parameter_bounds(precondition, symbol, &mut lower, &mut upper);
    }
    if lower > upper {
        return false;
    }
    let Some(shifted_lower) = lower.checked_add(affine.offset) else {
        return false;
    };
    let Some(shifted_upper) = upper.checked_add(affine.offset) else {
        return false;
    };
    shifted_lower >= type_lower && shifted_upper <= type_upper
}

fn compare_affine(operator: &str, left: Affine, right: Affine) -> Option<bool> {
    if left.base != right.base {
        return None;
    }
    Some(match operator {
        "==" => left.offset == right.offset,
        "!=" => left.offset != right.offset,
        "<" => left.offset < right.offset,
        "<=" => left.offset <= right.offset,
        ">" => left.offset > right.offset,
        ">=" => left.offset >= right.offset,
        _ => return None,
    })
}

fn postcondition_value(
    expression: &HirExpr,
    return_value: &HirExpr,
    preconditions: &[HirExpr],
) -> Option<bool> {
    match &expression.kind {
        HirExprKind::Bool(value) => Some(*value),
        HirExprKind::Unary { operator, operand } if operator == &HirUnaryOp::LogicalNot => {
            postcondition_value(operand, return_value, preconditions).map(|value| !value)
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if operator == &HirBinaryOp::LogicalAnd => {
            match (
                postcondition_value(left, return_value, preconditions),
                postcondition_value(right, return_value, preconditions),
            ) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            }
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if operator == &HirBinaryOp::LogicalOr => {
            match (
                postcondition_value(left, return_value, preconditions),
                postcondition_value(right, return_value, preconditions),
            ) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            }
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
            if matches!(&left.kind, HirExprKind::Result)
                && affine_return_is_safe(return_value, preconditions)
                && let (Some(left), Some(right)) = (affine_return(return_value), affine_atom(right))
                && let Some(value) = compare_affine(operator.as_str(), left, right)
            {
                return Some(value);
            }
            if matches!(&right.kind, HirExprKind::Result)
                && affine_return_is_safe(return_value, preconditions)
                && let (Some(left), Some(right)) = (affine_atom(left), affine_return(return_value))
                && let Some(value) = compare_affine(operator.as_str(), left, right)
            {
                return Some(value);
            }
            let substituted = substitute(expression, &HashMap::new(), Some(return_value));
            boolean_value(&substituted)
        }
        _ => {
            let substituted = substitute(expression, &HashMap::new(), Some(return_value));
            boolean_value(&substituted)
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct HirDifferenceForm {
    positive: Option<SymbolId>,
    negative: Option<SymbolId>,
    constant: i128,
}

impl HirDifferenceForm {
    fn constant(value: i128) -> Self {
        Self {
            positive: None,
            negative: None,
            constant: value,
        }
    }

    fn local(symbol: SymbolId) -> Self {
        Self {
            positive: Some(symbol),
            negative: None,
            constant: 0,
        }
    }

    fn add(self, rhs: Self) -> Option<Self> {
        let mut positives = Vec::new();
        let mut negatives = Vec::new();
        positives.extend(self.positive);
        positives.extend(rhs.positive);
        negatives.extend(self.negative);
        negatives.extend(rhs.negative);

        let mut index = 0;
        while index < positives.len() {
            if let Some(found) = negatives
                .iter()
                .position(|value| *value == positives[index])
            {
                positives.remove(index);
                negatives.remove(found);
            } else {
                index += 1;
            }
        }
        if positives.len() > 1 || negatives.len() > 1 {
            return None;
        }
        Some(Self {
            positive: positives.first().copied(),
            negative: negatives.first().copied(),
            constant: self.constant.checked_add(rhs.constant)?,
        })
    }

    fn negate(self) -> Option<Self> {
        Some(Self {
            positive: self.negative,
            negative: self.positive,
            constant: self.constant.checked_neg()?,
        })
    }

    fn subtract(self, rhs: Self) -> Option<Self> {
        self.add(rhs.negate()?)
    }
}

fn hir_difference_form(expression: &HirExpr) -> Option<HirDifferenceForm> {
    match &expression.kind {
        HirExprKind::Local(symbol) => Some(HirDifferenceForm::local(*symbol)),
        HirExprKind::Integer(value) => value
            .replace('_', "")
            .parse::<i128>()
            .ok()
            .map(HirDifferenceForm::constant),
        HirExprKind::Unary { operator, operand } if operator == &HirUnaryOp::Positive => {
            hir_difference_form(operand)
        },
        HirExprKind::Unary { operator, operand } if operator == &HirUnaryOp::Negate => {
            hir_difference_form(operand)?.negate()
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if operator == &HirBinaryOp::Add => {
            hir_difference_form(left)?.add(hir_difference_form(right)?)
        },
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if operator == &HirBinaryOp::Subtract => {
            hir_difference_form(left)?.subtract(hir_difference_form(right)?)
        },
        _ => None,
    }
}

fn form_le(state: &DifferenceBounds, form: HirDifferenceForm, strict: bool) -> bool {
    let Some(mut bound) = form.constant.checked_neg() else {
        return false;
    };
    if strict {
        let Some(strict_bound) = bound.checked_sub(1) else {
            return false;
        };
        bound = strict_bound;
    }
    state.entails_difference(form.positive, form.negative, bound)
}

fn prove_difference_comparison(
    state: &DifferenceBounds,
    operator: &str,
    form: HirDifferenceForm,
) -> Option<bool> {
    if form.positive.is_none() && form.negative.is_none() {
        return Some(match operator {
            "==" => form.constant == 0,
            "!=" => form.constant != 0,
            "<" => form.constant < 0,
            "<=" => form.constant <= 0,
            ">" => form.constant > 0,
            ">=" => form.constant >= 0,
            _ => return None,
        });
    }
    let reverse = form.negate()?;
    let less = form_le(state, form, true);
    let less_or_equal = form_le(state, form, false);
    let greater = form_le(state, reverse, true);
    let greater_or_equal = form_le(state, reverse, false);
    match operator {
        "<" if less => Some(true),
        "<" if greater_or_equal => Some(false),
        "<=" if less_or_equal => Some(true),
        "<=" if greater => Some(false),
        ">" if greater => Some(true),
        ">" if less_or_equal => Some(false),
        ">=" if greater_or_equal => Some(true),
        ">=" if less => Some(false),
        "==" if less || greater => Some(false),
        "==" if less_or_equal && greater_or_equal => Some(true),
        "!=" if less || greater => Some(true),
        "!=" if less_or_equal && greater_or_equal => Some(false),
        _ => None,
    }
}

fn hir_prove_condition(expression: &HirExpr, state: &DifferenceBounds) -> Option<bool> {
    match &expression.kind {
        HirExprKind::Bool(value) => Some(*value),
        HirExprKind::Unary { operator, operand } if operator == &HirUnaryOp::LogicalNot => {
            hir_prove_condition(operand, state).map(|value| !value)
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if operator == &HirBinaryOp::LogicalAnd => {
            match (
                hir_prove_condition(left, state),
                hir_prove_condition(right, state),
            ) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            }
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if operator == &HirBinaryOp::LogicalOr => {
            match (
                hir_prove_condition(left, state),
                hir_prove_condition(right, state),
            ) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            }
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
            let form = hir_difference_form(left)?.subtract(hir_difference_form(right)?)?;
            prove_difference_comparison(state, operator.as_str(), form)
        }
        _ => None,
    }
}

fn hir_assume_condition(expression: &HirExpr, truth: bool, state: &mut DifferenceBounds) {
    match &expression.kind {
        HirExprKind::Bool(value) => {
            if *value != truth {
                *state = DifferenceBounds::bottom();
            }
        }
        HirExprKind::Unary { operator, operand } if operator == &HirUnaryOp::LogicalNot => {
            hir_assume_condition(operand, !truth, state);
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if ((operator == &HirBinaryOp::LogicalAnd) && truth)
            || ((operator == &HirBinaryOp::LogicalOr) && !truth) =>
        {
            hir_assume_condition(left, truth, state);
            hir_assume_condition(right, truth, state);
        }
        HirExprKind::Binary {
            left,
            operator,
            right,
        } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
            let operator = if truth {
                operator.as_str()
            } else {
                match operator.as_str() {
                    "==" => "!=",
                    "!=" => "==",
                    "<" => ">=",
                    "<=" => ">",
                    ">" => "<=",
                    ">=" => "<",
                    _ => return,
                }
            };
            let Some(form) = hir_difference_form(left)
                .and_then(|left| hir_difference_form(right).and_then(|right| left.subtract(right)))
            else {
                return;
            };
            match operator {
                "<" => {
                    if let Some(bound) = form
                        .constant
                        .checked_neg()
                        .and_then(|value| value.checked_sub(1))
                    {
                        state.constrain_difference(form.positive, form.negative, bound);
                    }
                }
                "<=" => {
                    if let Some(bound) = form.constant.checked_neg() {
                        state.constrain_difference(form.positive, form.negative, bound);
                    }
                }
                ">" => {
                    if let Some(bound) = form.constant.checked_sub(1) {
                        state.constrain_difference(form.negative, form.positive, bound);
                    }
                }
                ">=" => {
                    state.constrain_difference(form.negative, form.positive, form.constant);
                }
                "==" => {
                    if let Some(bound) = form.constant.checked_neg() {
                        state.constrain_difference(form.positive, form.negative, bound);
                        state.constrain_difference(form.negative, form.positive, form.constant);
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}

fn hir_contract_state(
    parameters: &[crate::hir::HirParameter],
    preconditions: &[HirExpr],
) -> Option<DifferenceBounds> {
    let mut state = DifferenceBounds::new();
    for parameter in parameters {
        if let Some((lower, upper)) = integer_type_bounds(parameter.ty) {
            state.constrain_interval(parameter.symbol, Some(lower), Some(upper));
        }
    }
    for precondition in preconditions {
        hir_assume_condition(precondition, true, &mut state);
    }
    (!state.is_bottom()).then_some(state)
}

fn substitute_hir_result(expression: &HirExpr, return_value: &HirExpr) -> HirExpr {
    let kind = match &expression.kind {
        HirExprKind::Result => return_value.kind.clone(),
        HirExprKind::Unary { operator, operand } => HirExprKind::Unary {
            operator: operator.clone(),
            operand: Box::new(substitute_hir_result(operand, return_value)),
        },
        HirExprKind::Binary {
            left,
            operator,
            right,
        } => HirExprKind::Binary {
            left: Box::new(substitute_hir_result(left, return_value)),
            operator: operator.clone(),
            right: Box::new(substitute_hir_result(right, return_value)),
        },
        HirExprKind::Call {
            function,
            arguments,
        } => HirExprKind::Call {
            function: *function,
            arguments: arguments
                .iter()
                .map(|argument| substitute_hir_result(argument, return_value))
                .collect(),
        },
        other => other.clone(),
    };
    HirExpr {
        kind,
        ty: expression.ty,
        span: expression.span,
    }
}

fn difference_form_bounds(
    state: &DifferenceBounds,
    form: HirDifferenceForm,
) -> Option<(i128, i128)> {
    let upper = state
        .difference_bound(form.positive, form.negative)?
        .checked_add(form.constant)?;
    let lower = state
        .difference_bound(form.negative, form.positive)?
        .checked_neg()?
        .checked_add(form.constant)?;
    Some((lower, upper))
}

fn relational_postcondition_value(
    expression: &HirExpr,
    return_value: &HirExpr,
    parameters: &[crate::hir::HirParameter],
    preconditions: &[HirExpr],
) -> Option<bool> {
    let state = hir_contract_state(parameters, preconditions)?;
    let return_form = hir_difference_form(return_value)?;
    let (lower, upper) = difference_form_bounds(&state, return_form)?;
    let (type_lower, type_upper) = integer_type_bounds(return_value.ty)?;
    if lower < type_lower || upper > type_upper {
        return None;
    }
    let substituted = substitute_hir_result(expression, return_value);
    hir_prove_condition(&substituted, &state)
}

fn classify_postcondition(
    expression: &HirExpr,
    return_value: &HirExpr,
    parameters: &[crate::hir::HirParameter],
    preconditions: &[HirExpr],
) -> (ContractStatus, String) {
    let relational =
        relational_postcondition_value(expression, return_value, parameters, preconditions);
    match relational.or_else(|| postcondition_value(expression, return_value, preconditions)) {
        Some(true) => (
            ContractStatus::Proven,
            "La postcondición se demuestra por sustitución, identidad o relación afín segura del retorno."
                .into(),
        ),
        Some(false) if !preconditions.is_empty() => (
            ContractStatus::Unknown,
            "La postcondición parece falsa, pero no se ha demostrado que las precondiciones sean satisfacibles."
                .into(),
        ),
        Some(false) => (
            ContractStatus::Refuted,
            "La postcondición se reduce a falso para el cuerpo de retorno directo.".into(),
        ),
        None => (
            ContractStatus::Unknown,
            "La cláusula requiere razonamiento simbólico o análisis de rutas aún no implementado."
                .into(),
        ),
    }
}

fn classify(expression: &HirExpr, preconditions: bool) -> (ContractStatus, String) {
    match boolean_value(expression) {
        Some(true) => (
            ContractStatus::Proven,
            "La cláusula se reduce a verdadero por sustitución estructural o evaluación constante."
                .into(),
        ),
        Some(false) if preconditions => (
            ContractStatus::Refuted,
            "La precondición es falsa para los argumentos concretos de esta llamada.".into(),
        ),
        Some(false) => (
            ContractStatus::Refuted,
            "La postcondición se reduce a falso para el cuerpo de retorno directo.".into(),
        ),
        None => (
            ContractStatus::Unknown,
            "La cláusula requiere razonamiento simbólico o análisis de rutas aún no implementado."
                .into(),
        ),
    }
}

fn append_call_obligations(
    caller_name: &str,
    caller_has_preconditions: bool,
    calls: Vec<CallSite>,
    functions: &HashMap<SymbolId, &HirFunction>,
    valid_hir: bool,
    obligations: &mut Vec<ContractObligation>,
) {
    for call_site in calls {
        let call = call_site.expression;
        let HirExprKind::Call {
            function: target_id,
            arguments,
        } = &call.kind
        else {
            continue;
        };
        let Some(target) = functions.get(target_id).copied() else {
            continue;
        };
        for (index, precondition) in target.preconditions.iter().enumerate() {
            let mut replacements = HashMap::new();
            for (parameter, argument) in target.parameters.iter().zip(arguments) {
                replacements.insert(
                    parameter.symbol,
                    substitute(argument, &HashMap::new(), None),
                );
            }
            let substituted = substitute(precondition, &replacements, None);
            let (status, explanation) = if !valid_hir {
                (
                    ContractStatus::Invalid,
                    "El HIR contiene invariantes inválidos.".into(),
                )
            } else {
                let (status, explanation) = classify(&substituted, true);
                if status == ContractStatus::Refuted
                    && (call_site.guarded || caller_has_preconditions)
                {
                    (
                        ContractStatus::Unknown,
                        "La llamada podría no ejecutarse en esta ruta; falta análisis de alcanzabilidad."
                            .into(),
                    )
                } else {
                    (status, explanation)
                }
            };
            obligations.push(ContractObligation {
                function: target.name.clone(),
                caller: Some(caller_name.to_owned()),
                kind: ContractObligationKind::CallPrecondition,
                clause_index: index,
                span: call.span,
                clause_span: precondition.span,
                status,
                explanation,
            });
        }
    }
}

/// Checks postconditions for direct-return functions and preconditions at call sites.
/// Unsupported control flow or symbolic arithmetic is reported as UNKNOWN, never success.
pub fn verify_contracts(program: &HirProgram) -> ContractReport {
    let valid_hir = program.validate().is_ok();
    let functions: HashMap<_, _> = program
        .functions
        .iter()
        .map(|function| (function.symbol, function))
        .collect();
    let mut obligations = Vec::new();

    for function in &program.functions {
        for (index, postcondition) in function.postconditions.iter().enumerate() {
            let (status, explanation) = if !valid_hir {
                (
                    ContractStatus::Invalid,
                    "El HIR contiene invariantes inválidos.".into(),
                )
            } else if let Some(return_value) = single_return(function) {
                classify_postcondition(
                    postcondition,
                    return_value,
                    &function.parameters,
                    &function.preconditions,
                )
            } else {
                (
                    ContractStatus::Unknown,
                    "La función tiene control de flujo o retornos múltiples; falta generación de VCs por ruta."
                        .into(),
                )
            };
            obligations.push(ContractObligation {
                function: function.name.clone(),
                caller: None,
                kind: ContractObligationKind::Postcondition,
                clause_index: index,
                span: postcondition.span,
                clause_span: postcondition.span,
                status,
                explanation,
            });
        }
    }

    for caller in &program.functions {
        let mut calls = Vec::new();
        for condition in &caller.preconditions {
            collect_expression_calls(condition, false, &mut calls);
        }
        for condition in &caller.postconditions {
            collect_expression_calls(condition, true, &mut calls);
        }
        collect_block_calls(&caller.body, false, &mut calls);
        append_call_obligations(
            &caller.name,
            !caller.preconditions.is_empty(),
            calls,
            &functions,
            valid_hir,
            &mut obligations,
        );
    }

    if let Some(principal) = &program.principal {
        let mut calls = Vec::new();
        collect_block_calls(principal, false, &mut calls);
        append_call_obligations(
            "principal",
            false,
            calls,
            &functions,
            valid_hir,
            &mut obligations,
        );
    }

    ContractReport {
        valid_hir,
        obligations,
    }
}
