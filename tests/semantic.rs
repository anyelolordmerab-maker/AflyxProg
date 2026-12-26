#[test]
fn natural_constant_arithmetic_accepts_mixed_u128_representation() {
    let errors = check(
        "principal:\n    let x: Natural = 0 + 340282366920938463463374607431768211455\n    let diferencia: Natural = 340282366920938463463374607431768211455 - 0\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn natural_constant_arithmetic_rejects_mixed_u128_overflow() {
    let errors =
        check("principal:\n    let x: Natural = 340282366920938463463374607431768211455 + 1\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Desbordamiento o división por cero")),
        "{errors:?}"
    );
}

use aflyx::parser::Expr;
use aflyx::program::{Item, Statement, parse_program};
use aflyx::semantic::{analyze, analyze_with_results};
use aflyx::symbols::resolve;
use aflyx::types::Type;

fn check(source: &str) -> Vec<String> {
    let (program, parse_errors) = parse_program(source);
    assert!(
        parse_errors.is_empty(),
        "Errores sintácticos: {parse_errors:?}"
    );
    analyze(&program).into_iter().map(|d| d.message).collect()
}

#[test]
fn accepts_valid_function_call() {
    let errors = check(
        "funcion doble(x: Entero64) -> Entero64:\n    retornar x * 2\n\nprincipal:\n    let n = doble(21)\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn detects_undefined_variable() {
    let errors = check("principal:\n    let x = desconocida\n");
    assert!(errors.iter().any(|e| e.contains("Nombre no definido")));
}

#[test]
fn detects_unknown_function() {
    let errors = check("principal:\n    let x = fantasma(1)\n");
    assert!(errors.iter().any(|e| e.contains("Función no definida")));
}

#[test]
fn detects_wrong_argument_count() {
    let errors = check(
        "funcion doble(x: Entero64):\n    retornar x\n\nprincipal:\n    let x = doble(1, 2)\n",
    );
    assert!(errors.iter().any(|e| e.contains("espera 1 argumento")));
}

#[test]
fn detects_duplicate_variables() {
    let errors = check("principal:\n    let x = 1\n    let x = 2\n");
    assert!(errors.iter().any(|e| e.contains("Variable duplicada")));
}

#[test]
fn detects_duplicate_functions() {
    let errors = check("funcion uno():\n    retornar 1\n\nfuncion uno():\n    retornar 2\n");
    assert!(errors.iter().any(|e| e.contains("Función duplicada")));
}

#[test]
fn function_scopes_are_independent() {
    let errors = check(
        "funcion uno(x: Entero64):\n    retornar x\n\nfuncion dos(x: Entero64):\n    retornar x\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn detects_arithmetic_type_mismatch() {
    let errors = check("principal:\n    let x = 1 + \"dos\"\n");
    assert!(errors.iter().any(|e| e.contains("no está soportado")));
}

#[test]
fn detects_unary_type_mismatch() {
    let errors = check("principal:\n    let x = -\"texto\"\n");
    assert!(errors.iter().any(|e| e.contains("Operador '-'")));
}

#[test]
fn detects_function_argument_type_mismatch() {
    let errors = check(
        "funcion doble(x: Entero64) -> Entero64:\n    retornar x * 2\n\nprincipal:\n    let n = doble(\"texto\")\n",
    );
    assert!(errors.iter().any(|e| e.contains("Argumento 1")));
}

#[test]
fn detects_return_type_mismatch() {
    let errors = check("funcion obtener() -> Entero64:\n    retornar \"texto\"\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Tipo de retorno incompatible"))
    );
}

#[test]
fn infers_boolean_comparison_and_unary_type() {
    let errors = check("principal:\n    let valido = 1 < 2\n    let invertido = !valido\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn infers_unannotated_function_return_types_without_cascading() {
    let errors =
        check("funcion obtener():\n    retornar 1\n\nprincipal:\n    let x = obtener() + 2\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_unknown_declared_type() {
    let errors = check("funcion calcular(x: Flotante) -> Entero64:\n    retornar 1\n");
    assert!(errors.iter().any(|e| e.contains("Tipo no reconocido")));
}

#[test]
fn rejects_assignment_to_immutable_let() {
    let errors = check("principal:\n    let x = 1\n    x = 2\n");
    assert!(errors.iter().any(|e| e.contains("inmutable")), "{errors:?}");
}

#[test]
fn accepts_assignment_to_mutable_var() {
    let errors = check("principal:\n    var x = 1\n    x = 2\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_assignment_to_undefined_variable() {
    let errors = check("principal:\n    x = 2\n");
    assert!(
        errors.iter().any(|e| e.contains("no definida")),
        "{errors:?}"
    );
}

#[test]
fn rejects_assignment_with_incompatible_type() {
    let errors = check("principal:\n    var x = 1\n    x = \"texto\"\n");
    assert!(
        errors.iter().any(|e| e.contains("Asignación incompatible")),
        "{errors:?}"
    );
}

#[test]
fn accepts_assignment_with_inferred_boolean_type() {
    let errors = check("principal:\n    var valido = 1 < 2\n    valido = 2 > 1\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_typed_function_that_falls_through() {
    let errors = check("funcion calcular() -> Entero64:\n    let x = 1\n");
    assert!(
        errors.iter().any(|e| e.contains("ruta sin retornar")),
        "{errors:?}"
    );
}

#[test]
fn accepts_typed_function_returning_at_end() {
    let errors = check("funcion calcular() -> Entero64:\n    let x = 1\n    retornar x\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn detects_unreachable_statement_after_return() {
    let errors = check("funcion calcular() -> Entero64:\n    retornar 1\n    let x = 2\n");
    assert!(
        errors.iter().any(|e| e.contains("Código inalcanzable")),
        "{errors:?}"
    );
}

#[test]
fn empty_return_does_not_duplicate_missing_return_error() {
    let errors = check("funcion calcular() -> Entero64:\n    retornar\n");
    assert!(
        errors.iter().any(|e| e.contains("Se requiere un valor")),
        "{errors:?}"
    );
    assert!(
        !errors.iter().any(|e| e.contains("ruta sin retornar")),
        "{errors:?}"
    );
}

#[test]
fn untyped_function_can_fall_through() {
    let errors = check("funcion calcular():\n    let x = 1\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_return_outside_function() {
    let errors = check("principal:\n    retornar 1\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("solo puede utilizarse dentro de una función")),
        "{errors:?}"
    );
}

#[test]
fn invalid_return_in_principal_does_not_end_flow() {
    let errors = check("principal:\n    retornar 1\n    let x = 2\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("solo puede utilizarse dentro de una función")),
        "{errors:?}"
    );
    assert!(
        !errors.iter().any(|e| e.contains("Código inalcanzable")),
        "{errors:?}"
    );
}

#[test]
fn analyzes_errors_inside_unreachable_code() {
    let errors =
        check("funcion calcular() -> Entero64:\n    retornar 1\n    let x = nombre_inexistente\n");
    assert!(
        errors.iter().any(|e| e.contains("Código inalcanzable")),
        "{errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Nombre no definido 'nombre_inexistente'")),
        "{errors:?}"
    );
}

#[test]
fn accepts_if_else_with_both_branches_returning() {
    let errors = check(
        "funcion signo(x: Entero64) -> Entero64:\n    si x > 0:\n        retornar 1\n    sino:\n        retornar 0\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_if_without_else_as_complete_return() {
    let errors =
        check("funcion signo(x: Entero64) -> Entero64:\n    si x > 0:\n        retornar 1\n");
    assert!(errors.iter().any(|e| e.contains("ruta sin retornar")));
}

#[test]
fn rejects_if_else_when_one_branch_falls_through() {
    let errors = check(
        "funcion signo(x: Entero64) -> Entero64:\n    si x > 0:\n        retornar 1\n    sino:\n        let resultado = 0\n",
    );
    assert!(errors.iter().any(|e| e.contains("ruta sin retornar")));
}

#[test]
fn rejects_non_boolean_if_condition() {
    let errors = check("principal:\n    si 42:\n        let x = 1\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("debe ser de tipo Booleano"))
    );
}

#[test]
fn if_branch_variables_do_not_escape() {
    let errors =
        check("principal:\n    si 1 < 2:\n        let interno = 1\n    let externo = interno\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Nombre no definido 'interno'"))
    );
}

#[test]
fn supports_nested_if_else() {
    let errors = check(
        "funcion valor(x: Entero64) -> Entero64:\n    si x > 0:\n        si x > 10:\n            retornar 2\n        sino:\n            retornar 1\n    sino:\n        retornar 0\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn accepts_assignments_to_outer_mutable_variables_in_branches() {
    let errors = check(
        "principal:\n    var resultado = 0\n    si 1 < 2:\n        resultado = 1\n    sino:\n        resultado = 2\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn allows_independent_variables_with_same_name_in_branches() {
    let errors = check(
        "principal:\n    si 1 < 2:\n        let temporal = 1\n    sino:\n        let temporal = 2\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn detects_unreachable_code_after_both_branches_return() {
    let errors = check(
        "funcion valor(x: Entero64) -> Entero64:\n    si x > 0:\n        retornar 1\n    sino:\n        retornar 0\n    let despues = 3\n",
    );
    assert!(errors.iter().any(|e| e.contains("inalcanzable")));
}

#[test]
fn analyzes_errors_inside_unreachable_if_branch() {
    let errors = check(
        "funcion valor(x: Entero64) -> Entero64:\n    si x > 0:\n        retornar 1\n        let roto = desconocido\n    sino:\n        retornar 0\n",
    );
    assert!(errors.iter().any(|e| e.contains("inalcanzable")));
    assert!(errors.iter().any(|e| e.contains("desconocido")));
}

#[test]
fn accepts_boolean_while_condition() {
    let errors = check("principal:\n    mientras 1 < 2:\n        var x = 1\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_non_boolean_while_condition() {
    let errors = check("principal:\n    mientras 42:\n        let x = 1\n");
    assert!(errors.iter().any(|e| e.contains("condición de 'mientras'")));
}

#[test]
fn while_body_variables_do_not_escape() {
    let errors = check(
        "principal:\n    mientras 1 < 2:\n        let interno = 1\n    let externo = interno\n",
    );
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Nombre no definido 'interno'"))
    );
}

#[test]
fn accepts_assignment_to_outer_mutable_variable_in_while() {
    let errors = check(
        "principal:\n    var contador = 0\n    mientras contador < 10:\n        contador = contador + 1\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn supports_nested_while_loops() {
    let errors =
        check("principal:\n    mientras 1 < 2:\n        mientras 2 < 3:\n            let x = 1\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn while_with_unknown_condition_does_not_guarantee_function_return() {
    let errors = check(
        "funcion calcular(limite: Entero64) -> Entero64:\n    mientras limite > 0:\n        retornar 1\n",
    );
    assert!(
        errors.iter().any(|e| e.contains("ruta sin retornar")),
        "a non-constant loop may execute zero times: {errors:?}"
    );
}

#[test]
fn rejects_break_outside_loop() {
    let errors = check("principal:\n    romper\n");
    assert!(errors.iter().any(|e| e.contains("romper")));
}

#[test]
fn rejects_continue_outside_loop() {
    let errors = check("principal:\n    continuar\n");
    assert!(errors.iter().any(|e| e.contains("continuar")));
}

#[test]
fn accepts_break_inside_loop() {
    let errors = check("principal:\n    var x = 1\n    mientras x == 1:\n        romper\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn accepts_continue_inside_loop() {
    let errors = check("principal:\n    var x = 1\n    mientras x == 1:\n        continuar\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn detects_unreachable_after_break() {
    let errors =
        check("principal:\n    var x = 1\n    mientras x == 1:\n        romper\n        x = 2\n");
    assert!(errors.iter().any(|e| e.contains("inalcanzable")));
}

#[test]
fn detects_unreachable_after_continue() {
    let errors = check(
        "principal:\n    var x = 1\n    mientras x == 1:\n        continuar\n        x = 2\n",
    );
    assert!(errors.iter().any(|e| e.contains("inalcanzable")));
}

#[test]
fn nested_loop_consumes_its_own_break() {
    let errors = check(
        "principal:\n    var x = 1\n    mientras x == 1:\n        mientras x == 1:\n            romper\n        x = 2\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn if_branches_propagate_break_and_continue() {
    let errors = check(
        "principal:\n    var x = 1\n    mientras x == 1:\n        si x == 1:\n            romper\n        sino:\n            continuar\n        x = 2\n",
    );
    assert!(errors.iter().any(|e| e.contains("inalcanzable")));
}

#[test]
fn accepts_else_if_chain_with_all_paths_returning() {
    let errors = check(
        r#"
funcion signo(x: Entero64) -> Entero64:
    si x > 0:
        retornar 1
    sino si x == 0:
        retornar 0
    sino:
        retornar -1
        "#,
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_else_if_chain_with_missing_return_path() {
    let errors = check(
        r#"
funcion signo(x: Entero64) -> Entero64:
    si x > 0:
        retornar 1
    sino si x == 0:
        let resultado = 0
    sino:
        retornar -1
        "#,
    );
    assert!(
        errors.iter().any(|e| e.contains("ruta sin retornar")),
        "{errors:?}"
    );
}

#[test]
fn rejects_non_boolean_else_if_condition() {
    let errors = check(
        r#"
principal:
    si 1 < 2:
        let x = 1
    sino si 42:
        let resultado = 2
        "#,
    );
    assert!(
        errors.iter().any(|e| e.contains("condición de 'sino si'")),
        "{errors:?}"
    );
}

#[test]
fn else_if_branch_variables_do_not_escape() {
    let errors = check(
        r#"
principal:
    si 1 < 2:
        let x = 1
    sino si 2 < 3:
        let interno = 2
    let externo = interno
        "#,
    );
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Nombre no definido 'interno'")),
        "{errors:?}"
    );
}

#[test]
fn constant_true_if_without_else_guarantees_return() {
    let errors = check("funcion f() -> Entero64:\n    si 1 < 2:\n        retornar 1\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn constant_false_if_requires_fallback_return() {
    let errors = check("funcion f() -> Entero64:\n    si 1 > 2:\n        retornar 1\n");
    assert!(
        errors.iter().any(|e| e.contains("ruta sin retornar")),
        "{errors:?}"
    );
}

#[test]
fn constant_true_while_return_guarantees_return() {
    let errors = check("funcion f() -> Entero64:\n    mientras 1 < 2:\n        retornar 1\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn constant_false_while_does_not_guarantee_return() {
    let errors = check("funcion f() -> Entero64:\n    mientras 1 > 2:\n        retornar 1\n");
    assert!(
        errors.iter().any(|e| e.contains("ruta sin retornar")),
        "{errors:?}"
    );
}

#[test]
fn constant_true_while_with_break_can_fall_through() {
    let errors = check("funcion f() -> Entero64:\n    mientras 1 < 2:\n        romper\n");
    assert!(
        errors.iter().any(|e| e.contains("ruta sin retornar")),
        "{errors:?}"
    );
}

#[test]
fn constant_true_while_without_exit_is_not_fallthrough() {
    let errors = check("funcion f() -> Entero64:\n    mientras 1 < 2:\n        continuar\n");
    assert!(
        !errors.iter().any(|e| e.contains("ruta sin retornar")),
        "{errors:?}"
    );
}

#[test]
fn constant_if_selects_only_reachable_flow() {
    let errors = check(
        "funcion f() -> Entero64:\n    si 1 < 2:\n        retornar 1\n    sino:\n        let x = 2\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn constant_evaluation_overflow_is_conservative() {
    let errors = check(
        "funcion f() -> Entero128:\n    mientras 170141183460469231731687303715884105727 + 1 > 0:\n        retornar 1\n",
    );
    assert!(
        errors.iter().any(|e| e.contains("ruta sin retornar")),
        "{errors:?}"
    );
}

#[test]
fn constant_evaluation_division_by_zero_is_conservative() {
    let errors = check("funcion f() -> Entero64:\n    mientras 1 / 0 > 0:\n        retornar 1\n");
    assert!(
        errors.iter().any(|e| e.contains("ruta sin retornar")),
        "{errors:?}"
    );
}

#[test]
fn rejects_implicit_real_literals_in_decimal_contexts() {
    let errors = check(concat!(
        "funcion decimal() -> Decimal64:\n",
        "    retornar 1.5\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("requiere un destino Real32 o Real64")),
        "{errors:#?}"
    );
}

#[test]
fn rejects_integer_literals_outside_i64_range() {
    let errors = check("principal:\n    let x = 9223372036854775808\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("fuera del rango de Entero64")),
        "{errors:?}"
    );
}

#[test]
fn accepts_minimum_i64_literal_when_negated() {
    let errors = check("principal:\n    let minimo = -9223372036854775808\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_positive_magnitude_above_i64_max() {
    let errors = check("principal:\n    let invalido = 9223372036854775808\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("fuera del rango de Entero64")),
        "{errors:?}"
    );
}

#[test]
fn accepts_matching_explicit_local_type() {
    let errors =
        check("principal:\n    let total: Entero64 = 42\n    var activo: Booleano = verdadero\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_mismatched_explicit_local_type() {
    let errors = check("principal:\n    let total: Entero64 = verdadero\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Tipo incompatible en declaración"))
    );
}

#[test]
fn rejects_unknown_explicit_local_type() {
    let errors = check("principal:\n    let total: Entero256 = 42\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Tipo no reconocido 'Entero256'"))
    );
}

#[test]
fn accepts_all_declared_signed_integer_widths_at_boundaries() {
    for (ty, value) in [
        ("Entero8", "127"),
        ("Entero16", "32767"),
        ("Entero32", "2147483647"),
        ("Entero64", "9223372036854775807"),
        ("Entero128", "170141183460469231731687303715884105727"),
    ] {
        let source = format!("principal:\n    let valor: {ty} = {value}\n");
        let errors = check(&source);
        assert!(errors.is_empty(), "{ty}: {errors:?}");
    }
}

#[test]
fn accepts_minimum_signed_integer_for_each_width() {
    for (ty, value) in [
        ("Entero8", "-128"),
        ("Entero16", "-32768"),
        ("Entero32", "-2147483648"),
        ("Entero64", "-9223372036854775808"),
        ("Entero128", "-170141183460469231731687303715884105728"),
    ] {
        let source = format!("principal:\n    let valor: {ty} = {value}\n");
        let errors = check(&source);
        assert!(errors.is_empty(), "{ty}: {errors:?}");
    }
}

#[test]
fn rejects_signed_integer_values_outside_declared_width() {
    for (ty, value) in [
        ("Entero8", "128"),
        ("Entero16", "32768"),
        ("Entero32", "2147483648"),
        ("Entero64", "9223372036854775808"),
        ("Entero128", "170141183460469231731687303715884105728"),
    ] {
        let source = format!("principal:\n    let valor: {ty} = {value}\n");
        let errors = check(&source);
        assert!(
            errors.iter().any(|e| e.contains("fuera del rango")),
            "{ty}: {errors:?}"
        );
    }
}

#[test]
fn natural_accepts_unsigned_128_bit_range_and_rejects_negative_values() {
    let valid =
        check("principal:\n    let maximo: Natural = 340282366920938463463374607431768211455\n");
    assert!(valid.is_empty(), "{valid:?}");
    let invalid = check("principal:\n    let negativo: Natural = -1\n");
    assert!(
        invalid.iter().any(|e| e.contains("fuera del rango")),
        "{invalid:?}"
    );
}

#[test]
fn integer_arithmetic_preserves_the_explicit_operand_type() {
    let errors = check(
        "principal:\n    let suma: Entero16 = 100 + 200\n    let diferencia: Entero8 = 100 - 20\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn function_arguments_use_declared_integer_parameter_types() {
    let errors = check(
        "funcion duplicar(valor: Entero128) -> Entero128:\n    retornar valor\n\nprincipal:\n    let resultado: Entero128 = duplicar(170141183460469231731687303715884105727)\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn wrong_argument_count_still_analyzes_every_argument() {
    let errors = check(
        "funcion doble(x: Entero64):\n    retornar x\n\nprincipal:\n    let x = doble(variable_ausente, 2)\n",
    );
    assert!(errors.iter().any(|e| e.contains("espera 1 argumento")));
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Nombre no definido 'variable_ausente'"))
    );
}

#[test]
fn unknown_function_call_still_analyzes_arguments() {
    let errors = check("principal:\n    let x = fantasma(variable_ausente)\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Función no definida 'fantasma'"))
    );
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Nombre no definido 'variable_ausente'"))
    );
}

#[test]
fn rejects_constant_arithmetic_outside_declared_integer_range() {
    let errors = check("principal:\n    let x: Entero8 = 100 + 100\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Resultado constante fuera del rango de Entero8")),
        "{errors:?}"
    );
}

#[test]
fn rejects_constant_natural_underflow() {
    let errors = check("principal:\n    let x: Natural = 0 - 1\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("fuera del rango de Natural")),
        "{errors:?}"
    );
}

#[test]
fn rejects_constant_division_by_zero_in_typed_expression() {
    let errors = check("principal:\n    let x: Entero16 = 10 / 0\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Desbordamiento o división por cero")),
        "{errors:?}"
    );
}

#[test]
fn accepts_constant_arithmetic_inside_declared_integer_range() {
    let errors = check("principal:\n    let x: Entero8 = 100 + 20\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_nested_negation_overflow_for_signed_integer() {
    let errors = check("principal:\n    let x: Entero8 = -(-128)\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Resultado constante fuera del rango de Entero8")),
        "{errors:?}"
    );
}

#[test]
fn accepts_nested_negation_inside_signed_integer_range() {
    let errors = check("principal:\n    let x: Entero8 = -(-127)\n");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_negation_of_signed_128_bit_minimum() {
    let errors =
        check("principal:\n    let x: Entero128 = -(-170141183460469231731687303715884105728)\n");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("Desbordamiento en negación constante de Entero128")),
        "{errors:?}"
    );
}

#[test]
fn comparison_literals_infer_the_type_of_a_typed_variable_on_either_side() {
    let errors = check(concat!(
        "funcion menor_izquierda(x: Entero32) -> Booleano:\n",
        "    retornar x < 5\n",
        "funcion menor_derecha(x: Entero32) -> Booleano:\n",
        "    retornar 5 < x\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn nested_literal_arithmetic_infers_a_natural_operand_type() {
    let errors = check(concat!(
        "funcion menor(x: Natural) -> Booleano:\n",
        "    retornar 5 + 2 < x\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn invalid_return_in_principal_still_checks_its_expression() {
    let errors = check("principal:\n    retornar nombre_inexistente\n");
    assert!(
        errors
            .iter()
            .any(|error| error.contains("solo puede utilizarse dentro de una función")),
        "{errors:#?}"
    );
    assert!(
        errors
            .iter()
            .any(|error| error.contains("Nombre no definido 'nombre_inexistente'")),
        "{errors:#?}"
    );
}

#[test]
fn supports_unit_functions_with_implicit_or_explicit_empty_returns() {
    let errors = check(concat!(
        "funcion implicita() -> Unidad:\n",
        "    let valor = 1\n",
        "funcion explicita() -> Unidad:\n",
        "    retornar\n",
        "principal:\n",
        "    let resultado: Unidad = explicita()\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn unit_functions_reject_value_returns() {
    let errors = check("funcion invalida() -> Unidad:\n    retornar 1\n");
    assert!(
        errors
            .iter()
            .any(|error| error.contains("Tipo de retorno incompatible")),
        "{errors:#?}"
    );
}

#[test]
fn unit_functions_may_not_fall_through_when_returning_a_value_type() {
    let errors = check("funcion invalida() -> Entero32:\n    let valor = 1\n");
    assert!(
        errors
            .iter()
            .any(|error| error.contains("ruta sin retornar")),
        "{errors:#?}"
    );
}

#[test]
fn unary_negation_preserves_a_typed_signed_variable_width() {
    let errors = check(concat!(
        "funcion negar(valor: Entero32) -> Entero32:\n",
        "    retornar -valor\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn unary_negation_rejects_unsigned_natural_values() {
    let errors = check(concat!(
        "funcion negar(valor: Natural) -> Natural:\n",
        "    retornar -valor\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("incompatible con Natural")),
        "{errors:#?}"
    );
}

#[test]
fn interval_analysis_reports_division_by_a_proven_zero_variable() {
    let errors = check(concat!(
        "principal:\n",
        "    var divisor: Entero32\n",
        "    divisor = 0\n",
        "    let resultado = 10 / divisor\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("División por cero demostrada por análisis de intervalos")),
        "{errors:#?}"
    );
}

#[test]
fn interval_refinement_does_not_report_division_inside_a_positive_branch() {
    let errors = check(concat!(
        "funcion dividir(divisor: Entero32) -> Entero32:\n",
        "    si divisor > 0:\n",
        "        retornar 10 / divisor\n",
        "    retornar 0\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn interval_refinement_reports_zero_inside_an_equality_branch() {
    let errors = check(concat!(
        "funcion dividir(divisor: Entero32) -> Entero32:\n",
        "    si divisor == 0:\n",
        "        retornar 10 / divisor\n",
        "    retornar 0\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("División por cero demostrada por análisis de intervalos")),
        "{errors:#?}"
    );
}

#[test]
fn infers_unannotated_function_return_types_through_calls_and_recursion() {
    let errors = check(concat!(
        "funcion obtener():\n",
        "    retornar 41\n",
        "funcion consumir():\n",
        "    retornar obtener() + 1\n",
        "funcion recursiva(n: Entero32):\n",
        "    si n == 0:\n",
        "        retornar n\n",
        "    sino:\n",
        "        retornar recursiva(n - 1)\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn infers_unit_for_functions_without_value_returns() {
    let errors = check(concat!(
        "funcion inicializar():\n",
        "    let valor = 1\n",
        "funcion detener():\n",
        "    retornar\n",
        "principal:\n",
        "    let resultado: Unidad = inicializar()\n",
        "    let parada: Unidad = detener()\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn rejects_unannotated_functions_with_conflicting_return_types() {
    let errors = check(concat!(
        "funcion inconsistente():\n",
        "    si verdadero:\n",
        "        retornar 1\n",
        "    sino:\n",
        "        retornar \"texto\"\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("devuelve tipos incompatibles")),
        "{errors:#?}"
    );
}

#[test]
fn requires_explicit_return_types_for_unresolved_recursive_cycles() {
    let errors = check(concat!(
        "funcion primero(n: Entero32):\n",
        "    retornar segundo(n)\n",
        "funcion segundo(n: Entero32):\n",
        "    retornar primero(n)\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("No se pudo inferir el tipo de retorno")),
        "{errors:#?}"
    );
}

#[test]
fn interval_analysis_reports_modulo_by_a_proven_zero_variable() {
    let errors = check(concat!(
        "principal:\n",
        "    var divisor: Entero32\n",
        "    divisor = 0\n",
        "    let resultado = 10 % divisor\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("Módulo por cero demostrado por análisis de intervalos")),
        "{errors:#?}"
    );
}

#[test]
fn nonzero_natural_branch_refinement_proves_division_safe() {
    let errors = check(concat!(
        "funcion dividir(divisor: Natural) -> Natural:\n",
        "    si divisor != 0:\n",
        "        retornar 10 / divisor\n",
        "    sino:\n",
        "        retornar 0\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn interval_analysis_proves_identical_variable_subtraction_is_zero() {
    let errors = check(concat!(
        "funcion dividir(valor: Entero32) -> Entero32:\n",
        "    retornar 10 / (valor - valor)\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("División por cero demostrada por análisis de intervalos")),
        "{errors:#?}"
    );
}

#[test]
fn identical_symbol_condition_proves_a_return_path() {
    let errors = check(concat!(
        "funcion obtener(valor: Entero32):\n",
        "    si valor == valor:\n",
        "        retornar valor\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn identical_symbol_loop_condition_proves_non_fallthrough() {
    let errors = check(concat!(
        "funcion esperar(valor: Entero32) -> Entero32:\n",
        "    mientras valor == valor:\n",
        "        continuar\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn supports_decimal_types_with_explicit_precision_conversion() {
    let errors = check(concat!(
        "funcion calcular(importe: Real64) -> Decimal32:\n",
        "    retornar Decimal32(importe)\n",
        "funcion identidad(valor: Decimal64) -> Decimal64:\n",
        "    retornar valor\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn accepts_text_concatenation_in_function_returns() {
    let errors = check(concat!(
        "funcion saludar(nombre: Texto) -> Texto:\n",
        "    retornar \"Hola, \" + nombre\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn rejects_mixed_text_and_integer_addition() {
    let errors = check("principal:\n    let invalido = \"valor: \" + 1\n");
    assert!(
        errors
            .iter()
            .any(|error| error.contains("no está soportado")),
        "{errors:#?}"
    );
}

#[test]
fn promotes_mixed_signed_integer_addition_safely() {
    let errors = check(concat!(
        "funcion sumar(x: Entero8, b: Entero16) -> Entero16:\n",
        "    retornar x + b\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn supports_rational_real_and_decimal_arithmetic() {
    let errors = check(concat!(
        "funcion sumar_arbitrario(x: EnteroArbitrario, b: EnteroArbitrario) -> EnteroArbitrario:\n",
        "    retornar x + b\n",
        "funcion sumar_racional(x: Racional, b: Racional) -> Racional:\n",
        "    retornar x + b\n",
        "funcion sumar_real(x: Real32, b: Real64) -> Real64:\n",
        "    retornar x + b\n",
        "funcion sumar_decimal(x: Decimal32, b: Entero16) -> Decimal32:\n",
        "    retornar x + b\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn rejects_implicit_float_integer_and_accepts_same_quantized_domain() {
    let errors = check(concat!(
        "funcion sumar_real(x: Real64, b: Entero64) -> Real64:\n",
        "    retornar x + b\n",
        "funcion sumar_cuantizado(x: CuantizadoInt8, b: CuantizadoInt8) -> CuantizadoInt8:\n",
        "    retornar x + b\n",
    ));
    assert_eq!(
        errors
            .iter()
            .filter(|error| error.contains("no está soportado"))
            .count(),
        1,
        "{errors:#?}"
    );
}

#[test]
fn supports_real_ordering_and_rejects_complex_ordering() {
    let errors = check(concat!(
        "funcion mayor_real(x: Real64, b: Real64) -> Booleano:\n",
        "    retornar x > b\n",
        "funcion mayor_complejo(x: Complejo64, b: Complejo64) -> Booleano:\n",
        "    retornar x > b\n",
    ));
    assert_eq!(
        errors
            .iter()
            .filter(|error| error.contains("tipos numéricos ordenables"))
            .count(),
        1,
        "{errors:#?}"
    );
}

#[test]
fn supports_unary_negation_for_real_and_complex_values() {
    let errors = check(concat!(
        "funcion negar_real(x: Real64) -> Real64:\n",
        "    retornar -x\n",
        "funcion negar_complejo(x: Complejo64) -> Complejo64:\n",
        "    retornar -x\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn explicit_numeric_conversions_are_typechecked() {
    let errors = check(concat!(
        "funcion a_real(x: Entero64) -> Real64:\n",
        "    retornar Real64(x)\n",
        "funcion a_entero(x: Real64) -> Entero32:\n",
        "    retornar Entero32(x)\n",
        "funcion a_racional(x: Entero64) -> Racional:\n",
        "    retornar Racional(x)\n",
        "funcion a_decimal(x: Entero16) -> Decimal32:\n",
        "    retornar Decimal32(x)\n",
        "funcion a_decimal_real(x: Real64) -> Decimal32:\n",
        "    retornar Decimal32(x)\n",
        "funcion literal_decimal() -> Decimal32:\n",
        "    retornar Decimal32(1.25)\n",
        "funcion a_complejo(x: Real64) -> Complejo128:\n",
        "    retornar Complejo128(x)\n",
        "funcion a_intervalo(x: Real64) -> Intervalo64:\n",
        "    retornar Intervalo64(x)\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn rejects_unsupported_numeric_conversions() {
    let errors = check(concat!(
        "funcion a_real(x: Complejo64) -> Real64:\n",
        "    retornar Real64(x)\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("Conversión numérica no soportada")),
        "{errors:#?}"
    );
}

#[test]
fn supports_real_literals_with_default_and_contextual_precision() {
    let errors = check(concat!(
        "funcion sumar_literal() -> Real64:\n",
        "    retornar 1.5 + 2.25\n",
        "funcion sumar_real32(x: Real32) -> Real32:\n",
        "    retornar x + 1.5\n",
        "funcion negativo() -> Real64:\n",
        "    retornar -2.25\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn rejects_non_finite_real_literals() {
    let errors = check(concat!(
        "funcion desbordado() -> Real64:\n",
        "    retornar 1e400\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("Literal real no finito o inválido")),
        "{errors:#?}"
    );
}

#[test]
fn supports_arbitrary_integer_literals_and_negative_values() {
    let errors = check(concat!(
        "funcion positivo() -> EnteroArbitrario:\n",
        "    retornar 340282366920938463463374607431768211456\n",
        "funcion negativo() -> EnteroArbitrario:\n",
        "    retornar -340282366920938463463374607431768211456\n",
        "funcion inferido() -> EnteroArbitrario:\n",
        "    let valor: EnteroArbitrario = 340282366920938463463374607431768211456\n",
        "    retornar valor\n",
        "funcion construido() -> EnteroArbitrario:\n",
        "    retornar EnteroArbitrario(340282366920938463463374607431768211456)\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn supports_exact_rational_constructor_literals() {
    let errors = check(concat!(
        "funcion mitad() -> Racional:\n",
        "    retornar Racional(1, 2)\n",
        "funcion negativa() -> Racional:\n",
        "    retornar Racional(-3, 4)\n",
        "funcion sumar() -> Racional:\n",
        "    retornar Racional(1, 2) + Racional(1, 3)\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn rejects_zero_rational_denominators() {
    let errors = check(concat!(
        "funcion invalido() -> Racional:\n",
        "    retornar Racional(1, 0)\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("denominador de un racional no puede ser cero")),
        "{errors:#?}"
    );
}

#[test]
fn constant_text_concatenation_proves_returning_branch() {
    let errors = check(concat!(
        "funcion elegir() -> Entero32:\n",
        "    si \"A\" + \"B\" == \"AB\":\n",
        "        retornar 1\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn type_checks_preconditions_and_postconditions_with_result_binding() {
    let errors = check(concat!(
        "funcion doble(x: Entero64) -> Entero64:\n",
        "    requiere x >= 0\n",
        "    garantiza resultado == x * 2\n",
        "    retornar x * 2\n",
    ));
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn rejects_non_boolean_contract_expressions() {
    let errors = check(concat!(
        "funcion identidad(x: Entero64) -> Entero64:\n",
        "    requiere x\n",
        "    garantiza resultado\n",
        "    retornar x\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("cláusula 'requiere' debe producir Booleano")),
        "{errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|error| error.contains("cláusula 'garantiza' debe producir Booleano")),
        "{errors:?}"
    );
}

#[test]
fn supports_decimal_suffix_literals_with_explicit_precision() {
    let errors = check(concat!(
        "funcion decimal32() -> Decimal32:\n",
        "    retornar 1.25d32\n",
        "funcion decimal64() -> Decimal64:\n",
        "    retornar 6.02e23d64\n",
        "funcion negativo() -> Decimal32:\n",
        "    retornar -0.125d32\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn rejects_decimal_suffix_mismatches_without_implicit_precision_changes() {
    let errors = check(concat!(
        "funcion incorrecto() -> Decimal64:\n",
        "    retornar 1.25d32\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("use una conversión explícita")),
        "{errors:#?}"
    );
}

#[test]
fn supports_complex_and_interval_endpoint_constructors() {
    let errors = check(concat!(
        "funcion complejo() -> Complejo128:\n",
        "    retornar Complejo128(1.0, -2.0)\n",
        "funcion intervalo() -> Intervalo64:\n",
        "    retornar Intervalo64(-1.0, 2.0)\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn rejects_reversed_interval_literal_endpoints() {
    let errors = check(concat!(
        "funcion invalido() -> Intervalo64:\n",
        "    retornar Intervalo64(2.0, 1.0)\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("límite inferior del intervalo supera")),
        "{errors:#?}"
    );
}

#[test]
fn supports_quantized_literal_constructors_with_static_parameters() {
    let errors = check(concat!(
        "funcion int4() -> CuantizadoInt4:\n",
        "    retornar CuantizadoInt4(-7, 0.125, 0)\n",
        "funcion int8() -> CuantizadoInt8:\n",
        "    retornar CuantizadoInt8(-128, 0.5, 127)\n",
        "funcion natural8() -> CuantizadoNatural8:\n",
        "    retornar CuantizadoNatural8(255, 0.25, 128)\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn rejects_quantized_literals_outside_range_or_with_invalid_scale() {
    let errors = check(concat!(
        "funcion fuera_rango() -> CuantizadoInt4:\n",
        "    retornar CuantizadoInt4(8, 0.5, 0)\n",
        "funcion escala_cero() -> CuantizadoInt8:\n",
        "    retornar CuantizadoInt8(1, 0.0, 0)\n",
        "funcion natural_fuera_rango() -> CuantizadoNatural8:\n",
        "    retornar CuantizadoNatural8(256, 0.5, 0)\n",
    ));
    assert!(
        errors
            .iter()
            .any(|error| error.contains("raw y zero_point en")),
        "{errors:#?}"
    );
    assert!(
        errors
            .iter()
            .any(|error| error.contains("escala de un valor cuantizado")),
        "{errors:#?}"
    );
}

#[test]
fn supports_source_numeric_finiteness_and_range_contracts() {
    let errors = check(concat!(
        "funcion acotada(valor: Real64) -> Real64:\n",
        "    requiere finito(valor)\n",
        "    requiere abs(valor) <= 100.0\n",
        "    garantiza finito(resultado)\n",
        "    retornar valor\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn supports_float_remainder_floor_division_and_power() {
    let errors = check(concat!(
        "funcion resto() -> Real64:\n",
        "    retornar 5.5 % 2.0\n",
        "funcion piso() -> Real64:\n",
        "    retornar 5.5 // 2.0\n",
        "funcion potencia() -> Real64:\n",
        "    retornar 2.0 ** 3.0\n",
    ));
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn rejects_operators_not_implemented_for_complex_and_quantized_domains() {
    let errors = check(concat!(
        "funcion resto_complejo() -> Complejo128:\n",
        "    retornar Complejo128(5.0, 1.0) % Complejo128(2.0, 0.0)\n",
        "funcion potencia_cuantizada() -> CuantizadoInt8:\n",
        "    retornar CuantizadoInt8(5, 1.0, 0) ** CuantizadoInt8(2, 1.0, 0)\n",
    ));
    assert_eq!(
        errors
            .iter()
            .filter(|error| error.contains("no está soportado"))
            .count(),
        2,
        "{errors:#?}"
    );
}

#[test]
fn shadowed_locals_keep_distinct_symbol_ids_in_semantic_analysis() {
    let source = concat!(
        "funcion seleccionar(flag: Booleano) -> Entero64:\n",
        "    let valor = 1\n",
        "    si flag:\n",
        "        let valor = 2\n",
        "        retornar valor\n",
        "    retornar valor\n",
        "principal:\n",
        "    let salida = seleccionar(verdadero)\n",
    );
    let (program, parse_errors) = parse_program(source);
    assert!(parse_errors.is_empty(), "{parse_errors:#?}");
    let resolution = resolve(&program);
    assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
    let (model, diagnostics) = analyze_with_results(&program, &resolution);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");

    let Item::Function(function) = &program.items[0] else {
        panic!("expected function declaration");
    };
    let Statement::Let {
        span: outer_span, ..
    } = &function.body.statements[0]
    else {
        panic!("expected outer local declaration");
    };
    let Statement::If { then_branch, .. } = &function.body.statements[1] else {
        panic!("expected if statement");
    };
    let Statement::Let {
        span: inner_span, ..
    } = &then_branch.statements[0]
    else {
        panic!("expected shadowing local declaration");
    };
    let Statement::Return {
        value: Some(Expr::Name(_, inner_reference)),
        ..
    } = &then_branch.statements[1]
    else {
        panic!("expected inner return reference");
    };
    let Statement::Return {
        value: Some(Expr::Name(_, outer_reference)),
        ..
    } = &function.body.statements[2]
    else {
        panic!("expected outer return reference");
    };

    let outer_symbol = resolution
        .declaration_at(outer_span.start)
        .expect("outer SymbolId");
    let inner_symbol = resolution
        .declaration_at(inner_span.start)
        .expect("inner SymbolId");
    assert_ne!(
        outer_symbol, inner_symbol,
        "shadowed declarations must not alias"
    );
    assert_eq!(
        resolution.reference_at(inner_reference.start),
        Some(inner_symbol)
    );
    assert_eq!(
        resolution.reference_at(outer_reference.start),
        Some(outer_symbol)
    );

    let integer = Type::Integer {
        bits: 64,
        signed: true,
    };
    assert_eq!(model.type_of_symbol(outer_symbol), Some(integer));
    assert_eq!(model.type_of_symbol(inner_symbol), Some(integer));
}

#[test]
fn forward_calls_and_recursive_return_inference_are_keyed_by_symbol_id() {
    let source = concat!(
        "funcion primero():\n",
        "    retornar segundo()\n",
        "\n",
        "funcion segundo():\n",
        "    retornar factorial(4)\n",
        "\n",
        "funcion factorial(n: Entero64):\n",
        "    si n == 0:\n",
        "        retornar 1\n",
        "    sino:\n",
        "        retornar factorial(n - 1)\n",
    );
    let (program, parse_errors) = parse_program(source);
    assert!(parse_errors.is_empty(), "{parse_errors:#?}");
    let resolution = resolve(&program);
    assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
    let (model, diagnostics) = analyze_with_results(&program, &resolution);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let hir = aflyx::hir::lower_program(&program, &resolution)
        .expect("HIR lowering must consume SymbolId-indexed inferred returns");
    assert_eq!(hir.functions.len(), 3);

    let integer = Type::Integer {
        bits: 64,
        signed: true,
    };
    for item in &program.items {
        let Item::Function(function) = item else {
            continue;
        };
        let symbol = resolution
            .declaration_at(function.span.start)
            .expect("function SymbolId");
        let signature = model
            .function_signature(symbol)
            .expect("function signature");
        assert_eq!(signature.return_type, Some(integer), "{}", function.name);
    }
}

#[test]
fn local_named_resultado_keeps_its_own_symbol_outside_postconditions() {
    let source = concat!(
        "funcion calcular() -> Entero64:\n",
        "    garantiza resultado > 0\n",
        "    let resultado = 1\n",
        "    retornar resultado\n",
    );
    let (program, parse_errors) = parse_program(source);
    assert!(parse_errors.is_empty(), "{parse_errors:#?}");
    let resolution = resolve(&program);
    assert!(resolution.is_valid(), "{:#?}", resolution.diagnostics);
    let (model, diagnostics) = analyze_with_results(&program, &resolution);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");

    let Item::Function(function) = &program.items[0] else {
        panic!("expected function declaration");
    };
    let Statement::Let { span, .. } = &function.body.statements[0] else {
        panic!("expected local result declaration");
    };
    let local = resolution
        .declaration_at(span.start)
        .expect("local SymbolId");
    let integer = Type::Integer {
        bits: 64,
        signed: true,
    };
    assert_eq!(model.type_of_symbol(local), Some(integer));
}


#[test]
fn rejects_mutually_recursive_return_inference_without_a_concrete_anchor() {
    let errors = check(
        "funcion primero():\n    retornar segundo()\n\nfuncion segundo():\n    retornar primero()\n\nprincipal:\n    let valor = primero()\n",
    );
    assert!(
        errors
            .iter()
            .any(|error| error.contains("No se pudo inferir el tipo de retorno")),
        "{errors:?}"
    );
}
