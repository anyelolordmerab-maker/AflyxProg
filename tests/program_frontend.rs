use aflyx::numeric::IntegerBound;
use aflyx::program::{Item, Statement, parse_program};

#[test]
fn parses_module_function_and_principal() {
    let source = "\
modulo ejemplo

funcion doble(x: Entero64) -> Entero64:
    retornar x * 2

principal:
    let resultado = 42
";

    let (program, errors) = parse_program(source);

    assert!(errors.is_empty(), "{errors:#?}");
    assert_eq!(program.module.as_deref(), Some("ejemplo"));
    assert_eq!(program.items.len(), 2);

    match &program.items[0] {
        Item::Function(function) => {
            assert_eq!(function.name, "doble");
            assert_eq!(function.parameters.len(), 1);
            assert_eq!(function.parameters[0].name, "x");
            assert_eq!(function.parameters[0].type_name, "Entero64");
            assert_eq!(function.return_type.as_deref(), Some("Entero64"));
            assert_eq!(function.body.statements.len(), 1);
            assert!(matches!(
                function.body.statements[0],
                Statement::Return { .. }
            ));
        }
        other => panic!("Se esperaba una función: {other:#?}"),
    }

    match &program.items[1] {
        Item::Principal(block) => {
            assert_eq!(block.statements.len(), 1);
            assert!(matches!(
                block.statements[0],
                Statement::Let { mutable: false, .. }
            ));
        }
        other => panic!("Se esperaba principal: {other:#?}"),
    }
}

#[test]
fn parses_mutable_variable() {
    let source = "principal:\n    var contador = 10\n";
    let (program, errors) = parse_program(source);

    assert!(errors.is_empty(), "{errors:#?}");

    let Item::Principal(block) = &program.items[0] else {
        panic!("Falta principal");
    };

    assert!(matches!(
        block.statements[0],
        Statement::Let { mutable: true, .. }
    ));
}

#[test]
fn rejects_inconsistent_indentation() {
    let source = "principal:\n    let x = 1\n  let y = 2\n";
    let (_, errors) = parse_program(source);

    assert!(!errors.is_empty());
}

#[test]
fn rejects_unknown_statements() {
    let source = "principal:\n    hacer_algo\n";
    let (_, errors) = parse_program(source);

    assert!(!errors.is_empty());
}

#[test]
fn rejects_missing_function_parameter_type() {
    let source = "funcion sumar(x):\n    retornar x\n";
    let (_, errors) = parse_program(source);

    assert!(!errors.is_empty());
}

#[test]
fn rejects_tabs_in_indentation() {
    let source = "principal:\n\tlet x = 1\n";
    let (_, errors) = parse_program(source);

    assert!(!errors.is_empty());
}

#[test]
fn expression_name_span_is_absolute() {
    let source = "principal:\n    let x = variable\n";
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");

    let Item::Principal(block) = &program.items[0] else {
        panic!()
    };
    let Statement::Let {
        value: aflyx::parser::Expr::Name(_, span),
        ..
    } = &block.statements[0]
    else {
        panic!()
    };

    assert_eq!(&source[span.start..span.end], "variable");
}

#[test]
fn binary_expression_span_is_absolute() {
    let source = "principal:\n    let x = izquierda + derecha\n";
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");

    let Item::Principal(block) = &program.items[0] else {
        panic!()
    };
    let Statement::Let { value, .. } = &block.statements[0] else {
        panic!()
    };

    assert_eq!(
        &source[value.span().start..value.span().end],
        "izquierda + derecha"
    );
}

#[test]
fn nested_call_spans_are_absolute() {
    let source = "principal:\n    let x = externa(interna(valor))\n";
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");

    let Item::Principal(block) = &program.items[0] else {
        panic!()
    };
    let Statement::Let { value, .. } = &block.statements[0] else {
        panic!()
    };

    assert_eq!(
        &source[value.span().start..value.span().end],
        "externa(interna(valor))"
    );

    let aflyx::parser::Expr::Call { arguments, .. } = value else {
        panic!()
    };
    assert_eq!(
        &source[arguments[0].span().start..arguments[0].span().end],
        "interna(valor)"
    );
}

#[test]
fn expression_spans_respect_utf8_prefix() {
    let source = "modulo ñ\n\nprincipal:\n    let x = variable\n";
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");

    let Item::Principal(block) = &program.items[0] else {
        panic!()
    };
    let Statement::Let { value, .. } = &block.statements[0] else {
        panic!()
    };

    assert_eq!(&source[value.span().start..value.span().end], "variable");
}

#[test]
fn parses_while_loop_and_absolute_condition_span() {
    let source = "principal:\n    mientras 1 < 2:\n        let x = 1\n";
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");

    let Item::Principal(block) = &program.items[0] else {
        panic!("Falta principal");
    };
    let Statement::While {
        condition, body, ..
    } = &block.statements[0]
    else {
        panic!("Se esperaba mientras");
    };

    assert_eq!(
        &source[condition.span().start..condition.span().end],
        "1 < 2"
    );
    assert_eq!(body.statements.len(), 1);
}

#[test]
fn parses_explicit_local_type_annotations() {
    let source = "principal:\n    let total: Entero64 = 42\n    var activo: Booleano = verdadero\n";
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");
    let Item::Principal(block) = &program.items[0] else {
        panic!("Falta principal")
    };
    assert!(matches!(
        &block.statements[0],
        Statement::Let { name, type_name: Some(ty), mutable: false, .. }
            if name == "total" && ty == "Entero64"
    ));
    assert!(matches!(
        &block.statements[1],
        Statement::Let { name, type_name: Some(ty), mutable: true, .. }
            if name == "activo" && ty == "Booleano"
    ));
}

#[test]
fn parses_qualified_module_paths() {
    let source = "modulo app.usuarios.modelo\n\nprincipal:\n    let id = 1\n";
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");
    assert_eq!(program.module.as_deref(), Some("app.usuarios.modelo"));
}

#[test]
fn rejects_malformed_qualified_module_paths() {
    for source in [
        "modulo app..usuarios\n\nprincipal:\n    let id = 1\n",
        "modulo app.\n\nprincipal:\n    let id = 1\n",
        "modulo .usuarios\n\nprincipal:\n    let id = 1\n",
    ] {
        let (_, errors) = parse_program(source);
        assert!(!errors.is_empty(), "accepted invalid module path: {source}");
    }
}

#[test]
fn hash_line_comments_are_ignored_without_consuming_newlines() {
    let source = "# módulo de ejemplo\nprincipal:\n    let valor = 1 # comentario final\n    let texto = \"# no es comentario\"\n";
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");
    let Item::Principal(block) = &program.items[0] else {
        panic!("Falta principal");
    };
    assert_eq!(block.statements.len(), 2);
}

#[test]
fn empty_module_declaration_has_one_precise_diagnostic() {
    let (_, errors) = parse_program("modulo\n\nprincipal:\n    let valor = 1\n");
    assert_eq!(
        errors
            .iter()
            .filter(|error| error.message.contains("módulo"))
            .count(),
        1,
        "{errors:#?}"
    );
}

#[test]
fn malformed_program_and_expression_corpus_never_panics() {
    let programs = [
        "",
        " ",
        "principal",
        "principal:",
        "principal:\n    ",
        "principal:\n  let x = 1\n",
        "funcion",
        "funcion f(",
        "funcion f(x: Entero32)\n",
        "modulo",
        "modulo app..core\nprincipal:\n    retornar\n",
        "principal:\n    let x = (1 + 2\n",
        "principal:\n    si verdadero:\n        romper\n",
        "principal:\n    mientras verdadero:\n",
        "principal:\n    let x = \"sin cerrar\n",
        "principal:\n    let x = @@@\n",
    ];
    for source in programs {
        assert!(
            std::panic::catch_unwind(|| parse_program(source)).is_ok(),
            "parse_program panicked for {source:?}"
        );
    }

    let expressions = ["", "(", "1 +", "1 + )", "f(", "!", "-", "\"sin cerrar"];
    for source in expressions {
        assert!(
            std::panic::catch_unwind(|| aflyx::parser::parse_expression(source)).is_ok(),
            "parse_expression panicked for {source:?}"
        );
    }
}

#[test]
fn parser_survives_deterministic_malformed_source_corpus() {
    const ALPHABET: &[&str] = &[
        "a", "Z", "á", "1", "0", "_", ".", ":", "(", ")", "[", "]", "{", "}", "\"", "'", "\\", "#",
        "@", "\n", "\t", " ", "-", "+", "=", "<", ">",
    ];
    let mut state = 0xAF1E_2026_u64;
    for case in 0..512 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let length = (state as usize % 48) + 1;
        let mut source = String::new();
        for _ in 0..length {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            source.push_str(ALPHABET[state as usize % ALPHABET.len()]);
        }
        assert!(
            std::panic::catch_unwind(|| parse_program(&source)).is_ok(),
            "parse_program panicked in generated case {case}: {source:?}"
        );
        assert!(
            std::panic::catch_unwind(|| aflyx::parser::parse_expression(&source)).is_ok(),
            "parse_expression panicked in generated case {case}: {source:?}"
        );
    }
}

#[test]
fn expression_parser_rejects_excessive_nesting_without_panicking() {
    let source = format!("{}1{}", "(".repeat(300), ")".repeat(300));
    let (expression, diagnostics) = aflyx::parser::parse_expression(&source);
    assert!(expression.is_none());
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic
                .message
                .contains("profundidad máxima de anidamiento de expresiones")
        }),
        "{diagnostics:#?}"
    );
}

#[test]
fn program_parser_rejects_excessive_block_nesting_without_panicking() {
    let mut source = String::from("principal:\n");
    for depth in 1..=140 {
        source.push_str(&" ".repeat(depth * 4));
        source.push_str("si verdadero:\n");
    }
    source.push_str(&" ".repeat(141 * 4));
    source.push_str("let valor = 1\n");
    let (_, diagnostics) = parse_program(&source);
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic
                .message
                .contains("profundidad máxima de anidamiento de bloques")
        }),
        "{diagnostics:#?}"
    );
}

#[test]
fn parses_contract_clauses_without_executing_them_as_body_statements() {
    let source = concat!(
        "funcion doble(x: Entero64) -> Entero64:\n",
        "    requiere x >= 0\n",
        "    garantiza resultado == x * 2\n",
        "    retornar x * 2\n",
    );
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");
    let Item::Function(function) = &program.items[0] else {
        panic!("Falta la función");
    };
    assert_eq!(function.preconditions.len(), 1);
    assert_eq!(function.postconditions.len(), 1);
    assert_eq!(function.body.statements.len(), 1);
    assert!(matches!(
        function.body.statements[0],
        Statement::Return { .. }
    ));
}

#[test]
fn rejects_contract_clauses_after_function_body_started() {
    let source = concat!(
        "funcion identidad(x: Entero64) -> Entero64:\n",
        "    retornar x\n",
        "    requiere x >= 0\n",
    );
    let (_, errors) = parse_program(source);
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("deben preceder al cuerpo")),
        "{errors:#?}"
    );
}


#[test]
fn numeric_range_distinguishes_exclusive_and_inclusive_endpoints() {
    let source = concat!(
        "funcion exclusivo() -> Entero8 numerico rango=1..10:\n",
        "    retornar 1\n",
        "funcion inclusivo() -> Entero8 numerico rango=1..=10:\n",
        "    retornar 1\n",
        "principal:\n",
        "    let dummy = 0\n",
    );
    let (program, errors) = parse_program(source);
    assert!(errors.is_empty(), "{errors:#?}");

    let Item::Function(exclusive) = &program.items[0] else {
        panic!("Se esperaba la función exclusiva");
    };
    let exclusive = exclusive.numeric_policy.integer_range.unwrap();
    assert_eq!(exclusive.minimum, IntegerBound::Unsigned(1));
    assert_eq!(exclusive.maximum, IntegerBound::Unsigned(9));

    let Item::Function(inclusive) = &program.items[1] else {
        panic!("Se esperaba la función inclusiva");
    };
    let inclusive = inclusive.numeric_policy.integer_range.unwrap();
    assert_eq!(inclusive.minimum, IntegerBound::Unsigned(1));
    assert_eq!(inclusive.maximum, IntegerBound::Unsigned(10));
}
