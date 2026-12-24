use aflyx::{
    hir::{HirExprKind, HirStatement, HirType, lower_program},
    program::parse_program,
    symbols::resolve,
};

fn lower(source: &str) -> Result<aflyx::hir::HirProgram, Vec<aflyx::Diagnostic>> {
    let (program, parse_errors) = parse_program(source);
    assert!(parse_errors.is_empty(), "parser: {parse_errors:#?}");
    let resolution = resolve(&program);
    lower_program(&program, &resolution)
}

#[test]
fn lowers_functions_calls_and_locals_to_symbol_based_hir() {
    let hir = lower(concat!(
        "funcion doble(x: Entero64) -> Entero64:\n",
        "    retornar x * 2\n",
        "principal:\n",
        "    let salida = doble(21)\n",
    ))
    .unwrap();

    assert_eq!(hir.functions.len(), 1);
    assert_eq!(
        hir.functions[0].parameters[0].ty,
        HirType::Integer {
            bits: 64,
            signed: true
        }
    );
    assert!(matches!(
        &hir.functions[0].body.statements[0],
        HirStatement::Return { value: Some(_), .. }
    ));
    assert!(matches!(
        &hir.principal.as_ref().unwrap().statements[0],
        HirStatement::Let { value, .. } if matches!(&value.kind, HirExprKind::Call { .. })
    ));
    hir.validate().unwrap();
}

#[test]
fn lowers_nested_control_flow_and_preserves_symbol_identity() {
    let hir = lower(concat!(
        "principal:\n",
        "    var total: Entero64\n",
        "    si verdadero:\n",
        "        total = 1\n",
        "    sino:\n",
        "        total = 2\n",
        "    mientras total < 10:\n",
        "        total = total + 1\n",
        "        romper\n",
    ))
    .unwrap();

    let statements = &hir.principal.as_ref().unwrap().statements;
    assert!(matches!(&statements[1], HirStatement::If { .. }));
    assert!(matches!(&statements[2], HirStatement::While { .. }));
    hir.validate().unwrap();
}

#[test]
fn reports_type_mismatches_during_lowering() {
    let errors = lower(concat!(
        "funcion numero() -> Entero64:\n",
        "    retornar \"incorrecto\"\n",
    ))
    .unwrap_err();

    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("Tipo incompatible"))
    );
}

#[test]
fn preserves_module_and_effect_contracts_in_hir() {
    let (program, errors) = parse_program(concat!(
        "modulo almacenamiento\n",
        "funcion leer(ruta: Texto) -> Texto necesita Fs falla IoError:\n",
        "    retornar ruta\n",
        "principal:\n",
        "    let ruta = \"config\"\n",
    ));
    assert!(errors.is_empty(), "parser: {errors:#?}");
    let resolution = resolve(&program);
    assert!(
        resolution.is_valid(),
        "resolver: {:#?}",
        resolution.diagnostics
    );
    let hir = lower_program(&program, &resolution).unwrap();
    assert_eq!(hir.module.as_deref(), Some("almacenamiento"));
    assert_eq!(hir.functions[0].required_capabilities[0].name, "Fs");
    assert_eq!(hir.functions[0].possible_failures[0].name, "IoError");
    hir.validate().unwrap();
}

#[test]
fn unknown_types_are_not_treated_as_compatible_wildcards() {
    let errors = lower(concat!(
        "funcion desconocido(x: TipoInventado) -> Entero64:\n",
        "    retornar x\n",
    ))
    .unwrap_err();

    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("Tipo HIR no reconocido"))
    );
}
