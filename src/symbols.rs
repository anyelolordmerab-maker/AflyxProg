//! Lexical symbol resolution for Aflyx programs.
//!
//! Every declaration receives a stable per-program SymbolId. References are
//! resolved through lexical scopes, so shadowed names never share identity.

use std::collections::{BTreeMap, HashMap};

use crate::parser::Expr;
use crate::program::{Block, Function, Item, Program, Statement};
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SymbolId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    Function,
    Parameter,
    Local,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub id: SymbolId,
    pub name: String,
    pub kind: SymbolKind,
    pub declaration: Span,
    pub mutable: bool,
    /// Enclosing function name for diagnostics; None identifies principal or a function item.
    pub owner: Option<String>,
    /// Stable identity of the enclosing function; None identifies principal or a function item.
    pub owner_symbol: Option<SymbolId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Resolution {
    pub symbols: Vec<Symbol>,
    /// Byte offset of each variable/function reference to its resolved symbol.
    pub references: BTreeMap<usize, SymbolId>,
    /// Byte offset of each declaration statement/header to its symbol.
    pub declarations: BTreeMap<usize, SymbolId>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Resolution {
    pub fn symbol(&self, id: SymbolId) -> Option<&Symbol> {
        self.symbols.get(id.0)
    }

    pub fn reference_at(&self, byte_offset: usize) -> Option<SymbolId> {
        self.references.get(&byte_offset).copied()
    }

    pub fn declaration_at(&self, byte_offset: usize) -> Option<SymbolId> {
        self.declarations.get(&byte_offset).copied()
    }

    pub fn is_valid(&self) -> bool {
        self.diagnostics.is_empty()
    }

    /// Returns parameter IDs in declaration order for one function.
    pub fn parameter_symbols(&self, function: SymbolId) -> Vec<SymbolId> {
        self.symbols
            .iter()
            .filter(|symbol| {
                symbol.kind == SymbolKind::Parameter && symbol.owner_symbol == Some(function)
            })
            .map(|symbol| symbol.id)
            .collect()
    }
}

struct Resolver {
    result: Resolution,
    scopes: Vec<HashMap<String, SymbolId>>,
    functions: HashMap<String, SymbolId>,
    current_owner: Option<String>,
    current_owner_symbol: Option<SymbolId>,
}

impl Resolver {
    fn new() -> Self {
        Self {
            result: Resolution::default(),
            scopes: Vec::new(),
            functions: HashMap::new(),
            current_owner: None,
            current_owner_symbol: None,
        }
    }

    fn error(&mut self, message: impl Into<String>, span: Span) {
        self.result.diagnostics.push(Diagnostic {
           code: None,

            code: None,
            message: message.into(),
            span,
        });
    }

    fn declare(
        &mut self,
        name: &str,
        kind: SymbolKind,
        declaration: Span,
        mutable: bool,
    ) -> Option<SymbolId> {
        let Some(scope_index) = self.scopes.len().checked_sub(1) else {
            self.error(
                "No existe un ámbito léxico para la declaración",
                declaration,
            );
            return None;
        };

        if self.scopes[scope_index].contains_key(name) {
            self.error(
                format!("Declaración duplicada de '{name}' en el mismo ámbito"),
                declaration,
            );
            return None;
        }

        let id = SymbolId(self.result.symbols.len());
        self.result.symbols.push(Symbol {
            id,
            name: name.to_owned(),
            kind,
            declaration,
            mutable,
            owner: self.current_owner.clone(),
            owner_symbol: self.current_owner_symbol,
        });
        self.scopes[scope_index].insert(name.to_owned(), id);
        self.result.declarations.insert(declaration.start, id);
        Some(id)
    }

    fn lookup_local(&self, name: &str) -> Option<SymbolId> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    fn resolve_variable(&mut self, name: &str, span: Span) -> Option<SymbolId> {
        match self.lookup_local(name) {
            Some(id) => {
                self.result.references.insert(span.start, id);
                Some(id)
            }
            None => {
                self.error(format!("Variable no definida '{name}'"), span);
                None
            }
        }
    }

    fn resolve_expression(&mut self, expression: &Expr) {
        self.resolve_expression_with_result(expression, false);
    }

    fn resolve_expression_with_result(&mut self, expression: &Expr, allow_result: bool) {
        match expression {
            Expr::Name(name, _) if allow_result && name == "resultado" => {}
            Expr::Name(name, span) => {
                self.resolve_variable(name, *span);
            }
            Expr::Call {
                callee, arguments, ..
            } => {
                if let Expr::Name(name, span) = callee.as_ref() {
                    match self.functions.get(name).copied() {
                        Some(id) => {
                            self.result.references.insert(span.start, id);
                        }
                        None if crate::numeric::NumericType::from_source_name(name).is_some() => {}
                        None if matches!(
                            name.as_str(),
                            "finito"
                                | "abs"
                                | "valor_absoluto"
                                | "sqrt"
                                | "exp"
                                | "ln"
                                | "sin"
                                | "cos"
                                | "tan"
                                | "sinh"
                                | "cosh"
                                | "tanh"
                                | "conjugado"
                                | "conj"
                        ) => {}
                        None => self.error(format!("Función no definida '{name}'"), *span),
                    }
                } else {
                    self.resolve_expression_with_result(callee, allow_result);
                }

                for argument in arguments {
                    self.resolve_expression_with_result(argument, allow_result);
                }
            }
            Expr::Unary { operand, .. } => {
                self.resolve_expression_with_result(operand, allow_result);
            }
            Expr::Binary { left, right, .. } => {
                self.resolve_expression_with_result(left, allow_result);
                self.resolve_expression_with_result(right, allow_result);
            }
            Expr::Number(..) | Expr::String(..) | Expr::Bool(..) => {}
        }
    }

    fn resolve_statements(&mut self, statements: &[Statement]) {
        for statement in statements {
            match statement {
                Statement::Let {
                    name,
                    value,
                    mutable,
                    span,
                    ..
                } => {
                    // A declaration is not visible inside its own initializer.
                    self.resolve_expression(value);
                    self.declare(name, SymbolKind::Local, *span, *mutable);
                }
                Statement::Declare { name, span, .. } => {
                    self.declare(name, SymbolKind::Local, *span, true);
                }
                Statement::Assign { name, value, span } => {
                    if let Some(id) = self.resolve_variable(name, *span)
                        && self.result.symbol(id).is_some_and(|symbol| !symbol.mutable)
                    {
                        self.error(
                            format!("No se puede reasignar la variable inmutable '{name}'"),
                            *span,
                        );
                    }
                    self.resolve_expression(value);
                }
                Statement::Return { value, .. } => {
                    if let Some(value) = value {
                        self.resolve_expression(value);
                    }
                }
                Statement::If {
                    condition,
                    then_branch,
                    else_if_branches,
                    else_branch,
                    ..
                } => {
                    self.resolve_expression(condition);
                    self.resolve_child_block(then_branch);
                    for (condition, branch) in else_if_branches {
                        self.resolve_expression(condition);
                        self.resolve_child_block(branch);
                    }
                    if let Some(branch) = else_branch {
                        self.resolve_child_block(branch);
                    }
                }
                Statement::While {
                    condition, body, ..
                } => {
                    self.resolve_expression(condition);
                    self.resolve_child_block(body);
                }
                Statement::Break { .. } | Statement::Continue { .. } => {}
            }
        }
    }

    fn resolve_child_block(&mut self, block: &Block) {
        self.scopes.push(HashMap::new());
        self.resolve_statements(&block.statements);
        self.scopes.pop();
    }

    fn resolve_function(&mut self, function: &Function) {
        let function_symbol = self.result.declaration_at(function.span.start);
        let previous_owner = self.current_owner.replace(function.name.clone());
        let previous_owner_symbol =
            std::mem::replace(&mut self.current_owner_symbol, function_symbol);
        self.scopes.push(HashMap::new());

        for parameter in &function.parameters {
            self.declare(
                &parameter.name,
                SymbolKind::Parameter,
                parameter.span,
                false,
            );
        }

        for precondition in &function.preconditions {
            self.resolve_expression(precondition);
        }
        for postcondition in &function.postconditions {
            self.resolve_expression_with_result(postcondition, true);
        }
        self.resolve_statements(&function.body.statements);
        self.scopes.pop();
        self.current_owner = previous_owner;
        self.current_owner_symbol = previous_owner_symbol;
    }

    fn resolve_program(mut self, program: &Program) -> Resolution {
        // Register every function before resolving bodies to support forward calls
        // and recursion without confusing function names with local variables.
        for item in &program.items {
            if let Item::Function(function) = item {
                if self.functions.contains_key(&function.name) {
                    self.error(
                        format!("Función duplicada '{}'", function.name),
                        function.span,
                    );
                    continue;
                }

                let id = SymbolId(self.result.symbols.len());
                self.result.symbols.push(Symbol {
                    id,
                    name: function.name.clone(),
                    kind: SymbolKind::Function,
                    declaration: function.span,
                    mutable: false,
                    owner: None,
                    owner_symbol: None,
                });
                self.result.declarations.insert(function.span.start, id);
                self.functions.insert(function.name.clone(), id);
            }
        }

        for item in &program.items {
            match item {
                Item::Function(function) => self.resolve_function(function),
                Item::Principal(block) => {
                    self.current_owner = None;
                    self.current_owner_symbol = None;
                    self.scopes.push(HashMap::new());
                    self.resolve_statements(&block.statements);
                    self.scopes.pop();
                }
            }
        }

        self.result
    }
}

/// Resolve every local, parameter and function reference in a parsed program.
pub fn resolve(program: &Program) -> Resolution {
    Resolver::new().resolve_program(program)
}
