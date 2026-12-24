use std::collections::{BTreeMap, BTreeSet};

use crate::cfg::{BlockId, ControlFlowGraph, Terminator};
use crate::parser::Expr;
use crate::program::Statement;
use crate::resolver::{span_key, SymbolId};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Definition {
    Parameter(usize),
    Statement { block: BlockId, index: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataFlowAnalysis {
    pub live_in: Vec<BTreeSet<SymbolId>>,
    pub live_out: Vec<BTreeSet<SymbolId>>,
    pub reaching_in: Vec<BTreeMap<SymbolId, BTreeSet<Definition>>>,
    pub reaching_out: Vec<BTreeMap<SymbolId, BTreeSet<Definition>>>,
    pub initialized_in: Vec<BTreeSet<SymbolId>>,
    pub initialized_out: Vec<BTreeSet<SymbolId>>,
    pub reachable: Vec<bool>,
}

#[derive(Default)]
struct BlockFacts {
    uses: BTreeSet<SymbolId>,
    definitions: BTreeMap<SymbolId, BTreeSet<Definition>>,
}

fn collect_uses(expr: &Expr, resolution: &crate::resolver::Resolution, uses: &mut BTreeSet<SymbolId>) {
    match expr {
        Expr::Name(_, span) => { if let Some(id) = resolution.references.get(&span_key(*span)) { uses.insert(*id); } }
        Expr::Call { callee, arguments, .. } => {
            if !matches!(callee.as_ref(), Expr::Name(..)) { collect_uses(callee, resolution, uses); }
            for arg in arguments { collect_uses(arg, resolution, uses); }
        }
        Expr::Unary { operand, .. } => collect_uses(operand, resolution, uses),
        Expr::Binary { left, right, .. } => { collect_uses(left, resolution, uses); collect_uses(right, resolution, uses); }
        Expr::Number(..) | Expr::String(..) | Expr::Bool(..) => {}
    }
}

fn block_facts(cfg: &ControlFlowGraph) -> Vec<BlockFacts> {
    cfg.blocks
        .iter()
        .map(|block| {
            let mut facts = BlockFacts::default();
            let mut defined_before = BTreeSet::new();

            for (index, statement) in block.statements.iter().enumerate() {
                match statement {
                    Statement::Let { value, span, .. } => {
                        let mut statement_uses = BTreeSet::new();
                        collect_uses(value, &cfg.resolution, &mut statement_uses);
                        facts.uses.extend(
                            statement_uses
                                .into_iter()
                                .filter(|name| !defined_before.contains(name)),
                        );
                        if let Some(id) = cfg.resolution.declarations.get(&span_key(*span)) {
                            defined_before.insert(*id);
                            facts.definitions.insert(
                                *id,
                            BTreeSet::from([Definition::Statement {
                                block: block.id,
                                index,
                            }]),
                        );
                        }
                    }
                    Statement::Assign { name, value, span } => {
                        let mut statement_uses = BTreeSet::new();
                        collect_uses(value, &cfg.resolution, &mut statement_uses);
                        facts.uses.extend(
                            statement_uses
                                .into_iter()
                                .filter(|used| !defined_before.contains(used)),
                        );
                        if let Some(id) = cfg.resolution.assignments.get(&span_key(*span)) {
                            defined_before.insert(*id);
                            facts.definitions.insert(
                                *id,
                            BTreeSet::from([Definition::Statement {
                                block: block.id,
                                index,
                            }]),
                        );
                        }
                    }
                    Statement::Return { value, .. } => {
                        if let Some(value) = value {
                            let mut statement_uses = BTreeSet::new();
                            collect_uses(value, &cfg.resolution, &mut statement_uses);
                            facts.uses.extend(
                                statement_uses
                                    .into_iter()
                                    .filter(|name| !defined_before.contains(name)),
                            );
                        }
                    }
                    Statement::If { condition, .. } | Statement::While { condition, .. } => {
                        let mut statement_uses = BTreeSet::new();
                        collect_uses(condition, &cfg.resolution, &mut statement_uses);
                        facts.uses.extend(
                            statement_uses
                                .into_iter()
                                .filter(|name| !defined_before.contains(name)),
                        );
                    }
                    Statement::Break { .. } | Statement::Continue { .. } => {}
                }
            }

            match &block.terminator {
                Terminator::Branch { condition, .. } => {
                    let mut terminator_uses = BTreeSet::new();
                    collect_uses(condition, &cfg.resolution, &mut terminator_uses);
                    facts.uses.extend(
                        terminator_uses
                            .into_iter()
                            .filter(|name| !defined_before.contains(name)),
                    );
                }
                Terminator::Return(Some(value)) => {
                    let mut terminator_uses = BTreeSet::new();
                    collect_uses(value, &cfg.resolution, &mut terminator_uses);
                    facts.uses.extend(
                        terminator_uses
                            .into_iter()
                            .filter(|name| !defined_before.contains(name)),
                    );
                }
                _ => {}
            }
            facts
        })
        .collect()
}

fn merge_definition_maps(
    target: &mut BTreeMap<SymbolId, BTreeSet<Definition>>,
    source: &BTreeMap<SymbolId, BTreeSet<Definition>>,
) {
    for (name, definitions) in source {
        target
            .entry(name.clone())
            .or_default()
            .extend(definitions.iter().cloned());
    }
}

pub fn analyze(cfg: &ControlFlowGraph) -> DataFlowAnalysis {
    let count = cfg.blocks.len();
    let reachable = cfg.reachable_blocks();
    let predecessors = cfg.predecessors();
    let facts = block_facts(cfg);

    let mut live_in = vec![BTreeSet::new(); count];
    let mut live_out = vec![BTreeSet::new(); count];
    loop {
        let mut changed = false;
        for block in (0..count).rev() {
            if !reachable[block] {
                continue;
            }
            let mut next_out = BTreeSet::new();
            for successor in cfg.blocks[block].terminator.successors() {
                if successor < count && reachable[successor] {
                    next_out.extend(live_in[successor].iter().cloned());
                }
            }
            let mut next_in = facts[block].uses.clone();
            next_in.extend(
                next_out
                    .difference(
                        &facts[block]
                            .definitions
                            .keys()
                            .cloned()
                            .collect::<BTreeSet<_>>(),
                    )
                    .cloned(),
            );
            if next_in != live_in[block] || next_out != live_out[block] {
                live_in[block] = next_in;
                live_out[block] = next_out;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let mut reaching_in = vec![BTreeMap::new(); count];
    let mut reaching_out = vec![BTreeMap::new(); count];
    let mut initialized_in = vec![BTreeSet::new(); count];
    let mut initialized_out = vec![BTreeSet::new(); count];

    let parameter_definitions: BTreeMap<_, _> = cfg.parameter_symbols.iter()
        .enumerate().map(|(index, id)| (*id, BTreeSet::from([Definition::Parameter(index)]))).collect();
    let parameters: BTreeSet<_> = cfg.parameter_symbols.iter().copied().collect();

    let universe: BTreeSet<_> = facts
        .iter()
        .flat_map(|fact| fact.definitions.keys().cloned())
        .chain(parameters.iter().cloned())
        .collect();

    for block in 0..count {
        if reachable[block] && block != cfg.entry {
            initialized_in[block] = universe.clone();
            initialized_out[block] = universe.clone();
        }
    }
    if cfg.entry < count {
        reaching_in[cfg.entry] = parameter_definitions.clone();
        initialized_in[cfg.entry] = parameters.clone();
    }

    loop {
        let mut changed = false;
        for block in 0..count {
            if !reachable[block] {
                continue;
            }

            let mut next_reaching_in = if block == cfg.entry {
                parameter_definitions.clone()
            } else {
                BTreeMap::new()
            };
            let mut incoming_initialized = if block == cfg.entry {
                Some(parameters.clone())
            } else {
                None
            };
            if block != cfg.entry {
                for predecessor in &predecessors[block] {
                    if *predecessor >= count || !reachable[*predecessor] {
                        continue;
                    }
                    merge_definition_maps(&mut next_reaching_in, &reaching_out[*predecessor]);
                    incoming_initialized = Some(match incoming_initialized {
                        Some(current) => current
                            .intersection(&initialized_out[*predecessor])
                            .cloned()
                            .collect(),
                        None => initialized_out[*predecessor].clone(),
                    });
                }
            }

            let mut next_reaching_out = next_reaching_in.clone();
            for (name, generated) in &facts[block].definitions {
                next_reaching_out.insert(name.clone(), generated.clone());
            }
            let mut next_initialized_in = incoming_initialized.unwrap_or_default();
            let mut next_initialized_out = next_initialized_in.clone();
            next_initialized_out.extend(facts[block].definitions.keys().cloned());

            if next_reaching_in != reaching_in[block]
                || next_reaching_out != reaching_out[block]
                || next_initialized_in != initialized_in[block]
                || next_initialized_out != initialized_out[block]
            {
                reaching_in[block] = next_reaching_in;
                reaching_out[block] = next_reaching_out;
                initialized_in[block] = std::mem::take(&mut next_initialized_in);
                initialized_out[block] = next_initialized_out;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    DataFlowAnalysis {
        live_in,
        live_out,
        reaching_in,
        reaching_out,
        initialized_in,
        initialized_out,
        reachable,
    }
}
