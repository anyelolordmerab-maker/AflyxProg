use std::collections::{BTreeMap, BTreeSet};

use crate::Diagnostic;
use crate::cfg::{BlockId, ControlFlowGraph, Terminator};
use crate::parser::Expr;
use crate::program::{Program, Statement};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Definition {
    Parameter(usize),
    Statement { block: BlockId, index: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataFlowAnalysis {
    pub live_in: Vec<BTreeSet<String>>,
    pub live_out: Vec<BTreeSet<String>>,
    pub reaching_in: Vec<BTreeMap<String, BTreeSet<Definition>>>,
    pub reaching_out: Vec<BTreeMap<String, BTreeSet<Definition>>>,
    pub initialized_in: Vec<BTreeSet<String>>,
    pub initialized_out: Vec<BTreeSet<String>>,
    pub reachable: Vec<bool>,
}

#[derive(Default)]
struct BlockFacts {
    uses: BTreeSet<String>,
    definitions: BTreeMap<String, BTreeSet<Definition>>,
}

fn collect_uses(expr: &Expr, uses: &mut BTreeSet<String>) {
    match expr {
        Expr::Name(name, _) => {
            uses.insert(name.clone());
        }
        Expr::Call {
            callee, arguments, ..
        } => {
            collect_uses(callee, uses);
            for argument in arguments {
                collect_uses(argument, uses);
            }
        }
        Expr::Unary { operand, .. } => collect_uses(operand, uses),
        Expr::Binary { left, right, .. } => {
            collect_uses(left, uses);
            collect_uses(right, uses);
        }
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
                    Statement::Let { name, value, .. } => {
                        let mut statement_uses = BTreeSet::new();
                        collect_uses(value, &mut statement_uses);
                        facts.uses.extend(
                            statement_uses
                                .into_iter()
                                .filter(|name| !defined_before.contains(name)),
                        );
                        defined_before.insert(name.clone());
                        facts.definitions.insert(
                            name.clone(),
                            BTreeSet::from([Definition::Statement {
                                block: block.id,
                                index,
                            }]),
                        );
                    }
                    Statement::Assign { name, value, .. } => {
                        let mut statement_uses = BTreeSet::new();
                        collect_uses(value, &mut statement_uses);
                        facts.uses.extend(
                            statement_uses
                                .into_iter()
                                .filter(|used| !defined_before.contains(used)),
                        );
                        defined_before.insert(name.clone());
                        facts.definitions.insert(
                            name.clone(),
                            BTreeSet::from([Definition::Statement {
                                block: block.id,
                                index,
                            }]),
                        );
                    }
                    Statement::Declare { .. } => {}
                    Statement::Return { value, .. } => {
                        if let Some(value) = value {
                            let mut statement_uses = BTreeSet::new();
                            collect_uses(value, &mut statement_uses);
                            facts.uses.extend(
                                statement_uses
                                    .into_iter()
                                    .filter(|name| !defined_before.contains(name)),
                            );
                        }
                    }
                    Statement::If { condition, .. } | Statement::While { condition, .. } => {
                        let mut statement_uses = BTreeSet::new();
                        collect_uses(condition, &mut statement_uses);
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
                    collect_uses(condition, &mut terminator_uses);
                    facts.uses.extend(
                        terminator_uses
                            .into_iter()
                            .filter(|name| !defined_before.contains(name)),
                    );
                }
                Terminator::Return(Some(value)) => {
                    let mut terminator_uses = BTreeSet::new();
                    collect_uses(value, &mut terminator_uses);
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
    target: &mut BTreeMap<String, BTreeSet<Definition>>,
    source: &BTreeMap<String, BTreeSet<Definition>>,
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

    let parameter_definitions: BTreeMap<_, _> = cfg
        .parameters
        .iter()
        .enumerate()
        .map(|(index, name)| (name.clone(), BTreeSet::from([Definition::Parameter(index)])))
        .collect();
    let parameters: BTreeSet<_> = cfg.parameters.iter().cloned().collect();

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

/// Data-flow facts keyed by resolved symbol identity rather than identifier text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolDataFlowAnalysis {
    pub live_in: Vec<BTreeSet<crate::symbols::SymbolId>>,
    pub live_out: Vec<BTreeSet<crate::symbols::SymbolId>>,
    pub reaching_in: Vec<BTreeMap<crate::symbols::SymbolId, BTreeSet<Definition>>>,
    pub reaching_out: Vec<BTreeMap<crate::symbols::SymbolId, BTreeSet<Definition>>>,
    pub initialized_in: Vec<BTreeSet<crate::symbols::SymbolId>>,
    pub initialized_out: Vec<BTreeSet<crate::symbols::SymbolId>>,
    pub reachable: Vec<bool>,
}

#[derive(Default)]
struct SymbolBlockFacts {
    uses: BTreeSet<crate::symbols::SymbolId>,
    definitions: BTreeMap<crate::symbols::SymbolId, BTreeSet<Definition>>,
}

fn collect_symbol_uses(
    expression: &Expr,
    resolution: &crate::symbols::Resolution,
    uses: &mut BTreeSet<crate::symbols::SymbolId>,
) {
    use crate::symbols::SymbolKind;

    match expression {
        Expr::Name(_, span) => {
            if let Some(id) = resolution.reference_at(span.start)
                && resolution
                    .symbol(id)
                    .is_some_and(|symbol| symbol.kind != SymbolKind::Function)
            {
                uses.insert(id);
            }
        }
        Expr::Call {
            callee, arguments, ..
        } => {
            collect_symbol_uses(callee, resolution, uses);
            for argument in arguments {
                collect_symbol_uses(argument, resolution, uses);
            }
        }
        Expr::Unary { operand, .. } => collect_symbol_uses(operand, resolution, uses),
        Expr::Binary { left, right, .. } => {
            collect_symbol_uses(left, resolution, uses);
            collect_symbol_uses(right, resolution, uses);
        }
        Expr::Number(..) | Expr::String(..) | Expr::Bool(..) => {}
    }
}

fn symbol_block_facts(
    cfg: &ControlFlowGraph,
    resolution: &crate::symbols::Resolution,
) -> Vec<SymbolBlockFacts> {
    cfg.blocks
        .iter()
        .map(|block| {
            let mut facts = SymbolBlockFacts::default();
            let mut defined_before = BTreeSet::new();

            for (index, statement) in block.statements.iter().enumerate() {
                match statement {
                    Statement::Let { value, span, .. } => {
                        let mut statement_uses = BTreeSet::new();
                        collect_symbol_uses(value, resolution, &mut statement_uses);
                        facts.uses.extend(
                            statement_uses
                                .into_iter()
                                .filter(|id| !defined_before.contains(id)),
                        );
                        if let Some(id) = resolution.declaration_at(span.start) {
                            defined_before.insert(id);
                            facts.definitions.insert(
                                id,
                                BTreeSet::from([Definition::Statement {
                                    block: block.id,
                                    index,
                                }]),
                            );
                        }
                    }
                    Statement::Assign { value, span, .. } => {
                        let mut statement_uses = BTreeSet::new();
                        collect_symbol_uses(value, resolution, &mut statement_uses);
                        facts.uses.extend(
                            statement_uses
                                .into_iter()
                                .filter(|id| !defined_before.contains(id)),
                        );
                        if let Some(id) = resolution.reference_at(span.start) {
                            defined_before.insert(id);
                            facts.definitions.insert(
                                id,
                                BTreeSet::from([Definition::Statement {
                                    block: block.id,
                                    index,
                                }]),
                            );
                        }
                    }
                    Statement::Declare { .. } => {}
                    Statement::Return { value, .. } => {
                        if let Some(value) = value {
                            let mut statement_uses = BTreeSet::new();
                            collect_symbol_uses(value, resolution, &mut statement_uses);
                            facts.uses.extend(
                                statement_uses
                                    .into_iter()
                                    .filter(|id| !defined_before.contains(id)),
                            );
                        }
                    }
                    Statement::If { condition, .. } | Statement::While { condition, .. } => {
                        let mut statement_uses = BTreeSet::new();
                        collect_symbol_uses(condition, resolution, &mut statement_uses);
                        facts.uses.extend(
                            statement_uses
                                .into_iter()
                                .filter(|id| !defined_before.contains(id)),
                        );
                    }
                    Statement::Break { .. } | Statement::Continue { .. } => {}
                }
            }

            match &block.terminator {
                Terminator::Branch { condition, .. } | Terminator::Return(Some(condition)) => {
                    let mut terminator_uses = BTreeSet::new();
                    collect_symbol_uses(condition, resolution, &mut terminator_uses);
                    facts.uses.extend(
                        terminator_uses
                            .into_iter()
                            .filter(|id| !defined_before.contains(id)),
                    );
                }
                _ => {}
            }
            facts
        })
        .collect()
}

fn symbol_successors(cfg: &ControlFlowGraph, block: usize) -> Vec<usize> {
    match &cfg.blocks[block].terminator {
        Terminator::Branch {
            condition,
            then_block,
            else_block,
        } => match crate::semantic::constant_boolean(condition) {
            Some(true) => vec![*then_block],
            Some(false) => vec![*else_block],
            None => vec![*then_block, *else_block],
        },
        terminator => terminator.successors(),
    }
}

fn symbol_reachability(cfg: &ControlFlowGraph) -> (Vec<bool>, Vec<Vec<usize>>) {
    let count = cfg.blocks.len();
    let mut reachable = vec![false; count];
    let mut predecessors = vec![Vec::new(); count];
    if cfg.entry >= count {
        return (reachable, predecessors);
    }

    let mut pending = std::collections::VecDeque::from([cfg.entry]);
    reachable[cfg.entry] = true;
    while let Some(block) = pending.pop_front() {
        for successor in symbol_successors(cfg, block) {
            if successor >= count {
                continue;
            }
            predecessors[successor].push(block);
            if !reachable[successor] {
                reachable[successor] = true;
                pending.push_back(successor);
            }
        }
    }
    (reachable, predecessors)
}

/// Analyze liveness, reaching definitions and definite initialization using
/// SymbolId keys. The legacy analyze API remains available for name-based consumers.
pub fn analyze_with_symbols(
    cfg: &ControlFlowGraph,
    resolution: &crate::symbols::Resolution,
) -> SymbolDataFlowAnalysis {
    let (reachable, predecessors) = symbol_reachability(cfg);
    analyze_with_feasible_edges(cfg, resolution, &reachable, &predecessors)
}

pub(crate) fn analyze_with_feasible_edges(
    cfg: &ControlFlowGraph,
    resolution: &crate::symbols::Resolution,
    reachable: &[bool],
    predecessors: &[Vec<usize>],
) -> SymbolDataFlowAnalysis {
    use crate::symbols::SymbolId;

    let count = cfg.blocks.len();
    let reachable = reachable.to_vec();
    let predecessors = predecessors.to_vec();
    let mut successors = vec![Vec::new(); count];
    for (target, incoming) in predecessors.iter().enumerate() {
        for predecessor in incoming {
            if *predecessor < count {
                successors[*predecessor].push(target);
            }
        }
    }
    let facts = symbol_block_facts(cfg, resolution);

    let parameter_ids = cfg
        .declaration_start
        .and_then(|start| resolution.declaration_at(start))
        .map(|function| resolution.parameter_symbols(function))
        .unwrap_or_default();
    let parameters: BTreeSet<_> = parameter_ids.iter().copied().collect();
    let parameter_definitions: BTreeMap<_, _> = parameter_ids
        .iter()
        .enumerate()
        .map(|(index, id)| (*id, BTreeSet::from([Definition::Parameter(index)])))
        .collect();

    let mut live_in = vec![BTreeSet::new(); count];
    let mut live_out = vec![BTreeSet::new(); count];
    loop {
        let mut changed = false;
        for block in (0..count).rev() {
            if !reachable[block] {
                continue;
            }
            let mut next_out = BTreeSet::new();
            for successor in &successors[block] {
                if *successor < count && reachable[*successor] {
                    next_out.extend(live_in[*successor].iter().copied());
                }
            }
            let defined: BTreeSet<_> = facts[block].definitions.keys().copied().collect();
            let mut next_in = facts[block].uses.clone();
            next_in.extend(next_out.difference(&defined).copied());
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

    let mut reaching_in: Vec<BTreeMap<SymbolId, BTreeSet<Definition>>> =
        vec![BTreeMap::new(); count];
    let mut reaching_out: Vec<BTreeMap<SymbolId, BTreeSet<Definition>>> =
        vec![BTreeMap::new(); count];
    let mut initialized_in = vec![BTreeSet::new(); count];
    let mut initialized_out = vec![BTreeSet::new(); count];

    let universe: BTreeSet<SymbolId> = facts
        .iter()
        .flat_map(|fact| fact.definitions.keys().copied())
        .chain(parameters.iter().copied())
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
                    for (id, definitions) in &reaching_out[*predecessor] {
                        next_reaching_in
                            .entry(*id)
                            .or_insert_with(BTreeSet::new)
                            .extend(definitions.iter().cloned());
                    }
                    incoming_initialized = Some(match incoming_initialized {
                        Some(current) => current
                            .intersection(&initialized_out[*predecessor])
                            .copied()
                            .collect(),
                        None => initialized_out[*predecessor].clone(),
                    });
                }
            }

            let mut next_reaching_out = next_reaching_in.clone();
            for (id, generated) in &facts[block].definitions {
                next_reaching_out.insert(*id, generated.clone());
            }
            let next_initialized_in = incoming_initialized.unwrap_or_default();
            let mut next_initialized_out = next_initialized_in.clone();
            next_initialized_out.extend(facts[block].definitions.keys().copied());

            if next_reaching_in != reaching_in[block]
                || next_reaching_out != reaching_out[block]
                || next_initialized_in != initialized_in[block]
                || next_initialized_out != initialized_out[block]
            {
                reaching_in[block] = next_reaching_in;
                reaching_out[block] = next_reaching_out;
                initialized_in[block] = next_initialized_in;
                initialized_out[block] = next_initialized_out;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    for block in 0..count {
        initialized_in[block] = initialized_in[block]
            .intersection(&live_in[block])
            .copied()
            .collect();
        initialized_out[block] = initialized_out[block]
            .intersection(&live_out[block])
            .copied()
            .collect();
    }

    SymbolDataFlowAnalysis {
        live_in,
        live_out,
        reaching_in,
        reaching_out,
        initialized_in,
        initialized_out,
        reachable,
    }
}

fn check_expression_reads(
    expression: &Expr,
    resolution: &crate::symbols::Resolution,
    initialized: &BTreeSet<crate::symbols::SymbolId>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    use crate::symbols::SymbolKind;

    match expression {
        Expr::Name(name, span) => {
            let Some(id) = resolution.reference_at(span.start) else {
                return;
            };
            let Some(symbol) = resolution.symbol(id) else {
                return;
            };
            if symbol.kind != SymbolKind::Function && !initialized.contains(&id) {
                diagnostics.push(Diagnostic {
                   code: None,

                    code: None,
                    message: format!("La variable '{name}' se utiliza antes de estar inicializada"),
                    span: *span,
                });
            }
        }
        Expr::Call {
            callee, arguments, ..
        } => {
            check_expression_reads(callee, resolution, initialized, diagnostics);
            for argument in arguments {
                check_expression_reads(argument, resolution, initialized, diagnostics);
            }
        }
        Expr::Unary { operand, .. } => {
            check_expression_reads(operand, resolution, initialized, diagnostics);
        }
        Expr::Binary { left, right, .. } => {
            check_expression_reads(left, resolution, initialized, diagnostics);
            check_expression_reads(right, resolution, initialized, diagnostics);
        }
        Expr::Number(..) | Expr::String(..) | Expr::Bool(..) => {}
    }
}

/// Reports reads that are not initialized on every path reaching that use.
///
/// The pass uses resolved SymbolIds and CFG data-flow intersections, so shadowed
/// locals remain independent and loop bodies are not assumed to execute.
pub fn check_definite_initialization(program: &Program) -> Vec<Diagnostic> {
    let resolution = crate::symbols::resolve(program);
    check_definite_initialization_with_resolution(program, &resolution)
}

/// Reuse an existing symbol resolution when composing compiler passes.
pub fn check_definite_initialization_with_resolution(
    program: &Program,
    resolution: &crate::symbols::Resolution,
) -> Vec<Diagnostic> {
    let interval_analyses = crate::interval::analyze_program(program, resolution);
    check_definite_initialization_with_intervals(program, resolution, &interval_analyses)
}

/// Reuse one interval-analysis result across all static checker passes.
pub(crate) fn check_definite_initialization_with_intervals(
    program: &Program,
    resolution: &crate::symbols::Resolution,
    interval_analyses: &[crate::interval::IntervalAnalysis],
) -> Vec<Diagnostic> {
    let graphs = crate::cfg::build_program(program);
    let mut diagnostics = Vec::new();

    for (graph, intervals) in graphs.iter().zip(interval_analyses) {
        let analysis = analyze_with_feasible_edges(
            graph,
            resolution,
            &intervals.reachable,
            &intervals.predecessors,
        );

        for block in &graph.blocks {
            if !analysis.reachable.get(block.id).copied().unwrap_or(false) {
                continue;
            }

            let mut initialized = analysis.initialized_in[block.id].clone();
            for statement in &block.statements {
                match statement {
                    Statement::Let { value, span, .. } => {
                        check_expression_reads(value, resolution, &initialized, &mut diagnostics);
                        if let Some(id) = resolution.declaration_at(span.start) {
                            initialized.insert(id);
                        }
                    }
                    Statement::Declare { .. } => {}
                    Statement::Assign { value, span, .. } => {
                        check_expression_reads(value, resolution, &initialized, &mut diagnostics);
                        if let Some(id) = resolution.reference_at(span.start) {
                            initialized.insert(id);
                        }
                    }
                    Statement::Return { value, .. } => {
                        if let Some(value) = value {
                            check_expression_reads(
                                value,
                                resolution,
                                &initialized,
                                &mut diagnostics,
                            );
                        }
                    }
                    Statement::If { condition, .. } | Statement::While { condition, .. } => {
                        check_expression_reads(
                            condition,
                            resolution,
                            &initialized,
                            &mut diagnostics,
                        );
                    }
                    Statement::Break { .. } | Statement::Continue { .. } => {}
                }
            }

            match &block.terminator {
                Terminator::Branch { condition, .. } => {
                    check_expression_reads(condition, resolution, &initialized, &mut diagnostics);
                }
                Terminator::Return(Some(value)) => {
                    check_expression_reads(value, resolution, &initialized, &mut diagnostics);
                }
                Terminator::Open
                | Terminator::Jump(_)
                | Terminator::Return(None)
                | Terminator::Stop
                | Terminator::Unreachable => {}
            }
        }
    }

    diagnostics
}
