use std::collections::HashMap;

use crate::parser::Expr;
use crate::program::{Block, Function, Item, Program, Statement};
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Type {
    Int64,
    String,
    Bool,
    Unknown,
}

impl Type {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "Entero64" => Some(Self::Int64),
            "Cadena" => Some(Self::String),
            "Booleano" => Some(Self::Bool),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Int64 => "Entero64",
            Self::String => "Cadena",
            Self::Bool => "Booleano",
            Self::Unknown => "desconocido",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Flow(u8);

impl Flow {
    const FALLS: Self = Self(1);
    const RETURNS: Self = Self(2);
    const BREAKS: Self = Self(4);
    const CONTINUES: Self = Self(8);

    fn contains(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[derive(Debug, Clone, Copy)]
struct Binding {
    ty: Type,
    mutable: bool,
}

#[derive(Debug, Clone)]
struct FunctionInfo {
    parameters: Vec<Type>,
    return_type: Option<Type>,
    span: Span,
}

fn diagnostic(diagnostics: &mut Vec<Diagnostic>, message: impl Into<String>, span: Span) {
    diagnostics.push(Diagnostic {
        message: message.into(),
        span,
    });
}

fn declared_type(name: &str, span: Span, context: &str, diagnostics: &mut Vec<Diagnostic>) -> Type {
    match Type::from_name(name) {
        Some(ty) => ty,
        None => {
            diagnostic(
                diagnostics,
                format!("Tipo no reconocido '{name}' en {context}"),
                span,
            );
            Type::Unknown
        }
    }
}

pub fn analyze(program: &Program) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut functions = HashMap::<String, FunctionInfo>::new();
    let mut principal_seen = false;

    for item in &program.items {
        match item {
            Item::Function(function) => {
                let parameters = function
                    .parameters
                    .iter()
                    .map(|parameter| {
                        declared_type(
                            &parameter.type_name,
                            parameter.span,
                            "parámetro",
                            &mut diagnostics,
                        )
                    })
                    .collect();

                let return_type = function
                    .return_type
                    .as_ref()
                    .map(|name| declared_type(name, function.span, "retorno", &mut diagnostics));

                if let Some(previous) = functions.get(&function.name) {
                    diagnostic(
                        &mut diagnostics,
                        format!(
                            "Función duplicada '{}'; primera declaración en byte {}",
                            function.name, previous.span.start
                        ),
                        function.span,
                    );
                } else {
                    functions.insert(
                        function.name.clone(),
                        FunctionInfo {
                            parameters,
                            return_type,
                            span: function.span,
                        },
                    );
                }
            }
            Item::Principal(_) => {
                if principal_seen {
                    diagnostic(
                        &mut diagnostics,
                        "Bloque principal duplicado",
                        Span::new(0, 0),
                    );
                }
                principal_seen = true;
            }
        }
    }

    for item in &program.items {
        match item {
            Item::Function(function) => {
                analyze_function(function, &functions, &mut diagnostics);
            }
            Item::Principal(block) => {
                analyze_block(block, &functions, &mut diagnostics);
            }
        }
    }

    diagnostics
}

fn analyze_function(
    function: &Function,
    functions: &HashMap<String, FunctionInfo>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut scope = HashMap::new();

    for parameter in &function.parameters {
        let ty = Type::from_name(&parameter.type_name).unwrap_or(Type::Unknown);
        if scope.contains_key(&parameter.name) {
            diagnostic(
                diagnostics,
                format!("Parámetro duplicado '{}'", parameter.name),
                parameter.span,
            );
        } else {
            scope.insert(parameter.name.clone(), Binding { ty, mutable: false });
        }
    }

    let expected_return = function.return_type.as_deref().and_then(Type::from_name);

    let falls_through = analyze_statements(
        &function.body,
        functions,
        &mut scope,
        expected_return,
        true,
        0,
        diagnostics,
    );

    if expected_return.is_some() && falls_through.contains(Flow::FALLS) {
        diagnostic(
            diagnostics,
            format!(
                "La función '{}' declara retorno {}, pero existe una ruta sin retornar un valor",
                function.name,
                expected_return.unwrap().name()
            ),
            function.body.span,
        );
    }
}

fn analyze_block(
    block: &Block,
    functions: &HashMap<String, FunctionInfo>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut scope = HashMap::new();
    let _ = analyze_statements(block, functions, &mut scope, None, false, 0, diagnostics);
}

fn statement_span(statement: &Statement) -> Span {
    match statement {
        Statement::Let { span, .. }
        | Statement::Return { span, .. }
        | Statement::Break { span }
        | Statement::Continue { span }
        | Statement::Assign { span, .. }
        | Statement::If { span, .. }
        | Statement::While { span, .. } => *span,
    }
}

fn analyze_statements(
    block: &Block,
    functions: &HashMap<String, FunctionInfo>,
    scope: &mut HashMap<String, Binding>,
    expected_return: Option<Type>,
    allow_return: bool,
    loop_depth: usize,
    diagnostics: &mut Vec<Diagnostic>,
) -> Flow {
    let mut outcomes = Flow(0);
    let mut reachable = true;
    let mut unreachable_scope: Option<HashMap<String, Binding>> = None;

    for statement in &block.statements {
        if !reachable {
            diagnostic(
                diagnostics,
                "Código inalcanzable después de una sentencia de control",
                statement_span(statement),
            );
            if unreachable_scope.is_none() {
                unreachable_scope = Some(scope.clone());
            }
        }

        let active_scope = match unreachable_scope.as_mut() {
            Some(shadow) => shadow,
            None => scope,
        };

        let flow = match statement {
            Statement::Let {
                name,
                value,
                type_name,
                mutable,
                span,
            } => {
                let inferred = analyze_expr(value, functions, active_scope, diagnostics);
                let ty = if let Some(type_name) = type_name {
                    let declared = declared_type(type_name, *span, "variable local", diagnostics);
                    if inferred != Type::Unknown
                        && declared != Type::Unknown
                        && inferred != declared
                    {
                        diagnostic(
                            diagnostics,
                            format!(
                                "Tipo incompatible en declaración de '{name}': se declaró {}, se recibió {}",
                                declared.name(),
                                inferred.name()
                            ),
                            value.span(),
                        );
                    }
                    declared
                } else {
                    inferred
                };
                if active_scope.contains_key(name) {
                    diagnostic(diagnostics, format!("Variable duplicada '{name}'"), *span);
                } else {
                    active_scope.insert(
                        name.clone(),
                        Binding {
                            ty,
                            mutable: *mutable,
                        },
                    );
                }
                Flow::FALLS
            }
            Statement::Assign { name, value, span } => {
                let actual = analyze_expr(value, functions, active_scope, diagnostics);
                match active_scope.get(name) {
                    None => diagnostic(
                        diagnostics,
                        format!("Asignación a variable no definida '{name}'"),
                        *span,
                    ),
                    Some(binding) if !binding.mutable => diagnostic(
                        diagnostics,
                        format!("No se puede reasignar la variable inmutable '{name}'"),
                        *span,
                    ),
                    Some(binding)
                        if actual != Type::Unknown
                            && binding.ty != Type::Unknown
                            && actual != binding.ty =>
                    {
                        diagnostic(
                            diagnostics,
                            format!(
                                "Asignación incompatible para '{name}': se esperaba {}, se recibió {}",
                                binding.ty.name(),
                                actual.name()
                            ),
                            *span,
                        );
                    }
                    Some(_) => {}
                }
                Flow::FALLS
            }
            Statement::Return { value, span } => {
                if !allow_return {
                    diagnostic(
                        diagnostics,
                        "'retornar' solo puede utilizarse dentro de una función",
                        *span,
                    );
                    Flow::FALLS
                } else {
                    if value.is_none() && expected_return.is_some() {
                        diagnostic(
                            diagnostics,
                            "Se requiere un valor en esta instrucción retornar",
                            *span,
                        );
                    }
                    if let Some(value) = value {
                        let actual = analyze_expr(value, functions, active_scope, diagnostics);
                        if let Some(expected) = expected_return {
                            if actual != Type::Unknown
                                && expected != Type::Unknown
                                && actual != expected
                            {
                                diagnostic(
                                    diagnostics,
                                    format!(
                                        "Tipo de retorno incompatible: se esperaba {}, se recibió {}",
                                        expected.name(),
                                        actual.name()
                                    ),
                                    value.span(),
                                );
                            }
                        }
                    }
                    Flow::RETURNS
                }
            }
            Statement::Break { span } => {
                if loop_depth == 0 {
                    diagnostic(
                        diagnostics,
                        "'romper' solo puede utilizarse dentro de un bucle",
                        *span,
                    );
                    Flow::FALLS
                } else {
                    Flow::BREAKS
                }
            }
            Statement::Continue { span } => {
                if loop_depth == 0 {
                    diagnostic(
                        diagnostics,
                        "'continuar' solo puede utilizarse dentro de un bucle",
                        *span,
                    );
                    Flow::FALLS
                } else {
                    Flow::CONTINUES
                }
            }
            Statement::If {
                condition,
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                let mut possible = true;
                let mut branch_flows = Flow(0);

                let mut conditions = Vec::with_capacity(else_if_branches.len() + 1);
                conditions.push((condition, then_branch, "si"));
                for (condition, branch) in else_if_branches {
                    conditions.push((condition, branch, "sino si"));
                }

                for (branch_condition, branch, label) in conditions {
                    let ty = analyze_expr(branch_condition, functions, active_scope, diagnostics);
                    if ty != Type::Unknown && ty != Type::Bool {
                        diagnostic(
                            diagnostics,
                            format!("La condición de '{label}' debe ser de tipo Booleano"),
                            branch_condition.span(),
                        );
                    }

                    let constant = eval_constant(branch_condition);
                    let mut branch_scope = active_scope.clone();
                    let flow = analyze_statements(
                        branch,
                        functions,
                        &mut branch_scope,
                        expected_return,
                        allow_return,
                        loop_depth,
                        diagnostics,
                    );

                    if possible && constant != Some(ConstValue::Bool(false)) {
                        branch_flows = branch_flows.union(flow);
                    }

                    if constant == Some(ConstValue::Bool(true)) {
                        possible = false;
                    }
                }

                if let Some(branch) = else_branch {
                    let mut branch_scope = active_scope.clone();
                    let flow = analyze_statements(
                        branch,
                        functions,
                        &mut branch_scope,
                        expected_return,
                        allow_return,
                        loop_depth,
                        diagnostics,
                    );
                    if possible {
                        branch_flows.union(flow)
                    } else {
                        branch_flows
                    }
                } else if possible {
                    branch_flows.union(Flow::FALLS)
                } else {
                    branch_flows
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                let ty = analyze_expr(condition, functions, active_scope, diagnostics);
                if ty != Type::Unknown && ty != Type::Bool {
                    diagnostic(
                        diagnostics,
                        "La condición de 'mientras' debe ser de tipo Booleano",
                        condition.span(),
                    );
                }

                let mut loop_scope = active_scope.clone();
                let body_flow = analyze_statements(
                    body,
                    functions,
                    &mut loop_scope,
                    expected_return,
                    allow_return,
                    loop_depth + 1,
                    diagnostics,
                );

                match eval_constant(condition) {
                    Some(ConstValue::Bool(false)) => Flow::FALLS,
                    Some(ConstValue::Bool(true)) => {
                        let mut result = Flow(0);
                        if body_flow.contains(Flow::RETURNS) {
                            result = result.union(Flow::RETURNS);
                        }
                        if body_flow.contains(Flow::BREAKS) {
                            result = result.union(Flow::FALLS);
                        }
                        result
                    }
                    _ => {
                        if body_flow.contains(Flow::RETURNS) {
                            Flow::FALLS.union(Flow::RETURNS)
                        } else {
                            Flow::FALLS
                        }
                    }
                }
            }
        };

        if reachable {
            outcomes = outcomes.union(Flow(flow.0 & !Flow::FALLS.0));
            reachable = flow.contains(Flow::FALLS);
        }
    }

    if reachable {
        outcomes.union(Flow::FALLS)
    } else {
        outcomes
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ConstValue {
    Int(i64),
    Bool(bool),
    String(String),
}

fn eval_constant(expr: &Expr) -> Option<ConstValue> {
    match expr {
        Expr::Number(value, _) => value.parse::<i64>().ok().map(ConstValue::Int),
        Expr::String(value, _) => Some(ConstValue::String(value.clone())),
        Expr::Bool(value, _) => Some(ConstValue::Bool(*value)),
        Expr::Name(..) | Expr::Call { .. } => None,
        Expr::Unary {
            operator, operand, ..
        } => {
            if operator == "-" {
                if let Expr::Number(value, _) = operand.as_ref() {
                    if value == "9223372036854775808" {
                        return Some(ConstValue::Int(i64::MIN));
                    }
                }
            }
            match (operator.as_str(), eval_constant(operand)?) {
                ("-", ConstValue::Int(value)) => value.checked_neg().map(ConstValue::Int),
                ("!", ConstValue::Bool(value)) => Some(ConstValue::Bool(!value)),
                _ => None,
            }
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } => {
            let left = eval_constant(left)?;
            if operator == "y" && left == ConstValue::Bool(false) {
                return Some(ConstValue::Bool(false));
            }
            if operator == "o" && left == ConstValue::Bool(true) {
                return Some(ConstValue::Bool(true));
            }
            let right = eval_constant(right)?;
            match (left, operator.as_str(), right) {
                (ConstValue::Int(a), "+", ConstValue::Int(b)) => {
                    a.checked_add(b).map(ConstValue::Int)
                }
                (ConstValue::Int(a), "-", ConstValue::Int(b)) => {
                    a.checked_sub(b).map(ConstValue::Int)
                }
                (ConstValue::Int(a), "*", ConstValue::Int(b)) => {
                    a.checked_mul(b).map(ConstValue::Int)
                }
                (ConstValue::Int(a), "/", ConstValue::Int(b)) => {
                    a.checked_div(b).map(ConstValue::Int)
                }
                (ConstValue::Int(a), "%", ConstValue::Int(b)) => {
                    a.checked_rem(b).map(ConstValue::Int)
                }
                (ConstValue::Int(a), "==", ConstValue::Int(b)) => Some(ConstValue::Bool(a == b)),
                (ConstValue::Int(a), "!=", ConstValue::Int(b)) => Some(ConstValue::Bool(a != b)),
                (ConstValue::Int(a), "<", ConstValue::Int(b)) => Some(ConstValue::Bool(a < b)),
                (ConstValue::Int(a), "<=", ConstValue::Int(b)) => Some(ConstValue::Bool(a <= b)),
                (ConstValue::Int(a), ">", ConstValue::Int(b)) => Some(ConstValue::Bool(a > b)),
                (ConstValue::Int(a), ">=", ConstValue::Int(b)) => Some(ConstValue::Bool(a >= b)),
                (ConstValue::Bool(a), "y", ConstValue::Bool(b)) => Some(ConstValue::Bool(a && b)),
                (ConstValue::Bool(a), "o", ConstValue::Bool(b)) => Some(ConstValue::Bool(a || b)),
                (ConstValue::Bool(a), "==", ConstValue::Bool(b)) => Some(ConstValue::Bool(a == b)),
                (ConstValue::Bool(a), "!=", ConstValue::Bool(b)) => Some(ConstValue::Bool(a != b)),
                (ConstValue::String(a), "==", ConstValue::String(b)) => {
                    Some(ConstValue::Bool(a == b))
                }
                (ConstValue::String(a), "!=", ConstValue::String(b)) => {
                    Some(ConstValue::Bool(a != b))
                }
                _ => None,
            }
        }
    }
}

fn analyze_expr(
    expr: &Expr,
    functions: &HashMap<String, FunctionInfo>,
    scope: &HashMap<String, Binding>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Type {
    match expr {
        Expr::Number(value, span) => {
            if value.parse::<i64>().is_ok() {
                Type::Int64
            } else {
                let message = if value.contains('.') {
                    format!("Los literales decimales aún no están soportados: '{value}'")
                } else {
                    format!("Literal entero fuera del rango de Entero64: '{value}'")
                };
                diagnostic(diagnostics, message, *span);
                Type::Unknown
            }
        }
        Expr::String(..) => Type::String,
        Expr::Bool(..) => Type::Bool,

        Expr::Name(name, span) => match scope.get(name) {
            Some(binding) => binding.ty,
            None => {
                diagnostic(diagnostics, format!("Nombre no definido '{name}'"), *span);
                Type::Unknown
            }
        },

        Expr::Unary {
            operator,
            operand,
            span,
        } => {
            if operator == "-" {
                if let Expr::Number(value, _) = operand.as_ref() {
                    if value == "9223372036854775808" {
                        return Type::Int64;
                    }
                }
            }
            let actual = analyze_expr(operand, functions, scope, diagnostics);
            let required = match operator.as_str() {
                "-" => Type::Int64,
                "!" => Type::Bool,
                _ => Type::Unknown,
            };

            if actual == Type::Unknown || required == Type::Unknown {
                Type::Unknown
            } else if actual != required {
                diagnostic(
                    diagnostics,
                    format!("Operador '{operator}' incompatible con {}", actual.name()),
                    *span,
                );
                Type::Unknown
            } else {
                required
            }
        }

        Expr::Binary {
            left,
            operator,
            right,
            span,
        } => {
            let left_type = analyze_expr(left, functions, scope, diagnostics);
            let right_type = analyze_expr(right, functions, scope, diagnostics);

            if left_type == Type::Unknown || right_type == Type::Unknown {
                return Type::Unknown;
            }

            match operator.as_str() {
                "+" | "-" | "*" | "/" | "%" => {
                    if left_type != Type::Int64 || right_type != Type::Int64 {
                        diagnostic(
                            diagnostics,
                            format!(
                                "El operador '{operator}' requiere Entero64 en ambos operandos"
                            ),
                            *span,
                        );
                        Type::Unknown
                    } else {
                        Type::Int64
                    }
                }
                "y" | "o" => {
                    if left_type != Type::Bool || right_type != Type::Bool {
                        diagnostic(
                            diagnostics,
                            format!(
                                "El operador lógico '{operator}' requiere Booleano en ambos operandos"
                            ),
                            *span,
                        );
                        Type::Unknown
                    } else {
                        Type::Bool
                    }
                }
                "==" | "!=" => {
                    if left_type != right_type {
                        diagnostic(
                            diagnostics,
                            format!(
                                "Comparación incompatible: {} y {}",
                                left_type.name(),
                                right_type.name()
                            ),
                            *span,
                        );
                        Type::Unknown
                    } else {
                        Type::Bool
                    }
                }
                "<" | "<=" | ">" | ">=" => {
                    if left_type != Type::Int64 || right_type != Type::Int64 {
                        diagnostic(
                            diagnostics,
                            format!(
                                "La comparación '{operator}' requiere Entero64 en ambos operandos"
                            ),
                            *span,
                        );
                        Type::Unknown
                    } else {
                        Type::Bool
                    }
                }
                _ => Type::Unknown,
            }
        }

        Expr::Call {
            callee,
            arguments,
            span,
        } => {
            let argument_types: Vec<Type> = arguments
                .iter()
                .map(|argument| analyze_expr(argument, functions, scope, diagnostics))
                .collect();

            if let Expr::Name(name, _) = callee.as_ref() {
                match functions.get(name) {
                    Some(info) => {
                        if info.parameters.len() != arguments.len() {
                            diagnostic(
                                diagnostics,
                                format!(
                                    "La función '{name}' espera {} argumento(s), recibió {}",
                                    info.parameters.len(),
                                    arguments.len()
                                ),
                                *span,
                            );
                        } else {
                            for (index, (actual, expected)) in argument_types
                                .iter()
                                .zip(info.parameters.iter())
                                .enumerate()
                            {
                                if *actual != Type::Unknown
                                    && *expected != Type::Unknown
                                    && actual != expected
                                {
                                    diagnostic(
                                        diagnostics,
                                        format!(
                                            "Argumento {} de '{name}': se esperaba {}, se recibió {}",
                                            index + 1,
                                            expected.name(),
                                            actual.name()
                                        ),
                                        arguments[index].span(),
                                    );
                                }
                            }
                        }

                        info.return_type.unwrap_or(Type::Unknown)
                    }
                    None => {
                        diagnostic(
                            diagnostics,
                            format!("Función no definida '{name}'"),
                            callee.span(),
                        );
                        Type::Unknown
                    }
                }
            } else {
                diagnostic(
                    diagnostics,
                    "El destino de una llamada debe ser una función identificada por nombre",
                    callee.span(),
                );
                Type::Unknown
            }
        }
    }
}
