use crate::parser::Expr;
use crate::program::{Block, Function, Item, Program, Statement};

pub type BlockId = usize;

/// A control-flow graph for one function or the program's principal block.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlFlowGraph {
    pub name: String,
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

#[derive(Debug, Clone, Copy)]
struct LoopTargets {
    break_to: BlockId,
    continue_to: BlockId,
}

struct Builder {
    graph: ControlFlowGraph,
}

impl Builder {
    fn new(name: String) -> Self {
        let mut builder = Self {
            graph: ControlFlowGraph {
                name,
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
                Statement::Let { .. } | Statement::Assign { .. } => {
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

    fn lower_while(
        &mut self,
        current: BlockId,
        condition: &Expr,
        body: &Block,
    ) -> BlockId {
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
        if let Some(tail) =
            self.lower_statements(&body.statements, Some(body_entry), Some(targets))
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
            Item::Function(Function { name, body, .. }) => {
                Builder::new(name.clone()).lower(body)
            }
            Item::Principal(body) => Builder::new("principal".to_owned()).lower(body),
        })
        .collect()
}
