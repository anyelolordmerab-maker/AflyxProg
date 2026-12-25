//! Path-sensitive verification-condition generation for typed MIR.
//!
//! This module constructs weakest-precondition-shaped obligations for every
//! reachable normal return in an acyclic CFG path. Loops and path-budget
//! exhaustion are reported as incomplete; they are never treated as proven.
//! The module generates formulas only. It does not claim that a solver has
//! discharged them.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::logic::{Formula, SatResult};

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
        MirOperation::Unary {
            operator,
            operand: id,
        } => VcExprKind::Unary {
            operator: operator.clone(),
            operand: Box::new(operand(*id)),
        },
        MirOperation::Binary {
            operator,
            left,
            right,
        } => VcExprKind::Binary {
            left: Box::new(operand(*left)),
            operator: operator.clone(),
            right: Box::new(operand(*right)),
        },
        MirOperation::Call {
            function,
            arguments,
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
