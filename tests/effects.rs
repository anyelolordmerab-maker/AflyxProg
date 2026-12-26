use aflyx::{program::parse_program, semantic::analyze};

fn check_effects(source: &str) -> Vec<String> {
    let (program, parse_diagnostics) = parse_program(source);
    assert!(
        parse_diagnostics.is_empty(),
        "El fixture debe parsearse: {parse_diagnostics:#?}"
    );

    analyze(&program)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn accepts_calls_when_capabilities_and_failures_are_declared() {
    let diagnostics = check_effects(
        "funcion abrir() necesita Fs falla IoError:\n    retornar\n\
         funcion cargar() necesita Fs falla IoError:\n    let dato = abrir()\n    retornar\n\
         principal:\n    let dato = cargar()\n",
    );

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn rejects_missing_capability_and_failure_declarations() {
    let diagnostics = check_effects(
        "funcion abrir() necesita Fs falla IoError:\n    retornar\n\
         funcion cargar():\n    let dato = abrir()\n",
    );

    assert!(
        diagnostics
            .iter()
            .any(|message| message.contains("capacidad 'Fs'"))
    );
    assert!(
        diagnostics
            .iter()
            .any(|message| message.contains("error 'IoError'"))
    );
}

#[test]
fn effect_requirements_compose_through_multiple_call_levels() {
    let diagnostics = check_effects(
        "funcion bajo() necesita Net falla RedError:\n    retornar\n\
         funcion medio() necesita Net falla RedError:\n    let dato = bajo()\n\
         funcion alto():\n    let dato = medio()\n",
    );

    assert_eq!(
        diagnostics
            .iter()
            .filter(|message| message.contains("falta la capacidad 'Net'"))
            .count(),
        1
    );
    assert_eq!(
        diagnostics
            .iter()
            .filter(|message| message.contains("falta declarar el error 'RedError'"))
            .count(),
        1
    );
}

#[test]
fn rejects_duplicate_effect_names() {
    let diagnostics =
        check_effects("funcion abrir() necesita Fs, Fs falla IoError, IoError:\n    retornar\n");

    assert_eq!(
        diagnostics
            .iter()
            .filter(|message| message.contains("Efecto duplicado"))
            .count(),
        2
    );
}

#[test]
fn principal_is_the_host_authority_boundary() {
    let diagnostics = check_effects(
        "funcion abrir() necesita Fs falla IoError:\n    retornar\n\
         principal:\n    let dato = abrir()\n",
    );

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn checks_effects_in_conditions_nested_branches_loops_and_returns() {
    let diagnostics = check_effects(concat!(
        "funcion disponible() -> Booleano necesita Fs:\n",
        "    retornar verdadero\n",
        "funcion usar() -> Booleano:\n",
        "    si disponible():\n",
        "        retornar disponible()\n",
        "    sino si disponible():\n",
        "        mientras disponible():\n",
        "            retornar disponible()\n",
        "    retornar falso\n",
    ));
    assert_eq!(
        diagnostics
            .iter()
            .filter(|message| message.contains("falta la capacidad 'Fs'"))
            .count(),
        5,
        "{diagnostics:#?}"
    );
}

#[test]
fn checks_effects_in_nested_call_arguments() {
    let diagnostics = check_effects(concat!(
        "funcion interno() -> Entero64 necesita Fs:\n",
        "    retornar 1\n",
        "funcion externo(valor: Entero64) -> Entero64:\n",
        "    retornar valor\n",
        "funcion usar() -> Entero64:\n",
        "    retornar externo(interno())\n",
    ));
    assert_eq!(
        diagnostics
            .iter()
            .filter(|message| message.contains("falta la capacidad 'Fs'"))
            .count(),
        1,
        "{diagnostics:#?}"
    );
}


#[test]
fn effect_analysis_resolves_forward_calls_by_function_symbol() {
    let diagnostics = check_effects(concat!(
        "funcion usar():\n",
        "    let dato = abrir()\n",
        "funcion abrir() necesita Fs:\n",
        "    retornar\n",
    ));
    assert!(
        diagnostics
            .iter()
            .any(|message| message.contains("falta la capacidad 'Fs'")),
        "{diagnostics:#?}"
    );
}
