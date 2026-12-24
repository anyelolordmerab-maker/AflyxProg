use aflyx::{
    program::parse_program,
    symbols::{SymbolKind, resolve},
};

fn resolution(source: &str) -> aflyx::symbols::Resolution {
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "parser errors: {errors:#?}");
    resolve(&program)
}

#[test]
fn parameters_and_locals_receive_distinct_stable_ids() {
    let source =
        "funcion sumar(x: Entero64) -> Entero64:\n    let resultado = x\n    retornar resultado\n";
    let result = resolution(source);
    assert!(result.is_valid(), "{:#?}", result.diagnostics);

    let parameter = result
        .symbols
        .iter()
        .find(|symbol| symbol.name == "x")
        .unwrap();
    let local = result
        .symbols
        .iter()
        .find(|symbol| symbol.name == "resultado")
        .unwrap();

    assert_eq!(parameter.kind, SymbolKind::Parameter);
    assert_eq!(local.kind, SymbolKind::Local);
    assert_ne!(parameter.id, local.id);
    assert_eq!(
        result.reference_at(source.find("x\n").unwrap()),
        Some(parameter.id)
    );
    assert_eq!(
        result.reference_at(source.find("resultado\n").unwrap()),
        Some(local.id)
    );
}

#[test]
fn shadowed_names_resolve_to_the_nearest_lexical_scope() {
    let source = "funcion mostrar(v: Entero64):\n    retornar\nprincipal:\n    let valor = 1\n    si verdadero:\n        let valor = 2\n        let salida = mostrar(valor)\n    let salida_externa = mostrar(valor)\n";
    let result = resolution(source);
    assert!(result.is_valid(), "{:#?}", result.diagnostics);

    let declarations: Vec<_> = result
        .symbols
        .iter()
        .filter(|symbol| symbol.name == "valor")
        .collect();
    assert_eq!(declarations.len(), 2);
    assert_ne!(declarations[0].id, declarations[1].id);

    let references: Vec<_> = source
        .match_indices("mostrar(valor)")
        .map(|(offset, _)| result.reference_at(offset + "mostrar(".len()).unwrap())
        .collect();
    assert_eq!(references, vec![declarations[1].id, declarations[0].id]);
}

#[test]
fn nested_scope_does_not_leak_local_symbols() {
    let source = "funcion mostrar(v: Entero64):\n    retornar\nprincipal:\n    si verdadero:\n        let interno = 1\n    let salida = mostrar(interno)\n";
    let result = resolution(source);
    assert_eq!(result.diagnostics.len(), 1);
    assert!(result.diagnostics[0].message.contains("no definida"));
}

#[test]
fn forward_function_calls_and_recursion_resolve() {
    let source = "funcion primero(x: Entero64) -> Entero64:\n    retornar segundo(x)\nfuncion segundo(x: Entero64) -> Entero64:\n    retornar x\n";
    let result = resolution(source);
    assert!(result.is_valid(), "{:#?}", result.diagnostics);

    let call_offset = source.find("segundo(x)").unwrap();
    let function = result
        .symbols
        .iter()
        .find(|symbol| symbol.name == "segundo" && symbol.kind == SymbolKind::Function)
        .unwrap();
    assert_eq!(result.reference_at(call_offset), Some(function.id));
}

#[test]
fn undefined_variables_and_functions_are_reported() {
    let source = "principal:\n    let valor = ausente\n    let salida = desconocida(valor)\n";
    let result = resolution(source);
    assert_eq!(result.diagnostics.len(), 2);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.message.contains("Variable no definida 'ausente'"))
    );
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.message.contains("Función no definida 'desconocida'"))
    );
}

#[test]
fn immutable_bindings_cannot_be_reassigned() {
    let source = "principal:\n    let valor = 1\n    valor = 2\n";
    let result = resolution(source);
    assert_eq!(result.diagnostics.len(), 1);
    assert!(result.diagnostics[0].message.contains("inmutable"));
}

#[test]
fn duplicate_names_in_one_scope_are_rejected() {
    let source = "principal:\n    let valor = 1\n    let valor = 2\n";
    let result = resolution(source);
    assert_eq!(result.diagnostics.len(), 1);
    assert!(result.diagnostics[0].message.contains("duplicada"));
}

#[test]
fn assignment_target_resolves_to_existing_mutable_symbol() {
    let source = "principal:\n    var contador = 0\n    contador = contador + 1\n";
    let result = resolution(source);
    assert!(result.is_valid(), "{:#?}", result.diagnostics);

    let symbol = result
        .symbols
        .iter()
        .find(|s| s.name == "contador")
        .unwrap();
    let assignment_offset = source.rfind("contador =").unwrap();
    assert_eq!(result.reference_at(assignment_offset), Some(symbol.id));
}
