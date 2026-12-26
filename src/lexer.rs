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
    FloorDivide,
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
    FatArrow,
    DoubleColon,
    Power,
    ShiftLeft,
    ShiftRight,
    Range,
    RangeInclusive,
    Ampersand,
    Pipe,
    Caret,
    Tilde,
    Question,
    At,
    ForAll,
    Exists,
    In,
    NotIn,
    Subset,
    SubsetEqual,
    Union,
    Intersection,
    Implies,
    Iff,
    Summation,
    Product,
    Integral,
    Partial,
    Nabla,
    SquareRoot,
    Infinity,
    ApproxEqual,
    Equivalent,
    Proportional,
    TensorProduct,
    DirectSum,
    InnerProduct,
    RealNumbers,
    IntegerNumbers,
    NaturalNumbers,
    RationalNumbers,
    ComplexNumbers,
    PrimeNumbers,
    PlusMinus,
    MinusPlus,
    Divides,
    Angle,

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

    // UAX #31: underscore is admitted as an additional start character.
    // The pinned unicode-ident crate keeps the XID tables deterministic across hosts.
    fn is_reserved_math_symbol(ch: char) -> bool {
        matches!(ch, 'ℝ' | 'ℤ' | 'ℕ' | 'ℚ' | 'ℂ' | 'ℙ')
    }

    fn identifier_start(ch: char) -> bool {
        ch == '_'
            || (unicode_ident::is_xid_start(ch) && !Self::is_reserved_math_symbol(ch))
    }

    fn identifier_continue(ch: char) -> bool {
        unicode_ident::is_xid_continue(ch)
            && !Self::is_forbidden_identifier_format(ch)
            && !Self::is_reserved_math_symbol(ch)
    }

    fn is_forbidden_identifier_format(ch: char) -> bool {
        matches!(
            ch,
            '\u{061c}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}'
        )
    }

    fn scan_identifier(&mut self, start: usize) {
        while self.peek().is_some_and(Self::identifier_continue) {
            self.advance();
        }

        let value = &self.source[start..self.position];
        let kind = match value {
            "verdadero" => TokenKind::True,
            "falso" => TokenKind::False,
            "y" => TokenKind::And,
            "o" => TokenKind::Or,
            _ => TokenKind::Identifier(value.to_owned()),
        };
        self.emit(kind, start);
    }

    fn scan_number(&mut self, start: usize) {
        // Radix-prefixed integers preserve their spelling for later typed parsing.
        if self.source[start..].starts_with("0x")
            || self.source[start..].starts_with("0X")
            || self.source[start..].starts_with("0b")
            || self.source[start..].starts_with("0B")
            || self.source[start..].starts_with("0o")
            || self.source[start..].starts_with("0O")
        {
            let prefix = self.advance();
            let radix = match prefix {
                Some('x' | 'X') => 16,
                Some('b' | 'B') => 2,
                Some('o' | 'O') => 8,
                _ => unreachable!("radix prefix was checked before scanning"),
            };
            let digits_start = self.position;
            while self.peek().is_some_and(|c| c == '_' || c.is_digit(radix)) {
                self.advance();
            }
            if self.position == digits_start {
                self.error("Literal entero sin dígitos después del prefijo", start);
            }
            if self.peek().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                let invalid_start = self.position;
                while self.peek().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    self.advance();
                }
                self.error(
                    format!("Dígito o separador no válido para base {radix}"),
                    invalid_start,
                );
            }
            let digits = &self.source[digits_start..self.position];
            if digits.starts_with('_') || digits.ends_with('_') || digits.contains("__") {
                self.error("Separadores numéricos mal colocados", start);
            }
            self.emit(
                TokenKind::Number(self.source[start..self.position].to_owned()),
                start,
            );
            return;
        }

        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '_') {
            self.advance();
        }
        let decimal_literal =
            self.peek() == Some('.') && self.peek_next().is_some_and(|c| c.is_ascii_digit());
        if decimal_literal {
            self.advance();
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '_') {
                self.advance();
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.advance();
            if matches!(self.peek(), Some('+' | '-')) {
                self.advance();
            }
            let exponent_start = self.position;
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '_') {
                self.advance();
            }
            if self.position == exponent_start {
                self.error("Exponente numérico sin dígitos", start);
            }
        }
        if matches!(self.peek(), Some('d' | 'D')) {
            let suffix_start = self.position;
            self.advance();
            while self
                .peek()
                .is_some_and(|character| character.is_ascii_digit())
            {
                self.advance();
            }
            let suffix = &self.source[suffix_start..self.position];
            if !matches!(suffix, "d32" | "D32" | "d64" | "D64") {
                self.error(
                    "Sufijo decimal no válido; se esperaba d32 o d64",
                    suffix_start,
                );
            }
        }
        let literal = &self.source[start..self.position];
        if literal
            .split(['e', 'E'])
            .any(|part| part.starts_with('_') || part.ends_with('_') || part.contains("__"))
        {
            self.error("Separadores numéricos mal colocados", start);
        }
        self.emit(TokenKind::Number(literal.to_owned()), start);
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
                    if self.peek() == Some('*') {
                        self.advance();
                        self.emit(TokenKind::Power, start);
                    } else {
                        self.emit(TokenKind::Star, start);
                    }
                }
                '/' => {
                    self.advance();
                    if self.peek() == Some('/') {
                        self.advance();
                        self.emit(TokenKind::FloorDivide, start);
                    } else {
                        self.emit(TokenKind::Slash, start);
                    }
                }
                '%' => {
                    self.advance();
                    self.emit(TokenKind::Percent, start);
                }
                '&' => {
                    self.advance();
                    if self.peek() == Some('&') {
                        self.advance();
                        self.emit(TokenKind::And, start);
                    } else {
                        self.emit(TokenKind::Ampersand, start);
                    }
                }
                '|' => {
                    self.advance();
                    if self.peek() == Some('|') {
                        self.advance();
                        self.emit(TokenKind::Or, start);
                    } else {
                        self.emit(TokenKind::Pipe, start);
                    }
                }
                '^' => {
                    self.advance();
                    self.emit(TokenKind::Caret, start);
                }
                '~' => {
                    self.advance();
                    self.emit(TokenKind::Tilde, start);
                }
                '?' => {
                    self.advance();
                    self.emit(TokenKind::Question, start);
                }
                '@' => {
                    self.advance();
                    self.emit(TokenKind::At, start);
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
                    if self.peek() == Some(':') {
                        self.advance();
                        self.emit(TokenKind::DoubleColon, start);
                    } else {
                        self.emit(TokenKind::Colon, start);
                    }
                }
                ';' => {
                    self.advance();
                    self.emit(TokenKind::Semicolon, start);
                }
                '.' => {
                    self.advance();
                    if self.peek() == Some('.') {
                        self.advance();
                        if self.peek() == Some('=') {
                            self.advance();
                            self.emit(TokenKind::RangeInclusive, start);
                        } else {
                            self.emit(TokenKind::Range, start);
                        }
                    } else {
                        self.emit(TokenKind::Dot, start);
                    }
                }
                '=' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::EqualEqual, start);
                    } else if self.peek() == Some('>') {
                        self.advance();
                        self.emit(TokenKind::FatArrow, start);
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
                    } else if self.peek() == Some('<') {
                        self.advance();
                        self.emit(TokenKind::ShiftLeft, start);
                    } else {
                        self.emit(TokenKind::Less, start);
                    }
                }
                '>' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::GreaterEqual, start);
                    } else if self.peek() == Some('>') {
                        self.advance();
                        self.emit(TokenKind::ShiftRight, start);
                    } else {
                        self.emit(TokenKind::Greater, start);
                    }
                }
                '∀' => {
                    self.advance();
                    self.emit(TokenKind::ForAll, start);
                }
                '∃' => {
                    self.advance();
                    self.emit(TokenKind::Exists, start);
                }
                '∈' => {
                    self.advance();
                    self.emit(TokenKind::In, start);
                }
                '∉' => {
                    self.advance();
                    self.emit(TokenKind::NotIn, start);
                }
                '⊂' => {
                    self.advance();
                    self.emit(TokenKind::Subset, start);
                }
                '⊆' => {
                    self.advance();
                    self.emit(TokenKind::SubsetEqual, start);
                }
                '∪' => {
                    self.advance();
                    self.emit(TokenKind::Union, start);
                }
                '∩' => {
                    self.advance();
                    self.emit(TokenKind::Intersection, start);
                }
                '∧' => {
                    self.advance();
                    self.emit(TokenKind::And, start);
                }
                '∨' => {
                    self.advance();
                    self.emit(TokenKind::Or, start);
                }
                '¬' => {
                    self.advance();
                    self.emit(TokenKind::Bang, start);
                }
                '⇒' => {
                    self.advance();
                    self.emit(TokenKind::Implies, start);
                }
                '⇔' => {
                    self.advance();
                    self.emit(TokenKind::Iff, start);
                }
                '≠' => {
                    self.advance();
                    self.emit(TokenKind::BangEqual, start);
                }
                '≤' => {
                    self.advance();
                    self.emit(TokenKind::LessEqual, start);
                }
                '≥' => {
                    self.advance();
                    self.emit(TokenKind::GreaterEqual, start);
                }
                '×' => {
                    self.advance();
                    self.emit(TokenKind::Star, start);
                }
                '÷' => {
                    self.advance();
                    self.emit(TokenKind::Slash, start);
                }
                '∑' => {
                    self.advance();
                    self.emit(TokenKind::Summation, start);
                }
                '∏' => {
                    self.advance();
                    self.emit(TokenKind::Product, start);
                }
                '∫' => {
                    self.advance();
                    self.emit(TokenKind::Integral, start);
                }
                '∂' => {
                    self.advance();
                    self.emit(TokenKind::Partial, start);
                }
                '∇' => {
                    self.advance();
                    self.emit(TokenKind::Nabla, start);
                }
                '√' => {
                    self.advance();
                    self.emit(TokenKind::SquareRoot, start);
                }
                '∞' => {
                    self.advance();
                    self.emit(TokenKind::Infinity, start);
                }
                '≈' => {
                    self.advance();
                    self.emit(TokenKind::ApproxEqual, start);
                }
                '≡' => {
                    self.advance();
                    self.emit(TokenKind::Equivalent, start);
                }
                '∝' => {
                    self.advance();
                    self.emit(TokenKind::Proportional, start);
                }
                '⊗' => {
                    self.advance();
                    self.emit(TokenKind::TensorProduct, start);
                }
                '⊕' => {
                    self.advance();
                    self.emit(TokenKind::DirectSum, start);
                }
                '·' => {
                    self.advance();
                    self.emit(TokenKind::InnerProduct, start);
                }
                'ℝ' => {
                    self.advance();
                    self.emit(TokenKind::RealNumbers, start);
                }
                'ℤ' => {
                    self.advance();
                    self.emit(TokenKind::IntegerNumbers, start);
                }
                'ℕ' => {
                    self.advance();
                    self.emit(TokenKind::NaturalNumbers, start);
                }
                'ℚ' => {
                    self.advance();
                    self.emit(TokenKind::RationalNumbers, start);
                }
                'ℂ' => {
                    self.advance();
                    self.emit(TokenKind::ComplexNumbers, start);
                }
                'ℙ' => {
                    self.advance();
                    self.emit(TokenKind::PrimeNumbers, start);
                }
                '±' => {
                    self.advance();
                    self.emit(TokenKind::PlusMinus, start);
                }
                '∓' => {
                    self.advance();
                    self.emit(TokenKind::MinusPlus, start);
                }
                '∣' => {
                    self.advance();
                    self.emit(TokenKind::Divides, start);
                }
                '∠' => {
                    self.advance();
                    self.emit(TokenKind::Angle, start);
                }
                other if Self::is_forbidden_identifier_format(other) => {
                    self.advance();
                    self.error(
                        format!(
                            "Carácter de formato Unicode no permitido en código fuente: U+{:04X}",
                            other as u32
                        ),
                        start,
                    );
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

#[cfg(test)]
mod tests {
    use super::{Lexer, TokenKind};

    fn kinds(source: &str) -> Vec<TokenKind> {
        let (tokens, diagnostics) = Lexer::new(source).tokenize();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        tokens.into_iter().map(|token| token.kind).collect()
    }

    #[test]
    fn recognizes_extended_operator_families() {
        assert_eq!(
            kinds("a ** b << c >> d .. e ..= f => g :: h && i || j & k | l ^ m ~ ? @"),
            vec![
                TokenKind::Identifier("a".into()),
                TokenKind::Power,
                TokenKind::Identifier("b".into()),
                TokenKind::ShiftLeft,
                TokenKind::Identifier("c".into()),
                TokenKind::ShiftRight,
                TokenKind::Identifier("d".into()),
                TokenKind::Range,
                TokenKind::Identifier("e".into()),
                TokenKind::RangeInclusive,
                TokenKind::Identifier("f".into()),
                TokenKind::FatArrow,
                TokenKind::Identifier("g".into()),
                TokenKind::DoubleColon,
                TokenKind::Identifier("h".into()),
                TokenKind::And,
                TokenKind::Identifier("i".into()),
                TokenKind::Or,
                TokenKind::Identifier("j".into()),
                TokenKind::Ampersand,
                TokenKind::Identifier("k".into()),
                TokenKind::Pipe,
                TokenKind::Identifier("l".into()),
                TokenKind::Caret,
                TokenKind::Identifier("m".into()),
                TokenKind::Tilde,
                TokenKind::Question,
                TokenKind::At,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_unicode_logic_and_set_notation() {
        assert_eq!(
            kinds("∀x ∃z x ∈ A ∉ B ⊂ C ⊆ D ∪ E ∩ F ∧ G ∨ H ¬I ⇒ J ⇔ K ≠ L ≤ M ≥ N × O ÷ P"),
            vec![
                TokenKind::ForAll,
                TokenKind::Identifier("x".into()),
                TokenKind::Exists,
                TokenKind::Identifier("z".into()),
                TokenKind::Identifier("x".into()),
                TokenKind::In,
                TokenKind::Identifier("A".into()),
                TokenKind::NotIn,
                TokenKind::Identifier("B".into()),
                TokenKind::Subset,
                TokenKind::Identifier("C".into()),
                TokenKind::SubsetEqual,
                TokenKind::Identifier("D".into()),
                TokenKind::Union,
                TokenKind::Identifier("E".into()),
                TokenKind::Intersection,
                TokenKind::Identifier("F".into()),
                TokenKind::And,
                TokenKind::Identifier("G".into()),
                TokenKind::Or,
                TokenKind::Identifier("H".into()),
                TokenKind::Bang,
                TokenKind::Identifier("I".into()),
                TokenKind::Implies,
                TokenKind::Identifier("J".into()),
                TokenKind::Iff,
                TokenKind::Identifier("K".into()),
                TokenKind::BangEqual,
                TokenKind::Identifier("L".into()),
                TokenKind::LessEqual,
                TokenKind::Identifier("M".into()),
                TokenKind::GreaterEqual,
                TokenKind::Identifier("N".into()),
                TokenKind::Star,
                TokenKind::Identifier("O".into()),
                TokenKind::Slash,
                TokenKind::Identifier("P".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn radix_prefixed_integer_literals_preserve_their_base() {
        assert_eq!(
            kinds("0xff 0b1010 0o755"),
            vec![
                TokenKind::Number("0xff".into()),
                TokenKind::Number("0b1010".into()),
                TokenKind::Number("0o755".into()),
                TokenKind::Eof,
            ]
        );

        let (_, diagnostics) = Lexer::new("0b102").tokenize();
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].message.contains("base 2"));
    }

    #[test]
    fn identifiers_after_parameter_commas_are_not_reclassified() {
        assert_eq!(
            kinds("x: Entero64, z: Entero64"),
            vec![
                TokenKind::Identifier("x".into()),
                TokenKind::Colon,
                TokenKind::Identifier("Entero64".into()),
                TokenKind::Comma,
                TokenKind::Identifier("z".into()),
                TokenKind::Colon,
                TokenKind::Identifier("Entero64".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn unicode_identifiers_remain_identifiers() {
        assert_eq!(
            kinds("π café λ"),
            vec![
                TokenKind::Identifier("π".into()),
                TokenKind::Identifier("café".into()),
                TokenKind::Identifier("λ".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn identifiers_follow_unicode_xid_start_and_continue() {
        assert_eq!(
            kinds("π café λ Москва 東京 cafe\u{301}"),
            vec![
                TokenKind::Identifier("π".into()),
                TokenKind::Identifier("café".into()),
                TokenKind::Identifier("λ".into()),
                TokenKind::Identifier("Москва".into()),
                TokenKind::Identifier("東京".into()),
                TokenKind::Identifier("cafe\u{301}".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn combining_marks_cannot_start_identifiers() {
        let (tokens, diagnostics) = Lexer::new("\u{301}nombre").tokenize();
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].message.contains("Carácter no válido"));
        assert!(
            tokens
                .iter()
                .any(|token| token.kind == TokenKind::Identifier("nombre".into()))
        );
    }

    #[test]
    fn bidi_and_zero_width_format_controls_are_rejected() {
        for character in ['\u{200b}', '\u{200c}', '\u{200d}', '\u{202e}', '\u{2066}'] {
            let source = format!("nombre{character}oculto");
            let (_, diagnostics) = Lexer::new(&source).tokenize();
            assert_eq!(diagnostics.len(), 1, "U+{:04X}", character as u32);
            assert!(
                diagnostics[0]
                    .message
                    .contains("Carácter de formato Unicode"),
                "U+{:04X}: {:?}",
                character as u32,
                diagnostics[0]
            );
        }
    }

    #[test]
    fn recognizes_radix_decimal_exponent_and_floor_division_literals() {
        assert_eq!(
            kinds("0xff 0b1010 0o755 1_000 3.125 6.02e23 7E-2 1.25d32 6.02e23D64 9 // 2"),
            vec![
                TokenKind::Number("0xff".into()),
                TokenKind::Number("0b1010".into()),
                TokenKind::Number("0o755".into()),
                TokenKind::Number("1_000".into()),
                TokenKind::Number("3.125".into()),
                TokenKind::Number("6.02e23".into()),
                TokenKind::Number("7E-2".into()),
                TokenKind::Number("1.25d32".into()),
                TokenKind::Number("6.02e23D64".into()),
                TokenKind::Number("9".into()),
                TokenKind::FloorDivide,
                TokenKind::Number("2".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_calculus_linear_algebra_and_number_sets() {
        assert_eq!(
            kinds("∑ ∏ ∫ ∂ ∇ √ ∞ ≈ ≡ ∝ ⊗ ⊕ · ℝ ℤ ℕ ℚ ℂ ℙ ± ∓ ∣ ∠"),
            vec![
                TokenKind::Summation,
                TokenKind::Product,
                TokenKind::Integral,
                TokenKind::Partial,
                TokenKind::Nabla,
                TokenKind::SquareRoot,
                TokenKind::Infinity,
                TokenKind::ApproxEqual,
                TokenKind::Equivalent,
                TokenKind::Proportional,
                TokenKind::TensorProduct,
                TokenKind::DirectSum,
                TokenKind::InnerProduct,
                TokenKind::RealNumbers,
                TokenKind::IntegerNumbers,
                TokenKind::NaturalNumbers,
                TokenKind::RationalNumbers,
                TokenKind::ComplexNumbers,
                TokenKind::PrimeNumbers,
                TokenKind::PlusMinus,
                TokenKind::MinusPlus,
                TokenKind::Divides,
                TokenKind::Angle,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn malformed_radix_and_exponent_literals_report_diagnostics_without_panicking() {
        let (_, diagnostics) = Lexer::new("0x 1e+ 0b102 1__2").tokenize();
        assert_eq!(diagnostics.len(), 4);
    }
}
