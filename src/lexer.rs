use crate::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Identifier(String),
    True,
    False,
    And,
    Or,
    Number(String),
    String(String),

    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Comma,
    Colon,
    Semicolon,
    Dot,

    Equal,
    EqualEqual,
    Bang,
    BangEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Arrow,

    Newline,
    Indent,
    Dedent,
    Eof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub struct Lexer<'a> {
    source: &'a str,
    position: usize,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a str) -> Self {
        Self {
            source,
            position: 0,
            tokens: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.source[self.position..].chars().next()
    }

    fn peek_next(&self) -> Option<char> {
        let mut chars = self.source[self.position..].chars();
        chars.next()?;
        chars.next()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.position += ch.len_utf8();
        Some(ch)
    }

    fn emit(&mut self, kind: TokenKind, start: usize) {
        self.tokens.push(Token {
            kind,
            span: Span::new(start, self.position),
        });
    }

    fn error(&mut self, message: impl Into<String>, start: usize) {
        self.diagnostics.push(Diagnostic {
            message: message.into(),
            span: Span::new(start, self.position.max(start)),
        });
    }

    fn identifier_start(ch: char) -> bool {
        ch == '_' || ch.is_alphabetic()
    }

    fn identifier_continue(ch: char) -> bool {
        ch == '_' || ch.is_alphanumeric()
    }

    fn scan_identifier(&mut self, start: usize) {
        while self.peek().is_some_and(Self::identifier_continue) {
            self.advance();
        }

        let value = self.source[start..self.position].to_owned();
        let kind = match value.as_str() {
            "verdadero" => TokenKind::True,
            "falso" => TokenKind::False,
            "y" => TokenKind::And,
            "o" => TokenKind::Or,
            _ => TokenKind::Identifier(value),
        };
        self.emit(kind, start);
    }

    fn scan_number(&mut self, start: usize) {
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.advance();
        }

        let decimal_literal =
            self.peek() == Some('.') && self.peek_next().is_some_and(|c| c.is_ascii_digit());
        if decimal_literal {
            self.advance();
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.advance();
            }
        }

        let value = self.source[start..self.position].to_owned();
        self.emit(TokenKind::Number(value), start);
    }

    fn scan_string(&mut self, start: usize) {
        let mut value = String::new();

        loop {
            match self.advance() {
                None => {
                    self.error("Cadena sin cerrar", start);
                    return;
                }
                Some('"') => {
                    self.emit(TokenKind::String(value), start);
                    return;
                }
                Some('\n') => {
                    self.error("Salto de línea dentro de una cadena", start);
                    return;
                }
                Some('\\') => match self.advance() {
                    Some('n') => value.push('\n'),
                    Some('r') => value.push('\r'),
                    Some('t') => value.push('\t'),
                    Some('"') => value.push('"'),
                    Some('\\') => value.push('\\'),
                    Some(other) => {
                        self.error(
                            format!("Escape no reconocido: \\{other}"),
                            self.position - other.len_utf8() - 1,
                        );
                        value.push(other);
                    }
                    None => {
                        self.error("Escape incompleto", start);
                        return;
                    }
                },
                Some(ch) => value.push(ch),
            }
        }
    }

    pub fn tokenize(mut self) -> (Vec<Token>, Vec<Diagnostic>) {
        while let Some(ch) = self.peek() {
            let start = self.position;

            match ch {
                ' ' | '\t' | '\r' => {
                    self.advance();
                }
                '\n' => {
                    self.advance();
                    self.emit(TokenKind::Newline, start);
                }
                '#' => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.advance();
                    }
                }
                '/' if self.peek_next() == Some('/') => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.advance();
                    }
                }
                '"' => {
                    self.advance();
                    self.scan_string(start);
                }
                c if Self::identifier_start(c) => {
                    self.advance();
                    self.scan_identifier(start);
                }
                c if c.is_ascii_digit() => {
                    self.advance();
                    self.scan_number(start);
                }
                '+' => {
                    self.advance();
                    self.emit(TokenKind::Plus, start);
                }
                '-' => {
                    self.advance();
                    if self.peek() == Some('>') {
                        self.advance();
                        self.emit(TokenKind::Arrow, start);
                    } else {
                        self.emit(TokenKind::Minus, start);
                    }
                }
                '*' => {
                    self.advance();
                    self.emit(TokenKind::Star, start);
                }
                '/' => {
                    self.advance();
                    self.emit(TokenKind::Slash, start);
                }
                '%' => {
                    self.advance();
                    self.emit(TokenKind::Percent, start);
                }
                '(' => {
                    self.advance();
                    self.emit(TokenKind::LeftParen, start);
                }
                ')' => {
                    self.advance();
                    self.emit(TokenKind::RightParen, start);
                }
                '{' => {
                    self.advance();
                    self.emit(TokenKind::LeftBrace, start);
                }
                '}' => {
                    self.advance();
                    self.emit(TokenKind::RightBrace, start);
                }
                '[' => {
                    self.advance();
                    self.emit(TokenKind::LeftBracket, start);
                }
                ']' => {
                    self.advance();
                    self.emit(TokenKind::RightBracket, start);
                }
                ',' => {
                    self.advance();
                    self.emit(TokenKind::Comma, start);
                }
                ':' => {
                    self.advance();
                    self.emit(TokenKind::Colon, start);
                }
                ';' => {
                    self.advance();
                    self.emit(TokenKind::Semicolon, start);
                }
                '.' => {
                    self.advance();
                    self.emit(TokenKind::Dot, start);
                }
                '=' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::EqualEqual, start);
                    } else {
                        self.emit(TokenKind::Equal, start);
                    }
                }
                '!' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::BangEqual, start);
                    } else {
                        self.emit(TokenKind::Bang, start);
                    }
                }
                '<' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::LessEqual, start);
                    } else {
                        self.emit(TokenKind::Less, start);
                    }
                }
                '>' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::GreaterEqual, start);
                    } else {
                        self.emit(TokenKind::Greater, start);
                    }
                }
                other => {
                    self.advance();
                    self.error(format!("Carácter no válido: {other}"), start);
                }
            }
        }

        self.tokens.push(Token {
            kind: TokenKind::Eof,
            span: Span::new(self.position, self.position),
        });

        (self.tokens, self.diagnostics)
    }
}
