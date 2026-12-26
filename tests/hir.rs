use aflyx::{
    hir::{HirBinaryOp, HirExprKind, HirStatement, HirType, HirUnaryOp, lower_program},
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

#[test]
fn contextual_integer_types_are_preserved_through_arithmetic() {
    let hir = lower(concat!(
        "funcion sumar(x: Entero8) -> Entero8:\n",
        "    retornar x + 2\n",
        "principal:\n",
        "    let total: Entero8 = 1 + 2\n",
    ))
    .unwrap();
    hir.validate().unwrap();
    let HirStatement::Let { ty, value, .. } = &hir.principal.as_ref().unwrap().statements[0] else {
        panic!("expected local declaration");
    };
    assert_eq!(
        *ty,
        HirType::Integer {
            bits: 8,
            signed: true
        }
    );
    assert_eq!(value.ty, *ty);
}

#[test]
fn lowers_signed_minimum_integer_literals_without_overflowing_the_positive_operand() {
    let hir = lower(concat!(
        "funcion minimo() -> Entero8:\n",
        "    retornar -128\n",
        "principal:\n",
        "    let valor: Entero8 = -128\n",
    ))
    .unwrap();
    hir.validate().unwrap();
}

#[test]
fn rejects_negative_integer_literals_outside_the_contextual_type() {
    let errors = lower(concat!(
        "funcion fuera() -> Entero8:\n",
        "    retornar -129\n",
    ))
    .unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("Literal negativo fuera del rango")),
        "{errors:#?}"
    );
}

#[test]
fn unary_lowering_checks_the_expected_expression_type() {
    let errors = lower(concat!("principal:\n", "    let activo: Booleano = -1\n",)).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("Tipo incompatible")),
        "{errors:#?}"
    );
}

#[test]
fn verifier_rejects_mismatched_local_initializer_type() {
    let mut hir = lower("principal:\n    let total = 42\n").unwrap();
    let HirStatement::Let { value, .. } = &mut hir.principal.as_mut().unwrap().statements[0] else {
        panic!("expected local declaration");
    };
    value.ty = HirType::Bool;
    assert!(hir.validate().is_err());
}

#[test]
fn verifier_rejects_call_arguments_that_disagree_with_the_signature() {
    let mut hir = lower(concat!(
        "funcion identidad(valor: Entero64) -> Entero64:\n",
        "    retornar valor\n",
        "principal:\n",
        "    let salida = identidad(1)\n",
    ))
    .unwrap();
    let HirStatement::Let { value, .. } = &mut hir.principal.as_mut().unwrap().statements[0] else {
        panic!("expected local declaration");
    };
    let HirExprKind::Call { arguments, .. } = &mut value.kind else {
        panic!("expected function call");
    };
    arguments[0].ty = HirType::Text;
    assert!(hir.validate().is_err());
}

#[test]
fn verifier_rejects_return_values_that_disagree_with_the_signature() {
    let mut hir = lower("funcion valor() -> Entero64:\n    retornar 1\n").unwrap();
    let HirStatement::Return {
        value: Some(value), ..
    } = &mut hir.functions[0].body.statements[0]
    else {
        panic!("expected return");
    };
    value.ty = HirType::Text;
    assert!(hir.validate().is_err());
}

#[test]
fn verifier_rejects_loop_control_outside_a_loop() {
    let mut hir = lower("principal:\n    let valor = 1\n").unwrap();
    hir.principal
        .as_mut()
        .unwrap()
        .statements
        .push(HirStatement::Break {
            span: aflyx::Span::new(0, 0),
        });
    assert!(hir.validate().is_err());
}

#[test]
fn reversed_comparison_literals_inherit_the_non_literal_operand_type() {
    let hir = lower(concat!(
        "funcion menor(x: Entero32) -> Booleano:\n",
        "    retornar 5 < x\n",
        "funcion compuesto(x: Natural) -> Booleano:\n",
        "    retornar 5 + 2 < x\n",
    ))
    .unwrap();
    hir.validate().unwrap();
}

#[test]
fn lowers_and_verifies_unit_returning_functions() {
    let hir = lower(concat!(
        "funcion inicializar() -> Unidad:\n",
        "    retornar\n",
        "principal:\n",
        "    let resultado: Unidad = inicializar()\n",
    ))
    .unwrap();
    assert_eq!(hir.functions[0].return_type, Some(HirType::Unit));
    hir.validate().unwrap();
}

#[test]
fn unary_negation_infers_the_signed_type_of_a_variable() {
    let hir = lower(concat!(
        "funcion negar(valor: Entero32) -> Entero32:\n",
        "    retornar -valor\n",
    ))
    .unwrap();
    hir.validate().unwrap();
}

#[test]
fn hir_rejects_negation_of_unsigned_natural_variables() {
    let errors = lower(concat!(
        "funcion negar(valor: Natural) -> Natural:\n",
        "    retornar -valor\n",
    ))
    .unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("negación definida")),
        "{errors:#?}"
    );
}

#[test]
fn verifier_rejects_returns_outside_function_bodies() {
    let errors = lower("principal:\n    retornar 1\n").unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("Retorno HIR fuera de una función")),
        "{errors:#?}"
    );
}

#[test]
fn verifier_rejects_references_to_locals_from_sibling_scopes() {
    let mut hir = lower(concat!(
        "principal:\n",
        "    let base = 0\n",
        "    si verdadero:\n",
        "        let interno = 1\n",
        "    sino:\n",
        "        let otro = 2\n",
        "    let salida = base\n",
    ))
    .unwrap();
    let HirStatement::If {
        then_branch,
        else_branch: Some(else_branch),
        ..
    } = &mut hir.principal.as_mut().unwrap().statements[1]
    else {
        panic!("expected if with else");
    };
    let HirStatement::Let {
        symbol: sibling_symbol,
        ..
    } = &then_branch.statements[0]
    else {
        panic!("expected then-branch local");
    };
    let HirStatement::Let { value, .. } = &mut else_branch.statements[0] else {
        panic!("expected else-branch local");
    };
    value.kind = HirExprKind::Local(*sibling_symbol);
    value.ty = HirType::Integer {
        bits: 64,
        signed: true,
    };
    assert!(hir.validate().is_err());
}

#[test]
fn inferred_function_return_types_are_preserved_in_hir_and_calls() {
    let hir = lower(concat!(
        "funcion obtener():\n",
        "    retornar 42\n",
        "principal:\n",
        "    let resultado = obtener() + 1\n",
    ))
    .unwrap();
    assert_eq!(
        hir.functions[0].return_type,
        Some(HirType::Integer {
            bits: 64,
            signed: true,
        })
    );
    hir.validate().unwrap();
}

#[test]
fn infers_unit_for_unannotated_functions_without_value_returns() {
    let hir = lower(concat!(
        "funcion inicializar():\n",
        "    let valor = 1\n",
        "principal:\n",
        "    let resultado: Unidad = inicializar()\n",
    ))
    .unwrap();
    assert_eq!(hir.functions[0].return_type, Some(HirType::Unit));
    hir.validate().unwrap();
}

#[test]
fn verifier_rejects_unknown_types_and_missing_function_results() {
    let mut hir = lower(concat!(
        "funcion iniciar():\n",
        "    retornar\n",
        "principal:\n",
        "    let valor = 1\n",
    ))
    .unwrap();
    hir.functions[0].return_type = None;
    let HirStatement::Let { value, .. } = &mut hir.principal.as_mut().unwrap().statements[0] else {
        panic!("expected principal local");
    };
    value.ty = HirType::Unknown;
    assert!(hir.validate().is_err());
}

#[test]
fn verifier_rejects_malformed_module_paths() {
    let mut hir = lower("modulo app.core\nprincipal:\n    let valor = 1\n").unwrap();
    hir.module = Some("app..core".into());
    assert!(
        hir.validate()
            .unwrap_err()
            .iter()
            .any(|error| error.message.contains("Ruta de módulo HIR inválida"))
    );
}

#[test]
fn lowering_rejects_duplicate_principal_blocks() {
    let errors = lower(concat!(
        "principal:\n",
        "    let primero = 1\n",
        "principal:\n",
        "    let segundo = 2\n",
    ))
    .unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("Bloque principal duplicado")),
        "{errors:#?}"
    );
}

#[test]
fn verifier_rejects_non_unit_function_that_can_fall_through() {
    let errors = lower(concat!(
        "funcion obtener(condicion: Booleano):\n",
        "    si condicion:\n",
        "        retornar 1\n",
    ))
    .unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("puede finalizar sin retornar")),
        "{errors:#?}"
    );
}

#[test]
fn verifier_accepts_constant_true_return_and_non_fallthrough_loop() {
    let conditional = lower(concat!(
        "funcion obtener():\n",
        "    si verdadero:\n",
        "        retornar 1\n",
    ))
    .unwrap();
    conditional.validate().unwrap();

    let arithmetic = lower(concat!(
        "funcion obtener():\n",
        "    si 1 + 1 == 2:\n",
        "        retornar 1\n",
    ))
    .unwrap();
    arithmetic.validate().unwrap();

    let text = lower(concat!(
        "funcion obtener():\n",
        "    si \"aflyx\" == \"aflyx\":\n",
        "        retornar 1\n",
    ))
    .unwrap();
    text.validate().unwrap();

    let infinite = lower(concat!(
        "funcion esperar() -> Entero32:\n",
        "    mientras verdadero:\n",
        "        continuar\n",
    ))
    .unwrap();
    infinite.validate().unwrap();
}

#[test]
fn verifier_rejects_duplicate_function_names() {
    let mut hir = lower(concat!(
        "funcion primero():\n",
        "    retornar\n",
        "funcion segundo():\n",
        "    retornar\n",
    ))
    .unwrap();
    hir.functions[1].name = "primero".into();
    assert!(
        hir.validate()
            .unwrap_err()
            .iter()
            .any(|error| error.message.contains("Nombre de función duplicado"))
    );
}

#[test]
fn verifier_accepts_return_guarded_by_identical_symbol_identity() {
    let hir = lower(concat!(
        "funcion obtener(valor: Entero32):\n",
        "    si valor == valor:\n",
        "        retornar valor\n",
    ))
    .unwrap();
    hir.validate().unwrap();
}

#[test]
fn verifier_accepts_non_fallthrough_loop_from_symbol_identity() {
    let hir = lower(concat!(
        "funcion esperar(valor: Entero32) -> Entero32:\n",
        "    mientras valor == valor:\n",
        "        continuar\n",
    ))
    .unwrap();
    hir.validate().unwrap();
}

#[test]
fn lowering_supports_explicit_decimal_precision_casts() {
    let hir = lower(concat!(
        "funcion calcular(valor: Real64) -> Decimal64:\n",
        "    retornar Decimal64(valor)\n",
    ))
    .unwrap();
    hir.validate().unwrap();
}

#[test]
fn lowers_and_verifies_text_concatenation() {
    let hir = lower(concat!(
        "funcion saludar(nombre: Texto) -> Texto:\n",
        "    retornar \"Hola, \" + nombre\n",
    ))
    .unwrap();
    hir.validate().unwrap();
    let HirStatement::Return {
        value: Some(value), ..
    } = &hir.functions[0].body.statements[0]
    else {
        panic!("expected return");
    };
    assert_eq!(value.ty, HirType::Text);
    assert!(
        matches!(&value.kind, HirExprKind::Binary { operator, .. } if operator == &HirBinaryOp::Add)
    );
}

#[test]
fn verifier_rejects_effects_not_propagated_to_the_caller() {
    let mut hir = lower(concat!(
        "funcion leer(ruta: Texto) -> Texto necesita Fs falla IoError:\n",
        "    retornar ruta\n",
        "funcion envolver(texto: Texto) -> Texto:\n",
        "    retornar texto\n",
        "funcion usar(ruta: Texto) -> Texto necesita Fs falla IoError:\n",
        "    si verdadero:\n",
        "        retornar envolver(leer(ruta))\n",
        "    sino:\n",
        "        retornar ruta\n",
    ))
    .unwrap();
    hir.functions[2].required_capabilities.clear();
    hir.functions[2].possible_failures.clear();
    let errors = hir.validate().unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("falta la capacidad 'Fs'")),
        "{errors:#?}"
    );
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("falta declarar el error 'IoError'")),
        "{errors:#?}"
    );
}

#[test]
fn verifier_rejects_invalid_effect_identifiers() {
    let mut hir = lower(concat!(
        "funcion leer(ruta: Texto) -> Texto necesita Fs:\n",
        "    retornar ruta\n",
    ))
    .unwrap();
    hir.functions[0].required_capabilities[0].name = String::new();
    assert!(
        hir.validate()
            .unwrap_err()
            .iter()
            .any(|error| error.message.contains("Nombre de capacidad HIR inválido"))
    );
}

#[test]
fn hir_constant_text_concatenation_proves_returning_branch() {
    let hir = lower(concat!(
        "funcion elegir() -> Entero32:\n",
        "    si \"A\" + \"B\" == \"AB\":\n",
        "        retornar 1\n",
    ))
    .unwrap();
    hir.validate().unwrap();
}

#[test]
fn verifier_rejects_invalid_symbol_names_and_owners() {
    let mut hir = lower("principal:\n    let valor = 1\n").unwrap();
    hir.symbols[0].name.clear();
    assert!(
        hir.validate()
            .unwrap_err()
            .iter()
            .any(|error| { error.message.contains("Nombre de símbolo HIR inválido") })
    );

    let mut function_hir = lower(concat!(
        "funcion identidad(valor: Entero32) -> Entero32:\n",
        "    retornar valor\n",
    ))
    .unwrap();
    let parameter = function_hir.functions[0].parameters[0].symbol;
    function_hir.symbols[parameter.0].owner = Some("propietario inválido".to_owned());
    assert!(function_hir.validate().unwrap_err().iter().any(|error| {
        error
            .message
            .contains("Propietario de símbolo HIR inválido")
    }));
}

#[test]
fn verifier_rejects_mutable_function_and_parameter_symbols() {
    let mut hir = lower(concat!(
        "funcion identidad(valor: Entero32) -> Entero32:\n",
        "    retornar valor\n",
    ))
    .unwrap();
    hir.symbols[hir.functions[0].symbol.0].mutable = true;
    hir.symbols[hir.functions[0].parameters[0].symbol.0].mutable = true;
    let errors = hir.validate().unwrap_err();
    assert!(
        errors.iter().any(|error| {
            error
                .message
                .contains("La identidad/nombre de función no coincide con la tabla de símbolos")
        }),
        "{errors:#?}"
    );
    assert!(
        errors.iter().any(|error| {
            error
                .message
                .contains("Parámetro HIR asociado a una función o nombre incorrecto")
        }),
        "{errors:#?}"
    );
}

#[test]
fn verifier_rejects_duplicate_names_in_one_scope_but_allows_nested_shadowing() {
    let mut duplicate = lower(concat!(
        "principal:\n",
        "    let primero = 1\n",
        "    let segundo = 2\n",
    ))
    .unwrap();
    duplicate.symbols[1].name = "primero".to_owned();
    assert!(duplicate.validate().unwrap_err().iter().any(|error| {
        error
            .message
            .contains("Nombre local duplicado en el mismo ámbito HIR")
    }));

    let nested = lower(concat!(
        "principal:\n",
        "    let valor = 1\n",
        "    si verdadero:\n",
        "        let valor = 2\n",
    ))
    .unwrap();
    nested.validate().unwrap();
}

#[test]
fn verifier_rejects_duplicate_parameter_names() {
    let mut hir = lower(concat!(
        "funcion sumar(a: Entero32, b: Entero32) -> Entero32:\n",
        "    retornar a + b\n",
    ))
    .unwrap();
    hir.functions[0].parameters[1].name = "a".to_owned();
    let second = hir.functions[0].parameters[1].symbol;
    hir.symbols[second.0].name = "a".to_owned();
    assert!(
        hir.validate()
            .unwrap_err()
            .iter()
            .any(|error| { error.message.contains("Nombre de parámetro duplicado") })
    );
}

#[test]
fn verifier_keeps_principal_as_the_host_authority_boundary() {
    let hir = lower(concat!(
        "funcion abrir() necesita Fs falla IoError:\n",
        "    retornar\n",
        "principal:\n",
        "    let dato = abrir()\n",
    ))
    .unwrap();
    hir.validate().unwrap();
}

#[test]
fn lowers_function_contracts_and_result_placeholder_into_hir() {
    let hir = lower(concat!(
        "modulo contratos\n",
        "funcion positivo(x: Entero64) -> Entero64:\n",
        "    requiere x > 0\n",
        "    garantiza resultado > 0\n",
        "    retornar x\n",
        "principal:\n",
        "    let salida = positivo(1)\n",
    ))
    .unwrap();

    let function = &hir.functions[0];
    assert_eq!(function.preconditions.len(), 1);
    assert_eq!(function.postconditions.len(), 1);
    let HirExprKind::Binary { left, .. } = &function.postconditions[0].kind else {
        panic!("expected postcondition comparison");
    };
    assert!(matches!(&left.kind, HirExprKind::Result));
    assert_eq!(
        left.ty,
        HirType::Integer {
            bits: 64,
            signed: true
        }
    );
    hir.validate().unwrap();
}

#[test]
fn verifier_rejects_result_placeholder_outside_postconditions() {
    let mut hir = lower(concat!(
        "funcion positivo(x: Entero64) -> Entero64:\n",
        "    garantiza resultado > 0\n",
        "    retornar x\n",
    ))
    .unwrap();
    let HirStatement::Return {
        value: Some(value), ..
    } = &mut hir.functions[0].body.statements[0]
    else {
        panic!("expected function return");
    };
    value.kind = HirExprKind::Result;
    assert!(hir.validate().is_err());
}

#[test]
fn unary_plus_is_represented_by_a_typed_hir_opcode() {
    assert_eq!(HirUnaryOp::try_from("+"), Ok(HirUnaryOp::Positive));
    assert_eq!(HirUnaryOp::Positive.as_str(), "+");
}
