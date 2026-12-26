use std::collections::VecDeque;

use crate::parser::Expr;
use crate::program::{Block, Item, Program, Statement};

pub type BlockId = usize;

/// A control-flow graph for one function or the program's principal block.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlFlowGraph {
    pub name: String,
    /// Source declaration offset for stable function lookup; None for principal.
    pub declaration_start: Option<usize>,
    /// Function parameters are initialized at entry; principal has none.
    pub parameters: Vec<String>,
    pub entry: BlockId,
    pub exit: BlockId,
    pub blocks: Vec<BasicBlock>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BasicBlock {
    pub id: BlockId,
    /// Statements that execute sequentially before the terminator.
    pub statements: Vec<Statement>,
    pub terminator: Terminator,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Terminator {
    /// Temporary state used only while constructing a graph.
    Open,
    Jump(BlockId),
    Branch {
        condition: Expr,
        then_block: BlockId,
        else_block: BlockId,
    },
    Return(Option<Expr>),
    Stop,
    Unreachable,
}

impl Terminator {
    /// Returns outgoing edges in execution order.
    pub fn successors(&self) -> Vec<BlockId> {
        match self {
            Self::Jump(target) => vec![*target],
            Self::Branch {
                then_block,
                else_block,
                ..
            } => vec![*then_block, *else_block],
            Self::Open | Self::Return(_) | Self::Stop | Self::Unreachable => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CfgValidationError {
    InvalidEntry(BlockId),
    InvalidExit(BlockId),
    BlockIdMismatch { index: usize, actual: BlockId },
    OpenTerminator(BlockId),
    InvalidSuccessor { from: BlockId, to: BlockId },
    EntryEqualsExit(BlockId),
    EntryHasPredecessors(BlockId),
    ExitTerminatorNotStop(BlockId),
    StopOutsideExit(BlockId),
}

impl ControlFlowGraph {
    /// Builds the predecessor list for every block. Invalid edges are ignored;
    /// use validate() to report them.
    pub fn predecessors(&self) -> Vec<Vec<BlockId>> {
        let mut result = vec![Vec::new(); self.blocks.len()];
        for block in &self.blocks {
            for target in block.terminator.successors() {
                if let Some(incoming) = result.get_mut(target) {
                    incoming.push(block.id);
                }
            }
        }
        result
    }

    /// Marks all blocks reachable from entry.
    pub fn reachable_blocks(&self) -> Vec<bool> {
        let mut reachable = vec![false; self.blocks.len()];
        if self.entry >= self.blocks.len() {
            return reachable;
        }
        let mut pending = VecDeque::from([self.entry]);
        reachable[self.entry] = true;
        while let Some(id) = pending.pop_front() {
            for target in self.blocks[id].terminator.successors() {
                if target < reachable.len() && !reachable[target] {
                    reachable[target] = true;
                    pending.push_back(target);
                }
            }
        }
        reachable
    }

    /// result[b][d] is true when d dominates b. Unreachable blocks have no dominators.
    pub fn dominators(&self) -> Vec<Vec<bool>> {
        let count = self.blocks.len();
        let reachable = self.reachable_blocks();
        let predecessors = self.predecessors();
        let mut dom = vec![vec![false; count]; count];
        if self.entry >= count {
            return dom;
        }

        for block in 0..count {
            if reachable[block] {
                if block == self.entry {
                    dom[block][self.entry] = true;
                } else {
                    dom[block].clone_from(&reachable);
                }
            }
        }

        loop {
            let mut changed = false;
            for block in 0..count {
                if !reachable[block] || block == self.entry {
                    continue;
                }
                let incoming: Vec<_> = predecessors[block]
                    .iter()
                    .copied()
                    .filter(|pred| *pred < count && reachable[*pred])
                    .collect();
                let mut next = vec![false; count];
                if let Some(first) = incoming.first() {
                    next.clone_from(&dom[*first]);
                    for pred in incoming.iter().skip(1) {
                        for (slot, value) in next.iter_mut().zip(&dom[*pred]) {
                            *slot &= *value;
                        }
                    }
                }
                next[block] = true;
                if next != dom[block] {
                    dom[block] = next;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        dom
    }

    /// Checks IDs, finalized terminators and edge destinations.
    pub fn validate(&self) -> Result<(), Vec<CfgValidationError>> {
        let mut errors = Vec::new();
        let count = self.blocks.len();
        if self.entry >= count {
            errors.push(CfgValidationError::InvalidEntry(self.entry));
        }
        if self.exit >= count {
            errors.push(CfgValidationError::InvalidExit(self.exit));
        }
        if self.entry < count && self.entry == self.exit {
            errors.push(CfgValidationError::EntryEqualsExit(self.entry));
        }
        for (index, block) in self.blocks.iter().enumerate() {
            if block.id != index {
                errors.push(CfgValidationError::BlockIdMismatch {
                    index,
                    actual: block.id,
                });
            }
            if matches!(block.terminator, Terminator::Open) {
                errors.push(CfgValidationError::OpenTerminator(block.id));
            }
            if matches!(block.terminator, Terminator::Stop) && index != self.exit {
                errors.push(CfgValidationError::StopOutsideExit(index));
            }
            for target in block.terminator.successors() {
                if target >= count {
                    errors.push(CfgValidationError::InvalidSuccessor {
                        from: block.id,
                        to: target,
                    });
                }
            }
        }
        if self.exit < count && !matches!(self.blocks[self.exit].terminator, Terminator::Stop) {
            errors.push(CfgValidationError::ExitTerminatorNotStop(self.exit));
        }
        if self.entry < count && self.entry != self.exit {
            let predecessors = self.predecessors();
            if !predecessors[self.entry].is_empty() {
                errors.push(CfgValidationError::EntryHasPredecessors(self.entry));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct LoopTargets {
    break_to: BlockId,
    continue_to: BlockId,
}

struct Builder {
    graph: ControlFlowGraph,
}

impl Builder {
    fn new(name: String, parameters: Vec<String>, declaration_start: Option<usize>) -> Self {
        let mut builder = Self {
            graph: ControlFlowGraph {
                name,
                declaration_start,
                parameters,
                entry: 0,
                exit: 0,
                blocks: Vec::new(),
            },
        };
        let entry = builder.new_block();
        let exit = builder.new_block();
        builder.graph.entry = entry;
        builder.graph.exit = exit;
        builder.graph.blocks[exit].terminator = Terminator::Stop;
        builder
    }

    fn new_block(&mut self) -> BlockId {
        let id = self.graph.blocks.len();
        self.graph.blocks.push(BasicBlock {
            id,
            statements: Vec::new(),
            terminator: Terminator::Open,
        });
        id
    }

    fn terminate(&mut self, block: BlockId, terminator: Terminator) {
        debug_assert!(matches!(
            &self.graph.blocks[block].terminator,
            Terminator::Open
        ));
        self.graph.blocks[block].terminator = terminator;
    }

    fn lower(mut self, body: &Block) -> ControlFlowGraph {
        let entry = self.graph.entry;
        let tail = self.lower_statements(&body.statements, Some(entry), None);
        if let Some(tail) = tail {
            self.terminate(tail, Terminator::Jump(self.graph.exit));
        }
        for block in &mut self.graph.blocks {
            if matches!(&block.terminator, Terminator::Open) {
                block.terminator = Terminator::Unreachable;
            }
        }
        self.graph
    }

    fn lower_statements(
        &mut self,
        statements: &[Statement],
        mut current: Option<BlockId>,
        loops: Option<LoopTargets>,
    ) -> Option<BlockId> {
        for statement in statements {
            let Some(block) = current else {
                break;
            };

            match statement {
                Statement::Let { .. } | Statement::Declare { .. } | Statement::Assign { .. } => {
                    self.graph.blocks[block].statements.push(statement.clone());
                }
                Statement::Return { value, .. } => {
                    self.terminate(block, Terminator::Return(value.clone()));
                    current = None;
                }
                Statement::Break { .. } => {
                    if let Some(targets) = loops {
                        self.terminate(block, Terminator::Jump(targets.break_to));
                    } else {
                        self.terminate(block, Terminator::Unreachable);
                    }
                    current = None;
                }
                Statement::Continue { .. } => {
                    if let Some(targets) = loops {
                        self.terminate(block, Terminator::Jump(targets.continue_to));
                    } else {
                        self.terminate(block, Terminator::Unreachable);
                    }
                    current = None;
                }
                Statement::If {
                    condition,
                    then_branch,
                    else_if_branches,
                    else_branch,
                    ..
                } => {
                    let join = self.new_block();
                    let reaches_join = self.lower_if_chain(
                        block,
                        condition,
                        then_branch,
                        else_if_branches,
                        else_branch.as_ref(),
                        join,
                        loops,
                    );
                    current = reaches_join.then_some(join);
                }
                Statement::While {
                    condition, body, ..
                } => {
                    current = Some(self.lower_while(block, condition, body));
                }
            }
        }
        current
    }

    #[allow(clippy::too_many_arguments)] // explicit CFG construction context
    fn lower_if_chain(
        &mut self,
        decision: BlockId,
        condition: &Expr,
        then_branch: &Block,
        else_if: &[(Expr, Block)],
        else_branch: Option<&Block>,
        join: BlockId,
        loops: Option<LoopTargets>,
    ) -> bool {
        let then_entry = self.new_block();
        let false_entry = if else_if.is_empty() && else_branch.is_none() {
            join
        } else {
            self.new_block()
        };
        self.terminate(
            decision,
            Terminator::Branch {
                condition: condition.clone(),
                then_block: then_entry,
                else_block: false_entry,
            },
        );

        let then_reaches_join = if let Some(tail) =
            self.lower_statements(&then_branch.statements, Some(then_entry), loops)
        {
            self.terminate(tail, Terminator::Jump(join));
            true
        } else {
            false
        };

        let else_reaches_join = if let Some((next_condition, next_body)) = else_if.first() {
            self.lower_if_chain(
                false_entry,
                next_condition,
                next_body,
                &else_if[1..],
                else_branch,
                join,
                loops,
            )
        } else if let Some(else_body) = else_branch {
            if let Some(tail) =
                self.lower_statements(&else_body.statements, Some(false_entry), loops)
            {
                self.terminate(tail, Terminator::Jump(join));
                true
            } else {
                false
            }
        } else {
            true
        };

        then_reaches_join || else_reaches_join
    }

    fn lower_while(&mut self, current: BlockId, condition: &Expr, body: &Block) -> BlockId {
        let condition_block = self.new_block();
        let body_entry = self.new_block();
        let exit = self.new_block();

        self.terminate(current, Terminator::Jump(condition_block));
        self.terminate(
            condition_block,
            Terminator::Branch {
                condition: condition.clone(),
                then_block: body_entry,
                else_block: exit,
            },
        );

        let targets = LoopTargets {
            break_to: exit,
            continue_to: condition_block,
        };
        if let Some(tail) = self.lower_statements(&body.statements, Some(body_entry), Some(targets))
        {
            self.terminate(tail, Terminator::Jump(condition_block));
        }

        exit
    }
}

/// Lower every top-level callable/body into a separate control-flow graph.
pub fn build_program(program: &Program) -> Vec<ControlFlowGraph> {
    program
        .items
        .iter()
        .map(|item| match item {
            Item::Function(function) => Builder::new(
                function.name.clone(),
                function
                    .parameters
                    .iter()
                    .map(|parameter| parameter.name.clone())
                    .collect(),
                Some(function.span.start),
            )
            .lower(&function.body),
            Item::Principal(body) => {
                Builder::new("principal".to_owned(), Vec::new(), None).lower(body)
            }
        })
        .collect()
}
