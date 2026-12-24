use std::collections::{HashMap, HashSet};

use crate::parser::Expr;
use crate::program::{Block, Function, Item, Program, Statement};
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Type {
    Int8,
    Int16,
    Int32,
    Int64,
    Int128,
    Natural,
    String,
    Bool,
    Unknown,
}

impl Type {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "Entero8" => Some(Self::Int8),
            "Entero16" => Some(Self::Int16),
            "Entero32" => Some(Self::Int32),
            "Entero64" => Some(Self::Int64),
            "Entero128" => Some(Self::Int128),
            "Natural" => Some(Self::Natural),
            "Cadena" | "Texto" => Some(Self::String),
            "Booleano" => Some(Self::Bool),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Int8 => "Entero8",
            Self::Int16 => "Entero16",
            Self::Int32 => "Entero32",
            Self::Int64 => "Entero64",
            Self::Int128 => "Entero128",
            Self::Natural => "Natural",
            Self::String => "Cadena",
            Self::Bool => "Booleano",
            Self::Unknown => "desconocido",
        }
    }

    fn is_integer(self) -> bool {
        matches!(
            self,
            Self::Int8 | Self::Int16 | Self::Int32 | Self::Int64 | Self::Int128 | Self::Natural
        )
    }

    fn integer_range(self) -> Option<(i128, u128)> {
        match self {
            Self::Int8 => Some((i8::MIN as i128, i8::MAX as u128)),
            Self::Int16 => Some((i16::MIN as i128, i16::MAX as u128)),
            Self::Int32 => Some((i32::MIN as i128, i32::MAX as u128)),
            Self::Int64 => Some((i64::MIN as i128, i64::MAX as u128)),
            Self::Int128 => Some((i128::MIN, i128::MAX as u128)),
            Self::Natural => Some((0, u128::MAX)),
            _ => None,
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

    diagnostics.extend(crate::effects::analyze(program));
    diagnostics.extend(crate::dataflow::check_definite_initialization(program));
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
    let declared_here = scope.keys().cloned().collect();

    let falls_through = analyze_statements(
        &function.body,
        functions,
        &mut scope,
        expected_return,
        true,
        0,
        declared_here,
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
    let _ = analyze_statements(
        block,
        functions,
        &mut scope,
        None,
        false,
        0,
        HashSet::new(),
        diagnostics,
    );
}

fn statement_span(statement: &Statement) -> Span {
    match statement {
        Statement::Let { span, .. }
        | Statement::Declare { span, .. }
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
    mut declared_here: HashSet<String>,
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
                let declared = type_name.as_ref().map(|type_name| {
                    declared_type(type_name, *span, "variable local", diagnostics)
                });
                let inferred =
                    analyze_expr_expected(value, functions, active_scope, diagnostics, declared);
                let ty = declared.unwrap_or(inferred);
                if inferred != Type::Unknown && ty != Type::Unknown && inferred != ty {
                    diagnostic(
                        diagnostics,
                        format!(
                            "Tipo incompatible en declaración de '{name}': se declaró {}, se recibió {}",
                            ty.name(),
                            inferred.name()
                        ),
                        value.span(),
                    );
                }
                if !declared_here.insert(name.clone()) {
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
            Statement::Declare {
                name,
                type_name,
                span,
            } => {
                let ty = declared_type(type_name, *span, "variable local", diagnostics);
                if !declared_here.insert(name.clone()) {
                    diagnostic(diagnostics, format!("Variable duplicada '{name}'"), *span);
                } else {
                    active_scope.insert(name.clone(), Binding { ty, mutable: true });
                }
                Flow::FALLS
            }
            Statement::Assign { name, value, span } => {
                let expected = active_scope.get(name).map(|binding| binding.ty);
                let actual =
                    analyze_expr_expected(value, functions, active_scope, diagnostics, expected);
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
                        let actual = analyze_expr_expected(
                            value,
                            functions,
                            active_scope,
                            diagnostics,
                            expected_return,
                        );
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
                        HashSet::new(),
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
                        HashSet::new(),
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
                    HashSet::new(),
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
    Int(i128),
    UInt(u128),
    Bool(bool),
    String(String),
}

fn compare_integer_values(
    left: ConstValue,
    operator: &str,
    right: ConstValue,
) -> Option<ConstValue> {
    let ordering = match (left, right) {
        (ConstValue::Int(a), ConstValue::Int(b)) => a.cmp(&b),
        (ConstValue::UInt(a), ConstValue::UInt(b)) => a.cmp(&b),
        (ConstValue::Int(a), ConstValue::UInt(b)) => {
            if a < 0 {
                std::cmp::Ordering::Less
            } else {
                (a as u128).cmp(&b)
            }
        }
        (ConstValue::UInt(a), ConstValue::Int(b)) => {
            if b < 0 {
                std::cmp::Ordering::Greater
            } else {
                a.cmp(&(b as u128))
            }
        }
        _ => return None,
    };

    Some(ConstValue::Bool(match operator {
        "==" => ordering.is_eq(),
        "!=" => !ordering.is_eq(),
        "<" => ordering.is_lt(),
        "<=" => !ordering.is_gt(),
        ">" => ordering.is_gt(),
        ">=" => !ordering.is_lt(),
        _ => return None,
    }))
}

fn eval_unsigned_arithmetic(left: u128, operator: &str, right: u128) -> Option<ConstValue> {
    match operator {
        "+" => left.checked_add(right).map(ConstValue::UInt),
        "-" => left.checked_sub(right).map(ConstValue::UInt),
        "*" => left.checked_mul(right).map(ConstValue::UInt),
        "/" => left.checked_div(right).map(ConstValue::UInt),
        "%" => left.checked_rem(right).map(ConstValue::UInt),
        _ => None,
    }
}

fn eval_constant(expr: &Expr) -> Option<ConstValue> {
    match expr {
        Expr::Number(value, _) => match value.parse::<i128>() {
            Ok(number) => Some(ConstValue::Int(number)),
            Err(_) => value.parse::<u128>().ok().map(ConstValue::UInt),
        },
        Expr::String(value, _) => Some(ConstValue::String(value.clone())),
        Expr::Bool(value, _) => Some(ConstValue::Bool(*value)),
        Expr::Name(..) | Expr::Call { .. } => None,
        Expr::Unary {
            operator, operand, ..
        } => match (operator.as_str(), eval_constant(operand)?) {
            ("-", ConstValue::Int(value)) => value.checked_neg().map(ConstValue::Int),
            ("-", ConstValue::UInt(value)) => {
                if value == (i128::MAX as u128) + 1 {
                    Some(ConstValue::Int(i128::MIN))
                } else if value <= i128::MAX as u128 {
                    Some(ConstValue::Int(-(value as i128)))
                } else {
                    None
                }
            }
            ("!", ConstValue::Bool(value)) => Some(ConstValue::Bool(!value)),
            _ => None,
        },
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
                (ConstValue::UInt(a), "+", ConstValue::UInt(b)) => {
                    a.checked_add(b).map(ConstValue::UInt)
                }
                (ConstValue::UInt(a), "-", ConstValue::UInt(b)) => {
                    a.checked_sub(b).map(ConstValue::UInt)
                }
                (ConstValue::UInt(a), "*", ConstValue::UInt(b)) => {
                    a.checked_mul(b).map(ConstValue::UInt)
                }
                (ConstValue::UInt(a), "/", ConstValue::UInt(b)) => {
                    a.checked_div(b).map(ConstValue::UInt)
                }
                (ConstValue::UInt(a), "%", ConstValue::UInt(b)) => {
                    a.checked_rem(b).map(ConstValue::UInt)
                }
                (ConstValue::Int(a), op, ConstValue::UInt(b))
                    if a >= 0 && matches!(op, "+" | "-" | "*" | "/" | "%") =>
                {
                    eval_unsigned_arithmetic(a as u128, op, b)
                }
                (ConstValue::UInt(a), op, ConstValue::Int(b))
                    if b >= 0 && matches!(op, "+" | "-" | "*" | "/" | "%") =>
                {
                    eval_unsigned_arithmetic(a, op, b as u128)
                }
                (
                    a @ (ConstValue::Int(_) | ConstValue::UInt(_)),
                    op @ ("==" | "!=" | "<" | "<=" | ">" | ">="),
                    b @ (ConstValue::Int(_) | ConstValue::UInt(_)),
                ) => compare_integer_values(a, op, b),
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

#[cfg(test)]
mod constant_evaluation_tests {
    use super::{ConstValue, eval_constant};
    use crate::Span;
    use crate::parser::Expr;

    fn number(value: &str) -> Expr {
        Expr::Number(value.to_owned(), Span::new(0, 0))
    }

    fn unary(operator: &str, operand: Expr) -> Expr {
        Expr::Unary {
            operator: operator.to_owned(),
            operand: Box::new(operand),
            span: Span::new(0, 0),
        }
    }

    fn binary(left: Expr, operator: &str, right: Expr) -> Expr {
        Expr::Binary {
            left: Box::new(left),
            operator: operator.to_owned(),
            right: Box::new(right),
            span: Span::new(0, 0),
        }
    }

    #[test]
    fn evaluates_signed_128_bit_minimum() {
        let expr = unary("-", number("170141183460469231731687303715884105728"));
        assert_eq!(eval_constant(&expr), Some(ConstValue::Int(i128::MIN)));
    }

    #[test]
    fn evaluates_unsigned_128_bit_maximum() {
        let expr = number("340282366920938463463374607431768211455");
        assert_eq!(eval_constant(&expr), Some(ConstValue::UInt(u128::MAX)));
    }

    #[test]
    fn mixed_small_and_large_unsigned_addition_evaluates() {
        let expr = binary(
            number("0"),
            "+",
            number("340282366920938463463374607431768211455"),
        );
        assert_eq!(eval_constant(&expr), Some(ConstValue::UInt(u128::MAX)));
    }

    #[test]
    fn mixed_small_and_large_unsigned_subtraction_evaluates() {
        let expr = binary(
            number("340282366920938463463374607431768211455"),
            "-",
            number("0"),
        );
        assert_eq!(eval_constant(&expr), Some(ConstValue::UInt(u128::MAX)));
    }

    #[test]
    fn mixed_unsigned_arithmetic_detects_overflow() {
        let expr = binary(
            number("340282366920938463463374607431768211455"),
            "+",
            number("1"),
        );
        assert_eq!(eval_constant(&expr), None);
    }

    #[test]
    fn unsigned_128_bit_overflow_is_conservative() {
        let expr = binary(
            number("340282366920938463463374607431768211455"),
            "+",
            number("1"),
        );
        assert_eq!(eval_constant(&expr), None);
    }

    #[test]
    fn signed_128_bit_overflow_is_conservative() {
        let expr = binary(
            number("170141183460469231731687303715884105727"),
            "+",
            number("1"),
        );
        assert_eq!(eval_constant(&expr), None);
    }

    #[test]
    fn unsuffixed_integer_subtraction_keeps_signed_constant_value() {
        let expr = binary(number("0"), "-", number("1"));
        assert_eq!(eval_constant(&expr), Some(ConstValue::Int(-1)));
    }

    #[test]
    fn division_by_zero_is_conservative_for_both_integer_kinds() {
        let signed = binary(number("1"), "/", number("0"));
        let unsigned = binary(
            number("340282366920938463463374607431768211455"),
            "%",
            number("0"),
        );
        assert_eq!(eval_constant(&signed), None);
        assert_eq!(eval_constant(&unsigned), None);
    }

    #[test]
    fn signed_unsigned_equality_handles_zero_and_negative_values() {
        let equal_zero = binary(unary("-", number("0")), "==", number("0"));
        let negative = binary(unary("-", number("1")), "==", number("0"));
        assert_eq!(eval_constant(&equal_zero), Some(ConstValue::Bool(true)));
        assert_eq!(eval_constant(&negative), Some(ConstValue::Bool(false)));
    }

    #[test]
    fn compares_signed_and_unsigned_values_without_cast_overflow() {
        let expr = binary(
            unary("-", number("1")),
            "<",
            number("340282366920938463463374607431768211455"),
        );
        assert_eq!(eval_constant(&expr), Some(ConstValue::Bool(true)));
    }

    #[test]
    fn logical_and_short_circuits_false_left_operand() {
        let expr = binary(
            Expr::Bool(false, Span::new(0, 0)),
            "y",
            binary(number("1"), "/", number("0")),
        );
        assert_eq!(eval_constant(&expr), Some(ConstValue::Bool(false)));
    }

    #[test]
    fn logical_or_short_circuits_true_left_operand() {
        let expr = binary(
            Expr::Bool(true, Span::new(0, 0)),
            "o",
            binary(number("1"), "/", number("0")),
        );
        assert_eq!(eval_constant(&expr), Some(ConstValue::Bool(true)));
    }

    #[test]
    fn unary_boolean_not_evaluates_constant_values() {
        let expr = unary("!", Expr::Bool(false, Span::new(0, 0)));
        assert_eq!(eval_constant(&expr), Some(ConstValue::Bool(true)));
    }
}

fn validate_constant_integer_negation(
    expr: &Expr,
    ty: Type,
    diagnostics: &mut Vec<Diagnostic>,
    span: Span,
) {
    let Expr::Unary {
        operator, operand, ..
    } = expr
    else {
        return;
    };

    if operator != "-" || eval_constant(operand).is_none() {
        return;
    }

    let Some((minimum, maximum)) = ty.integer_range() else {
        return;
    };

    match eval_constant(expr) {
        Some(ConstValue::Int(value))
            if value < minimum || (value >= 0 && value as u128 > maximum) =>
        {
            diagnostic(
                diagnostics,
                format!("Resultado constante fuera del rango de {}", ty.name()),
                span,
            );
        }
        Some(ConstValue::UInt(value)) if value > maximum => {
            diagnostic(
                diagnostics,
                format!("Resultado constante fuera del rango de {}", ty.name()),
                span,
            );
        }
        None => {
            diagnostic(
                diagnostics,
                format!("Desbordamiento en negación constante de {}", ty.name()),
                span,
            );
        }
        _ => {}
    }
}

fn validate_constant_integer_arithmetic(
    expr: &Expr,
    ty: Type,
    diagnostics: &mut Vec<Diagnostic>,
    span: Span,
) {
    let Expr::Binary {
        left,
        operator,
        right,
        ..
    } = expr
    else {
        return;
    };

    if !matches!(operator.as_str(), "+" | "-" | "*" | "/" | "%")
        || eval_constant(left).is_none()
        || eval_constant(right).is_none()
    {
        return;
    }

    let Some((minimum, maximum)) = ty.integer_range() else {
        return;
    };

    match eval_constant(expr) {
        Some(ConstValue::Int(value))
            if value < minimum || (value >= 0 && value as u128 > maximum) =>
        {
            diagnostic(
                diagnostics,
                format!("Resultado constante fuera del rango de {}", ty.name()),
                span,
            );
        }
        Some(ConstValue::UInt(value)) if value > maximum => {
            diagnostic(
                diagnostics,
                format!("Resultado constante fuera del rango de {}", ty.name()),
                span,
            );
        }
        None => {
            diagnostic(
                diagnostics,
                format!(
                    "Desbordamiento o división por cero en operación constante de {}",
                    ty.name()
                ),
                span,
            );
        }
        _ => {}
    }
}

fn analyze_expr(
    expr: &Expr,
    functions: &HashMap<String, FunctionInfo>,
    scope: &HashMap<String, Binding>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Type {
    analyze_expr_expected(expr, functions, scope, diagnostics, None)
}

fn analyze_expr_expected(
    expr: &Expr,
    functions: &HashMap<String, FunctionInfo>,
    scope: &HashMap<String, Binding>,
    diagnostics: &mut Vec<Diagnostic>,
    expected: Option<Type>,
) -> Type {
    match expr {
        Expr::Number(value, span) => {
            if value.contains('.') {
                diagnostic(
                    diagnostics,
                    format!("Los literales decimales aún no están soportados: '{value}'"),
                    *span,
                );
                return Type::Unknown;
            }
            let ty = expected.filter(|ty| ty.is_integer()).unwrap_or(Type::Int64);
            match value.parse::<u128>() {
                Ok(magnitude) if magnitude <= ty.integer_range().unwrap().1 => ty,
                _ => {
                    diagnostic(
                        diagnostics,
                        format!("Literal entero fuera del rango de {}: '{value}'", ty.name()),
                        *span,
                    );
                    Type::Unknown
                }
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
            let required = match operator.as_str() {
                "-" => expected.filter(|ty| ty.is_integer()).unwrap_or(Type::Int64),
                "!" => Type::Bool,
                _ => Type::Unknown,
            };
            let actual = if operator == "-" {
                if let Expr::Number(value, _) = operand.as_ref() {
                    match value.parse::<u128>() {
                        Ok(magnitude) => {
                            let minimum = required.integer_range().map(|range| range.0);
                            if minimum.is_some_and(|minimum| magnitude <= minimum.unsigned_abs()) {
                                required
                            } else {
                                diagnostic(
                                    diagnostics,
                                    format!(
                                        "Literal entero fuera del rango de {}: '-{value}'",
                                        required.name()
                                    ),
                                    *span,
                                );
                                Type::Unknown
                            }
                        }
                        Err(_) => analyze_expr(operand, functions, scope, diagnostics),
                    }
                } else {
                    analyze_expr_expected(operand, functions, scope, diagnostics, Some(required))
                }
            } else {
                analyze_expr_expected(operand, functions, scope, diagnostics, Some(required))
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
                if operator == "-" && required.is_integer() {
                    validate_constant_integer_negation(expr, required, diagnostics, *span);
                }
                required
            }
        }

        Expr::Binary {
            left,
            operator,
            right,
            span,
        } => {
            let left_type = analyze_expr_expected(left, functions, scope, diagnostics, expected);
            let right_type = analyze_expr_expected(right, functions, scope, diagnostics, expected);

            if left_type == Type::Unknown || right_type == Type::Unknown {
                return Type::Unknown;
            }

            match operator.as_str() {
                "+" | "-" | "*" | "/" | "%" => {
                    if !left_type.is_integer() || left_type != right_type {
                        diagnostic(
                            diagnostics,
                            format!(
                                "El operador '{operator}' requiere operandos enteros del mismo tipo"
                            ),
                            *span,
                        );
                        Type::Unknown
                    } else {
                        validate_constant_integer_arithmetic(expr, left_type, diagnostics, *span);
                        left_type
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
                    if !left_type.is_integer() || left_type != right_type {
                        diagnostic(
                            diagnostics,
                            format!(
                                "La comparación '{operator}' requiere operandos enteros del mismo tipo"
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
                        }

                        for (index, argument) in arguments.iter().enumerate() {
                            let actual = match info.parameters.get(index) {
                                Some(expected_type) => analyze_expr_expected(
                                    argument,
                                    functions,
                                    scope,
                                    diagnostics,
                                    Some(*expected_type),
                                ),
                                None => analyze_expr(argument, functions, scope, diagnostics),
                            };

                            if let Some(expected_type) = info.parameters.get(index) {
                                if actual != Type::Unknown
                                    && *expected_type != Type::Unknown
                                    && actual != *expected_type
                                {
                                    diagnostic(
                                        diagnostics,
                                        format!(
                                            "Argumento {} de '{name}': se esperaba {}, se recibió {}",
                                            index + 1,
                                            expected_type.name(),
                                            actual.name()
                                        ),
                                        argument.span(),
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
                        for argument in arguments {
                            analyze_expr(argument, functions, scope, diagnostics);
                        }
                        Type::Unknown
                    }
                }
            } else {
                diagnostic(
                    diagnostics,
                    "El destino de una llamada debe ser una función identificada por nombre",
                    callee.span(),
                );
                analyze_expr(callee, functions, scope, diagnostics);
                for argument in arguments {
                    analyze_expr(argument, functions, scope, diagnostics);
                }
                Type::Unknown
            }
        }
    }
}
