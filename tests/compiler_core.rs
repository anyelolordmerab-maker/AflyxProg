use aflyx::{
    lexer::{Lexer, TokenKind},
    parser::{Expr, parse_expression},
};

#[test]
fn lexer_recognizes_identifiers_and_numbers() {
    let (tokens, errors) = Lexer::new("modulo demo\n42").tokenize();

    assert!(errors.is_empty());
    assert!(matches!(&tokens[0].kind, TokenKind::Identifier(s) if s == "modulo"));
    assert!(matches!(&tokens[3].kind, TokenKind::Number(s) if s == "42"));
}

#[test]
fn lexer_reports_invalid_characters_without_panicking() {
    let (tokens, errors) = Lexer::new("a @ b").tokenize();

    assert_eq!(errors.len(), 1);
    assert!(matches!(&tokens[0].kind, TokenKind::Identifier(s) if s == "a"));
    assert!(matches!(&tokens[1].kind, TokenKind::Identifier(s) if s == "b"));
}

#[test]
fn lexer_reports_unclosed_strings() {
    let (_, errors) = Lexer::new("\"texto").tokenize();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].message, "Cadena sin cerrar");
}

#[test]
fn parser_respects_operator_precedence() {
    let (ast, errors) = parse_expression("1 + 2 * 3");

    assert!(errors.is_empty());
    let ast = ast.unwrap();

    match ast {
        Expr::Binary {
            operator, right, ..
        } => {
            assert_eq!(operator, "+");
            assert!(matches!(*right, Expr::Binary { operator, .. } if operator == "*"));
        }
        other => panic!("AST inesperado: {other:?}"),
    }
}

#[test]
fn parser_handles_parentheses() {
    let (ast, errors) = parse_expression("(1 + 2) * 3");
    assert!(errors.is_empty());
    assert!(matches!(ast, Some(Expr::Binary { operator, .. }) if operator == "*"));
}

#[test]
fn parser_rejects_trailing_tokens() {
    let (_, errors) = parse_expression("1 2");
    assert!(!errors.is_empty());
}

#[test]
fn parser_handles_empty_token_stream() {
    use aflyx::parser::Parser;

    let (ast, errors) = Parser::new(Vec::new()).parse_expression();

    assert!(ast.is_none());
    assert!(!errors.is_empty());
}

#[test]
fn lexer_error_spans_respect_utf8_boundaries() {
    let source = "é @";
    let (_, errors) = Lexer::new(source).tokenize();

    assert_eq!(errors.len(), 1);

    let span = errors[0].span;
    assert!(source.is_char_boundary(span.start));
    assert!(source.is_char_boundary(span.end));
    assert!(span.start <= span.end);
    assert!(span.end <= source.len());
}

#[test]
fn parser_handles_function_calls() {
    use aflyx::parser::{Expr, parse_expression};

    let (expr, diagnostics) = parse_expression("sumar(10, 20)");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");

    match expr.unwrap() {
        Expr::Call { arguments, .. } => assert_eq!(arguments.len(), 2),
        other => panic!("Se esperaba Call, recibido: {other:?}"),
    }
}

#[test]
fn parser_handles_nested_function_calls() {
    use aflyx::parser::{Expr, parse_expression};

    let (expr, diagnostics) = parse_expression("doble(sumar(2, 3))");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");

    match expr.unwrap() {
        Expr::Call { arguments, .. } => {
            assert!(matches!(arguments[0], Expr::Call { .. }));
        }
        other => panic!("Se esperaba Call, recibido: {other:?}"),
    }
}

#[test]
fn parser_rejects_unclosed_function_call() {
    use aflyx::parser::parse_expression;

    let (expr, diagnostics) = parse_expression("sumar(1, 2");
    assert!(expr.is_none());
    assert!(!diagnostics.is_empty());
}
