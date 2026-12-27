use std::collections::{HashMap, HashSet};

use crate::parser::Expr;
use crate::program::{Block, Function, Item, Program, Statement};
use crate::symbols::{Resolution, SymbolId};
use crate::type_engine::{InferenceTable, TypeTerm};
use crate::types::Type;
use crate::{Diagnostic, Span};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionSignature {
    pub parameters: Vec<Type>,
    pub return_type: Option<Type>,
}

#[derive(Debug, Clone)]
pub struct SemanticModel {
    pub resolution: Resolution,
    pub symbol_types: HashMap<SymbolId, Type>,
    pub function_signatures: HashMap<SymbolId, FunctionSignature>,
}

impl SemanticModel {
    pub fn type_of_symbol(&self, symbol: SymbolId) -> Option<Type> {
        self.symbol_types.get(&symbol).copied()
    }

    pub fn function_signature(&self, symbol: SymbolId) -> Option<&FunctionSignature> {
        self.function_signatures.get(&symbol)
    }
}

fn record_symbol_type(
    resolution: &Resolution,
    symbol_types: &mut HashMap<SymbolId, Type>,
    declaration_span: Span,
    ty: Type,
) {
    if let Some(symbol) = resolution.declaration_at(declaration_span.start) {
        symbol_types.insert(symbol, ty);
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

#[derive(Debug, Clone, Copy)]
struct ReturnCandidate {
    ty: Type,
    span: Span,
    has_prior_error: bool,
}

// Resolver IDs are dense from zero; this sentinel exists only in postcondition scopes.
const RESULT_SYMBOL: SymbolId = SymbolId(usize::MAX);

fn expression_uses_invalid_local(
    expression: &Expr,
    invalid: &HashSet<SymbolId>,
    resolution: &Resolution,
) -> bool {
    match expression {
        Expr::Name(_, span) => resolution
            .reference_at(span.start)
            .is_some_and(|symbol| invalid.contains(&symbol)),
        Expr::Call { arguments, .. } => arguments
            .iter()
            .any(|argument| expression_uses_invalid_local(argument, invalid, resolution)),
        Expr::Unary { operand, .. } => expression_uses_invalid_local(operand, invalid, resolution),
        Expr::Binary { left, right, .. } => {
            expression_uses_invalid_local(left, invalid, resolution)
                || expression_uses_invalid_local(right, invalid, resolution)
        }
        Expr::Number(..) | Expr::String(..) | Expr::Bool(..) => false,
    }
}

fn collect_return_candidates(
    block: &Block,
    functions: &HashMap<SymbolId, FunctionInfo>,
    scope: &mut HashMap<SymbolId, Binding>,
    invalid_locals: &mut HashSet<SymbolId>,
    resolution: &Resolution,
    candidates: &mut Vec<ReturnCandidate>,
) {
    for statement in &block.statements {
        match statement {
            Statement::Let {
                value,
                type_name,
                mutable,
                span,
                ..
            } => {
                let mut scratch = Vec::new();
                let declared = type_name
                    .as_ref()
                    .map(|name| Type::from_name(name).unwrap_or(Type::Unknown));
                let inferred = analyze_expr_expected(
                    value,
                    functions,
                    scope,
                    resolution,
                    &mut scratch,
                    declared,
                );
                let ty = declared.unwrap_or(inferred);
                if let Some(symbol) = resolution.declaration_at(span.start) {
                    if !scratch.is_empty()
                        || declared == Some(Type::Unknown)
                        || (ty == Type::Unknown
                            && expression_uses_invalid_local(value, invalid_locals, resolution))
                    {
                        invalid_locals.insert(symbol);
                    }
                    scope.insert(
                        symbol,
                        Binding {
                            ty,
                            mutable: *mutable,
                        },
                    );
                }
            }
            Statement::Declare {
                type_name, span, ..
            } => {
                let ty = Type::from_name(type_name).unwrap_or(Type::Unknown);
                if let Some(symbol) = resolution.declaration_at(span.start) {
                    if ty == Type::Unknown {
                        invalid_locals.insert(symbol);
                    }
                    scope.insert(symbol, Binding { ty, mutable: true });
                }
            }
            Statement::Assign { .. } => {}
            Statement::Return { value, span } => {
                if let Some(value) = value {
                    let mut scratch = Vec::new();
                    let ty = analyze_expr(value, functions, scope, resolution, &mut scratch);
                    candidates.push(ReturnCandidate {
                        ty,
                        span: *span,
                        has_prior_error: !scratch.is_empty()
                            || expression_uses_invalid_local(value, invalid_locals, resolution),
                    });
                } else {
                    candidates.push(ReturnCandidate {
                        ty: Type::Unit,
                        span: *span,
                        has_prior_error: false,
                    });
                }
            }
            Statement::If {
                then_branch,
                else_if_branches,
                else_branch,
                ..
            } => {
                let mut branch_scope = scope.clone();
                let mut branch_invalid = invalid_locals.clone();
                collect_return_candidates(
                    then_branch,
                    functions,
                    &mut branch_scope,
                    &mut branch_invalid,
                    resolution,
                    candidates,
                );
                for (_, branch) in else_if_branches {
                    let mut branch_scope = scope.clone();
                    let mut branch_invalid = invalid_locals.clone();
                    collect_return_candidates(
                        branch,
                        functions,
                        &mut branch_scope,
                        &mut branch_invalid,
                        resolution,
                        candidates,
                    );
                }
                if let Some(branch) = else_branch {
                    let mut branch_scope = scope.clone();
                    let mut branch_invalid = invalid_locals.clone();
                    collect_return_candidates(
                        branch,
                        functions,
                        &mut branch_scope,
                        &mut branch_invalid,
                        resolution,
                        candidates,
                    );
                }
            }
            Statement::While { body, .. } => {
                let mut body_scope = scope.clone();
                let mut body_invalid = invalid_locals.clone();
                collect_return_candidates(
                    body,
                    functions,
                    &mut body_scope,
                    &mut body_invalid,
                    resolution,
                    candidates,
                );
            }
            Statement::Break { .. } | Statement::Continue { .. } => {}
        }
    }
}

fn function_return_candidates(
    function: &Function,
    function_symbol: SymbolId,
    functions: &HashMap<SymbolId, FunctionInfo>,
    resolution: &Resolution,
) -> Vec<ReturnCandidate> {
    let Some(info) = functions.get(&function_symbol) else {
        return Vec::new();
    };
    let mut scope = HashMap::new();
    let mut invalid_locals = HashSet::new();
    for (parameter, ty) in function.parameters.iter().zip(&info.parameters) {
        if let Some(symbol) = resolution.declaration_at(parameter.span.start) {
            scope.insert(
                symbol,
                Binding {
                    ty: *ty,
                    mutable: false,
                },
            );
            if *ty == Type::Unknown {
                invalid_locals.insert(symbol);
            }
        }
    }
    let mut candidates = Vec::new();
    collect_return_candidates(
        &function.body,
        functions,
        &mut scope,
        &mut invalid_locals,
        resolution,
        &mut candidates,
    );
    candidates
}

fn infer_unannotated_return_types(
    program: &Program,
    resolution: &Resolution,
    functions: &mut HashMap<SymbolId, FunctionInfo>,
) -> Vec<Diagnostic> {
    let unannotated = program
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Function(function) if function.return_type.is_none() => resolution
                .declaration_at(function.span.start)
                .map(|id| (id, function)),
            _ => None,
        })
        .collect::<Vec<_>>();

    let mut diagnostics = Vec::new();
    for _ in 0..=unannotated.len() {
        let mut changed = false;
        for (symbol, function) in &unannotated {
            if functions
                .get(symbol)
                .is_some_and(|info| info.return_type.is_some())
            {
                continue;
            }
            let candidates = function_return_candidates(function, *symbol, functions, resolution);
            if candidates.is_empty() {
                if let Some(info) = functions.get_mut(symbol) {
                    info.return_type = Some(Type::Unit);
                    changed = true;
                }
                continue;
            }
            let known = candidates
                .iter()
                .map(|candidate| candidate.ty)
                .filter(|ty| *ty != Type::Unknown)
                .collect::<Vec<_>>();
            if !known.is_empty() {
                let mut inference = InferenceTable::new();
                let result_type = match inference.try_fresh_variable() {
                    Ok(variable) => variable,
                    Err(error) => {
                        diagnostic(
                            &mut diagnostics,
                            format!("No se pudo reservar una variable de inferencia: {error}"),
                            function.span,
                        );
                        continue;
                    }
                };
                let compatible = known.iter().all(|ty| {
                    inference
                        .unify(&result_type, &TypeTerm::Concrete(*ty))
                        .is_ok()
                });
                if compatible
                    && let TypeTerm::Concrete(inferred_type) = inference.resolve(&result_type)
                    && let Some(info) = functions.get_mut(symbol)
                    && info.return_type != Some(inferred_type)
                {
                    info.return_type = Some(inferred_type);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }

    for (symbol, function) in unannotated {
        let candidates = function_return_candidates(function, symbol, functions, resolution);
        let inferred = functions.get(&symbol).and_then(|info| info.return_type);
        if let Some(expected) = inferred {
            for candidate in &candidates {
                if candidate.ty != Type::Unknown
                    && candidate.ty != expected
                    && !candidate.has_prior_error
                {
                    diagnostic(
                        &mut diagnostics,
                        format!(
                            "La función '{}' devuelve tipos incompatibles: se esperaba {} y se recibió {}",
                            function.name,
                            expected.name(),
                            candidate.ty.name()
                        ),
                        candidate.span,
                    );
                }
            }
            if let Some(candidate) = candidates
                .iter()
                .find(|candidate| candidate.ty == Type::Unknown && !candidate.has_prior_error)
            {
                diagnostic(
                    &mut diagnostics,
                    format!(
                        "No se pudo inferir el tipo de retorno de '{}'; declara un tipo explícito para resolver la dependencia recursiva",
                        function.name
                    ),
                    candidate.span,
                );
            }
            continue;
        }

        let mut known = candidates
            .iter()
            .filter(|candidate| candidate.ty != Type::Unknown)
            .map(|candidate| candidate.ty);
        let first = known.next();
        let has_conflict = first.is_some_and(|first| known.any(|ty| ty != first));
        if let Some(expected) = first.filter(|_| has_conflict) {
            for candidate in &candidates {
                if candidate.ty != Type::Unknown
                    && candidate.ty != expected
                    && !candidate.has_prior_error
                {
                    diagnostic(
                        &mut diagnostics,
                        format!(
                            "La función '{}' devuelve tipos incompatibles: se esperaba {} y se recibió {}",
                            function.name,
                            expected.name(),
                            candidate.ty.name()
                        ),
                        candidate.span,
                    );
                }
            }
        } else if let Some(candidate) = candidates
            .iter()
            .find(|candidate| candidate.ty == Type::Unknown && !candidate.has_prior_error)
        {
            diagnostic(
                &mut diagnostics,
                format!(
                    "No se pudo inferir el tipo de retorno de '{}'; declara un tipo explícito",
                    function.name
                ),
                candidate.span,
            );
        }
    }
    diagnostics
}

pub(crate) fn inferred_return_types(
    program: &Program,
    resolution: &Resolution,
) -> HashMap<SymbolId, Option<Type>> {
    let mut functions = HashMap::new();
    for item in &program.items {
        if let Item::Function(function) = item
            && let Some(symbol) = resolution.declaration_at(function.span.start)
        {
            functions.entry(symbol).or_insert_with(|| FunctionInfo {
                parameters: function
                    .parameters
                    .iter()
                    .map(|parameter| Type::from_name(&parameter.type_name).unwrap_or(Type::Unknown))
                    .collect(),
                return_type: function.return_type.as_deref().and_then(Type::from_name),
                span: function.span,
            });
        }
    }
    let _ = infer_unannotated_return_types(program, resolution, &mut functions);
    functions
        .into_iter()
        .map(|(symbol, info)| (symbol, info.return_type))
        .collect()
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
                if name == "Decimal" {
                    format!(
                        "El tipo decimal '{name}' requiere un ADR de representación y precisión antes de poder usarse en {context}"
                    )
                } else {
                    format!("Tipo no reconocido '{name}' en {context}")
                },
                span,
            );
            Type::Unknown
        }
    }
}

pub fn analyze(program: &Program) -> Vec<Diagnostic> {
    let resolution = crate::symbols::resolve(program);
    analyze_with_resolution(program, &resolution)
}

/// Run semantic, effect and initialization checks with a shared name resolution.
pub fn analyze_with_resolution(program: &Program, resolution: &Resolution) -> Vec<Diagnostic> {
    analyze_with_results(program, resolution).1
}

/// Analyze a program and publish type metadata keyed by the resolver's stable SymbolIds.
pub fn analyze_with_results(
    program: &Program,
    resolution: &Resolution,
) -> (SemanticModel, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let mut symbol_types = HashMap::new();
    let mut function_signatures = HashMap::new();
    let mut functions = HashMap::<SymbolId, FunctionInfo>::new();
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
                let Some(symbol) = resolution.declaration_at(function.span.start) else {
                    diagnostic(
                        &mut diagnostics,
                        format!("Función duplicada o sin SymbolId: '{}'", function.name),
                        function.span,
                    );
                    continue;
                };
                if let Some(previous) = functions.get(&symbol) {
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
                        symbol,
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

    diagnostics.extend(infer_unannotated_return_types(
        program,
        resolution,
        &mut functions,
    ));

    for item in &program.items {
        if let Item::Function(function) = item
            && let Some(symbol) = resolution.declaration_at(function.span.start)
            && let Some(info) = functions.get(&symbol)
        {
            function_signatures.insert(
                symbol,
                FunctionSignature {
                    parameters: info.parameters.clone(),
                    return_type: info.return_type,
                },
            );
        }
    }

    for item in &program.items {
        match item {
            Item::Function(function) => analyze_function(
                function,
                &functions,
                resolution,
                &mut symbol_types,
                &mut diagnostics,
            ),
            Item::Principal(block) => analyze_block(
                block,
                &functions,
                resolution,
                &mut symbol_types,
                &mut diagnostics,
            ),
        }
    }

    diagnostics.extend(crate::effects::analyze_with_resolution(program, resolution));
    let interval_analyses = crate::interval::analyze_program(program, resolution);
    diagnostics.extend(
        crate::dataflow::check_definite_initialization_with_intervals(
            program,
            resolution,
            &interval_analyses,
        ),
    );
    for diagnostic in crate::interval::check_division_by_zero_with_analyses(
        program,
        resolution,
        &interval_analyses,
    ) {
        if !diagnostics
            .iter()
            .any(|existing| existing.span == diagnostic.span)
        {
            diagnostics.push(diagnostic);
        }
    }
    for diagnostic in
        crate::interval::check_unreachable_blocks_with_analyses(program, &interval_analyses)
    {
        if !diagnostics
            .iter()
            .any(|existing| existing.span == diagnostic.span)
        {
            diagnostics.push(diagnostic);
        }
    }

    (
        SemanticModel {
            resolution: resolution.clone(),
            symbol_types,
            function_signatures,
        },
        diagnostics,
    )
}

fn analyze_function(
    function: &Function,
    functions: &HashMap<SymbolId, FunctionInfo>,
    resolution: &Resolution,
    symbol_types: &mut HashMap<SymbolId, Type>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut scope = HashMap::new();
    for parameter in &function.parameters {
        let ty = Type::from_name(&parameter.type_name).unwrap_or(Type::Unknown);
        if let Some(symbol) = resolution.declaration_at(parameter.span.start) {
            scope.insert(symbol, Binding { ty, mutable: false });
            record_symbol_type(resolution, symbol_types, parameter.span, ty);
        } else {
            diagnostic(
                diagnostics,
                format!("Parámetro duplicado o sin SymbolId: '{}'", parameter.name),
                parameter.span,
            );
        }
    }

    let function_symbol = resolution.declaration_at(function.span.start);
    let expected_return = function_symbol
        .and_then(|symbol| functions.get(&symbol))
        .and_then(|info| info.return_type);

    for contract in &function.preconditions {
        let actual = analyze_expr(contract, functions, &scope, resolution, diagnostics);
        if actual != Type::Bool && actual != Type::Unknown {
            diagnostic(
                diagnostics,
                "La cláusula 'requiere' debe producir Booleano",
                contract.span(),
            );
        }
    }

    let mut postcondition_scope = scope.clone();
    if !function.postconditions.is_empty()
        && function
            .parameters
            .iter()
            .any(|parameter| parameter.name == "resultado")
    {
        diagnostic(
            diagnostics,
            "El parámetro 'resultado' está reservado cuando se usa en 'garantiza'",
            function.span,
        );
    }
    postcondition_scope.insert(
        RESULT_SYMBOL,
        Binding {
            ty: expected_return.unwrap_or(Type::Unit),
            mutable: false,
        },
    );
    for contract in &function.postconditions {
        let actual = analyze_expr(
            contract,
            functions,
            &postcondition_scope,
            resolution,
            diagnostics,
        );
        if actual != Type::Bool && actual != Type::Unknown {
            diagnostic(
                diagnostics,
                "La cláusula 'garantiza' debe producir Booleano",
                contract.span(),
            );
        }
    }

    let declared_here = scope.keys().copied().collect();
    let falls_through = analyze_statements(
        &function.body,
        functions,
        &mut scope,
        expected_return,
        true,
        0,
        declared_here,
        resolution,
        symbol_types,
        diagnostics,
    );

    if let Some(expected_return) = expected_return.filter(|ty| *ty != Type::Unit)
        && falls_through.contains(Flow::FALLS)
    {
        diagnostic(
            diagnostics,
            format!(
                "La función '{}' declara retorno {}, pero existe una ruta sin retornar un valor",
                function.name,
                expected_return.name()
            ),
            function.body.span,
        );
    }
}

fn analyze_block(
    block: &Block,
    functions: &HashMap<SymbolId, FunctionInfo>,
    resolution: &Resolution,
    symbol_types: &mut HashMap<SymbolId, Type>,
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
        resolution,
        symbol_types,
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

#[allow(clippy::too_many_arguments)] // explicit semantic environment and flow context
fn analyze_statements(
    block: &Block,
    functions: &HashMap<SymbolId, FunctionInfo>,
    scope: &mut HashMap<SymbolId, Binding>,
    expected_return: Option<Type>,
    allow_return: bool,
    loop_depth: usize,
    mut declared_here: HashSet<SymbolId>,
    resolution: &Resolution,
    symbol_types: &mut HashMap<SymbolId, Type>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Flow {
    let mut outcomes = Flow(0);
    let mut reachable = true;
    let mut unreachable_scope: Option<HashMap<SymbolId, Binding>> = None;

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
                let inferred = analyze_expr_expected(
                    value,
                    functions,
                    active_scope,
                    resolution,
                    diagnostics,
                    declared,
                );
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
                if let Some(symbol) = resolution.declaration_at(span.start) {
                    if declared_here.insert(symbol) {
                        active_scope.insert(
                            symbol,
                            Binding {
                                ty,
                                mutable: *mutable,
                            },
                        );
                        record_symbol_type(resolution, symbol_types, *span, ty);
                    }
                } else {
                    diagnostic(
                        diagnostics,
                        format!("Variable duplicada o declaración local sin SymbolId: '{name}'"),
                        *span,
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
                if let Some(symbol) = resolution.declaration_at(span.start) {
                    if declared_here.insert(symbol) {
                        active_scope.insert(symbol, Binding { ty, mutable: true });
                        record_symbol_type(resolution, symbol_types, *span, ty);
                    }
                } else {
                    diagnostic(
                        diagnostics,
                        format!("Variable duplicada o declaración local sin SymbolId: '{name}'"),
                        *span,
                    );
                }
                Flow::FALLS
            }
            Statement::Assign { name, value, span } => {
                let target = resolution.reference_at(span.start);
                let expected =
                    target.and_then(|symbol| active_scope.get(&symbol).map(|binding| binding.ty));
                let actual = analyze_expr_expected(
                    value,
                    functions,
                    active_scope,
                    resolution,
                    diagnostics,
                    expected,
                );
                match target.and_then(|symbol| active_scope.get(&symbol)) {
                    None => diagnostic(
                        diagnostics,
                        format!(
                            "Asignación a variable no definida '{name}' o referencia sin SymbolId"
                        ),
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
                    if let Some(value) = value {
                        analyze_expr(value, functions, active_scope, resolution, diagnostics);
                    }
                    diagnostic(
                        diagnostics,
                        "'retornar' solo puede utilizarse dentro de una función",
                        *span,
                    );
                    Flow::FALLS
                } else {
                    if value.is_none() && expected_return.is_some_and(|ty| ty != Type::Unit) {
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
                            resolution,
                            diagnostics,
                            expected_return,
                        );
                        if let Some(expected) = expected_return
                            && actual != Type::Unknown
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
                    let ty = analyze_expr(
                        branch_condition,
                        functions,
                        active_scope,
                        resolution,
                        diagnostics,
                    );
                    if ty != Type::Unknown && ty != Type::Bool {
                        diagnostic(
                            diagnostics,
                            format!("La condición de '{label}' debe ser de tipo Booleano"),
                            branch_condition.span(),
                        );
                    }
                    let constant = constant_boolean(branch_condition);
                    let mut branch_scope = active_scope.clone();
                    let flow = analyze_statements(
                        branch,
                        functions,
                        &mut branch_scope,
                        expected_return,
                        allow_return,
                        loop_depth,
                        HashSet::new(),
                        resolution,
                        symbol_types,
                        diagnostics,
                    );
                    if possible && constant != Some(false) {
                        branch_flows = branch_flows.union(flow);
                    }
                    if constant == Some(true) {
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
                        resolution,
                        symbol_types,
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
                let ty = analyze_expr(condition, functions, active_scope, resolution, diagnostics);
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
                    resolution,
                    symbol_types,
                    diagnostics,
                );
                match constant_boolean(condition) {
                    Some(false) => Flow::FALLS,
                    Some(true) => {
                        let mut result = Flow(0);
                        if body_flow.contains(Flow::RETURNS) {
                            result = result.union(Flow::RETURNS);
                        }
                        if body_flow.contains(Flow::BREAKS) {
                            result = result.union(Flow::FALLS);
                        }
                        result
                    }
                    None => {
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
        "/" | "//" => left.checked_div(right).map(ConstValue::UInt),
        "%" => left.checked_rem(right).map(ConstValue::UInt),
        "**" => u32::try_from(right)
            .ok()
            .and_then(|power| left.checked_pow(power))
            .map(ConstValue::UInt),
        "&" => Some(ConstValue::UInt(left & right)),
        "|" => Some(ConstValue::UInt(left | right)),
        "^" => Some(ConstValue::UInt(left ^ right)),
        "<<" => u32::try_from(right)
            .ok()
            .filter(|shift| *shift < 128)
            .and_then(|shift| {
                let shifted = left.checked_shl(shift)?;
                (shifted >> shift == left).then_some(ConstValue::UInt(shifted))
            }),
        ">>" => u32::try_from(right)
            .ok()
            .filter(|shift| *shift < 128)
            .map(|shift| ConstValue::UInt(left >> shift)),
        _ => None,
    }
}

pub(crate) fn constant_boolean(expr: &Expr) -> Option<bool> {
    if let Expr::Binary {
        left,
        operator,
        right,
        ..
    } = expr
        && let (Expr::Name(left, _), Expr::Name(right, _)) = (&**left, &**right)
        && left == right
    {
        return match operator.as_str() {
            "==" | "<=" | ">=" => Some(true),
            "!=" | "<" | ">" => Some(false),
            _ => None,
        };
    }
    match eval_constant(expr)? {
        ConstValue::Bool(value) => Some(value),
        _ => None,
    }
}

fn constant_integer_literal(expression: &Expr) -> Option<i128> {
    match expression {
        Expr::Number(value, _) => {
            i128::try_from(crate::numeric::parse_integer_literal(value)?).ok()
        }
        Expr::Unary {
            operator, operand, ..
        } if operator == "-" => constant_integer_literal(operand)?.checked_neg(),
        _ => None,
    }
}

fn constant_real_literal(expression: &Expr) -> Option<f64> {
    match expression {
        Expr::Number(value, _) => crate::numeric::parse_float_literal(value),
        Expr::Unary {
            operator, operand, ..
        } if operator == "-" => constant_real_literal(operand).map(|value| -value),
        _ => None,
    }
}

fn parse_u128_literal(value: &str) -> Option<u128> {
    crate::numeric::parse_integer_literal(value)
}

fn eval_constant(expr: &Expr) -> Option<ConstValue> {
    match expr {
        Expr::Number(value, _) => parse_u128_literal(value).map(|number| {
            if number <= i128::MAX as u128 {
                ConstValue::Int(number as i128)
            } else {
                ConstValue::UInt(number)
            }
        }),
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
                (ConstValue::Int(a), "//", ConstValue::Int(b)) => {
                    a.checked_div_euclid(b).map(ConstValue::Int)
                }
                (ConstValue::Int(a), "**", ConstValue::Int(b)) => u32::try_from(b)
                    .ok()
                    .and_then(|power| a.checked_pow(power))
                    .map(ConstValue::Int),
                (ConstValue::Int(a), "&", ConstValue::Int(b)) => Some(ConstValue::Int(a & b)),
                (ConstValue::Int(a), "|", ConstValue::Int(b)) => Some(ConstValue::Int(a | b)),
                (ConstValue::Int(a), "^", ConstValue::Int(b)) => Some(ConstValue::Int(a ^ b)),
                (ConstValue::Int(a), "<<", ConstValue::Int(b)) => u32::try_from(b)
                    .ok()
                    .filter(|shift| *shift < 128)
                    .and_then(|shift| {
                        let shifted = a.checked_shl(shift)?;
                        (shifted >> shift == a).then_some(ConstValue::Int(shifted))
                    }),
                (ConstValue::Int(a), ">>", ConstValue::Int(b)) => u32::try_from(b)
                    .ok()
                    .filter(|shift| *shift < 128)
                    .map(|shift| ConstValue::Int(a >> shift)),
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
                (ConstValue::UInt(a), "//", ConstValue::UInt(b)) => {
                    a.checked_div(b).map(ConstValue::UInt)
                }
                (ConstValue::UInt(a), "**", ConstValue::UInt(b)) => u32::try_from(b)
                    .ok()
                    .and_then(|power| a.checked_pow(power))
                    .map(ConstValue::UInt),
                (ConstValue::UInt(a), "&", ConstValue::UInt(b)) => Some(ConstValue::UInt(a & b)),
                (ConstValue::UInt(a), "|", ConstValue::UInt(b)) => Some(ConstValue::UInt(a | b)),
                (ConstValue::UInt(a), "^", ConstValue::UInt(b)) => Some(ConstValue::UInt(a ^ b)),
                (ConstValue::UInt(a), "<<", ConstValue::UInt(b)) => u32::try_from(b)
                    .ok()
                    .filter(|shift| *shift < 128)
                    .and_then(|shift| {
                        let shifted = a.checked_shl(shift)?;
                        (shifted >> shift == a).then_some(ConstValue::UInt(shifted))
                    }),
                (ConstValue::UInt(a), ">>", ConstValue::UInt(b)) => u32::try_from(b)
                    .ok()
                    .filter(|shift| *shift < 128)
                    .map(|shift| ConstValue::UInt(a >> shift)),
                (ConstValue::UInt(a), "%", ConstValue::UInt(b)) => {
                    a.checked_rem(b).map(ConstValue::UInt)
                }
                (ConstValue::Int(a), op, ConstValue::UInt(b))
                    if a >= 0
                        && matches!(
                            op,
                            "+" | "-"
                                | "*"
                                | "/"
                                | "//"
                                | "%"
                                | "**"
                                | "&"
                                | "|"
                                | "^"
                                | "<<"
                                | ">>"
                        ) =>
                {
                    eval_unsigned_arithmetic(a as u128, op, b)
                }
                (ConstValue::UInt(a), op, ConstValue::Int(b))
                    if b >= 0
                        && matches!(
                            op,
                            "+" | "-"
                                | "*"
                                | "/"
                                | "//"
                                | "%"
                                | "**"
                                | "&"
                                | "|"
                                | "^"
                                | "<<"
                                | ">>"
                        ) =>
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
                (ConstValue::String(a), "+", ConstValue::String(b)) => {
                    let length = a.len().checked_add(b.len())?;
                    if length > 1_048_576 {
                        return None;
                    }
                    let mut value = String::with_capacity(length);
                    value.push_str(&a);
                    value.push_str(&b);
                    Some(ConstValue::String(value))
                }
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

#[allow(clippy::items_after_test_module)]
#[cfg(test)]
mod semantic_model_tests {
    use super::{Type, analyze_with_results};
    use crate::program::{Item, Statement};
    use crate::symbols::resolve;

    #[test]
    fn unannotated_function_rejects_conflicting_return_types_even_after_first_inference() {
        let source = "funcion elegir(condicion: Booleano):\n    si condicion:\n        retornar 1\n    sino:\n        retornar verdadero\n";
        let (program, parse_diagnostics) = crate::program::parse_program(source);
        assert!(parse_diagnostics.is_empty(), "{parse_diagnostics:#?}");
        let resolution = resolve(&program);
        assert!(resolution.diagnostics.is_empty(), "{:#?}", resolution.diagnostics);
        let (_, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("devuelve tipos incompatibles")),
            "expected conflicting inferred return types, got {diagnostics:#?}"
        );
    }

    #[test]
    fn unannotated_function_infers_a_consistent_return_type() {
        let source = "funcion elegir(condicion: Booleano):\n    si condicion:\n        retornar 1\n    sino:\n        retornar 2\n";
        let (program, parse_diagnostics) = crate::program::parse_program(source);
        assert!(parse_diagnostics.is_empty(), "{parse_diagnostics:#?}");
        let resolution = resolve(&program);
        assert!(resolution.diagnostics.is_empty(), "{:#?}", resolution.diagnostics);
        let (model, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let signature = model
            .function_signatures
            .values()
            .next()
            .expect("inferred function signature");
        assert!(signature.return_type.is_some());
    }

    #[test]
    fn semantic_model_publishes_types_by_resolved_symbol_id() {
        let source = "funcion doble(x: Entero64) -> Entero64:\n    let producto = x * 2\n    retornar producto\n\nprincipal:\n    let z = doble(3)\n";
        let (program, parse_diagnostics) = crate::program::parse_program(source);
        assert!(parse_diagnostics.is_empty(), "{parse_diagnostics:#?}");

        let resolution = resolve(&program);
        let (model, diagnostics) = analyze_with_results(&program, &resolution);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");

        let Item::Function(function) = &program.items[0] else {
            panic!("expected function declaration");
        };
        let function_id = resolution
            .declaration_at(function.span.start)
            .expect("function SymbolId");
        let signature = model
            .function_signature(function_id)
            .expect("function signature");
        let integer = Type::Integer {
            bits: 64,
            signed: true,
        };
        assert_eq!(signature.parameters, vec![integer]);
        assert_eq!(signature.return_type, Some(integer));

        let parameter_id = resolution
            .declaration_at(function.parameters[0].span.start)
            .expect("parameter SymbolId");
        assert_eq!(model.type_of_symbol(parameter_id), Some(integer));

        let Statement::Let {
            span: local_span, ..
        } = &function.body.statements[0]
        else {
            panic!("expected local declaration");
        };
        let local_id = resolution
            .declaration_at(local_span.start)
            .expect("local SymbolId");
        assert_eq!(model.type_of_symbol(local_id), Some(integer));

        let Item::Principal(principal) = &program.items[1] else {
            panic!("expected principal block");
        };
        let Statement::Let {
            span: principal_span,
            ..
        } = &principal.statements[0]
        else {
            panic!("expected principal local declaration");
        };
        let principal_id = resolution
            .declaration_at(principal_span.start)
            .expect("principal local SymbolId");
        assert_eq!(model.type_of_symbol(principal_id), Some(integer));

        let hir = crate::hir::lower_program_with_semantic_model(&program, &model)
            .expect("HIR must agree with semantic type results");
        assert_eq!(hir.functions.len(), 1);
        assert!(hir.principal.is_some());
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
    #[test]
    fn evaluates_radix_literals_and_extended_integer_operators() {
        assert_eq!(eval_constant(&number("0xff")), Some(ConstValue::Int(255)));
        assert_eq!(eval_constant(&number("0b1010")), Some(ConstValue::Int(10)));
        assert_eq!(
            eval_constant(&number("1_000")),
            Some(ConstValue::Int(1_000))
        );
        assert_eq!(
            eval_constant(&binary(unary("-", number("3")), "//", number("2"))),
            Some(ConstValue::Int(-2))
        );
        assert_eq!(
            eval_constant(&binary(number("2"), "**", number("10"))),
            Some(ConstValue::Int(1_024))
        );
        assert_eq!(
            eval_constant(&binary(number("12"), "&", number("10"))),
            Some(ConstValue::Int(8))
        );
        assert_eq!(
            eval_constant(&binary(number("3"), "<<", number("4"))),
            Some(ConstValue::Int(48))
        );
        assert_eq!(
            eval_constant(&binary(number("48"), ">>", number("4"))),
            Some(ConstValue::Int(3))
        );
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

    if !matches!(
        operator.as_str(),
        "+" | "-" | "*" | "/" | "//" | "%" | "**" | "&" | "|" | "^" | "<<" | ">>"
    ) || eval_constant(left).is_none()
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

fn is_contextual_integer_expr(expression: &Expr) -> bool {
    match expression {
        Expr::Number(..) => true,
        Expr::Unary {
            operator, operand, ..
        } if operator == "-" => is_contextual_integer_expr(operand),
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } if matches!(
            operator.as_str(),
            "+" | "-" | "*" | "/" | "//" | "%" | "**" | "&" | "|" | "^" | "<<" | ">>"
        ) =>
        {
            is_contextual_integer_expr(left) && is_contextual_integer_expr(right)
        }
        _ => false,
    }
}

fn analyze_expr(
    expr: &Expr,
    functions: &HashMap<SymbolId, FunctionInfo>,
    scope: &HashMap<SymbolId, Binding>,
    resolution: &Resolution,
    diagnostics: &mut Vec<Diagnostic>,
) -> Type {
    analyze_expr_expected(expr, functions, scope, resolution, diagnostics, None)
}

fn analyze_expr_expected(
    expr: &Expr,
    functions: &HashMap<SymbolId, FunctionInfo>,
    scope: &HashMap<SymbolId, Binding>,
    resolution: &Resolution,
    diagnostics: &mut Vec<Diagnostic>,
    expected: Option<Type>,
) -> Type {
    match expr {
        Expr::Number(value, span) => {
            if let Some(decimal_type) = crate::numeric::parse_decimal_literal(value) {
                let ty = Type::Numeric(decimal_type);
                if expected.is_some_and(|expected| expected != ty) {
                    diagnostic(
                        diagnostics,
                        format!(
                            "El literal decimal '{value}' tiene tipo {}; use una conversión explícita",
                            ty.name()
                        ),
                        *span,
                    );
                    return Type::Unknown;
                }
                return ty;
            }
            if value.contains('.') || value.contains('e') || value.contains('E') {
                let target = match expected {
                    None => crate::numeric::NumericType::F64,
                    Some(ty) => match ty.numeric_type() {
                        Some(crate::numeric::NumericType::F32) => crate::numeric::NumericType::F32,
                        Some(crate::numeric::NumericType::F64) => crate::numeric::NumericType::F64,
                        _ => {
                            diagnostic(
                                diagnostics,
                                format!(
                                    "El literal real '{value}' requiere un destino Real32 o Real64"
                                ),
                                *span,
                            );
                            return Type::Unknown;
                        }
                    },
                };
                let Some(parsed) = crate::numeric::parse_float_literal(value) else {
                    diagnostic(
                        diagnostics,
                        format!("Literal real no finito o inválido: '{value}'"),
                        *span,
                    );
                    return Type::Unknown;
                };
                if target == crate::numeric::NumericType::F32 && !(parsed as f32).is_finite() {
                    diagnostic(
                        diagnostics,
                        format!("Literal real fuera del rango de Real32: '{value}'"),
                        *span,
                    );
                    return Type::Unknown;
                }
                return Type::Numeric(target);
            }
            if !crate::numeric::is_valid_integer_literal(value) {
                diagnostic(
                    diagnostics,
                    format!("Literal entero inválido: '{value}'"),
                    *span,
                );
                return Type::Unknown;
            }
            let magnitude = parse_u128_literal(value);
            let wants_big_integer =
                expected == Some(Type::Numeric(crate::numeric::NumericType::BigInt));
            if wants_big_integer {
                return Type::Numeric(crate::numeric::NumericType::BigInt);
            }
            let ty = expected
                .filter(|ty| ty.is_integer())
                .unwrap_or(Type::Integer {
                    bits: 64,
                    signed: true,
                });
            match magnitude {
                Some(magnitude) if magnitude <= ty.integer_range().unwrap().1 => ty,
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
        Expr::String(..) => Type::Text,
        Expr::Bool(..) => Type::Bool,

        Expr::Name(name, span) => {
            let symbol = resolution.reference_at(span.start).or_else(|| {
                (name == "resultado" && scope.contains_key(&RESULT_SYMBOL)).then_some(RESULT_SYMBOL)
            });
            match symbol.and_then(|symbol| scope.get(&symbol)) {
                Some(binding) => binding.ty,
                None => {
                    diagnostic(
                        diagnostics,
                        format!("Nombre no definido '{name}' o referencia sin SymbolId"),
                        *span,
                    );
                    Type::Unknown
                }
            }
        }

        Expr::Unary {
            operator,
            operand,
            span,
        } => {
            if operator == "-" {
                if let Expr::Number(value, _) = operand.as_ref()
                    && let Some(decimal_type) = crate::numeric::parse_decimal_literal(value)
                {
                    let ty = Type::Numeric(decimal_type);
                    if expected.is_some_and(|expected| expected != ty) {
                        diagnostic(
                            diagnostics,
                            format!(
                                "El literal decimal negativo '-{value}' tiene tipo {}; use una conversión explícita",
                                ty.name()
                            ),
                            *span,
                        );
                        return Type::Unknown;
                    }
                    return ty;
                }
                if let Expr::Number(value, _) = operand.as_ref()
                    && (value.contains('.') || value.contains('e') || value.contains('E'))
                {
                    let target = match expected {
                        None => crate::numeric::NumericType::F64,
                        Some(ty) => match ty.numeric_type() {
                            Some(crate::numeric::NumericType::F32) => {
                                crate::numeric::NumericType::F32
                            }
                            Some(crate::numeric::NumericType::F64) => {
                                crate::numeric::NumericType::F64
                            }
                            _ => {
                                diagnostic(
                                    diagnostics,
                                    format!(
                                        "El literal real negativo '-{value}' requiere Real32 o Real64"
                                    ),
                                    *span,
                                );
                                return Type::Unknown;
                            }
                        },
                    };
                    let Some(parsed) = crate::numeric::parse_float_literal(value) else {
                        diagnostic(
                            diagnostics,
                            format!("Literal real negativo inválido: '-{value}'"),
                            *span,
                        );
                        return Type::Unknown;
                    };
                    if target == crate::numeric::NumericType::F32 && !(parsed as f32).is_finite() {
                        diagnostic(
                            diagnostics,
                            format!("Literal real fuera del rango de Real32: '-{value}'"),
                            *span,
                        );
                        return Type::Unknown;
                    }
                    return Type::Numeric(target);
                }

                if expected
                    == Some(Type::Integer {
                        bits: 128,
                        signed: false,
                    })
                    && let Expr::Number(value, _) = operand.as_ref()
                {
                    if parse_u128_literal(value).is_some_and(|magnitude| magnitude == 0) {
                        return Type::Integer {
                            bits: 128,
                            signed: false,
                        };
                    }
                    diagnostic(
                        diagnostics,
                        format!("Literal entero fuera del rango de Natural: '-{value}'"),
                        *span,
                    );
                    return Type::Unknown;
                }
                if let Expr::Number(value, _) = operand.as_ref() {
                    let wants_big_integer =
                        expected == Some(Type::Numeric(crate::numeric::NumericType::BigInt));
                    if crate::numeric::is_valid_integer_literal(value) && wants_big_integer {
                        return Type::Numeric(crate::numeric::NumericType::BigInt);
                    }
                }
                if let Expr::Number(value, _) = operand.as_ref() {
                    let required =
                        expected
                            .filter(|ty| ty.is_signed_integer())
                            .unwrap_or(Type::Integer {
                                bits: 64,
                                signed: true,
                            });
                    match parse_u128_literal(value) {
                        Some(magnitude) => {
                            let minimum = required.integer_range().map(|range| range.0);
                            if minimum.is_some_and(|minimum| magnitude <= minimum.unsigned_abs()) {
                                validate_constant_integer_negation(
                                    expr,
                                    required,
                                    diagnostics,
                                    *span,
                                );
                                return required;
                            }
                            diagnostic(
                                diagnostics,
                                format!(
                                    "Literal entero fuera del rango de {}: '-{value}'",
                                    required.name()
                                ),
                                *span,
                            );
                            return Type::Unknown;
                        }
                        None => {
                            diagnostic(diagnostics, "Literal negativo inválido", *span);
                            return Type::Unknown;
                        }
                    }
                }

                let expected_numeric = expected.filter(|ty| {
                    ty.numeric_type()
                        .is_some_and(crate::numeric::NumericType::supports_negation)
                });
                let actual = if let Some(required) = expected_numeric {
                    analyze_expr_expected(
                        operand,
                        functions,
                        scope,
                        resolution,
                        diagnostics,
                        Some(required),
                    )
                } else {
                    analyze_expr(operand, functions, scope, resolution, diagnostics)
                };
                if actual == Type::Unknown {
                    return Type::Unknown;
                }
                let supports_negation = actual
                    .numeric_type()
                    .is_some_and(crate::numeric::NumericType::supports_negation);
                if !supports_negation || expected_numeric.is_some_and(|required| actual != required)
                {
                    diagnostic(
                        diagnostics,
                        format!("Operador '-' incompatible con {}", actual.name()),
                        *span,
                    );
                    return Type::Unknown;
                }
                if actual.is_integer() {
                    validate_constant_integer_negation(expr, actual, diagnostics, *span);
                }
                return actual;
            }

            if operator == "!" {
                let actual = analyze_expr_expected(
                    operand,
                    functions,
                    scope,
                    resolution,
                    diagnostics,
                    Some(Type::Bool),
                );
                if actual == Type::Unknown {
                    return Type::Unknown;
                }
                if actual != Type::Bool {
                    diagnostic(
                        diagnostics,
                        format!("Operador '!' incompatible con {}", actual.name()),
                        *span,
                    );
                    return Type::Unknown;
                }
                return Type::Bool;
            }

            diagnostic(
                diagnostics,
                format!("Operador unario no soportado '{operator}'"),
                *span,
            );
            Type::Unknown
        }

        Expr::Binary {
            left,
            operator,
            right,
            span,
        } => {
            let arithmetic = matches!(
                operator.as_str(),
                "+" | "-" | "*" | "/" | "//" | "%" | "**" | "&" | "|" | "^" | "<<" | ">>"
            );
            let logical = matches!(operator.as_str(), "y" | "o");
            let contextual = if arithmetic {
                expected.filter(|ty| ty.is_integer())
            } else {
                None
            };

            // A literal-only left operand must inherit the type of a non-literal
            // right operand (e.g. 1 < edad where edad: Entero32).
            let (left_type, right_type) = if contextual.is_none()
                && is_contextual_integer_expr(left)
                && !is_contextual_integer_expr(right)
            {
                let right_type = analyze_expr_expected(
                    right,
                    functions,
                    scope,
                    resolution,
                    diagnostics,
                    if logical { Some(Type::Bool) } else { None },
                );
                let left_type = analyze_expr_expected(
                    left,
                    functions,
                    scope,
                    resolution,
                    diagnostics,
                    right_type.is_integer().then_some(right_type),
                );
                (left_type, right_type)
            } else {
                let left_expected = if logical {
                    Some(Type::Bool)
                } else {
                    contextual
                };
                let left_type = analyze_expr_expected(
                    left,
                    functions,
                    scope,
                    resolution,
                    diagnostics,
                    left_expected,
                );
                let right_expected = if logical {
                    Some(Type::Bool)
                } else if left_type != Type::Unknown {
                    Some(left_type)
                } else {
                    contextual
                };
                let right_type = analyze_expr_expected(
                    right,
                    functions,
                    scope,
                    resolution,
                    diagnostics,
                    right_expected,
                );
                (left_type, right_type)
            };

            if left_type == Type::Unknown || right_type == Type::Unknown {
                return Type::Unknown;
            }

            match operator.as_str() {
                "+" if left_type == Type::Text && right_type == Type::Text => Type::Text,
                "+" | "-" | "*" | "/" | "//" | "%" | "**" => {
                    let promoted = left_type
                        .numeric_type()
                        .zip(right_type.numeric_type())
                        .filter(|(left, right)| {
                            left.supports_arithmetic() && right.supports_arithmetic()
                        })
                        .and_then(|(left, right)| left.promote(right).ok())
                        .filter(|promoted| promoted.supports_binary_operator(operator));
                    if let Some(promoted) = promoted {
                        let result_type = Type::from_numeric_type(promoted);
                        if result_type.is_integer() {
                            validate_constant_integer_arithmetic(
                                expr,
                                result_type,
                                diagnostics,
                                *span,
                            );
                        }
                        result_type
                    } else {
                        diagnostic(
                            diagnostics,
                            format!(
                                "El operador '{operator}' no está soportado para {} y {}",
                                left_type.name(),
                                right_type.name()
                            ),
                            *span,
                        );
                        Type::Unknown
                    }
                }
                "&" | "|" | "^" | "<<" | ">>" => {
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
                    let compatible = left_type == right_type
                        || left_type
                            .numeric_type()
                            .zip(right_type.numeric_type())
                            .is_some_and(|(left, right)| left.promote(right).is_ok());
                    if compatible {
                        Type::Bool
                    } else {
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
                    }
                }
                "<" | "<=" | ">" | ">=" => {
                    let compatible = left_type
                        .numeric_type()
                        .zip(right_type.numeric_type())
                        .is_some_and(|(left, right)| {
                            left.supports_ordering()
                                && right.supports_ordering()
                                && left.promote(right).is_ok()
                        });
                    if compatible {
                        Type::Bool
                    } else {
                        diagnostic(
                            diagnostics,
                            format!(
                                "La comparación '{operator}' requiere tipos numéricos ordenables y promoción segura"
                            ),
                            *span,
                        );
                        Type::Unknown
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
            if let Expr::Name(name, _) = callee.as_ref()
                && name == "finito"
            {
                if arguments.len() != 1 {
                    diagnostic(
                        diagnostics,
                        "finito(valor) requiere exactamente un argumento",
                        *span,
                    );
                    return Type::Unknown;
                }
                let value = analyze_expr(&arguments[0], functions, scope, resolution, diagnostics);
                if value
                    .numeric_type()
                    .is_some_and(|numeric| numeric != crate::numeric::NumericType::Bool)
                {
                    return Type::Bool;
                }
                diagnostic(
                    diagnostics,
                    "finito(valor) requiere un argumento numérico",
                    *span,
                );
                return Type::Unknown;
            }
            if let Expr::Name(name, _) = callee.as_ref()
                && matches!(name.as_str(), "abs" | "valor_absoluto")
            {
                if arguments.len() != 1 {
                    diagnostic(
                        diagnostics,
                        "abs(valor) requiere exactamente un argumento",
                        *span,
                    );
                    return Type::Unknown;
                }
                let value = analyze_expr(&arguments[0], functions, scope, resolution, diagnostics);
                let Some(numeric) = value.numeric_type() else {
                    diagnostic(
                        diagnostics,
                        "abs(valor) requiere un argumento numérico",
                        *span,
                    );
                    return Type::Unknown;
                };
                if !numeric.supports_arithmetic() {
                    diagnostic(
                        diagnostics,
                        "abs(valor) no está definido para este dominio numérico",
                        *span,
                    );
                    return Type::Unknown;
                }
                return match numeric {
                    crate::numeric::NumericType::C64 => {
                        Type::from_numeric_type(crate::numeric::NumericType::F32)
                    }
                    crate::numeric::NumericType::C128 => {
                        Type::from_numeric_type(crate::numeric::NumericType::F64)
                    }
                    _ => value,
                };
            }
            if let Expr::Name(name, _) = callee.as_ref()
                && matches!(
                    name.as_str(),
                    "sqrt"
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
                )
            {
                if arguments.len() != 1 {
                    diagnostic(
                        diagnostics,
                        format!("{name}(valor) requiere exactamente un argumento"),
                        *span,
                    );
                    return Type::Unknown;
                }
                let value = analyze_expr(&arguments[0], functions, scope, resolution, diagnostics);
                let Some(numeric) = value.numeric_type() else {
                    diagnostic(
                        diagnostics,
                        format!("{name}(valor) requiere un argumento numérico"),
                        *span,
                    );
                    return Type::Unknown;
                };
                let supported = match name.as_str() {
                    "sqrt" | "exp" | "ln" | "sin" | "cos" => {
                        numeric.is_float() || numeric.is_complex() || numeric.is_interval()
                    }
                    "tan" | "sinh" | "cosh" | "tanh" | "conjugado" | "conj" => {
                        numeric.is_float() || numeric.is_complex()
                    }
                    _ => false,
                };
                if !supported {
                    diagnostic(
                        diagnostics,
                        format!("{name}(valor) no está definido para este dominio numérico"),
                        *span,
                    );
                    return Type::Unknown;
                }
                return value;
            }
            if let Expr::Name(name, _) = callee.as_ref() {
                if let Some(target) = Type::from_name(name).filter(|ty| ty.numeric_type().is_some())
                {
                    if arguments.len() == 3
                        && target.numeric_type().is_some_and(|ty| ty.is_quantized())
                    {
                        let target_numeric = target.numeric_type().unwrap();
                        let unsigned = target_numeric == crate::numeric::NumericType::QUInt8;
                        let integer_type = if unsigned {
                            Type::Integer {
                                bits: 128,
                                signed: false,
                            }
                        } else {
                            Type::Integer {
                                bits: 8,
                                signed: true,
                            }
                        };
                        let scale_type = Type::Numeric(crate::numeric::NumericType::F32);
                        let raw = analyze_expr_expected(
                            &arguments[0],
                            functions,
                            scope,
                            resolution,
                            diagnostics,
                            Some(integer_type),
                        );
                        let scale = analyze_expr_expected(
                            &arguments[1],
                            functions,
                            scope,
                            resolution,
                            diagnostics,
                            Some(scale_type),
                        );
                        let zero_point = analyze_expr_expected(
                            &arguments[2],
                            functions,
                            scope,
                            resolution,
                            diagnostics,
                            Some(integer_type),
                        );
                        if raw != integer_type || scale != scale_type || zero_point != integer_type
                        {
                            diagnostic(
                                diagnostics,
                                format!(
                                    "{} requiere raw/zero_point enteros y scale Real32",
                                    target.name()
                                ),
                                *span,
                            );
                            return Type::Unknown;
                        }
                        let (minimum, maximum) = match target_numeric {
                            crate::numeric::NumericType::QInt4 => (-8, 7),
                            crate::numeric::NumericType::QInt8 => (-128, 127),
                            crate::numeric::NumericType::QUInt8 => (0, 255),
                            _ => unreachable!(),
                        };
                        let (Some(raw_value), Some(scale_value), Some(zero_value)) = (
                            constant_integer_literal(&arguments[0]),
                            constant_real_literal(&arguments[1]),
                            constant_integer_literal(&arguments[2]),
                        ) else {
                            diagnostic(
                                diagnostics,
                                "El constructor cuantizado exige raw, scale y zero_point constantes",
                                *span,
                            );
                            return Type::Unknown;
                        };
                        if !(minimum..=maximum).contains(&raw_value)
                            || !(minimum..=maximum).contains(&zero_value)
                        {
                            diagnostic(
                                diagnostics,
                                format!(
                                    "{} requiere raw y zero_point en [{minimum}, {maximum}]",
                                    target.name()
                                ),
                                *span,
                            );
                            return Type::Unknown;
                        }
                        if !scale_value.is_finite() || scale_value <= 0.0 {
                            diagnostic(
                                diagnostics,
                                "La escala de un valor cuantizado debe ser positiva y finita",
                                *span,
                            );
                            return Type::Unknown;
                        }
                        return target;
                    }
                    if (arguments.len() == 2
                        || (arguments.len() == 4
                            && target
                                .numeric_type()
                                .is_some_and(|numeric| numeric.is_interval())))
                        && matches!(
                            target.numeric_type(),
                            Some(
                                crate::numeric::NumericType::C64
                                    | crate::numeric::NumericType::C128
                                    | crate::numeric::NumericType::Interval32
                                    | crate::numeric::NumericType::Interval64
                            )
                        )
                    {
                        let target_numeric = target.numeric_type().unwrap();
                        let component_numeric = match target_numeric {
                            crate::numeric::NumericType::C64
                            | crate::numeric::NumericType::Interval32 => {
                                crate::numeric::NumericType::F32
                            }
                            _ => crate::numeric::NumericType::F64,
                        };
                        let component_type = Type::Numeric(component_numeric);
                        let first = analyze_expr_expected(
                            &arguments[0],
                            functions,
                            scope,
                            resolution,
                            diagnostics,
                            Some(component_type),
                        );
                        let second = analyze_expr_expected(
                            &arguments[1],
                            functions,
                            scope,
                            resolution,
                            diagnostics,
                            Some(component_type),
                        );
                        if first != component_type || second != component_type {
                            diagnostic(
                                diagnostics,
                                format!(
                                    "{} requiere dos componentes de tipo {}",
                                    target.name(),
                                    component_type.name()
                                ),
                                *span,
                            );
                            return Type::Unknown;
                        }
                        if target_numeric.is_interval()
                            && let (Some(lower), Some(upper)) = (
                                constant_real_literal(&arguments[0]),
                                constant_real_literal(&arguments[1]),
                            )
                            && lower > upper
                        {
                            diagnostic(
                                diagnostics,
                                "El límite inferior del intervalo supera el límite superior",
                                *span,
                            );
                            return Type::Unknown;
                        }
                        if arguments.len() == 4 {
                            let lower_open_type = analyze_expr_expected(
                                &arguments[2],
                                functions,
                                scope,
                                resolution,
                                diagnostics,
                                Some(Type::Bool),
                            );
                            let upper_open_type = analyze_expr_expected(
                                &arguments[3],
                                functions,
                                scope,
                                resolution,
                                diagnostics,
                                Some(Type::Bool),
                            );
                            if lower_open_type != Type::Bool
                                || upper_open_type != Type::Bool
                                || !matches!(&arguments[2], Expr::Bool(..))
                                || !matches!(&arguments[3], Expr::Bool(..))
                            {
                                diagnostic(
                                    diagnostics,
                                    "Los indicadores de apertura del intervalo deben ser booleanos literales",
                                    *span,
                                );
                                return Type::Unknown;
                            }
                        }
                        return target;
                    }
                    if target == Type::Numeric(crate::numeric::NumericType::Rational)
                        && arguments.len() == 2
                    {
                        let numerator = analyze_expr_expected(
                            &arguments[0],
                            functions,
                            scope,
                            resolution,
                            diagnostics,
                            Some(Type::Integer {
                                bits: 128,
                                signed: true,
                            }),
                        );
                        let denominator = analyze_expr_expected(
                            &arguments[1],
                            functions,
                            scope,
                            resolution,
                            diagnostics,
                            Some(Type::Integer {
                                bits: 128,
                                signed: false,
                            }),
                        );
                        if !numerator.is_signed_integer()
                            || denominator
                                != (Type::Integer {
                                    bits: 128,
                                    signed: false,
                                })
                        {
                            diagnostic(
                                diagnostics,
                                "Racional(numerador, denominador) requiere numerador Entero y denominador Natural",
                                *span,
                            );
                            return Type::Unknown;
                        }
                        if matches!(
                            &arguments[1],
                            Expr::Number(value, _) if parse_u128_literal(value) == Some(0)
                        ) {
                            diagnostic(
                                diagnostics,
                                "El denominador de un racional no puede ser cero",
                                *span,
                            );
                            return Type::Unknown;
                        }
                        return target;
                    }
                    if arguments.len() != 1 {
                        diagnostic(
                            diagnostics,
                            format!(
                                "La conversión numérica a {} requiere exactamente un argumento",
                                target.name()
                            ),
                            *span,
                        );
                        return Type::Unknown;
                    }
                    let integer_literal_argument = match &arguments[0] {
                        Expr::Number(value, _) => {
                            !(value.contains('.') || value.contains('e') || value.contains('E'))
                        }
                        Expr::Unary {
                            operator, operand, ..
                        } if operator == "-" => matches!(
                            operand.as_ref(),
                            Expr::Number(value, _)
                                if !(value.contains('.')
                                    || value.contains('e')
                                    || value.contains('E'))
                        ),
                        _ => false,
                    };
                    let source = if target == Type::Numeric(crate::numeric::NumericType::BigInt)
                        && integer_literal_argument
                    {
                        analyze_expr_expected(
                            &arguments[0],
                            functions,
                            scope,
                            resolution,
                            diagnostics,
                            Some(target),
                        )
                    } else {
                        analyze_expr(&arguments[0], functions, scope, resolution, diagnostics)
                    };
                    let Some(source_numeric) = source.numeric_type() else {
                        diagnostic(
                            diagnostics,
                            format!(
                                "No se puede convertir explícitamente {} a {}",
                                source.name(),
                                target.name()
                            ),
                            *span,
                        );
                        return Type::Unknown;
                    };
                    let Some(target_numeric) = target.numeric_type() else {
                        return Type::Unknown;
                    };
                    if source_numeric.conversion_to(target_numeric)
                        == crate::numeric::ConversionKind::Unsupported
                    {
                        diagnostic(
                            diagnostics,
                            format!(
                                "Conversión numérica no soportada: {} a {}",
                                source.name(),
                                target.name()
                            ),
                            *span,
                        );
                        return Type::Unknown;
                    }
                    return target;
                }

                match resolution
                    .reference_at(callee.span().start)
                    .and_then(|symbol| functions.get(&symbol))
                {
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
                                    resolution,
                                    diagnostics,
                                    Some(*expected_type),
                                ),
                                None => analyze_expr(
                                    argument,
                                    functions,
                                    scope,
                                    resolution,
                                    diagnostics,
                                ),
                            };

                            if let Some(expected_type) = info.parameters.get(index)
                                && actual != Type::Unknown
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

                        info.return_type.unwrap_or(Type::Unknown)
                    }
                    None => {
                        diagnostic(
                            diagnostics,
                            format!("Función no definida '{name}'"),
                            callee.span(),
                        );
                        for argument in arguments {
                            analyze_expr(argument, functions, scope, resolution, diagnostics);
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
                analyze_expr(callee, functions, scope, resolution, diagnostics);
                for argument in arguments {
                    analyze_expr(argument, functions, scope, resolution, diagnostics);
                }
                Type::Unknown
            }
        }
    }
}
