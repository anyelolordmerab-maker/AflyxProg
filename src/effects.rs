//! Static capability and failure-effect checking inspired by Blood.
//!
//! A function may call another function only when its signature declares every
//! capability and possible failure exposed by the callee.

use std::collections::{BTreeMap, BTreeSet};

use crate::parser::Expr;
use crate::program::{Block, EffectName, Function, Item, Program, Statement};
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, Default)]
struct EffectSignature {
    capabilities: BTreeSet<String>,
    failures: BTreeSet<String>,
}

fn diagnostic(diagnostics: &mut Vec<Diagnostic>, message: String, span: Span) {
    diagnostics.push(Diagnostic { message, span });
}

fn collect_effect_names(
    effects: &[EffectName],
    category: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> BTreeSet<String> {
    let mut names = BTreeSet::new();

    for effect in effects {
        if !names.insert(effect.name.clone()) {
            diagnostic(
                diagnostics,
                format!(
                    "Efecto duplicado '{}' en la cláusula '{}'",
                    effect.name, category
                ),
                effect.span,
            );
        }
    }

    names
}

fn collect_expression_calls(expression: &Expr, calls: &mut Vec<(String, Span)>) {
    match expression {
        Expr::Call {
            callee, arguments, ..
        } => {
            if let Expr::Name(name, span) = callee.as_ref() {
                calls.push((name.clone(), *span));
            } else {
                collect_expression_calls(callee, calls);
            }

            for argument in arguments {
                collect_expression_calls(argument, calls);
            }
        }
        Expr::Unary { operand, .. } => collect_expression_calls(operand, calls),
        Expr::Binary { left, right, .. } => {
            collect_expression_calls(left, calls);
            collect_expression_calls(right, calls);
        }
        Expr::Number(..) | Expr::String(..) | Expr::Bool(..) | Expr::Name(..) => {}
    }
}

fn collect_block_calls(block: &Block, calls: &mut Vec<(String, Span)>) {
    for statement in &block.statements {
        match statement {
            Statement::Let { value, .. } | Statement::Assign { value, .. } => {
                collect_expression_calls(value, calls);
            }
            Statement::Return { value, .. } => {
                if let Some(value) = value {
                    collect_expression_calls(value, calls);
                }
            }
            Statement::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                collect_expression_calls(condition, calls);
                collect_block_calls(then_branch, calls);
                for (condition, branch) in else_if_branches {
                    collect_expression_calls(condition, calls);
                    collect_block_calls(branch, calls);
                }
                if let Some(branch) = else_branch {
                    collect_block_calls(branch, calls);
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                collect_expression_calls(condition, calls);
                collect_block_calls(body, calls);
            }
            Statement::Break { .. } | Statement::Continue { .. } => {}
        }
    }
}

fn signature_for(
    function: &Function,
    diagnostics: &mut Vec<Diagnostic>,
) -> EffectSignature {
    EffectSignature {
        capabilities: collect_effect_names(
            &function.required_capabilities,
            "necesita",
            diagnostics,
        ),
        failures: collect_effect_names(
            &function.possible_failures,
            "falla",
            diagnostics,
        ),
    }
}

/// Checks duplicate effects and verifies that callers declare callee effects.
///
/// The principal block is currently the host authority boundary. Explicit
/// capability grants there are a follow-up; function-to-function calls are
/// checked here.
pub fn analyze(program: &Program) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut signatures = BTreeMap::<String, EffectSignature>::new();

    for item in &program.items {
        if let Item::Function(function) = item {
            let signature = signature_for(function, &mut diagnostics);
            signatures.entry(function.name.clone()).or_insert(signature);
        }
    }

    for item in &program.items {
        let Item::Function(function) = item else {
            continue;
        };
        let Some(caller) = signatures.get(&function.name) else {
            continue;
        };

        let mut calls = Vec::new();
        collect_block_calls(&function.body, &mut calls);

        for (callee_name, call_span) in calls {
            let Some(callee) = signatures.get(&callee_name) else {
                continue;
            };

            for capability in callee.capabilities.difference(&caller.capabilities) {
                diagnostic(
                    &mut diagnostics,
                    format!(
                        "La función '{}' llama a '{}': falta la capacidad '{}'; usa 'necesita'",
                        function.name, callee_name, capability
                    ),
                    call_span,
                );
            }

            for failure in callee.failures.difference(&caller.failures) {
                diagnostic(
                    &mut diagnostics,
                    format!(
                        "La función '{}' llama a '{}': falta declarar el error '{}'; usa 'falla'",
                        function.name, callee_name, failure
                    ),
                    call_span,
                );
            }
        }
    }

    diagnostics
}
