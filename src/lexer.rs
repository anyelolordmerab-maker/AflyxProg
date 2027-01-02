use crate::{Diagnostic, Span};
use crate::identifier_security::IdentifierSecurityIssueKind;
use unicode_normalization::UnicodeNormalization;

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
    PlusEqual,
    MinusEqual,
    StarEqual,
    SlashEqual,
    PercentEqual,
    FloorDivideEqual,
    PowerEqual,
    AmpersandEqual,
    PipeEqual,
    CaretEqual,
    ShiftLeftEqual,
    ShiftRightEqual,
    NullCoalesce,
    OptionalDot,
    Ellipsis,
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

impl Token {
    /// Recover the exact source spelling represented by this token.
    /// The span remains byte-based and is checked against the supplied source.
    pub fn raw_text<'a>(&self, source: &'a str) -> Option<&'a str> {
        source.get(self.span.start..self.span.end)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LexerLimits {
    /// Maximum number of non-EOF tokens accepted from one source file.
    pub max_tokens: usize,
    /// Maximum UTF-8 byte length of one identifier, number, or string token.
    pub max_token_bytes: usize,
    /// Maximum number of diagnostics retained for one source file.
    pub max_diagnostics: usize,
}

impl Default for LexerLimits {
    fn default() -> Self {
        Self {
            max_tokens: 1_000_000,
            max_token_bytes: 1_048_576,
            max_diagnostics: 1_000,
        }
    }
}

pub struct Lexer<'a> {
    source: &'a str,
    position: usize,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
    limits: LexerLimits,
    diagnostics_truncated: bool,
    security_warnings: Vec<crate::identifier_security::IdentifierSecurityIssue>,
    security_warnings_truncated: bool,
    security_config: crate::identifier_security::IdentifierSecurityConfig,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a str) -> Self {
        Self::with_limits(source, LexerLimits::default())
    }

    pub fn with_limits(source: &'a str, limits: LexerLimits) -> Self {
        Self::with_security_config(
            source,
            limits,
            crate::identifier_security::IdentifierSecurityConfig::default(),
        )
    }

    pub fn with_security_config(
        source: &'a str,
        limits: LexerLimits,
        security_config: crate::identifier_security::IdentifierSecurityConfig,
    ) -> Self {
        Self {
            source,
            position: 0,
            tokens: Vec::new(),
            diagnostics: Vec::new(),
            limits,
            diagnostics_truncated: false,
            security_warnings: Vec::new(),
            security_warnings_truncated: false,
            security_config,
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
        if self.limits.max_diagnostics == 0 || self.diagnostics_truncated {
            return;
        }
        let message = message.into();
        let code = crate::diagnostics::lexer_diagnostic_code(&message);
        let diagnostic = Diagnostic::with_code(
            code,
            message,
            Span::new(start, self.position.max(start)),
        );
        if self.diagnostics.len() < self.limits.max_diagnostics {
            self.diagnostics.push(diagnostic);
        } else {
            if let Some(last) = self.diagnostics.last_mut() {
                last.code = Some("LEX0099".into());
                last.message =
                    "Se omitieron diagnósticos adicionales por el límite configurado".into();
                last.span = diagnostic.span;
            }
            self.diagnostics_truncated = true;
        }
    }

    fn push_string_character(
        &mut self,
        value: &mut String,
        character: char,
        start: usize,
        too_long: &mut bool,
    ) {
        if *too_long {
            return;
        }
        if value.len().saturating_add(character.len_utf8()) > self.limits.max_token_bytes {
            *too_long = true;
            self.error(
                "La cadena supera el tamaño máximo de token configurado",
                start,
            );
        } else {
            value.push(character);
        }
    }

    fn identifier_start(ch: char) -> bool {
        ch == '_'
            || (unicode_ident::is_xid_start(ch) && !matches!(ch, 'ℝ' | 'ℤ' | 'ℕ' | 'ℚ' | 'ℂ' | 'ℙ'))
    }

    fn identifier_continue(ch: char) -> bool {
        !Self::is_forbidden_format_control(ch) && unicode_ident::is_xid_continue(ch)
    }

    fn scan_comment(&mut self) {
        while let Some(character) = self.peek() {
            if matches!(character, '\n' | '\r') {
                break;
            }
            let character_start = self.position;
            self.advance();
            if Self::is_forbidden_format_control(character) {
                self.error(
                    format!(
                        "Carácter de control invisible o bidireccional no permitido en comentario: U+{:04X}",
                        character as u32
                    ),
                    character_start,
                );
            }
        }
    }

    /// Scan a nestable block comment without losing logical newlines.
    ///
    /// Newline tokens are emitted while comment contents remain trivia. This
    /// keeps layout-sensitive parsing independent from whether a comment
    /// appears between two statements.
    fn scan_block_comment(&mut self, start: usize) {
        const MAX_NESTING: usize = 256;

        let mut depth = 1usize;
        let mut nesting_limit_reported = false;

        while let Some(character) = self.peek() {
            if character == '/' && self.peek_next() == Some('*') {
                let nested_start = self.position;
                self.advance();
                self.advance();
                depth = depth.saturating_add(1);
                if depth > MAX_NESTING && !nesting_limit_reported {
                    self.error(
                        "El anidamiento de comentarios de bloque supera el límite máximo",
                        nested_start,
                    );
                    nesting_limit_reported = true;
                }
                continue;
            }

            if character == '*' && self.peek_next() == Some('/') {
                self.advance();
                self.advance();
                depth -= 1;
                if depth == 0 {
                    return;
                }
                continue;
            }

            if matches!(character, '\r' | '\n') {
                let newline_start = self.position;
                self.advance();
                if character == '\r' && self.peek() == Some('\n') {
                    self.advance();
                }
                self.emit(TokenKind::Newline, newline_start);
                continue;
            }

            let character_start = self.position;
            self.advance();
            if Self::is_forbidden_format_control(character) {
                self.error(
                    format!(
                        "Carácter de control invisible o bidireccional no permitido en comentario: U+{:04X}",
                        character as u32
                    ),
                    character_start,
                );
            }
        }

        self.error("Comentario de bloque sin cerrar", start);
    }

    fn scan_identifier(&mut self, start: usize) {
        while self.peek().is_some_and(Self::identifier_continue) {
            self.advance();
        }
        if self.position - start > self.limits.max_token_bytes {
            self.error(
                "El identificador supera el tamaño máximo de token configurado",
                start,
            );
            return;
        }

        // Aflyx compares identifiers by their NFC form while spans continue to
        // point at the exact original UTF-8 spelling in the source file.
        let original = &self.source[start..self.position];
        if !original.is_ascii() {
            for mut issue in crate::identifier_security::analyze_identifier_with_config(
                original,
                self.security_config,
            )
            .issues
            {
                issue.span = Span::new(start + issue.span.start, start + issue.span.end);
                if self.security_warnings.len() < self.limits.max_diagnostics {
                    self.security_warnings.push(issue);
                } else if !self.security_warnings_truncated && self.limits.max_diagnostics > 0 {
                    if let Some(last) = self.security_warnings.last_mut() {
                        *last = crate::identifier_security::IdentifierSecurityIssue {
                            kind: IdentifierSecurityIssueKind::TooManyWarnings,
                            span: Span::new(start, self.position),
                            character: None,
                        };
                    }
                    self.security_warnings_truncated = true;
                }
            }
        }

        let normalized: String = original.nfc().collect();
        let kind = match normalized.as_str() {
            "verdadero" => TokenKind::True,
            "falso" => TokenKind::False,
            "y" => TokenKind::And,
            "o" => TokenKind::Or,
            "no" => TokenKind::Bang,
            _ => TokenKind::Identifier(normalized),
        };
        self.emit(kind, start);
    }

    fn is_forbidden_format_control(ch: char) -> bool {
        matches!(
            ch,
            '\u{061C}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
                | '\u{200C}'
                | '\u{200D}'
        )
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
            if self.position - start > self.limits.max_token_bytes {
                self.error(
                    "El literal numérico supera el tamaño máximo de token configurado",
                    start,
                );
                return;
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
        let decimal_literal = self.peek() == Some('.')
            && self
                .peek_next()
                .is_some_and(|character| character.is_ascii_digit() || character == '_');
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
        let literal_bytes = literal.as_bytes();
        let misplaced_separator = literal_bytes.iter().enumerate().any(|(index, byte)| {
            *byte == b'_'
                && (index == 0
                    || index + 1 == literal_bytes.len()
                    || !literal_bytes[index - 1].is_ascii_digit()
                    || !literal_bytes[index + 1].is_ascii_digit())
        });
        if misplaced_separator {
            self.error("Separadores numéricos mal colocados", start);
        }
        if self.position - start > self.limits.max_token_bytes {
            self.error(
                "El literal numérico supera el tamaño máximo de token configurado",
                start,
            );
            return;
        }
        self.emit(TokenKind::Number(literal.to_owned()), start);
    }

    fn scan_unicode_escape(&mut self, escape_start: usize) -> Option<char> {
        if self.peek() != Some('{') {
            self.error(
                "Escape Unicode inválido; se esperaba `\\u{...`}",
                escape_start,
            );
            return None;
        }
        self.advance();

        let digits_start = self.position;
        while self.peek().is_some_and(|ch| ch.is_ascii_hexdigit()) {
            self.advance();
        }
        let digits_end = self.position;
        let digits = &self.source[digits_start..digits_end];

        let has_invalid_tail = self
            .peek()
            .is_some_and(|ch| !matches!(ch, '}' | '"' | '\n' | '\r'));
        let closed = if self.peek() == Some('}') {
            self.advance();
            true
        } else {
            while self
                .peek()
                .is_some_and(|ch| !matches!(ch, '}' | '"' | '\n' | '\r'))
            {
                self.advance();
            }
            if self.peek() == Some('}') {
                self.advance();
                true
            } else {
                false
            }
        };

        if !closed || has_invalid_tail || digits.is_empty() || digits.len() > 6 {
            self.error(
                "Escape Unicode inválido; utiliza entre 1 y 6 dígitos hexadecimales",
                escape_start,
            );
            return None;
        }

        match u32::from_str_radix(digits, 16)
            .ok()
            .and_then(char::from_u32)
        {
            Some(character) => Some(character),
            None => {
                self.error(
                    "El escape Unicode no representa un escalar Unicode válido",
                    escape_start,
                );
                None
            }
        }
    }

    fn scan_string(&mut self, start: usize) {
        let mut value = String::new();
        let mut too_long = false;

        loop {
            if !too_long && self.position - start >= self.limits.max_token_bytes {
                too_long = true;
                self.error(
                    "La cadena supera el tamaño máximo de token configurado",
                    start,
                );
            }
            match self.advance() {
                None => {
                    self.error("Cadena sin cerrar", start);
                    return;
                }
                Some('"') => {
                    if !too_long {
                        self.emit(TokenKind::String(value), start);
                    }
                    return;
                }
                Some('\n' | '\r') => {
                    self.error("Salto de línea dentro de una cadena", start);
                    return;
                }
                Some('\\') => match self.advance() {
                    Some('0') => self.push_string_character(&mut value, '\0', start, &mut too_long),
                    Some('n') => self.push_string_character(&mut value, '\n', start, &mut too_long),
                    Some('r') => self.push_string_character(&mut value, '\r', start, &mut too_long),
                    Some('t') => self.push_string_character(&mut value, '\t', start, &mut too_long),
                    Some('"') => self.push_string_character(&mut value, '"', start, &mut too_long),
                    Some('\\') => {
                        self.push_string_character(&mut value, '\\', start, &mut too_long)
                    }
                    Some('u') => {
                        let escape_start = self.position - 2;
                        if let Some(character) = self.scan_unicode_escape(escape_start) {
                            self.push_string_character(&mut value, character, start, &mut too_long);
                        }
                    }
                    Some(other) => {
                        self.error(
                            format!("Escape no reconocido: \\{other}"),
                            self.position - other.len_utf8() - 1,
                        );
                        self.push_string_character(&mut value, other, start, &mut too_long);
                    }
                    None => {
                        self.error("Escape incompleto", start);
                        return;
                    }
                },
                Some(ch) => self.push_string_character(&mut value, ch, start, &mut too_long),
            }
        }
    }

    pub fn tokenize(self) -> (Vec<Token>, Vec<Diagnostic>) {
        let (tokens, diagnostics, _) = self.tokenize_with_security();
        (tokens, diagnostics)
    }

    /// Tokenize while returning UTS #39 identifier warnings separately from
    /// fatal lexer diagnostics. Warnings never alter token identity or spelling.
    pub fn tokenize_with_security(
        mut self,
    ) -> (
        Vec<Token>,
        Vec<Diagnostic>,
        Vec<crate::identifier_security::IdentifierSecurityIssue>,
    ) {
        while let Some(ch) = self.peek() {
            if self.tokens.len() >= self.limits.max_tokens && !matches!(ch, ' ' | '\t' | '\r' | '#')
            {
                let start = self.position;
                self.position = self.source.len();
                self.error(
                    "El archivo supera el número máximo de tokens configurado",
                    start,
                );
                break;
            }
            let start = self.position;

            match ch {
                ' ' | '\t' => {
                    self.advance();
                }
                '\r' => {
                    self.advance();
                    if self.peek() == Some('\n') {
                        self.advance();
                    }
                    self.emit(TokenKind::Newline, start);
                }
                '\n' => {
                    self.advance();
                    self.emit(TokenKind::Newline, start);
                }
                '#' => {
                    self.advance();
                    self.scan_comment();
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
                    if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::PlusEqual, start);
                    } else {
                        self.emit(TokenKind::Plus, start);
                    }
                }
                '-' => {
                    self.advance();
                    if self.peek() == Some('>') {
                        self.advance();
                        self.emit(TokenKind::Arrow, start);
                    } else if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::MinusEqual, start);
                    } else {
                        self.emit(TokenKind::Minus, start);
                    }
                }
                '*' => {
                    self.advance();
                    if self.peek() == Some('*') {
                        self.advance();
                        if self.peek() == Some('=') {
                            self.advance();
                            self.emit(TokenKind::PowerEqual, start);
                        } else {
                            self.emit(TokenKind::Power, start);
                        }
                    } else if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::StarEqual, start);
                    } else {
                        self.emit(TokenKind::Star, start);
                    }
                }
                '/' => {
                    self.advance();
                    if self.peek() == Some('*') {
                        self.advance();
                        self.scan_block_comment(start);
                    } else if self.peek() == Some('/') {
                        self.advance();
                        if self.peek() == Some('=') {
                            self.advance();
                            self.emit(TokenKind::FloorDivideEqual, start);
                        } else {
                            self.emit(TokenKind::FloorDivide, start);
                        }
                    } else if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::SlashEqual, start);
                    } else {
                        self.emit(TokenKind::Slash, start);
                    }

                }
                '%' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::PercentEqual, start);
                    } else {
                        self.emit(TokenKind::Percent, start);
                    }
                }
                '&' => {
                    self.advance();
                    if self.peek() == Some('&') {
                        self.advance();
                        self.emit(TokenKind::And, start);
                    } else if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::AmpersandEqual, start);
                    } else {
                        self.emit(TokenKind::Ampersand, start);
                    }
                }
                '|' => {
                    self.advance();
                    if self.peek() == Some('|') {
                        self.advance();
                        self.emit(TokenKind::Or, start);
                    } else if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::PipeEqual, start);
                    } else {
                        self.emit(TokenKind::Pipe, start);
                    }
                }
                '^' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        self.emit(TokenKind::CaretEqual, start);
                    } else {
                        self.emit(TokenKind::Caret, start);
                    }
                }
                '~' => {
                    self.advance();
                    self.emit(TokenKind::Tilde, start);
                }
                '?' => {
                    self.advance();
                    if self.peek() == Some('?') {
                        self.advance();
                        self.emit(TokenKind::NullCoalesce, start);
                    } else if self.peek() == Some('.') {
                        self.advance();
                        self.emit(TokenKind::OptionalDot, start);
                    } else {
                        self.emit(TokenKind::Question, start);
                    }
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
                        if self.peek() == Some('.') {
                            self.advance();
                            self.emit(TokenKind::Ellipsis, start);
                        } else if self.peek() == Some('=') {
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
                        if self.peek() == Some('=') {
                            self.advance();
                            self.emit(TokenKind::ShiftLeftEqual, start);
                        } else {
                            self.emit(TokenKind::ShiftLeft, start);
                        }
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
                        if self.peek() == Some('=') {
                            self.advance();
                            self.emit(TokenKind::ShiftRightEqual, start);
                        } else {
                            self.emit(TokenKind::ShiftRight, start);
                        }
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
                other => {
                    self.advance();
                    let message = if Self::is_forbidden_format_control(other) {
                        format!(
                            "Carácter de control invisible o bidireccional no permitido: U+{:04X}",
                            other as u32
                        )
                    } else if other.is_whitespace() {
                        format!(
                            "Espacio Unicode no permitido en código fuente; utiliza espacio ASCII: U+{:04X}",
                            other as u32
                        )
                    } else {
                        format!("Carácter no válido: {other}")
                    };
                    self.error(message, start);
                }
            }
        }

        self.tokens.push(Token {
            kind: TokenKind::Eof,
            span: Span::new(self.position, self.position),
        });

        (self.tokens, self.diagnostics, self.security_warnings)
    }
}

#[cfg(test)]
mod block_comment_tests {
    #[test]
    fn lexer_diagnostic_truncation_uses_a_stable_marker_code() {
        let limits = super::LexerLimits {
            max_tokens: 32,
            max_token_bytes: 32,
            max_diagnostics: 1,
        };
        let (_, diagnostics) = Lexer::with_limits("\u{0001} \u{0002} \u{0003}", limits).tokenize();
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code.as_deref(), Some("LEX0099"));
    }

    #[test]
    fn lexical_errors_emit_stable_codes() {
        let diagnostics = Lexer::new("\"cadena sin cerrar").tokenize().1;
        assert!(diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.as_deref() == Some("LEX0030")));
    }

    #[test]
    fn exposes_uts39_warnings_separately_from_fatal_lexical_diagnostics() {
        let (tokens, diagnostics, warnings) =
            super::Lexer::new("pаypal").tokenize_with_security();
        assert!(diagnostics.is_empty());
        assert!(matches!(
            tokens.first().map(|token| &token.kind),
            Some(super::TokenKind::Identifier(_))
        ));
        assert!(warnings.iter().any(|issue| {
            issue.kind == crate::identifier_security::IdentifierSecurityIssueKind::MixedScript
        }));
        assert!(warnings.iter().all(|issue| issue.span.end <= "pаypal".len()));
    }

    use super::{Lexer, TokenKind};

    #[test]
    fn block_comments_are_nested_and_preserve_logical_newlines() {
        let source = r#"principal:
    let uno = 1 /* outer
       /* nested */
    */
    retornar uno
"#;
        let (tokens, diagnostics) = Lexer::new(source).tokenize();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert_eq!(
            tokens.iter().filter(|token| matches!(token.kind, TokenKind::Newline)).count(),
            5
        );
        assert!(tokens.iter().any(|token| matches!(
            &token.kind,
            TokenKind::Identifier(name) if name == "retornar"
        )));
        assert_eq!(
            tokens.iter().filter(|token| matches!(token.kind, TokenKind::Eof)).count(),
            1
        );
    }

    #[test]
    fn block_comment_preserves_lf_crlf_and_bare_cr_as_newline_tokens() {
        let (tokens, diagnostics) = Lexer::new("/* uno\r\ndos\rtres\n */x").tokenize();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert_eq!(
            tokens.iter().filter(|token| matches!(token.kind, TokenKind::Newline)).count(),
            3
        );
        assert!(matches!(
            tokens
                .iter()
                .find(|token| matches!(token.kind, TokenKind::Identifier(_)))
                .map(|token| &token.kind),
            Some(TokenKind::Identifier(name)) if name == "x"
        ));
    }

    #[test]
    fn excessive_block_comment_nesting_is_bounded_and_reported() {
        let source = format!("{}x{}", "/*".repeat(300), "*/".repeat(300));
        let (_, diagnostics) = Lexer::new(&source).tokenize();
        assert_eq!(
            diagnostics.iter().filter(|diagnostic| {
                diagnostic.message.contains("anidamiento de comentarios")
            }).count(),
            1
        );
    }

    #[test]
    fn unterminated_block_comment_reports_its_opening_delimiter() {
        let source = "let valor = 1 /* sin cerrar";
        let (_, diagnostics) = Lexer::new(source).tokenize();
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.message.contains("Comentario de bloque sin cerrar")
                && diagnostic.span.start == source.find("/*").unwrap()
        }));
    }

    #[test]
    fn forbidden_format_controls_are_reported_inside_block_comments() {
        let (_, diagnostics) = Lexer::new("/* texto \u{202e} oculto */").tokenize();
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.message.contains("bidireccional")
        }));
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
    fn normalized_identifiers_and_cooked_strings_keep_exact_raw_spelling() {
        let source = "e\u{301} \"hola\\n\"";
        let (tokens, diagnostics) = Lexer::new(source).tokenize();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert_eq!(tokens[0].kind, TokenKind::Identifier("é".into()));
        assert_eq!(tokens[0].raw_text(source), Some("e\u{301}"));
        assert_eq!(tokens[1].kind, TokenKind::String("hola\n".into()));
        assert_eq!(tokens[1].raw_text(source), Some("\"hola\\n\""));
    }

    #[test]
    fn oversized_unicode_escape_does_not_create_an_unbounded_temporary_string() {
        use super::LexerLimits;

        let source = format!("\"\\u{{{}}}\"", "A".repeat(100_000));
        let limits = LexerLimits {
            max_tokens: 8,
            max_token_bytes: 16,
            max_diagnostics: 4,
        };
        let (tokens, diagnostics) = Lexer::with_limits(&source, limits).tokenize();
        assert!(tokens.iter().all(|token| !matches!(token.kind, TokenKind::String(_))));
        assert!(!diagnostics.is_empty());
        assert!(diagnostics.len() <= limits.max_diagnostics);
    }

    #[test]
    fn generated_adversarial_unicode_inputs_preserve_lexer_invariants() {
        use super::LexerLimits;

        let alphabet = [
            'a', 'é', '界', '🦀', '\u{202e}', '\u{2066}', '\u{200d}', '\r', '\n',
            '"', '#', '\\', '{', '}', '0', '_', '∑', '\u{00a0}',
        ];
        let limits = LexerLimits {
            max_tokens: 128,
            max_token_bytes: 64,
            max_diagnostics: 16,
        };

        for seed in 0..128_u64 {
            let mut state = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut source = String::new();
            for _ in 0..64 {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                source.push(alphabet[(state as usize) % alphabet.len()]);
            }

            let (tokens, diagnostics) = Lexer::with_limits(&source, limits).tokenize();
            assert_eq!(
                tokens.iter().filter(|token| matches!(token.kind, TokenKind::Eof)).count(),
                1
            );
            assert_eq!(tokens.last().map(|token| token.span.start), Some(source.len()));
            assert!(diagnostics.len() <= limits.max_diagnostics);
            for token in &tokens {
                assert!(token.span.start <= token.span.end);
                assert!(token.span.end <= source.len());
                assert!(source.is_char_boundary(token.span.start));
                assert!(source.is_char_boundary(token.span.end));
                if !matches!(token.kind, TokenKind::Eof) {
                    assert!(token.span.start < token.span.end);
                }
            }
        }
    }

    #[test]
    fn lexer_limits_bound_tokens_literals_and_diagnostic_volume() {
        use super::LexerLimits;

        let limits = LexerLimits {
            max_tokens: 2,
            max_token_bytes: 16,
            max_diagnostics: 2,
        };
        let (tokens, diagnostics) = Lexer::with_limits("alpha beta gamma", limits).tokenize();
        assert_eq!(
            tokens.last().map(|token| &token.kind),
            Some(&TokenKind::Eof)
        );
        assert!(tokens.len() <= 3);
        assert!(diagnostics.len() <= 2);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("máximo de tokens"))
        );

        let literal_limits = LexerLimits {
            max_tokens: 32,
            max_token_bytes: 4,
            max_diagnostics: 8,
        };
        let (tokens, diagnostics) =
            Lexer::with_limits("\"demasiado largo\"", literal_limits).tokenize();
        assert!(
            tokens
                .iter()
                .all(|token| !matches!(token.kind, TokenKind::String(_)))
        );
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("tamaño máximo"))
        );

        let escaped_source = r#""\0\0\0\0""#;
        let (tokens, diagnostics) = Lexer::with_limits(escaped_source, literal_limits).tokenize();
        assert!(
            tokens
                .iter()
                .all(|token| !matches!(token.kind, TokenKind::String(_)))
        );
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("tamaño máximo"))
        );
    }

    #[test]
    fn token_limit_does_not_reject_trailing_whitespace_or_comments() {
        use super::LexerLimits;

        let limits = LexerLimits {
            max_tokens: 1,
            max_token_bytes: 16,
            max_diagnostics: 4,
        };
        let (tokens, diagnostics) =
            Lexer::with_limits("alpha   # trailing comment", limits).tokenize();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert_eq!(tokens.len(), 2);
        assert!(matches!(tokens[0].kind, TokenKind::Identifier(_)));
        assert!(matches!(tokens[1].kind, TokenKind::Eof));
    }

    #[test]
    fn lexer_rejects_oversized_identifiers_and_numeric_literals_without_panicking() {
        use super::LexerLimits;

        let limits = LexerLimits {
            max_tokens: 32,
            max_token_bytes: 4,
            max_diagnostics: 8,
        };
        let (tokens, diagnostics) = Lexer::with_limits("identifier 123456789 1", limits).tokenize();
        assert!(tokens.iter().all(|token| !matches!(
            &token.kind,
            TokenKind::Identifier(name) if name == "identifier"
        )));
        assert!(tokens.iter().all(|token| !matches!(
            &token.kind,
            TokenKind::Number(number) if number == "123456789"
        )));
        assert!(diagnostics.len() >= 2);
    }

    #[test]
    fn rejects_bidi_and_zero_width_controls_inside_comments() {
        for control in ['\u{202E}', '\u{2066}', '\u{200D}', '\u{200C}'] {
            let source = format!("# comentario{control}oculto\nprincipal");
            let (tokens, diagnostics) = Lexer::new(&source).tokenize();
            assert!(
                diagnostics.iter().any(|diagnostic| {
                    diagnostic.message.contains("control invisible")
                        && diagnostic.span.start == "# comentario".len()
                }),
                "control U+{:04X} was not diagnosed: {diagnostics:#?}",
                control as u32
            );
            assert!(matches!(tokens.last().map(|token| &token.kind), Some(TokenKind::Eof)));
        }
    }

    #[test]
    fn ordinary_unicode_comment_text_remains_valid() {
        let (tokens, diagnostics) = Lexer::new("# comentario científico: física, cálculo y álgebras\nprincipal").tokenize();
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert_eq!(tokens.len(), 2);
        assert!(matches!(tokens[0].kind, TokenKind::Identifier(_)));
    }

    #[test]
    fn recognizes_lf_crlf_and_bare_cr_as_single_newline_tokens() {
        assert_eq!(
            kinds("uno\rdos\r\ntres\n"),
            vec![
                TokenKind::Identifier("uno".into()),
                TokenKind::Newline,
                TokenKind::Identifier("dos".into()),
                TokenKind::Newline,
                TokenKind::Identifier("tres".into()),
                TokenKind::Newline,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn comments_stop_at_all_supported_line_endings() {
        assert_eq!(
            kinds("# primero\rsegundo\r\n# tercero\ncuarto"),
            vec![
                TokenKind::Identifier("segundo".into()),
                TokenKind::Newline,
                TokenKind::Identifier("cuarto".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn rejects_bare_cr_inside_string_literals() {
        let (tokens, diagnostics) = Lexer::new("\"primero\rsegundo\"").tokenize();
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.message.contains("Salto de línea dentro de una cadena")
        }));
        assert!(tokens.iter().all(|token| !matches!(token.kind, TokenKind::String(_))));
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
    fn string_literals_support_null_and_unicode_scalar_escapes() {
        assert_eq!(
            kinds(r#""A\u{1F600}\0\n""#),
            vec![TokenKind::String("A😀\0\n".into()), TokenKind::Eof]
        );
    }

    #[test]
    fn malformed_unicode_escapes_report_diagnostics_and_recover() {
        let (tokens, diagnostics) = Lexer::new(r#""\u{}" "\u{110000}" "\u{1G}" "ok""#).tokenize();
        assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
        assert!(matches!(
            tokens.last().map(|token| &token.kind),
            Some(TokenKind::Eof)
        ));
        assert!(
            tokens
                .iter()
                .any(|token| matches!(&token.kind, TokenKind::String(value) if value == "ok"))
        );
    }

    #[test]
    fn recognizes_spanish_logical_negation_keyword() {
        assert_eq!(
            kinds("no verdadero"),
            vec![TokenKind::Bang, TokenKind::True, TokenKind::Eof]
        );
    }

    #[test]
    fn identifiers_follow_unicode_xid_and_are_normalized_to_nfc() {
        let source = "cafe\u{301} café π 東京";
        let (tokens, diagnostics) = Lexer::new(source).tokenize();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        assert_eq!(
            tokens
                .iter()
                .filter_map(|token| match &token.kind {
                    TokenKind::Identifier(name) => Some(name.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            vec!["café", "café", "π", "東京"]
        );

        // Normalization must not rewrite source coordinates or token spans.
        assert_eq!(
            &source[tokens[0].span.start..tokens[0].span.end],
            "cafe\u{301}"
        );
        assert_eq!(tokens[0].span.end - tokens[0].span.start, 6);
    }

    #[test]
    fn rejects_invisible_controls_and_non_ascii_whitespace_outside_literals() {
        let (_, diagnostics) = Lexer::new("a\u{200D}b\u{00A0}c\u{202E}d").tokenize();
        assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
        assert!(diagnostics[0].message.contains("invisible"));
        assert!(diagnostics[1].message.contains("Espacio Unicode"));
        assert!(diagnostics[2].message.contains("bidireccional"));
    }

    #[test]
    fn rejects_non_xid_identifier_starts_without_panicking() {
        let (_, diagnostics) = Lexer::new("\u{301}nombre").tokenize();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].span.end > diagnostics[0].span.start);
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
    fn rejects_numeric_separators_adjacent_to_decimal_and_exponent_markers() {
        let (_, diagnostics) = Lexer::new("1._2 1_.2 1e_2 1_2.3").tokenize();
        assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.message.contains("Separadores numéricos"))
        );
    }

    #[test]
    fn recognizes_compound_assignment_null_coalescing_optional_access_and_spread() {
        assert_eq!(
            kinds("a += b -= c *= d /= e %= f //= g **= h &= i |= j ^= k <<= 2 >>= 1 ?? fallback obj?.field ...args"),
            vec![
                TokenKind::Identifier("a".into()), TokenKind::PlusEqual,
                TokenKind::Identifier("b".into()), TokenKind::MinusEqual,
                TokenKind::Identifier("c".into()), TokenKind::StarEqual,
                TokenKind::Identifier("d".into()), TokenKind::SlashEqual,
                TokenKind::Identifier("e".into()), TokenKind::PercentEqual,
                TokenKind::Identifier("f".into()), TokenKind::FloorDivideEqual,
                TokenKind::Identifier("g".into()), TokenKind::PowerEqual,
                TokenKind::Identifier("h".into()), TokenKind::AmpersandEqual,
                TokenKind::Identifier("i".into()), TokenKind::PipeEqual,
                TokenKind::Identifier("j".into()), TokenKind::CaretEqual,
                TokenKind::Identifier("k".into()), TokenKind::ShiftLeftEqual,
                TokenKind::Number("2".into()), TokenKind::ShiftRightEqual,
                TokenKind::Number("1".into()), TokenKind::NullCoalesce,
                TokenKind::Identifier("fallback".into()), TokenKind::Identifier("obj".into()),
                TokenKind::OptionalDot, TokenKind::Identifier("field".into()),
                TokenKind::Ellipsis, TokenKind::Identifier("args".into()), TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn range_decimal_and_spread_longest_match_are_unambiguous() {
        assert_eq!(
            kinds("1..4 1..=4 1.25 ..."),
            vec![
                TokenKind::Number("1".into()), TokenKind::Range, TokenKind::Number("4".into()),
                TokenKind::Number("1".into()),
                TokenKind::RangeInclusive,
                TokenKind::Number("4".into()),
                TokenKind::Number("1.25".into()), TokenKind::Ellipsis, TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn malformed_radix_and_exponent_literals_report_diagnostics_without_panicking() {
        let (_, diagnostics) = Lexer::new("0x 1e+ 0b102 1__2").tokenize();
        assert_eq!(diagnostics.len(), 4);
    }
}
