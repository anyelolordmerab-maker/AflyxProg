use aflyx::program::parse_program;
use aflyx::semantic::analyze;

fn diagnostics(source: &str) -> Vec<String> {
    let (program, parse_errors) = parse_program(source);
    assert!(
        parse_errors.is_empty(),
        "El fixture debe parsearse: {parse_errors:#?}"
    );
    analyze(&program)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn rejects_read_before_initialization() {
    let errors = diagnostics(concat!(
        "principal:\n",
        "    var total: Entero64\n",
        "    let copia = total\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("antes de estar inicializada")),
        "{errors:#?}"
    );
}

#[test]
fn accepts_assignment_before_first_read() {
    let errors = diagnostics(concat!(
        "principal:\n",
        "    var total: Entero64\n",
        "    total = 10\n",
        "    let copia = total\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn assignment_does_not_initialize_a_variable_before_its_rhs_is_read() {
    let errors = diagnostics(concat!(
        "principal:\n",
        "    var total: Entero64\n",
        "    total = total + 1\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("antes de estar inicializada")),
        "{errors:#?}"
    );
}

#[test]
fn initialization_from_both_branches_reaches_the_join() {
    let errors = diagnostics(concat!(
        "principal:\n",
        "    var total: Entero64\n",
        "    si verdadero:\n",
        "        total = 1\n",
        "    sino:\n",
        "        total = 2\n",
        "    let copia = total\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn initialization_from_only_one_branch_does_not_reach_the_join() {
    let errors = diagnostics(concat!(
        "principal:\n",
        "    var listo: Booleano\n",
        "    var total: Entero64\n",
        "    listo = verdadero\n",
        "    si listo:\n",
        "        total = 1\n",
        "    let copia = total\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("antes de estar inicializada")),
        "{errors:#?}"
    );
}

#[test]
fn loop_body_is_not_assumed_to_execute() {
    let errors = diagnostics(concat!(
        "principal:\n",
        "    var seguir: Booleano\n",
        "    var total: Entero64\n",
        "    seguir = verdadero\n",
        "    mientras seguir:\n",
        "        total = 1\n",
        "        seguir = falso\n",
        "    let copia = total\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("antes de estar inicializada")),
        "{errors:#?}"
    );
}

#[test]
fn shadowed_declarations_have_independent_initialization_states() {
    let errors = diagnostics(concat!(
        "principal:\n",
        "    var dato: Entero64\n",
        "    si verdadero:\n",
        "        var dato: Entero64\n",
        "        dato = 1\n",
        "    dato = 2\n",
        "    let salida = dato\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn uninitialized_let_is_rejected_and_var_requires_a_type() {
    let (_, immutable_errors) = parse_program(concat!("principal:\n", "    let dato: Entero64\n",));
    let (_, untyped_errors) = parse_program(concat!("principal:\n", "    var dato\n",));
    assert!(!immutable_errors.is_empty());
    assert!(!untyped_errors.is_empty());
}

#[test]
fn definite_initialization_uses_constant_true_branch_edges() {
    let errors = diagnostics(concat!(
        "principal:\n",
        "    var valor: Entero64\n",
        "    si verdadero:\n",
        "        valor = 1\n",
        "    let copia = valor\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn definite_initialization_uses_only_break_exits_from_constant_true_loops() {
    let errors = diagnostics(concat!(
        "principal:\n",
        "    var valor: Entero64\n",
        "    mientras verdadero:\n",
        "        valor = 1\n",
        "        romper\n",
        "    let copia = valor\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn constant_false_branches_do_not_initialize_values() {
    let errors = diagnostics(concat!(
        "principal:\n",
        "    var valor: Entero64\n",
        "    si falso:\n",
        "        valor = 1\n",
        "    let copia = valor\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("se utiliza antes de estar inicializada")),
        "{errors:#?}"
    );
}

#[test]
fn interval_infeasible_nested_branch_does_not_create_false_uninitialized_reads() {
    let errors = diagnostics(concat!(
        "funcion comprobar(valor: Entero32) -> Entero32:\n",
        "    var resultado: Entero32\n",
        "    si valor > 0:\n",
        "        si valor < 0:\n",
        "            let imposible = resultado\n",
        "        sino:\n",
        "            resultado = 1\n",
        "    sino:\n",
        "        resultado = 2\n",
        "    retornar resultado\n",
    ));
    assert!(
        errors.iter().any(
            |error| error.contains("Código inalcanzable demostrado por análisis de intervalos")
        ),
        "{errors:#?}"
    );
    assert!(
        !errors
            .iter()
            .any(|error| error.contains("se utiliza antes de estar inicializada")),
        "{errors:#?}"
    );
}
