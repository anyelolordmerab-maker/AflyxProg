//! Path-sensitive verification-condition generation for typed MIR.
//!
//! This module constructs weakest-precondition-shaped obligations for every
//! reachable normal return in an acyclic CFG path. Loops and path-budget
//! exhaustion are reported as incomplete; they are never treated as proven.
//! The module generates formulas only. It does not claim that a solver has
//! discharged them.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::congruence::Congruence;
use crate::logic::{Formula, SatResult};
use crate::relational::DifferenceBounds;
use crate::symbols::SymbolId;

use super::{
    BlockId, MirContractExpr, MirContractExprKind, MirContractKind, MirFunction, MirOperation,
    MirProgram, MirTerminator, MirType, MirValidationError, ValueId,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VcExpr {
    pub ty: MirType,
    pub kind: VcExprKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VcExprKind {
    Unit,
    Integer(i128),
    Natural(u128),
    BigInteger(String),
    Decimal {
        ty: crate::numeric::NumericType,
        value: String,
    },
    Float32(u32),
    Float64(u64),
    Boolean(bool),
    Text(String),
    Parameter(usize),
    SsaValue(ValueId),
    Result,
    Unary {
        operator: String,
        operand: Box<VcExpr>,
    },
    Binary {
        left: Box<VcExpr>,
        operator: String,
        right: Box<VcExpr>,
    },
    Call {
        function: String,
        arguments: Vec<VcExpr>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirVerificationCondition {
    pub function: String,
    pub return_block: BlockId,
    pub postcondition_index: usize,
    pub clause_span: super::super::Span,
    /// Formula: (all preconditions AND this path condition) => postcondition.
    pub formula: VcExpr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncompleteReason {
    LoopRequiresInvariant,
    PathBudgetExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncompletePath {
    pub function: String,
    pub block: BlockId,
    pub reason: IncompleteReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MirVcReport {
    pub conditions: Vec<MirVerificationCondition>,
    pub incomplete_paths: Vec<IncompletePath>,
}

#[derive(Clone)]
struct PathState {
    block: BlockId,
    values: HashMap<ValueId, VcExpr>,
    path: Vec<VcExpr>,
    visited: HashSet<BlockId>,
}

fn boolean(value: bool) -> VcExpr {
    VcExpr {
        ty: MirType::Bool,
        kind: VcExprKind::Boolean(value),
    }
}

fn unary(ty: MirType, operator: &str, operand: VcExpr) -> VcExpr {
    VcExpr {
        ty,
        kind: VcExprKind::Unary {
            operator: operator.to_owned(),
            operand: Box::new(operand),
        },
    }
}

fn binary(ty: MirType, left: VcExpr, operator: &str, right: VcExpr) -> VcExpr {
    VcExpr {
        ty,
        kind: VcExprKind::Binary {
            left: Box::new(left),
            operator: operator.to_owned(),
            right: Box::new(right),
        },
    }
}

fn conjunction(expressions: impl IntoIterator<Item = VcExpr>) -> VcExpr {
    expressions
        .into_iter()
        .reduce(|left, right| binary(MirType::Bool, left, "y", right))
        .unwrap_or_else(|| boolean(true))
}

fn implication(premise: VcExpr, conclusion: VcExpr) -> VcExpr {
    binary(MirType::Bool, premise, "=>", conclusion)
}

fn contract_expression(expression: &MirContractExpr) -> VcExpr {
    let kind = match &expression.kind {
        MirContractExprKind::Integer(value) => VcExprKind::Integer(*value),
        MirContractExprKind::Natural(value) => VcExprKind::Natural(*value),
        MirContractExprKind::BigInteger(value) => VcExprKind::BigInteger(value.clone()),
        MirContractExprKind::Decimal { ty, value } => VcExprKind::Decimal {
            ty: *ty,
            value: value.clone(),
        },
        MirContractExprKind::Float32(bits) => VcExprKind::Float32(*bits),
        MirContractExprKind::Float64(bits) => VcExprKind::Float64(*bits),
        MirContractExprKind::Boolean(value) => VcExprKind::Boolean(*value),
        MirContractExprKind::Text(value) => VcExprKind::Text(value.clone()),
        MirContractExprKind::Parameter(index) => VcExprKind::Parameter(*index),
        MirContractExprKind::Result => VcExprKind::Result,
        MirContractExprKind::Unary { operator, operand } if operator == "cast" => {
            contract_expression(operand).kind
        }
        MirContractExprKind::Unary { operator, operand } => VcExprKind::Unary {
            operator: operator.clone(),
            operand: Box::new(contract_expression(operand)),
        },
        MirContractExprKind::Binary {
            left,
            operator,
            right,
        } => VcExprKind::Binary {
            left: Box::new(contract_expression(left)),
            operator: operator.clone(),
            right: Box::new(contract_expression(right)),
        },
        MirContractExprKind::Call {
            function,
            arguments,
        } => VcExprKind::Call {
            function: function.clone(),
            arguments: arguments.iter().map(contract_expression).collect(),
        },
    };
    VcExpr {
        ty: expression.ty,
        kind,
    }
}

fn substitute_result(expression: VcExpr, result: &VcExpr) -> VcExpr {
    let kind = match expression.kind {
        VcExprKind::Result => return result.clone(),
        VcExprKind::Unary { operator, operand } => VcExprKind::Unary {
            operator,
            operand: Box::new(substitute_result(*operand, result)),
        },
        VcExprKind::Binary {
            left,
            operator,
            right,
        } => VcExprKind::Binary {
            left: Box::new(substitute_result(*left, result)),
            operator,
            right: Box::new(substitute_result(*right, result)),
        },
        VcExprKind::Call {
            function,
            arguments,
        } => VcExprKind::Call {
            function,
            arguments: arguments
                .into_iter()
                .map(|argument| substitute_result(argument, result))
                .collect(),
        },
        other => other,
    };
    VcExpr {
        ty: expression.ty,
        kind,
    }
}

fn value(state: &PathState, id: ValueId, ty: MirType) -> VcExpr {
    state.values.get(&id).cloned().unwrap_or(VcExpr {
        ty,
        kind: VcExprKind::SsaValue(id),
    })
}

fn operation_expression(
    state: &PathState,
    operation: &MirOperation,
    result_type: MirType,
    types: &HashMap<ValueId, MirType>,
) -> VcExpr {
    let operand = |id: ValueId| value(state, id, types.get(&id).copied().unwrap_or(result_type));
    let kind = match operation {
        MirOperation::Integer(value) => VcExprKind::Integer(*value),
        MirOperation::Natural(value) => VcExprKind::Natural(*value),
        MirOperation::BigInteger(value) => VcExprKind::BigInteger(value.clone()),
        MirOperation::Decimal { ty, value } => VcExprKind::Decimal {
            ty: *ty,
            value: value.clone(),
        },
        MirOperation::Quantized {
            ty,
            raw,
            scale,
            zero_point,
        } => VcExprKind::Call {
            function: format!("__{}", ty.source_name()),
            arguments: vec![operand(*raw), operand(*scale), operand(*zero_point)],
        },
        MirOperation::Float32(bits) => VcExprKind::Float32(*bits),
        MirOperation::Float64(bits) => VcExprKind::Float64(*bits),
        MirOperation::Boolean(value) => VcExprKind::Boolean(*value),
        MirOperation::Text(value) => VcExprKind::Text(value.clone()),
        MirOperation::Copy(id) => return operand(*id),
        MirOperation::NumericCast {
            operand: id,
            ..
        } => VcExprKind::Unary {
            operator: "cast".into(),
            operand: Box::new(operand(*id)),
        },
        MirOperation::Unary {
            operator,
            operand: id,
            ..
        } => VcExprKind::Unary {
            operator: operator.clone(),
            operand: Box::new(operand(*id)),
        },
        MirOperation::Binary {
            operator,
            left,
            right,
            ..
        } => VcExprKind::Binary {
            left: Box::new(operand(*left)),
            operator: operator.clone(),
            right: Box::new(operand(*right)),
        },
        MirOperation::Call {
            function,
            arguments,
            ..
        } => VcExprKind::Call {
            function: function.clone(),
            arguments: arguments.iter().map(|id| operand(*id)).collect(),
        },
    };
    VcExpr {
        ty: result_type,
        kind,
    }
}

fn function_types(function: &MirFunction) -> HashMap<ValueId, MirType> {
    let mut types = HashMap::new();
    for block in &function.blocks {
        for (id, ty) in &block.parameters {
            types.insert(*id, *ty);
        }
        for instruction in &block.instructions {
            types.insert(instruction.result, instruction.ty);
        }
    }
    types
}

fn bind_edge(
    state: &mut PathState,
    target: &super::MirBlock,
    arguments: &[ValueId],
    types: &HashMap<ValueId, MirType>,
) {
    for ((parameter, ty), argument) in target.parameters.iter().zip(arguments) {
        let incoming = value(
            state,
            *argument,
            types.get(argument).copied().unwrap_or(*ty),
        );
        state.values.insert(*parameter, incoming);
    }
}

fn generate_function(function: &MirFunction, max_paths: usize, report: &mut MirVcReport) {
    let Some(entry) = function.blocks.get(function.entry.0 as usize) else {
        return;
    };
    let mut initial = HashMap::new();
    for (index, (id, ty)) in entry.parameters.iter().enumerate() {
        initial.insert(
            *id,
            VcExpr {
                ty: *ty,
                kind: VcExprKind::Parameter(index),
            },
        );
    }
    let types = function_types(function);
    let mut pending = VecDeque::from([PathState {
        block: function.entry,
        values: initial,
        path: Vec::new(),
        visited: HashSet::new(),
    }]);
    let mut explored = 0usize;

    while let Some(mut state) = pending.pop_front() {
        if explored >= max_paths {
            report.incomplete_paths.push(IncompletePath {
                function: function.name.clone(),
                block: state.block,
                reason: IncompleteReason::PathBudgetExceeded,
            });
            report
                .incomplete_paths
                .extend(pending.drain(..).map(|pending_state| IncompletePath {
                    function: function.name.clone(),
                    block: pending_state.block,
                    reason: IncompleteReason::PathBudgetExceeded,
                }));
            break;
        }
        explored += 1;
        if !state.visited.insert(state.block) {
            report.incomplete_paths.push(IncompletePath {
                function: function.name.clone(),
                block: state.block,
                reason: IncompleteReason::LoopRequiresInvariant,
            });
            continue;
        }
        let Some(block) = function.blocks.get(state.block.0 as usize) else {
            continue;
        };
        for instruction in &block.instructions {
            let expression =
                operation_expression(&state, &instruction.operation, instruction.ty, &types);
            state.values.insert(instruction.result, expression);
        }

        match &block.terminator {
            MirTerminator::Jump { target, arguments } => {
                if let Some(target_block) = function.blocks.get(target.0 as usize) {
                    let mut next = state;
                    bind_edge(&mut next, target_block, arguments, &types);
                    next.block = *target;
                    pending.push_back(next);
                }
            }
            MirTerminator::Branch {
                condition,
                then_target,
                then_arguments,
                else_target,
                else_arguments,
            } => {
                let condition_type = types.get(condition).copied().unwrap_or(MirType::Bool);
                let condition = value(&state, *condition, condition_type);
                for (target, arguments, predicate) in [
                    (*then_target, then_arguments, condition.clone()),
                    (
                        *else_target,
                        else_arguments,
                        unary(MirType::Bool, "!", condition),
                    ),
                ] {
                    if let Some(target_block) = function.blocks.get(target.0 as usize) {
                        let mut next = state.clone();
                        next.path.push(predicate);
                        bind_edge(&mut next, target_block, arguments, &types);
                        next.block = target;
                        pending.push_back(next);
                    }
                }
            }
            MirTerminator::Return(return_value) => {
                let result = return_value.map_or(
                    VcExpr {
                        ty: MirType::Unit,
                        kind: VcExprKind::Unit,
                    },
                    |id| {
                        value(
                            &state,
                            id,
                            types.get(&id).copied().unwrap_or(function.signature.result),
                        )
                    },
                );
                let preconditions = function
                    .contracts
                    .iter()
                    .filter(|contract| contract.kind == MirContractKind::Precondition)
                    .map(|contract| contract_expression(&contract.expression));
                let premise = conjunction(preconditions.chain(state.path.clone()));
                for contract in function
                    .contracts
                    .iter()
                    .filter(|contract| contract.kind == MirContractKind::Postcondition)
                {
                    let postcondition =
                        substitute_result(contract_expression(&contract.expression), &result);
                    report.conditions.push(MirVerificationCondition {
                        function: function.name.clone(),
                        return_block: block.id,
                        postcondition_index: contract.clause_index,
                        clause_span: contract.expression.span,
                        formula: implication(premise.clone(), postcondition),
                    });
                }
            }
            MirTerminator::Unreachable => {}
        }
    }
}

/// Generate path-specific postcondition obligations for a verified MIR program.
///
/// The generator explores acyclic paths up to `max_paths`. A back-edge is not
/// assumed safe: it is recorded as incomplete until loop invariants are added.
/// The caller must not interpret generated formulas as PROVEN; this function
/// performs no theorem proving or SMT solving.
pub fn generate(
    program: &MirProgram,
    max_paths: usize,
) -> Result<MirVcReport, Vec<MirValidationError>> {
    program.verify()?;
    let mut report = MirVcReport::default();
    for function in &program.functions {
        if function
            .contracts
            .iter()
            .any(|contract| contract.kind == MirContractKind::Postcondition)
        {
            generate_function(function, max_paths.max(1), &mut report);
        }
    }
    Ok(report)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VcProofStatus {
    Proven,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VcDischarge {
    pub status: VcProofStatus,
    pub explanation: String,
}

fn contains_call(expression: &VcExpr) -> bool {
    match &expression.kind {
        VcExprKind::Call { .. } => true,
        VcExprKind::Unary { operand, .. } => contains_call(operand),
        VcExprKind::Binary { left, right, .. } => contains_call(left) || contains_call(right),
        _ => false,
    }
}

fn numeric_literal(expression: &VcExpr) -> Option<i128> {
    match &expression.kind {
        VcExprKind::Integer(value) => Some(*value),
        VcExprKind::Natural(value) => i128::try_from(*value).ok(),
        _ => None,
    }
}

fn constant_boolean(expression: &VcExpr) -> Option<bool> {
    match &expression.kind {
        VcExprKind::Boolean(value) => Some(*value),
        VcExprKind::Unary { operator, operand } if operator == "!" => {
            constant_boolean(operand).map(|value| !value)
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } => match operator.as_str() {
            "y" | "&&" => match (constant_boolean(left), constant_boolean(right)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            "o" | "||" => match (constant_boolean(left), constant_boolean(right)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            "=>" => match (constant_boolean(left), constant_boolean(right)) {
                (Some(false), _) | (_, Some(true)) => Some(true),
                (Some(true), Some(false)) => Some(false),
                _ => None,
            },
            "==" | "!=" if left == right && !contains_call(left) => Some(operator == "=="),
            "==" | "!=" => {
                let equal = if left.ty == MirType::Bool && right.ty == MirType::Bool {
                    constant_boolean(left)
                        .zip(constant_boolean(right))
                        .map(|(a, b)| a == b)
                } else if left.ty.is_integer() && right.ty.is_integer() {
                    numeric_literal(left)
                        .zip(numeric_literal(right))
                        .map(|(a, b)| a == b)
                } else {
                    None
                };
                equal.map(|equal| if operator == "==" { equal } else { !equal })
            }
            ">" | ">=" | "<" | "<=" => numeric_literal(left).zip(numeric_literal(right)).map(
                |(left, right)| match operator.as_str() {
                    ">" => left > right,
                    ">=" => left >= right,
                    "<" => left < right,
                    "<=" => left <= right,
                    _ => unreachable!(),
                },
            ),
            _ => None,
        },
        _ => None,
    }
}

fn proposition(expression: &VcExpr) -> Option<Formula> {
    if let Some(value) = constant_boolean(expression) {
        return Some(Formula::Constant(value));
    }
    match &expression.kind {
        VcExprKind::Parameter(index) if expression.ty == MirType::Bool => {
            Some(Formula::variable(format!("arg{index}")))
        }
        VcExprKind::SsaValue(id) if expression.ty == MirType::Bool => {
            Some(Formula::variable(format!("ssa{}", id.0)))
        }
        VcExprKind::Unary { operator, operand } if operator == "!" => {
            Some(Formula::negate(proposition(operand)?))
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } => match operator.as_str() {
            "y" | "&&" => Some(Formula::and([proposition(left)?, proposition(right)?])),
            "o" | "||" => Some(Formula::or([proposition(left)?, proposition(right)?])),
            "=>" => Some(Formula::implies(proposition(left)?, proposition(right)?)),
            "==" if left.ty == MirType::Bool && right.ty == MirType::Bool => {
                Some(Formula::iff(proposition(left)?, proposition(right)?))
            }
            "!=" if left.ty == MirType::Bool && right.ty == MirType::Bool => Some(Formula::negate(
                Formula::iff(proposition(left)?, proposition(right)?),
            )),
            _ if expression.ty == MirType::Bool => Some(Formula::variable(expression.to_string())),
            _ => None,
        },
        _ if expression.ty == MirType::Bool => Some(Formula::variable(expression.to_string())),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
struct VcDifferenceForm {
    positive: Option<SymbolId>,
    negative: Option<SymbolId>,
    constant: i128,
}

impl VcDifferenceForm {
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

#[derive(Default)]
struct VcCongruenceState {
    values: HashMap<SymbolId, Congruence>,
    bottom: bool,
}

impl VcCongruenceState {
    fn constrain(&mut self, symbol: SymbolId, constraint: Congruence) {
        if self.bottom {
            return;
        }
        let current = self
            .values
            .get(&symbol)
            .copied()
            .unwrap_or_else(Congruence::top);
        match current.meet(constraint) {
            Some(value) => {
                self.values.insert(symbol, value);
            }
            None => self.bottom = true,
        }
    }
}

fn vc_integer_constant(expression: &VcExpr) -> Option<i128> {
    if !expression.ty.is_integer() {
        return None;
    }
    match &expression.kind {
        VcExprKind::Integer(value) => Some(*value),
        VcExprKind::Natural(value) => i128::try_from(*value).ok(),
        VcExprKind::BigInteger(value) => value.parse().ok(),
        _ => None,
    }
}

fn vc_congruence_form(expression: &VcExpr, state: &VcCongruenceState) -> Option<Congruence> {
    match &expression.kind {
        VcExprKind::Integer(value) if expression.ty.is_integer() => {
            Some(Congruence::constant(*value))
        }
        VcExprKind::Natural(value) if expression.ty.is_integer() => {
            i128::try_from(*value).ok().map(Congruence::constant)
        }
        VcExprKind::BigInteger(value) if expression.ty.is_integer() => {
            value.parse().ok().map(Congruence::constant)
        }
        VcExprKind::Parameter(_) | VcExprKind::SsaValue(_) if expression.ty.is_integer() => {
            let symbol = vc_symbol(expression)?;
            Some(
                state
                    .values
                    .get(&symbol)
                    .copied()
                    .unwrap_or_else(Congruence::top),
            )
        }
        VcExprKind::Unary { operator, operand }
            if operator == "+" && expression.ty.is_integer() && operand.ty.is_integer() =>
        {
            vc_congruence_form(operand, state)
        }
        VcExprKind::Unary { operator, operand }
            if operator == "-" && expression.ty.is_integer() && operand.ty.is_integer() =>
        {
            Some(vc_congruence_form(operand, state)?.negate())
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "+"
            && expression.ty.is_integer()
            && left.ty.is_integer()
            && right.ty.is_integer() =>
        {
            Some(vc_congruence_form(left, state)?.add(vc_congruence_form(right, state)?))
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "-"
            && expression.ty.is_integer()
            && left.ty.is_integer()
            && right.ty.is_integer() =>
        {
            Some(vc_congruence_form(left, state)?.sub(vc_congruence_form(right, state)?))
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "*"
            && expression.ty.is_integer()
            && left.ty.is_integer()
            && right.ty.is_integer() =>
        {
            Some(vc_congruence_form(left, state)?.mul(vc_congruence_form(right, state)?))
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "%"
            && expression.ty.is_integer()
            && left.ty.is_integer()
            && right.ty.is_integer() =>
        {
            let divisor = vc_integer_constant(right)?.checked_abs()?;
            if divisor == 0 {
                return None;
            }
            let value = vc_congruence_form(left, state)?;
            if value.is_constant() || value.modulus() % divisor == 0 {
                Some(Congruence::constant(value.residue().rem_euclid(divisor)))
            } else {
                Some(Congruence::top())
            }
        }
        _ => None,
    }
}

fn vc_modulo_constraint(expression: &VcExpr) -> Option<(SymbolId, i128)> {
    let VcExprKind::Binary {
        left,
        operator,
        right,
    } = &expression.kind
    else {
        return None;
    };
    if operator != "%"
        || !expression.ty.is_integer()
        || !left.ty.is_integer()
        || !right.ty.is_integer()
    {
        return None;
    }
    let symbol = vc_symbol(left)?;
    let divisor = vc_integer_constant(right)?.checked_abs()?;
    (divisor > 0).then_some((symbol, divisor))
}

fn vc_assume_congruence_condition(expression: &VcExpr, truth: bool, state: &mut VcCongruenceState) {
    if state.bottom {
        return;
    }
    match &expression.kind {
        VcExprKind::Boolean(value) => {
            if *value != truth {
                state.bottom = true;
            }
        }
        VcExprKind::Unary { operator, operand } if operator == "!" => {
            vc_assume_congruence_condition(operand, !truth, state);
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if ((operator == "y" || operator == "&&") && truth)
            || ((operator == "o" || operator == "||") && !truth) =>
        {
            vc_assume_congruence_condition(left, truth, state);
            vc_assume_congruence_condition(right, truth, state);
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "=>" && !truth => {
            vc_assume_congruence_condition(left, true, state);
            vc_assume_congruence_condition(right, false, state);
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if (operator == "==" && truth) || (operator == "!=" && !truth) => {
            let constraint = vc_modulo_constraint(left)
                .and_then(|(symbol, divisor)| {
                    vc_integer_constant(right).map(|residue| (symbol, divisor, residue))
                })
                .or_else(|| {
                    vc_modulo_constraint(right).and_then(|(symbol, divisor)| {
                        vc_integer_constant(left).map(|residue| (symbol, divisor, residue))
                    })
                });
            if let Some((symbol, divisor, residue)) = constraint {
                state.constrain(symbol, Congruence::new(residue, divisor));
            }
        }
        _ => {}
    }
}

fn vc_prove_congruence_condition(expression: &VcExpr, state: &VcCongruenceState) -> Option<bool> {
    match &expression.kind {
        VcExprKind::Boolean(value) => Some(*value),
        VcExprKind::Unary { operator, operand } if operator == "!" => {
            vc_prove_congruence_condition(operand, state).map(|value| !value)
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "y" || operator == "&&" => {
            match (
                vc_prove_congruence_condition(left, state),
                vc_prove_congruence_condition(right, state),
            ) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            }
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "o" || operator == "||" => {
            match (
                vc_prove_congruence_condition(left, state),
                vc_prove_congruence_condition(right, state),
            ) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            }
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "=>" => {
            match (
                vc_prove_congruence_condition(left, state),
                vc_prove_congruence_condition(right, state),
            ) {
                (Some(false), _) | (_, Some(true)) => Some(true),
                (Some(true), Some(false)) => Some(false),
                _ => None,
            }
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
            let left = vc_congruence_form(left, state)?;
            let right = vc_congruence_form(right, state)?;
            if !left.is_constant() || !right.is_constant() {
                return None;
            }
            let ordering = left.residue().cmp(&right.residue());
            Some(match operator.as_str() {
                "==" => ordering.is_eq(),
                "!=" => !ordering.is_eq(),
                "<" => ordering.is_lt(),
                "<=" => !ordering.is_gt(),
                ">" => ordering.is_gt(),
                ">=" => !ordering.is_lt(),
                _ => return None,
            })
        }
        _ => None,
    }
}

fn discharge_congruence_arithmetic(condition: &MirVerificationCondition) -> Option<VcDischarge> {
    if contains_call(&condition.formula) {
        return None;
    }
    let mut state = VcCongruenceState::default();
    let conclusion = match &condition.formula.kind {
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "=>" => {
            vc_assume_congruence_condition(left, true, &mut state);
            right.as_ref()
        }
        _ => &condition.formula,
    };
    if state.bottom {
        return Some(VcDischarge {
            status: VcProofStatus::Proven,
            explanation: "La obligación se demuestra porque las congruencias de sus premisas son incompatibles.".into(),
        });
    }
    if vc_prove_congruence_condition(conclusion, &state) == Some(true) {
        Some(VcDischarge {
            status: VcProofStatus::Proven,
            explanation:
                "La obligación se demuestra con congruencias enteras y residuos compatibles.".into(),
        })
    } else {
        None
    }
}

fn vc_symbol(expression: &VcExpr) -> Option<SymbolId> {
    match &expression.kind {
        VcExprKind::Parameter(index) => Some(SymbolId(*index)),
        VcExprKind::SsaValue(id) => {
            let index = usize::try_from(id.0).ok()?;
            Some(SymbolId(usize::MAX.checked_sub(index)?))
        }
        _ => None,
    }
}

fn vc_type_bounds(ty: MirType) -> Option<(i128, i128)> {
    let (bits, signed) = match ty {
        MirType::Integer { bits, signed } => (bits, signed),
        MirType::Numeric(numeric) if numeric.is_fixed_integer() => {
            (numeric.integer_bits()?, numeric.is_signed_integer())
        }
        _ => return None,
    };
    if bits == 0 || bits > 128 || (!signed && bits == 128) {
        return None;
    }
    if signed {
        if bits == 128 {
            Some((i128::MIN, i128::MAX))
        } else {
            let limit = 1_i128 << (bits - 1);
            Some((-limit, limit - 1))
        }
    } else if bits == 127 {
        Some((0, i128::MAX))
    } else {
        Some((0, (1_i128 << bits) - 1))
    }
}

fn vc_difference_form(expression: &VcExpr) -> Option<VcDifferenceForm> {
    match &expression.kind {
        VcExprKind::Integer(value) => Some(VcDifferenceForm::constant(*value)),
        VcExprKind::Natural(value) => i128::try_from(*value).ok().map(VcDifferenceForm::constant),
        VcExprKind::BigInteger(value) => value.parse::<i128>().ok().map(VcDifferenceForm::constant),
        VcExprKind::Parameter(_) | VcExprKind::SsaValue(_) => {
            Some(VcDifferenceForm::variable(vc_symbol(expression)?))
        }
        VcExprKind::Unary { operator, operand } if operator == "+" => vc_difference_form(operand),
        VcExprKind::Unary { operator, operand } if operator == "-" => {
            vc_difference_form(operand)?.negate()
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "+" => vc_difference_form(left)?.add(vc_difference_form(right)?),
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "-" => vc_difference_form(left)?.subtract(vc_difference_form(right)?),
        _ => None,
    }
}

fn vc_form_bounds(state: &DifferenceBounds, form: VcDifferenceForm) -> Option<(i128, i128)> {
    let upper = state
        .difference_bound(form.positive, form.negative)?
        .checked_add(form.constant)?;
    let lower = state
        .difference_bound(form.negative, form.positive)?
        .checked_neg()?
        .checked_add(form.constant)?;
    Some((lower, upper))
}

fn vc_form_is_safe(expression: &VcExpr, state: &DifferenceBounds) -> bool {
    let (Some(form), Some((type_lower, type_upper))) = (
        vc_difference_form(expression),
        vc_type_bounds(expression.ty),
    ) else {
        return false;
    };
    vc_form_bounds(state, form)
        .is_some_and(|(lower, upper)| lower >= type_lower && upper <= type_upper)
}

fn vc_form_le(state: &DifferenceBounds, form: VcDifferenceForm, strict: bool) -> bool {
    let Some(mut bound) = form.constant.checked_neg() else {
        return false;
    };
    if strict {
        let Some(value) = bound.checked_sub(1) else {
            return false;
        };
        bound = value;
    }
    state.entails_difference(form.positive, form.negative, bound)
}

fn vc_prove_comparison(
    state: &DifferenceBounds,
    operator: &str,
    form: VcDifferenceForm,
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
    let less = vc_form_le(state, form, true);
    let less_or_equal = vc_form_le(state, form, false);
    let greater = vc_form_le(state, reverse, true);
    let greater_or_equal = vc_form_le(state, reverse, false);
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

fn vc_prove_condition(expression: &VcExpr, state: &DifferenceBounds) -> Option<bool> {
    match &expression.kind {
        VcExprKind::Boolean(value) => Some(*value),
        VcExprKind::Unary { operator, operand } if operator == "!" => {
            vc_prove_condition(operand, state).map(|value| !value)
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "y" || operator == "&&" => {
            match (
                vc_prove_condition(left, state),
                vc_prove_condition(right, state),
            ) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            }
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "o" || operator == "||" => {
            match (
                vc_prove_condition(left, state),
                vc_prove_condition(right, state),
            ) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            }
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "=>" => {
            match (
                vc_prove_condition(left, state),
                vc_prove_condition(right, state),
            ) {
                (Some(false), _) | (_, Some(true)) => Some(true),
                (Some(true), Some(false)) => Some(false),
                _ => None,
            }
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
            if !vc_form_is_safe(left, state) || !vc_form_is_safe(right, state) {
                return None;
            }
            let form = vc_difference_form(left)?.subtract(vc_difference_form(right)?)?;
            vc_prove_comparison(state, operator, form)
        }
        _ => None,
    }
}

fn vc_assume_condition(expression: &VcExpr, truth: bool, state: &mut DifferenceBounds) {
    match &expression.kind {
        VcExprKind::Boolean(value) => {
            if *value != truth {
                *state = DifferenceBounds::bottom();
            }
        }
        VcExprKind::Unary { operator, operand } if operator == "!" => {
            vc_assume_condition(operand, !truth, state);
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if ((operator == "y" || operator == "&&") && truth)
            || ((operator == "o" || operator == "||") && !truth) =>
        {
            vc_assume_condition(left, truth, state);
            vc_assume_condition(right, truth, state);
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "=>" && !truth => {
            vc_assume_condition(left, true, state);
            vc_assume_condition(right, false, state);
        }
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => {
            if !vc_form_is_safe(left, state) || !vc_form_is_safe(right, state) {
                return;
            }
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
            let Some(form) = vc_difference_form(left)
                .and_then(|left| vc_difference_form(right).and_then(|right| left.subtract(right)))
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

fn vc_collect_bounds(expression: &VcExpr, state: &mut DifferenceBounds) {
    if let Some(symbol) = vc_symbol(expression)
        && let Some((lower, upper)) = vc_type_bounds(expression.ty)
    {
        state.constrain_interval(symbol, Some(lower), Some(upper));
    }
    match &expression.kind {
        VcExprKind::Unary { operand, .. } => vc_collect_bounds(operand, state),
        VcExprKind::Binary { left, right, .. } => {
            vc_collect_bounds(left, state);
            vc_collect_bounds(right, state);
        }
        VcExprKind::Call { arguments, .. } => {
            for argument in arguments {
                vc_collect_bounds(argument, state);
            }
        }
        _ => {}
    }
}

fn discharge_difference_arithmetic(condition: &MirVerificationCondition) -> Option<VcDischarge> {
    if contains_call(&condition.formula) {
        return None;
    }
    let mut state = DifferenceBounds::new();
    vc_collect_bounds(&condition.formula, &mut state);
    let conclusion = match &condition.formula.kind {
        VcExprKind::Binary {
            left,
            operator,
            right,
        } if operator == "=>" => {
            vc_assume_condition(left, true, &mut state);
            right.as_ref()
        }
        _ => &condition.formula,
    };
    if state.is_bottom() {
        return None;
    }
    if vc_prove_condition(conclusion, &state) == Some(true) {
        Some(VcDischarge {
            status: VcProofStatus::Proven,
            explanation: "La obligación se demuestra con cotas enteras relacionales y aritmética afín sin desbordamiento.".into(),
        })
    } else {
        None
    }
}

/// Discharge only propositional tautologies of the generated VC.
///
/// Arithmetic comparisons are treated as independent Boolean atoms. This is
/// a sound over-approximation for pure MIR terms: UNSAT of the negated
/// abstraction proves the original formula. SAT and resource exhaustion are
/// both UNKNOWN, never counterexamples. Calls are rejected because their
/// purity/stability is not established by this generator.
pub fn discharge_propositionally(
    condition: &MirVerificationCondition,
    decision_budget: usize,
) -> VcDischarge {
    if let Some(discharge) = discharge_difference_arithmetic(condition) {
        return discharge;
    }
    if let Some(discharge) = discharge_congruence_arithmetic(condition) {
        return discharge;
    }
    if contains_call(&condition.formula) {
        return VcDischarge {
            status: VcProofStatus::Unknown,
            explanation: "La obligación contiene llamadas opacas; no se presupone su pureza."
                .into(),
        };
    }
    let Some(formula) = proposition(&condition.formula) else {
        return VcDischarge {
            status: VcProofStatus::Unknown,
            explanation: "La fórmula no puede abstraerse con seguridad a lógica proposicional."
                .into(),
        };
    };
    match crate::logic::solve(&Formula::negate(formula), decision_budget) {
        SatResult::Unsat => VcDischarge {
            status: VcProofStatus::Proven,
            explanation: "La negación de la obligación es UNSAT en la abstracción proposicional conservadora.".into(),
        },
        SatResult::Sat(_) => VcDischarge {
            status: VcProofStatus::Unknown,
            explanation: "La abstracción proposicional admite un modelo; se requiere razonamiento de teoría.".into(),
        },
        SatResult::Unknown => VcDischarge {
            status: VcProofStatus::Unknown,
            explanation: "El presupuesto del solver proposicional se agotó.".into(),
        },
    }
}

impl std::fmt::Display for VcExpr {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.kind {
            VcExprKind::Unit => formatter.write_str("unit"),
            VcExprKind::Integer(value) => write!(formatter, "{value}"),
            VcExprKind::Natural(value) => write!(formatter, "{value}u"),
            VcExprKind::BigInteger(value) => formatter.write_str(value),
            VcExprKind::Decimal { value, .. } => formatter.write_str(value),
            VcExprKind::Float32(bits) => write!(formatter, "{:?}f32", f32::from_bits(*bits)),
            VcExprKind::Float64(bits) => write!(formatter, "{:?}f64", f64::from_bits(*bits)),
            VcExprKind::Boolean(value) => write!(formatter, "{value}"),
            VcExprKind::Text(value) => write!(formatter, "{value:?}"),
            VcExprKind::Parameter(index) => write!(formatter, "arg{index}"),
            VcExprKind::SsaValue(id) => write!(formatter, "%{}", id.0),
            VcExprKind::Result => formatter.write_str("result"),
            VcExprKind::Unary { operator, operand } => {
                write!(formatter, "({operator}{operand})")
            }
            VcExprKind::Binary {
                left,
                operator,
                right,
            } => write!(formatter, "({left} {operator} {right})"),
            VcExprKind::Call {
                function,
                arguments,
            } => {
                write!(formatter, "{function}(")?;
                for (index, argument) in arguments.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str(", ")?;
                    }
                    write!(formatter, "{argument}")?;
                }
                formatter.write_str(")")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Span;
    use crate::mir::MirContract;

    fn int_type() -> MirType {
        MirType::Integer {
            bits: 64,
            signed: true,
        }
    }

    fn postcondition() -> MirContract {
        MirContract {
            kind: MirContractKind::Postcondition,
            clause_index: 0,
            expression: MirContractExpr {
                ty: MirType::Bool,
                kind: MirContractExprKind::Binary {
                    left: Box::new(MirContractExpr {
                        ty: int_type(),
                        kind: MirContractExprKind::Result,
                        span: Span::new(10, 18),
                    }),
                    operator: ">".into(),
                    right: Box::new(MirContractExpr {
                        ty: int_type(),
                        kind: MirContractExprKind::Integer(0),
                        span: Span::new(21, 22),
                    }),
                },
                span: Span::new(10, 22),
            },
        }
    }

    fn arithmetic_condition(include_upper_bound: bool) -> MirVerificationCondition {
        let parameter = VcExpr {
            ty: int_type(),
            kind: VcExprKind::Parameter(0),
        };
        let zero = VcExpr {
            ty: int_type(),
            kind: VcExprKind::Integer(0),
        };
        let maximum = VcExpr {
            ty: int_type(),
            kind: VcExprKind::Integer(i128::from(i64::MAX)),
        };
        let mut premises = vec![binary(MirType::Bool, parameter.clone(), ">", zero)];
        if include_upper_bound {
            premises.push(binary(MirType::Bool, parameter.clone(), "<", maximum));
        }
        let incremented = binary(
            int_type(),
            parameter.clone(),
            "+",
            VcExpr {
                ty: int_type(),
                kind: VcExprKind::Integer(1),
            },
        );
        let postcondition = binary(MirType::Bool, incremented, ">", parameter);
        MirVerificationCondition {
            function: "incrementar".into(),
            return_block: BlockId(0),
            postcondition_index: 0,
            clause_span: Span::new(0, 0),
            formula: implication(conjunction(premises), postcondition),
        }
    }

    fn modulo_condition(symbol: usize, divisor: i128, residue: i128) -> VcExpr {
        let parameter = VcExpr {
            ty: int_type(),
            kind: VcExprKind::Parameter(symbol),
        };
        let modulo = binary(
            int_type(),
            parameter,
            "%",
            VcExpr {
                ty: int_type(),
                kind: VcExprKind::Integer(divisor),
            },
        );
        binary(
            MirType::Bool,
            modulo,
            "==",
            VcExpr {
                ty: int_type(),
                kind: VcExprKind::Integer(residue),
            },
        )
    }

    fn congruence_condition(formula: VcExpr) -> MirVerificationCondition {
        MirVerificationCondition {
            function: "residuo".into(),
            return_block: BlockId(0),
            postcondition_index: 0,
            clause_span: Span::new(0, 0),
            formula,
        }
    }

    #[test]
    fn proves_modular_implications_with_congruence_theory() {
        let premise = modulo_condition(0, 4, 1);
        let conclusion = modulo_condition(0, 2, 1);
        let condition = congruence_condition(implication(premise, conclusion));
        let discharge = discharge_propositionally(&condition, 100);
        assert_eq!(discharge.status, VcProofStatus::Proven);
        assert!(discharge.explanation.contains("congruencias"));
    }

    #[test]
    fn does_not_prove_a_false_modular_implication() {
        let premise = modulo_condition(0, 4, 1);
        let conclusion = modulo_condition(0, 2, 0);
        let condition = congruence_condition(implication(premise, conclusion));
        let discharge = discharge_propositionally(&condition, 100);
        assert_eq!(discharge.status, VcProofStatus::Unknown);
    }

    #[test]
    fn proves_vacuous_paths_with_incompatible_modular_premises() {
        let premise = conjunction([modulo_condition(0, 2, 0), modulo_condition(0, 2, 1)]);
        let conclusion = boolean(false);
        let condition = congruence_condition(implication(premise, conclusion));
        let discharge = discharge_propositionally(&condition, 100);
        assert_eq!(discharge.status, VcProofStatus::Proven);
    }

    #[test]
    fn relational_arithmetic_vcs_are_discharged_with_overflow_bounds() {
        let condition = arithmetic_condition(true);
        let discharge = discharge_propositionally(&condition, 100);
        assert_eq!(discharge.status, VcProofStatus::Proven);
        assert!(discharge.explanation.contains("relacionales"));
    }

    #[test]
    fn arithmetic_vcs_remain_unknown_when_overflow_is_not_excluded() {
        let condition = arithmetic_condition(false);
        let discharge = discharge_propositionally(&condition, 100);
        assert_eq!(discharge.status, VcProofStatus::Unknown);
    }

    #[test]
    fn generates_one_postcondition_vc_per_reachable_return_path() {
        let function = MirFunction {
            name: "positive".into(),
            signature: super::super::MirSignature {
                parameters: vec![MirType::Bool],
                result: int_type(),
            },
            entry: BlockId(0),
            blocks: vec![
                super::super::MirBlock {
                    id: BlockId(0),
                    parameters: vec![(ValueId(0), MirType::Bool)],
                    instructions: vec![],
                    terminator: MirTerminator::Branch {
                        condition: ValueId(0),
                        then_target: BlockId(1),
                        then_arguments: vec![],
                        else_target: BlockId(2),
                        else_arguments: vec![],
                    },
                },
                super::super::MirBlock {
                    id: BlockId(1),
                    parameters: vec![],
                    instructions: vec![super::super::MirInstruction {
                        span: crate::Span::new(0, 0),
                        result: ValueId(1),
                        ty: int_type(),
                        operation: MirOperation::Integer(1),
                    }],
                    terminator: MirTerminator::Return(Some(ValueId(1))),
                },
                super::super::MirBlock {
                    id: BlockId(2),
                    parameters: vec![],
                    instructions: vec![super::super::MirInstruction {
                        span: crate::Span::new(0, 0),
                        result: ValueId(2),
                        ty: int_type(),
                        operation: MirOperation::Integer(2),
                    }],
                    terminator: MirTerminator::Return(Some(ValueId(2))),
                },
            ],
            contracts: vec![postcondition()],
        };
        let report = generate(
            &MirProgram {
                functions: vec![function],
            },
            16,
        )
        .expect("valid MIR");
        assert_eq!(report.conditions.len(), 2);
        assert!(report.incomplete_paths.is_empty());
        assert_eq!(report.conditions[0].return_block, BlockId(1));
        assert_eq!(report.conditions[1].return_block, BlockId(2));
        for (condition, expected) in report.conditions.iter().zip([1_i128, 2_i128]) {
            let VcExprKind::Binary {
                operator,
                right: postcondition,
                ..
            } = &condition.formula.kind
            else {
                panic!("expected implication formula");
            };
            assert_eq!(operator, "=>");
            let VcExprKind::Binary {
                left: returned_value,
                operator,
                ..
            } = &postcondition.kind
            else {
                panic!("expected substituted postcondition");
            };
            assert_eq!(operator, ">");
            assert_eq!(returned_value.kind, VcExprKind::Integer(expected));
        }
    }

    #[test]
    fn substitutes_ssa_block_parameters_on_each_predecessor_edge() {
        let function = MirFunction {
            name: "select".into(),
            signature: super::super::MirSignature {
                parameters: vec![MirType::Bool, int_type(), int_type()],
                result: int_type(),
            },
            entry: BlockId(0),
            blocks: vec![
                super::super::MirBlock {
                    id: BlockId(0),
                    parameters: vec![
                        (ValueId(0), MirType::Bool),
                        (ValueId(1), int_type()),
                        (ValueId(2), int_type()),
                    ],
                    instructions: vec![],
                    terminator: MirTerminator::Branch {
                        condition: ValueId(0),
                        then_target: BlockId(1),
                        then_arguments: vec![],
                        else_target: BlockId(2),
                        else_arguments: vec![],
                    },
                },
                super::super::MirBlock {
                    id: BlockId(1),
                    parameters: vec![],
                    instructions: vec![],
                    terminator: MirTerminator::Jump {
                        target: BlockId(3),
                        arguments: vec![ValueId(1)],
                    },
                },
                super::super::MirBlock {
                    id: BlockId(2),
                    parameters: vec![],
                    instructions: vec![],
                    terminator: MirTerminator::Jump {
                        target: BlockId(3),
                        arguments: vec![ValueId(2)],
                    },
                },
                super::super::MirBlock {
                    id: BlockId(3),
                    parameters: vec![(ValueId(3), int_type())],
                    instructions: vec![],
                    terminator: MirTerminator::Return(Some(ValueId(3))),
                },
            ],
            contracts: vec![postcondition()],
        };
        let report = generate(
            &MirProgram {
                functions: vec![function],
            },
            16,
        )
        .expect("valid MIR");
        assert_eq!(report.conditions.len(), 2);
        let returned_parameters = report
            .conditions
            .iter()
            .map(|condition| {
                let VcExprKind::Binary {
                    right: postcondition,
                    ..
                } = &condition.formula.kind
                else {
                    panic!("expected implication formula");
                };
                let VcExprKind::Binary { left, .. } = &postcondition.kind else {
                    panic!("expected postcondition comparison");
                };
                match &left.kind {
                    VcExprKind::Parameter(index) => *index,
                    _ => panic!("expected incoming function parameter"),
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(returned_parameters, vec![1, 2]);
        assert!(report.incomplete_paths.is_empty());
    }

    #[test]
    fn reports_loops_as_incomplete_instead_of_assuming_them_proven() {
        let function = MirFunction {
            name: "looping".into(),
            signature: super::super::MirSignature {
                parameters: vec![],
                result: MirType::Unit,
            },
            entry: BlockId(0),
            blocks: vec![
                super::super::MirBlock {
                    id: BlockId(0),
                    parameters: vec![],
                    instructions: vec![super::super::MirInstruction {
                        span: crate::Span::new(0, 0),
                        result: ValueId(0),
                        ty: MirType::Bool,
                        operation: MirOperation::Boolean(true),
                    }],
                    terminator: MirTerminator::Jump {
                        target: BlockId(1),
                        arguments: vec![],
                    },
                },
                super::super::MirBlock {
                    id: BlockId(1),
                    parameters: vec![],
                    instructions: vec![super::super::MirInstruction {
                        span: crate::Span::new(0, 0),
                        result: ValueId(1),
                        ty: MirType::Bool,
                        operation: MirOperation::Boolean(true),
                    }],
                    terminator: MirTerminator::Branch {
                        condition: ValueId(1),
                        then_target: BlockId(1),
                        then_arguments: vec![],
                        else_target: BlockId(2),
                        else_arguments: vec![],
                    },
                },
                super::super::MirBlock {
                    id: BlockId(2),
                    parameters: vec![],
                    instructions: vec![],
                    terminator: MirTerminator::Return(None),
                },
            ],
            contracts: vec![MirContract {
                kind: MirContractKind::Postcondition,
                clause_index: 0,
                expression: MirContractExpr {
                    ty: MirType::Bool,
                    kind: MirContractExprKind::Boolean(true),
                    span: Span::new(0, 4),
                },
            }],
        };
        let report = generate(
            &MirProgram {
                functions: vec![function],
            },
            16,
        )
        .expect("valid MIR");
        assert_eq!(report.conditions.len(), 1);
        assert_eq!(report.incomplete_paths.len(), 1);
        assert_eq!(
            report.incomplete_paths[0].reason,
            IncompleteReason::LoopRequiresInvariant
        );
    }

    fn condition_with_formula(formula: VcExpr) -> MirVerificationCondition {
        MirVerificationCondition {
            function: "test".into(),
            return_block: BlockId(0),
            postcondition_index: 0,
            clause_span: Span::new(0, 1),
            formula,
        }
    }

    #[test]
    fn propositional_discharge_proves_tautologies() {
        let atom = VcExpr {
            ty: MirType::Bool,
            kind: VcExprKind::Parameter(0),
        };
        let condition = condition_with_formula(binary(MirType::Bool, atom.clone(), "=>", atom));
        let result = discharge_propositionally(&condition, 100);
        assert_eq!(result.status, VcProofStatus::Proven);
    }

    #[test]
    fn arithmetic_atoms_that_are_not_tautologies_remain_unknown() {
        let condition = condition_with_formula(VcExpr {
            ty: MirType::Bool,
            kind: VcExprKind::Binary {
                left: Box::new(VcExpr {
                    ty: int_type(),
                    kind: VcExprKind::Parameter(0),
                }),
                operator: ">".into(),
                right: Box::new(VcExpr {
                    ty: int_type(),
                    kind: VcExprKind::Integer(0),
                }),
            },
        });
        let result = discharge_propositionally(&condition, 100);
        assert_eq!(result.status, VcProofStatus::Unknown);
    }

    #[test]
    fn opaque_calls_are_never_discharged_propositionally() {
        let condition = condition_with_formula(VcExpr {
            ty: MirType::Bool,
            kind: VcExprKind::Call {
                function: "possibly_effectful".into(),
                arguments: vec![],
            },
        });
        let result = discharge_propositionally(&condition, 100);
        assert_eq!(result.status, VcProofStatus::Unknown);
    }
}
