use crate::lexer::{Lexer, Token, TokenKind};
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(String, Span),
    String(String, Span),
    Bool(bool, Span),
    Name(String, Span),
    Call {
        callee: Box<Expr>,
        arguments: Vec<Expr>,
        span: Span,
    },
    Unary {
        operator: String,
        operand: Box<Expr>,
        span: Span,
    },
    Binary {
        left: Box<Expr>,
        operator: String,
        right: Box<Expr>,
        span: Span,
    },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Self::Number(_, s) | Self::String(_, s) | Self::Name(_, s) | Self::Bool(_, s) => *s,
            Self::Call { span, .. }
            | Self::Unary { span, .. }
            | Self::Binary { span, .. } => *span,
        }
    }
    pub(crate) fn shift_spans(&mut self, offset: usize) {
        fn shift(span: &mut Span, offset: usize) {
            *span = Span::new(span.start + offset, span.end + offset);
        }

        match self {
            Self::Number(_, span)
            | Self::String(_, span)
            | Self::Name(_, span)
            | Self::Bool(_, span) => {
                shift(span, offset);
            }
            Self::Call {
                callee,
                arguments,
                span,
            } => {
                callee.shift_spans(offset);
                for argument in arguments {
                    argument.shift_spans(offset);
                }
                shift(span, offset);
            }
            Self::Unary { operand, span, .. } => {
                operand.shift_spans(offset);
                shift(span, offset);
            }
            Self::Binary {
                left, right, span, ..
            } => {
                left.shift_spans(offset);
                right.shift_spans(offset);
                shift(span, offset);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParserLimits {
    pub max_expression_depth: usize,
    pub max_diagnostics: usize,
}

impl Default for ParserLimits {
    fn default() -> Self {
        Self {
            max_expression_depth: 256,
            max_diagnostics: 1_000,
        }
    }
}

pub struct Parser {
    tokens: Vec<Token>,
    current: usize,
    expression_depth: usize,
    diagnostics: Vec<Diagnostic>,
    limits: ParserLimits,
    diagnostics_truncated: bool,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self::with_limits(tokens, ParserLimits::default())
    }

    pub fn with_limits(mut tokens: Vec<Token>, limits: ParserLimits) -> Self {
        let has_eof = tokens
            .last()
            .is_some_and(|token| matches!(token.kind, TokenKind::Eof));

        if !has_eof {
            let end = tokens.last().map_or(0, |token| token.span.end);
            tokens.push(Token {
                kind: TokenKind::Eof,
                span: Span::new(end, end),
            });
        }

        Self {
            tokens,
            current: 0,
            expression_depth: 0,
            diagnostics: Vec::new(),
            limits,
            diagnostics_truncated: false,
        }
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.current.min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> Token {
        let token = self.peek().clone();
        if !matches!(token.kind, TokenKind::Eof) {
            self.current += 1;
        }
        token
    }

    fn error(&mut self, message: impl Into<String>, span: Span) {
        if self.limits.max_diagnostics == 0 || self.diagnostics_truncated {
            return;
        }
        let message = message.into();
        let code = crate::diagnostics::parser_diagnostic_code(&message);
        let diagnostic = Diagnostic::with_code(code, message, span);
        if self.diagnostics.len() < self.limits.max_diagnostics {
            self.diagnostics.push(diagnostic);
        } else {
            if let Some(last) = self.diagnostics.last_mut() {
                last.code = Some("PAR0099".into());
                last.message =
                    "Se omitieron diagnósticos adicionales por el límite configurado".into();
                last.span = diagnostic.span;
            }
            self.diagnostics_truncated = true;
        }
    }

    fn precedence(kind: &TokenKind) -> Option<u8> {
        match kind {
            // Null coalescing is right-associative and binds more weakly than
            // boolean disjunction, matching its fallback semantics.
            TokenKind::NullCoalesce => Some(1),
            TokenKind::Or => Some(2),
            TokenKind::And => Some(3),
            TokenKind::Pipe => Some(4),
            TokenKind::Caret => Some(5),
            TokenKind::Ampersand => Some(6),
            TokenKind::EqualEqual | TokenKind::BangEqual => Some(7),
            TokenKind::Less
            | TokenKind::LessEqual
            | TokenKind::Greater
            | TokenKind::GreaterEqual => Some(8),
            TokenKind::ShiftLeft | TokenKind::ShiftRight => Some(9),
            TokenKind::Plus | TokenKind::Minus => Some(10),
            TokenKind::Star | TokenKind::Slash | TokenKind::FloorDivide | TokenKind::Percent => {
                Some(11)
            }
            TokenKind::Power => Some(12),
            _ => None,
        }
    }

    fn is_comparison_operator(kind: &TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::EqualEqual
                | TokenKind::BangEqual
                | TokenKind::Less
                | TokenKind::LessEqual
                | TokenKind::Greater
                | TokenKind::GreaterEqual
        )
    }

    fn is_comparison_expression(expression: &Expr) -> bool {
        matches!(
            expression,
            Expr::Binary { operator, .. }
                if matches!(operator.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=")
        )
    }

    fn operator(kind: &TokenKind) -> Option<&'static str> {
        Some(match kind {
            TokenKind::NullCoalesce => "??",
            TokenKind::Or => "o",
            TokenKind::And => "y",
            TokenKind::Pipe => "|",
            TokenKind::Caret => "^",
            TokenKind::Ampersand => "&",
            TokenKind::ShiftLeft => "<<",
            TokenKind::ShiftRight => ">>",
            TokenKind::Power => "**",
            TokenKind::FloorDivide => "//",
            TokenKind::EqualEqual => "==",
            TokenKind::BangEqual => "!=",
            TokenKind::Less => "<",
            TokenKind::LessEqual => "<=",
            TokenKind::Greater => ">",
            TokenKind::GreaterEqual => ">=",
            TokenKind::Plus => "+",
            TokenKind::Minus => "-",
            TokenKind::Star => "*",
            TokenKind::Slash => "/",
            TokenKind::Percent => "%",
            _ => return None,
        })
    }

    fn prefix(&mut self) -> Option<Expr> {
        let token = self.advance();

        match token.kind {
            TokenKind::Number(value) => Some(Expr::Number(value, token.span)),
            TokenKind::String(value) => Some(Expr::String(value, token.span)),
            TokenKind::True => Some(Expr::Bool(true, token.span)),
            TokenKind::False => Some(Expr::Bool(false, token.span)),
            TokenKind::Identifier(value) => Some(Expr::Name(value, token.span)),
            TokenKind::Minus | TokenKind::Bang => {
                let operator = if matches!(token.kind, TokenKind::Minus) {
                    "-"
                } else {
                    "!"
                };
                // Power binds more tightly than unary operators; multiplication and
                // lower-precedence operators bind less tightly.
                let operand = self.expression(12)?;
                let span = Span::new(token.span.start, operand.span().end);
                Some(Expr::Unary {
                    operator: operator.to_owned(),
                    operand: Box::new(operand),
                    span,
                })
            }
            TokenKind::LeftParen => {
                let expr = self.expression(0)?;
                if matches!(self.peek().kind, TokenKind::RightParen) {
                    self.advance();
                    Some(expr)
                } else {
                    self.error("Se esperaba ')'", self.peek().span);
                    None
                }
            }
            _ => {
                self.error("Se esperaba una expresión", token.span);
                None
            }
        }
    }

    fn expression(&mut self, min_precedence: u8) -> Option<Expr> {
        if self.expression_depth >= self.limits.max_expression_depth {
            self.error(
                "Se excedió la profundidad máxima de anidamiento de expresiones",
                self.peek().span,
            );
            return None;
        }
        self.expression_depth += 1;
        let result = self.expression_inner(min_precedence);
        self.expression_depth -= 1;
        result
    }

    fn expression_inner(&mut self, min_precedence: u8) -> Option<Expr> {
        let mut left = self.prefix()?;

        loop {
            if matches!(self.peek().kind, TokenKind::LeftParen) {
                let opening = self.advance();
                let mut arguments = Vec::new();

                if !matches!(self.peek().kind, TokenKind::RightParen) {
                    loop {
                        let argument = self.expression(0)?;
                        arguments.push(argument);

                        if matches!(self.peek().kind, TokenKind::Comma) {
                            self.advance();
                            if matches!(self.peek().kind, TokenKind::RightParen) {
                                break;
                            }
                            continue;
                        }
                        break;
                    }
                }

                if !matches!(self.peek().kind, TokenKind::RightParen) {
                    self.error(
                        "Se esperaba ')' después de los argumentos",
                        self.peek().span,
                    );
                    return None;
                }

                let closing = self.advance();
                let span = Span::new(left.span().start, closing.span.end);
                let _ = opening;

                left = Expr::Call {
                    callee: Box::new(left),
                    arguments,
                    span,
                };
                continue;
            }

            let Some(precedence) = Self::precedence(&self.peek().kind) else {
                break;
            };

            if precedence < min_precedence {
                break;
            }

            if Self::is_comparison_operator(&self.peek().kind)
                && Self::is_comparison_expression(&left)
            {
                self.error(
                    "Las comparaciones no se pueden encadenar; combina comparaciones completas con un operador lógico",
                    self.peek().span,
                );
                return None;
            }

            let operator_token = self.advance();
            let operator = Self::operator(&operator_token.kind)?.to_owned();
            let right_minimum = if matches!(
                operator_token.kind,
                TokenKind::Power | TokenKind::NullCoalesce
            ) {
                precedence
            } else {
                precedence + 1
            };
            let right = self.expression(right_minimum)?;
            let span = Span::new(left.span().start, right.span().end);

            left = Expr::Binary {
                left: Box::new(left),
                operator,
                right: Box::new(right),
                span,
            };
        }

        Some(left)
    }

    pub fn parse_expression(mut self) -> (Option<Expr>, Vec<Diagnostic>) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }

        let expression = self.expression(0);

        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }

        if expression.is_some() && !matches!(self.peek().kind, TokenKind::Eof) {
            self.error(
                "Contenido inesperado después de la expresión",
                self.peek().span,
            );
        }

        (expression, self.diagnostics)
    }
}

pub fn parse_expression(source: &str) -> (Option<Expr>, Vec<Diagnostic>) {
    parse_expression_with_limits(
        source,
        super::lexer::LexerLimits::default(),
        ParserLimits::default(),
    )
}

pub fn parse_expression_with_limits(
    source: &str,
    lexer_limits: super::lexer::LexerLimits,
    parser_limits: ParserLimits,
) -> (Option<Expr>, Vec<Diagnostic>) {
    let (tokens, mut diagnostics) = Lexer::with_limits(source, lexer_limits).tokenize();
    let (expression, mut parser_diagnostics) =
        parse_expression_with_tokens(tokens, parser_limits);

    diagnostics.append(&mut parser_diagnostics);
    (expression, diagnostics)
}

/// Parse a pre-tokenized source stream produced by the shared frontend model.
pub(crate) fn parse_expression_with_tokens(
    tokens: Vec<Token>,
    parser_limits: ParserLimits,
) -> (Option<Expr>, Vec<Diagnostic>) {
    Parser::with_limits(tokens, parser_limits).parse_expression()
}

#[cfg(test)]
mod extended_operator_tests {
    use super::{Expr, ParserLimits, parse_expression, parse_expression_with_limits};
    use crate::lexer::LexerLimits;

    #[test]
    fn parser_errors_emit_stable_codes() {
        let (_, diagnostics) = super::parse_expression("");
        assert!(!diagnostics.is_empty());
        assert!(diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code.as_deref().is_some()));
    }

    #[test]
    fn deterministic_adversarial_expression_corpus_never_emits_invalid_spans() {
        const ALPHABET: &[char] = &[
            'a', 'Z', '0', '1', '(', ')', '[', ']', '+', '-', '*', '/', '=', '<',
            '>', ',', ':', ' ', '\n', '\r', 'á', 'λ', '漢', '😀', '\u{200B}',
        ];
        let mut state = 0x7f4a_7c15_u32;
        let lexer_limits = LexerLimits::default();
        let parser_limits = ParserLimits {
            max_expression_depth: 64,
            max_diagnostics: 128,
        };

        for case in 0..512 {
            let mut source = String::new();
            for _ in 0..96 {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                source.push(ALPHABET[(state as usize) % ALPHABET.len()]);
            }

            let (expression, diagnostics) =
                parse_expression_with_limits(&source, lexer_limits, parser_limits);
            assert!(diagnostics.len() <= parser_limits.max_diagnostics, "case={case}");
            for diagnostic in diagnostics {
                assert!(diagnostic.span.start <= diagnostic.span.end, "case={case}");
                assert!(diagnostic.span.end <= source.len(), "case={case}");
                assert!(source.is_char_boundary(diagnostic.span.start), "case={case}");
                assert!(source.is_char_boundary(diagnostic.span.end), "case={case}");
            }
            if let Some(expression) = expression {
                fn check(expression: &Expr, source: &str, case: usize) {
                    let span = expression.span();
                    assert!(span.start <= span.end, "case={case}");
                    assert!(span.end <= source.len(), "case={case}");
                    assert!(source.is_char_boundary(span.start), "case={case}");
                    assert!(source.is_char_boundary(span.end), "case={case}");
                    match expression {
                        Expr::Call { callee, arguments, .. } => {
                            check(callee, source, case);
                            for argument in arguments { check(argument, source, case); }
                        }
                        Expr::Unary { operand, .. } => check(operand, source, case),
                        Expr::Binary { left, right, .. } => {
                            check(left, source, case);
                            check(right, source, case);
                        }
                        Expr::Number(..) | Expr::String(..) | Expr::Bool(..) | Expr::Name(..) => {}
                    }
                }
                check(&expression, &source, case);
            }
        }
    }

    #[test]
    fn null_coalescing_is_parsed_as_a_right_associative_fallback_operator() {
        let (expression, diagnostics) = parse_expression("a ?? b ?? c");
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let Some(Expr::Binary { operator, right, .. }) = expression else {
            panic!("expected null-coalescing binary expression");
        };
        assert_eq!(operator, "??");
        assert!(matches!(*right, Expr::Binary { ref operator, .. } if operator == "??"));
    }

    #[test]
    fn null_coalescing_binds_more_weakly_than_boolean_disjunction() {
        let (expression, diagnostics) = parse_expression("a o b ?? c");
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert!(matches!(expression, Some(Expr::Binary { ref operator, .. }) if operator == "??"));
    }

    #[test]
    fn rejects_chained_comparisons_and_accepts_logically_separated_comparisons() {
        for source in ["a < b < c", "a == b != c", "a < b == c", "a == b < c"] {
            let (expression, diagnostics) = parse_expression(source);
            assert!(expression.is_none(), "source={source:?}: {expression:#?}");
            assert!(
                diagnostics.iter().any(|diagnostic| {
                    diagnostic.message.contains("no se pueden encadenar")
                }),
                "source={source:?}: {diagnostics:#?}"
            );
        }

        let (expression, diagnostics) = parse_expression("a < b && c < d");
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert!(matches!(
            expression,
            Some(Expr::Binary { ref operator, .. }) if operator == "y"
        ));
    }

    #[test]
    fn parses_power_right_associatively_and_floor_division() {
        let (expr, diagnostics) = parse_expression("2 ** 3 ** 2 // 4");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let Some(Expr::Binary { operator, left, .. }) = expr else {
            panic!("expected binary expression");
        };
        assert_eq!(operator, "//");
        assert!(matches!(*left, Expr::Binary { ref operator, .. } if operator == "**"));
    }

    #[test]
    fn accepts_trailing_commas_in_call_arguments() {
        let (expr, diagnostics) = parse_expression("f(1, 2,)");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(matches!(
            expr,
            Some(Expr::Call { arguments, .. }) if arguments.len() == 2
        ));
    }

    #[test]
    fn parses_spanish_logical_negation() {
        let (expr, diagnostics) = parse_expression("no verdadero");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(matches!(
            expr,
            Some(Expr::Unary { operator, operand, .. })
                if operator == "!" && matches!(operand.as_ref(), Expr::Bool(true, _))
        ));
    }

    #[test]
    fn configurable_parser_depth_rejects_adversarial_nesting_without_panicking() {
        use super::{ParserLimits, parse_expression_with_limits};
        use crate::lexer::LexerLimits;

        let source = format!("{}1{}", "(".repeat(32), ")".repeat(32));
        let (expression, diagnostics) = parse_expression_with_limits(
            &source,
            LexerLimits::default(),
            ParserLimits {
                max_expression_depth: 8,
                max_diagnostics: 4,
            },
        );
        assert!(expression.is_none());
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| { diagnostic.message.contains("profundidad máxima") })
        );
    }

    #[test]
    fn malformed_and_truncated_expressions_never_panic() {
        for source in [
            "", "-", "(", "foo(", "foo(1,", "1 +", "2 **", "!!", "1 + (2 *",
        ] {
            let _ = parse_expression(source);
        }
    }

    #[test]
    fn unary_operators_bind_below_power_but_above_multiplication() {
        let (expr, diagnostics) = parse_expression("-2 * 3");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(matches!(
            expr,
            Some(Expr::Binary { ref operator, ref left, .. })
                if operator == "*" && matches!(left.as_ref(), Expr::Unary { .. })
        ));

        let (expr, diagnostics) = parse_expression("-2 ** 3");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(matches!(
            expr,
            Some(Expr::Unary { ref operand, .. })
                if matches!(operand.as_ref(), Expr::Binary { operator, .. } if operator == "**")
        ));

        let (expr, diagnostics) = parse_expression("2 ** -3");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(matches!(
            expr,
            Some(Expr::Binary { ref operator, ref right, .. })
                if operator == "**" && matches!(right.as_ref(), Expr::Unary { .. })
        ));
    }

    #[test]
    fn parses_bitwise_and_shift_precedence() {
        let (expr, diagnostics) = parse_expression("1 | 2 ^ 3 & 4 << 1");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(matches!(expr, Some(Expr::Binary { ref operator, .. }) if operator == "|"));
    }
}
