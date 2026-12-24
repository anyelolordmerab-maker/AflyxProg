//! Backend-independent, symbol-resolved high-level IR for Aflyx.
//!
//! HIR removes source-name lookup from later compiler stages, keeps source spans,
//! and assigns an explicit type to every expression. It is intentionally not MIR:
//! control-flow blocks, SSA values and machine/runtime operations come later.

use std::collections::{HashMap, HashSet};

use crate::parser::Expr;
use crate::program::{Block, Function, Item, Program, Statement};
use crate::symbols::{Resolution, Symbol, SymbolId, SymbolKind};
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HirType {
    Unit,
    Bool,
    Integer { bits: u16, signed: bool },
    Text,
    Unknown,
}

impl HirType {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Unidad" => Self::Unit,
            "Booleano" => Self::Bool,
            "Cadena" | "Texto" => Self::Text,
            "Entero8" => Self::Integer {
                bits: 8,
                signed: true,
            },
            "Entero16" => Self::Integer {
                bits: 16,
                signed: true,
            },
            "Entero32" => Self::Integer {
                bits: 32,
                signed: true,
            },
            "Entero64" => Self::Integer {
                bits: 64,
                signed: true,
            },
            "Entero128" => Self::Integer {
                bits: 128,
                signed: true,
            },
            "Natural" => Self::Integer {
                bits: 128,
                signed: false,
            },
            _ => return None,
        })
    }

    pub const fn is_integer(self) -> bool {
        matches!(self, Self::Integer { .. })
    }

    fn accepts_integer(self, literal: &str) -> bool {
        let Self::Integer { bits, signed } = self else {
            return false;
        };
        if signed {
            let Ok(value) = literal.parse::<i128>() else {
                return false;
            };
            if bits == 128 {
                true
            } else {
                let bound = 1_i128 << (bits - 1);
                value >= -bound && value < bound
            }
        } else {
            let Ok(value) = literal.parse::<u128>() else {
                return false;
            };
            bits == 128 || value < (1_u128 << bits)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HirProgram {
    pub module: Option<String>,
    pub symbols: Vec<Symbol>,
    pub functions: Vec<HirFunction>,
    pub principal: Option<HirBlock>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HirFunction {
    pub symbol: SymbolId,
    pub name: String,
    pub parameters: Vec<HirParameter>,
    pub return_type: Option<HirType>,
    pub required_capabilities: Vec<HirEffect>,
    pub possible_failures: Vec<HirEffect>,
    pub body: HirBlock,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirEffect {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HirParameter {
    pub symbol: SymbolId,
    pub name: String,
    pub ty: HirType,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HirBlock {
    pub statements: Vec<HirStatement>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HirStatement {
    Let {
        symbol: SymbolId,
        ty: HirType,
        mutable: bool,
        value: HirExpr,
        span: Span,
    },
    Declare {
        symbol: SymbolId,
        ty: HirType,
        span: Span,
    },
    Assign {
        target: SymbolId,
        value: HirExpr,
        span: Span,
    },
    Return {
        value: Option<HirExpr>,
        span: Span,
    },
    If {
        condition: HirExpr,
        then_branch: HirBlock,
        else_if_branches: Vec<(HirExpr, HirBlock)>,
        else_branch: Option<HirBlock>,
        span: Span,
    },
    While {
        condition: HirExpr,
        body: HirBlock,
        span: Span,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct HirExpr {
    pub kind: HirExprKind,
    pub ty: HirType,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HirExprKind {
    Integer(String),
    Text(String),
    Bool(bool),
    Local(SymbolId),
    Call {
        function: SymbolId,
        arguments: Vec<HirExpr>,
    },
    Unary {
        operator: String,
        operand: Box<HirExpr>,
    },
    Binary {
        left: Box<HirExpr>,
        operator: String,
        right: Box<HirExpr>,
    },
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirValidationError {
    pub message: String,
    pub span: Span,
}

impl HirProgram {
    /// Check symbol identity, symbol class and mutability invariants.
    pub fn validate(&self) -> Result<(), Vec<HirValidationError>> {
        let mut errors = Vec::new();
        let mut function_ids = HashSet::new();

        for function in &self.functions {
            if !function_ids.insert(function.symbol) {
                errors.push(HirValidationError {
                    message: "Identidad de función duplicada en HIR".into(),
                    span: function.span,
                });
            }
            check_symbol(
                &self.symbols,
                function.symbol,
                SymbolKind::Function,
                function.span,
                &mut errors,
            );
            for parameter in &function.parameters {
                check_symbol(
                    &self.symbols,
                    parameter.symbol,
                    SymbolKind::Parameter,
                    parameter.span,
                    &mut errors,
                );
            }
            validate_block(&self.symbols, &function.body, &mut errors);
        }

        if let Some(principal) = &self.principal {
            validate_block(&self.symbols, principal, &mut errors);
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

fn check_symbol(
    symbols: &[Symbol],
    id: SymbolId,
    expected: SymbolKind,
    span: Span,
    errors: &mut Vec<HirValidationError>,
) {
    match symbols.get(id.0) {
        Some(symbol) if symbol.id == id && symbol.kind == expected => {}
        Some(_) => errors.push(HirValidationError {
            message: format!("SymbolId {} tiene una clase incompatible", id.0),
            span,
        }),
        None => errors.push(HirValidationError {
            message: format!("SymbolId {} no existe", id.0),
            span,
        }),
    }
}

fn validate_expr(symbols: &[Symbol], expression: &HirExpr, errors: &mut Vec<HirValidationError>) {
    match &expression.kind {
        HirExprKind::Local(id) => match symbols.get(id.0) {
            Some(symbol)
                if symbol.id == *id
                    && matches!(symbol.kind, SymbolKind::Parameter | SymbolKind::Local) => {}
            _ => errors.push(HirValidationError {
                message: format!("Referencia local inválida a SymbolId {}", id.0),
                span: expression.span,
            }),
        },
        HirExprKind::Call {
            function,
            arguments,
        } => {
            check_symbol(
                symbols,
                *function,
                SymbolKind::Function,
                expression.span,
                errors,
            );
            for argument in arguments {
                validate_expr(symbols, argument, errors);
            }
        }
        HirExprKind::Unary { operand, .. } => validate_expr(symbols, operand, errors),
        HirExprKind::Binary { left, right, .. } => {
            validate_expr(symbols, left, errors);
            validate_expr(symbols, right, errors);
        }
        HirExprKind::Integer(_)
        | HirExprKind::Text(_)
        | HirExprKind::Bool(_)
        | HirExprKind::Error => {}
    }
}

fn validate_block(symbols: &[Symbol], block: &HirBlock, errors: &mut Vec<HirValidationError>) {
    for statement in &block.statements {
        match statement {
            HirStatement::Let {
                symbol,
                value,
                span,
                ..
            } => {
                check_symbol(symbols, *symbol, SymbolKind::Local, *span, errors);
                validate_expr(symbols, value, errors);
            }
            HirStatement::Declare { symbol, span, .. } => {
                check_symbol(symbols, *symbol, SymbolKind::Local, *span, errors);
            }
            HirStatement::Assign {
                target,
                value,
                span,
            } => {
                match symbols.get(target.0) {
                    Some(symbol)
                        if symbol.id == *target
                            && symbol.kind == SymbolKind::Local
                            && symbol.mutable => {}
                    Some(_) => errors.push(HirValidationError {
                        message: "La asignación HIR requiere un local mutable".into(),
                        span: *span,
                    }),
                    None => errors.push(HirValidationError {
                        message: format!("Destino HIR inexistente {}", target.0),
                        span: *span,
                    }),
                }
                validate_expr(symbols, value, errors);
            }
            HirStatement::Return { value, .. } => {
                if let Some(value) = value {
                    validate_expr(symbols, value, errors);
                }
            }
            HirStatement::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                validate_expr(symbols, condition, errors);
                validate_block(symbols, then_branch, errors);
                for (condition, branch) in else_if_branches {
                    validate_expr(symbols, condition, errors);
                    validate_block(symbols, branch, errors);
                }
                if let Some(branch) = else_branch {
                    validate_block(symbols, branch, errors);
                }
            }
            HirStatement::While {
                condition, body, ..
            } => {
                validate_expr(symbols, condition, errors);
                validate_block(symbols, body, errors);
            }
            HirStatement::Break { .. } | HirStatement::Continue { .. } => {}
        }
    }
}

#[derive(Debug, Clone)]
struct FunctionSignature {
    parameters: Vec<HirType>,
    result: Option<HirType>,
}

struct HirLowerer<'a> {
    resolution: &'a Resolution,
    signatures: HashMap<SymbolId, FunctionSignature>,
    diagnostics: Vec<Diagnostic>,
}

impl HirLowerer<'_> {
    fn error(&mut self, message: impl Into<String>, span: Span) {
        self.diagnostics.push(Diagnostic {
            message: message.into(),
            span,
        });
    }

    fn named_type(&mut self, name: &str, span: Span) -> HirType {
        match HirType::from_name(name) {
            Some(ty) => ty,
            None => {
                self.error(format!("Tipo HIR no reconocido '{name}'"), span);
                HirType::Unknown
            }
        }
    }

    fn compatible(&mut self, actual: HirType, expected: HirType, span: Span, context: &str) {
        if actual != HirType::Unknown && expected != HirType::Unknown && actual != expected {
            self.error(
                format!(
                    "Tipo incompatible en {context}: se esperaba {expected:?}, se obtuvo {actual:?}"
                ),
                span,
            );
        }
    }

    fn lower_expr(
        &mut self,
        expression: &Expr,
        environment: &HashMap<SymbolId, HirType>,
        expected: Option<HirType>,
    ) -> HirExpr {
        let span = expression.span();
        match expression {
            Expr::Number(value, _) => {
                let inferred = if value.parse::<i64>().is_ok() {
                    HirType::Integer {
                        bits: 64,
                        signed: true,
                    }
                } else if value.parse::<i128>().is_ok() {
                    HirType::Integer {
                        bits: 128,
                        signed: true,
                    }
                } else if value.parse::<u128>().is_ok() {
                    HirType::Integer {
                        bits: 128,
                        signed: false,
                    }
                } else {
                    self.error("Literal entero fuera del rango soportado por HIR", span);
                    HirType::Unknown
                };
                let ty = expected
                    .filter(|ty| ty.accepts_integer(value))
                    .unwrap_or(inferred);
                if let Some(expected) = expected {
                    self.compatible(ty, expected, span, "literal entero");
                }
                HirExpr {
                    kind: HirExprKind::Integer(value.clone()),
                    ty,
                    span,
                }
            }
            Expr::String(value, _) => {
                self.compatible(
                    HirType::Text,
                    expected.unwrap_or(HirType::Text),
                    span,
                    "texto",
                );
                HirExpr {
                    kind: HirExprKind::Text(value.clone()),
                    ty: HirType::Text,
                    span,
                }
            }
            Expr::Bool(value, _) => {
                self.compatible(
                    HirType::Bool,
                    expected.unwrap_or(HirType::Bool),
                    span,
                    "booleano",
                );
                HirExpr {
                    kind: HirExprKind::Bool(*value),
                    ty: HirType::Bool,
                    span,
                }
            }
            Expr::Name(_, _) => match self.resolution.reference_at(span.start) {
                Some(id) => match environment.get(&id).copied() {
                    Some(ty) => HirExpr {
                        kind: HirExprKind::Local(id),
                        ty,
                        span,
                    },
                    None => {
                        self.error("El nombre resuelto no es un local visible en HIR", span);
                        HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        }
                    }
                },
                None => {
                    self.error("La expresión no tiene SymbolId resuelto", span);
                    HirExpr {
                        kind: HirExprKind::Error,
                        ty: HirType::Unknown,
                        span,
                    }
                }
            },
            Expr::Call {
                callee, arguments, ..
            } => {
                let function = self.resolution.reference_at(callee.span().start);
                let signature = function.and_then(|id| self.signatures.get(&id).cloned());
                let mut lowered = Vec::with_capacity(arguments.len());
                for (index, argument) in arguments.iter().enumerate() {
                    let argument_type = signature
                        .as_ref()
                        .and_then(|signature| signature.parameters.get(index).copied());
                    let value = self.lower_expr(argument, environment, argument_type);
                    if let Some(expected) = argument_type {
                        self.compatible(value.ty, expected, value.span, "argumento");
                    }
                    lowered.push(value);
                }
                match (function, signature) {
                    (Some(function), Some(signature)) => {
                        if lowered.len() != signature.parameters.len() {
                            self.error(
                                format!(
                                    "Aridad HIR incorrecta: se esperaban {} argumentos y llegaron {}",
                                    signature.parameters.len(),
                                    lowered.len()
                                ),
                                span,
                            );
                        }
                        HirExpr {
                            kind: HirExprKind::Call {
                                function,
                                arguments: lowered,
                            },
                            ty: signature.result.unwrap_or(HirType::Unknown),
                            span,
                        }
                    }
                    _ => {
                        self.error("Llamada HIR sin función resuelta o firma disponible", span);
                        HirExpr {
                            kind: HirExprKind::Error,
                            ty: HirType::Unknown,
                            span,
                        }
                    }
                }
            }
            Expr::Unary {
                operator, operand, ..
            } => {
                let value = self.lower_expr(operand, environment, expected);
                let ty = match operator.as_str() {
                    "-" if value.ty.is_integer() => value.ty,
                    "!" if value.ty == HirType::Bool => HirType::Bool,
                    "-" => {
                        self.error("El operador unario '-' requiere un entero", span);
                        HirType::Unknown
                    }
                    "!" => {
                        self.error("El operador '!' requiere Booleano", span);
                        HirType::Unknown
                    }
                    _ => {
                        self.error(
                            format!("Operador unario HIR no soportado '{operator}'"),
                            span,
                        );
                        HirType::Unknown
                    }
                };
                HirExpr {
                    kind: HirExprKind::Unary {
                        operator: operator.clone(),
                        operand: Box::new(value),
                    },
                    ty,
                    span,
                }
            }
            Expr::Binary {
                left,
                operator,
                right,
                ..
            } => {
                let lhs = self.lower_expr(left, environment, None);
                let rhs_expected = (lhs.ty != HirType::Unknown).then_some(lhs.ty);
                let rhs = self.lower_expr(right, environment, rhs_expected);
                let lhs = if lhs.ty == HirType::Unknown && rhs.ty != HirType::Unknown {
                    self.lower_expr(left, environment, Some(rhs.ty))
                } else {
                    lhs
                };
                let ty = match operator.as_str() {
                    "+" | "-" | "*" | "/" | "%" => {
                        if lhs.ty.is_integer() && lhs.ty == rhs.ty {
                            lhs.ty
                        } else {
                            self.error(
                                format!("El operador '{operator}' requiere enteros del mismo tipo"),
                                span,
                            );
                            HirType::Unknown
                        }
                    }
                    "y" | "o" => {
                        if lhs.ty == HirType::Bool && rhs.ty == HirType::Bool {
                            HirType::Bool
                        } else {
                            self.error(format!("El operador '{operator}' requiere Booleano"), span);
                            HirType::Unknown
                        }
                    }
                    "==" | "!=" => {
                        if lhs.ty == rhs.ty && lhs.ty != HirType::Unknown {
                            HirType::Bool
                        } else {
                            self.error(
                                "La igualdad requiere operandos del mismo tipo conocido",
                                span,
                            );
                            HirType::Unknown
                        }
                    }
                    "<" | "<=" | ">" | ">=" => {
                        if lhs.ty.is_integer() && lhs.ty == rhs.ty {
                            HirType::Bool
                        } else {
                            self.error(
                                "La comparación de orden requiere enteros del mismo tipo",
                                span,
                            );
                            HirType::Unknown
                        }
                    }
                    _ => {
                        self.error(
                            format!("Operador binario HIR no soportado '{operator}'"),
                            span,
                        );
                        HirType::Unknown
                    }
                };
                if let Some(expected) = expected {
                    self.compatible(ty, expected, span, "expresión");
                }
                HirExpr {
                    kind: HirExprKind::Binary {
                        left: Box::new(lhs),
                        operator: operator.clone(),
                        right: Box::new(rhs),
                    },
                    ty,
                    span,
                }
            }
        }
    }

    fn lower_block(
        &mut self,
        block: &Block,
        environment: &mut HashMap<SymbolId, HirType>,
        return_type: Option<HirType>,
    ) -> HirBlock {
        let mut statements = Vec::with_capacity(block.statements.len());
        for statement in &block.statements {
            match statement {
                Statement::Let {
                    name,
                    value,
                    type_name,
                    mutable,
                    span,
                } => {
                    let declared = type_name
                        .as_deref()
                        .map(|name| self.named_type(name, *span));
                    let value = self.lower_expr(value, environment, declared);
                    let ty = declared.unwrap_or(value.ty);
                    self.compatible(value.ty, ty, value.span, "inicializador");
                    let symbol = self
                        .resolution
                        .declaration_at(span.start)
                        .unwrap_or(SymbolId(usize::MAX));
                    if symbol.0 == usize::MAX {
                        self.error(format!("Declaración '{name}' sin SymbolId"), *span);
                    }
                    environment.insert(symbol, ty);
                    statements.push(HirStatement::Let {
                        symbol,
                        ty,
                        mutable: *mutable,
                        value,
                        span: *span,
                    });
                }
                Statement::Declare {
                    name,
                    type_name,
                    span,
                } => {
                    let ty = self.named_type(type_name, *span);
                    let symbol = self
                        .resolution
                        .declaration_at(span.start)
                        .unwrap_or(SymbolId(usize::MAX));
                    if symbol.0 == usize::MAX {
                        self.error(format!("Declaración '{name}' sin SymbolId"), *span);
                    }
                    environment.insert(symbol, ty);
                    statements.push(HirStatement::Declare {
                        symbol,
                        ty,
                        span: *span,
                    });
                }
                Statement::Assign { name, value, span } => {
                    let target = self
                        .resolution
                        .reference_at(span.start)
                        .unwrap_or(SymbolId(usize::MAX));
                    let expected = environment.get(&target).copied();
                    if target.0 == usize::MAX {
                        self.error(format!("Asignación a '{name}' sin SymbolId"), *span);
                    }
                    let value = self.lower_expr(value, environment, expected);
                    if let Some(expected) = expected {
                        self.compatible(value.ty, expected, value.span, "asignación");
                    }
                    statements.push(HirStatement::Assign {
                        target,
                        value,
                        span: *span,
                    });
                }
                Statement::Return { value, span } => {
                    let value = value
                        .as_ref()
                        .map(|value| self.lower_expr(value, environment, return_type));
                    match (return_type, value.as_ref()) {
                        (Some(expected), Some(value)) => {
                            self.compatible(value.ty, expected, value.span, "retorno");
                        }
                        (Some(HirType::Unit), None) | (None, _) => {}
                        (Some(_), None) => {
                            self.error("La función requiere un valor de retorno", *span);
                        }
                    }
                    statements.push(HirStatement::Return { value, span: *span });
                }
                Statement::If {
                    condition,
                    then_branch,
                    else_if_branches,
                    else_branch,
                    span,
                } => {
                    let condition = self.lower_expr(condition, environment, Some(HirType::Bool));
                    self.compatible(condition.ty, HirType::Bool, condition.span, "condición");
                    let mut then_env = environment.clone();
                    let then_branch = self.lower_block(&then_branch, &mut then_env, return_type);
                    let mut lowered_else_if = Vec::with_capacity(else_if_branches.len());
                    for (condition, branch) in else_if_branches {
                        let condition =
                            self.lower_expr(condition, environment, Some(HirType::Bool));
                        self.compatible(
                            condition.ty,
                            HirType::Bool,
                            condition.span,
                            "condición sino si",
                        );
                        let mut branch_env = environment.clone();
                        let branch = self.lower_block(branch, &mut branch_env, return_type);
                        lowered_else_if.push((condition, branch));
                    }
                    let else_branch = else_branch.as_ref().map(|branch| {
                        let mut branch_env = environment.clone();
                        self.lower_block(branch, &mut branch_env, return_type)
                    });
                    statements.push(HirStatement::If {
                        condition,
                        then_branch,
                        else_if_branches: lowered_else_if,
                        else_branch,
                        span: *span,
                    });
                }
                Statement::While {
                    condition,
                    body,
                    span,
                } => {
                    let condition = self.lower_expr(condition, environment, Some(HirType::Bool));
                    self.compatible(
                        condition.ty,
                        HirType::Bool,
                        condition.span,
                        "condición de bucle",
                    );
                    let mut body_env = environment.clone();
                    let body = self.lower_block(body, &mut body_env, return_type);
                    statements.push(HirStatement::While {
                        condition,
                        body,
                        span: *span,
                    });
                }
                Statement::Break { span } => {
                    statements.push(HirStatement::Break { span: *span });
                }
                Statement::Continue { span } => {
                    statements.push(HirStatement::Continue { span: *span });
                }
            }
        }
        HirBlock {
            statements,
            span: block.span,
        }
    }

    fn lower_function(&mut self, function: &Function) -> Option<HirFunction> {
        let symbol = self.resolution.declaration_at(function.span.start)?;
        let return_type = function
            .return_type
            .as_deref()
            .map(|name| self.named_type(name, function.span));
        let mut environment = HashMap::new();
        let mut parameters = Vec::with_capacity(function.parameters.len());

        for parameter in &function.parameters {
            let id = self
                .resolution
                .declaration_at(parameter.span.start)
                .unwrap_or(SymbolId(usize::MAX));
            let ty = self.named_type(&parameter.type_name, parameter.span);
            if id.0 == usize::MAX {
                self.error(
                    format!("Parámetro '{}' sin SymbolId", parameter.name),
                    parameter.span,
                );
            }
            environment.insert(id, ty);
            parameters.push(HirParameter {
                symbol: id,
                name: parameter.name.clone(),
                ty,
                span: parameter.span,
            });
        }

        let body = self.lower_block(&function.body, &mut environment, return_type);
        Some(HirFunction {
            symbol,
            name: function.name.clone(),
            parameters,
            return_type,
            required_capabilities: function
                .required_capabilities
                .iter()
                .map(|effect| HirEffect {
                    name: effect.name.clone(),
                    span: effect.span,
                })
                .collect(),
            possible_failures: function
                .possible_failures
                .iter()
                .map(|effect| HirEffect {
                    name: effect.name.clone(),
                    span: effect.span,
                })
                .collect(),
            body,
            span: function.span,
        })
    }
}

/// Lower a parsed program after lexical resolution. Unknown types remain explicit.
pub fn lower_program(
    program: &Program,
    resolution: &Resolution,
) -> Result<HirProgram, Vec<Diagnostic>> {
    if !resolution.is_valid() {
        return Err(resolution.diagnostics.clone());
    }

    let mut lowerer = HirLowerer {
        resolution,
        signatures: HashMap::new(),
        diagnostics: Vec::new(),
    };

    for item in &program.items {
        if let Item::Function(function) = item {
            let Some(id) = resolution.declaration_at(function.span.start) else {
                lowerer.error("Función sin SymbolId", function.span);
                continue;
            };
            let parameters = function
                .parameters
                .iter()
                .map(|parameter| {
                    HirType::from_name(&parameter.type_name).unwrap_or(HirType::Unknown)
                })
                .collect();
            let result = function.return_type.as_deref().and_then(HirType::from_name);
            lowerer
                .signatures
                .insert(id, FunctionSignature { parameters, result });
        }
    }

    let mut functions = Vec::new();
    let mut principal = None;
    for item in &program.items {
        match item {
            Item::Function(function) => {
                if let Some(function) = lowerer.lower_function(function) {
                    functions.push(function);
                }
            }
            Item::Principal(block) => {
                let mut environment = HashMap::new();
                principal = Some(lowerer.lower_block(block, &mut environment, None));
            }
        }
    }

    if !lowerer.diagnostics.is_empty() {
        return Err(lowerer.diagnostics);
    }

    let hir = HirProgram {
        module: program.module.clone(),
        symbols: resolution.symbols.clone(),
        functions,
        principal,
    };
    hir.validate().map_err(|errors| {
        errors
            .into_iter()
            .map(|error| Diagnostic {
                message: error.message,
                span: error.span,
            })
            .collect::<Vec<_>>()
    })?;
    Ok(hir)
}
