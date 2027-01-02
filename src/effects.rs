//! Static capability and failure-effect checking inspired by Blood.
//!
//! A function may call another function only when its signature declares every
//! capability and possible failure exposed by the callee.

use std::collections::{BTreeMap, BTreeSet};

use crate::parser::Expr;
use crate::program::{Block, EffectName, Function, Item, Program, Statement};
use crate::symbols::{Resolution, SymbolId};
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, Default)]
struct EffectSignature {
    capabilities: BTreeSet<String>,
    failures: BTreeSet<String>,
}

fn diagnostic(diagnostics: &mut Vec<Diagnostic>, message: String, span: Span) {
    diagnostics.push(Diagnostic { code: None, message, span });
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

fn collect_expression_calls(
    expression: &Expr,
    resolution: &Resolution,
    calls: &mut Vec<(SymbolId, Span)>,
) {
    match expression {
        Expr::Call {
            callee, arguments, ..
        } => {
            if let Expr::Name(_, span) = callee.as_ref() {
                if let Some(symbol) = resolution.reference_at(span.start) {
                    calls.push((symbol, *span));
                }
            } else {
                collect_expression_calls(callee, resolution, calls);
            }

            for argument in arguments {
                collect_expression_calls(argument, resolution, calls);
            }
        }
        Expr::Unary { operand, .. } => collect_expression_calls(operand, resolution, calls),
        Expr::Binary { left, right, .. } => {
            collect_expression_calls(left, resolution, calls);
            collect_expression_calls(right, resolution, calls);
        }
        Expr::Number(..) | Expr::String(..) | Expr::Bool(..) | Expr::Name(..) => {}
    }
}

fn collect_block_calls(block: &Block, resolution: &Resolution, calls: &mut Vec<(SymbolId, Span)>) {
    for statement in &block.statements {
        match statement {
            Statement::Let { value, .. } | Statement::Assign { value, .. } => {
                collect_expression_calls(value, resolution, calls);
            }
            Statement::Declare { .. } => {}
            Statement::Return { value, .. } => {
                if let Some(value) = value {
                    collect_expression_calls(value, resolution, calls);
                }
            }
            Statement::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                collect_expression_calls(condition, resolution, calls);
                collect_block_calls(then_branch, resolution, calls);
                for (condition, branch) in else_if_branches {
                    collect_expression_calls(condition, resolution, calls);
                    collect_block_calls(branch, resolution, calls);
                }
                if let Some(branch) = else_branch {
                    collect_block_calls(branch, resolution, calls);
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                collect_expression_calls(condition, resolution, calls);
                collect_block_calls(body, resolution, calls);
            }
            Statement::Break { .. } | Statement::Continue { .. } => {}
        }
    }
}

fn signature_for(function: &Function, diagnostics: &mut Vec<Diagnostic>) -> EffectSignature {
    EffectSignature {
        capabilities: collect_effect_names(
            &function.required_capabilities,
            "necesita",
            diagnostics,
        ),
        failures: collect_effect_names(&function.possible_failures, "falla", diagnostics),
    }
}

/// Checks duplicate effects and verifies that callers declare callee effects.
///
/// The principal block is currently the host authority boundary. Explicit
/// capability grants there are a follow-up; function-to-function calls are
/// checked here.
pub fn analyze(program: &Program) -> Vec<Diagnostic> {
    let resolution = crate::symbols::resolve(program);
    analyze_with_resolution(program, &resolution)
}

pub fn analyze_with_resolution(program: &Program, resolution: &Resolution) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut signatures = BTreeMap::<SymbolId, EffectSignature>::new();

    for item in &program.items {
        if let Item::Function(function) = item
            && let Some(symbol) = resolution.declaration_at(function.span.start)
        {
            let signature = signature_for(function, &mut diagnostics);
            signatures.entry(symbol).or_insert(signature);
        }
    }

    for item in &program.items {
        let Item::Function(function) = item else {
            continue;
        };
        let Some(function_symbol) = resolution.declaration_at(function.span.start) else {
            continue;
        };
        let Some(caller) = signatures.get(&function_symbol) else {
            continue;
        };

        let mut calls = Vec::new();
        collect_block_calls(&function.body, resolution, &mut calls);

        for (callee_symbol, call_span) in calls {
            let Some(callee) = signatures.get(&callee_symbol) else {
                continue;
            };
            let callee_name = resolution
                .symbol(callee_symbol)
                .map_or("<símbolo>", |symbol| symbol.name.as_str());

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
