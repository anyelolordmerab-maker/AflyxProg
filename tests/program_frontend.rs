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
