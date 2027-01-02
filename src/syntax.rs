//! Lossless lexical document model for formatter and editor tooling.
//!
//! The parser consumes significant tokens, while this layer retains every byte
//! between them as trivia. Comments are deliberately not re-tokenized here:
//! their exact spelling, line endings and placement remain source-owned text.
//! This avoids the common AST-formatting failure mode of silently dropping
//! comments or directives.

use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

use crate::{
    Diagnostic, Span,
    lexer::{Lexer, LexerLimits, Token, TokenKind},
};

const MAX_SYNTAX_DIAGNOSTICS: usize = 256;

fn push_bounded_diagnostic(diagnostics: &mut Vec<Diagnostic>, diagnostic: Diagnostic) {
    if diagnostics.len() < MAX_SYNTAX_DIAGNOSTICS {
        diagnostics.push(diagnostic);
    } else if diagnostics
        .last()
        .is_none_or(|last| last.code.as_deref() != Some("SYN0003"))
    {
        if let Some(last) = diagnostics.last_mut() {
            *last = Diagnostic::with_code(
                "SYN0003",
                "Se omitieron errores adicionales de construcción del documento sintáctico",
                last.span,
            );
        }
    }
}

/// A source-backed significant token. The token's semantic payload is kept
/// separately from its original spelling so NFC-normalized identifiers never
/// destroy the exact source representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxToken {
    pub kind: TokenKind,
    pub span: Span,
    pub subspans: Vec<SyntaxSubspan>,
    pub cooked_mappings: Vec<CookedSourceMapping>,
    pub normalized_mappings: Vec<CookedSourceMapping>,
}

impl SyntaxToken {
    pub fn source_span_for_cooked_offset(&self, offset: usize) -> Option<Span> {
        self.cooked_mappings
            .iter()
            .find(|mapping| {
                mapping.cooked_span.start <= offset && offset < mapping.cooked_span.end
            })
            .map(|mapping| mapping.source_span)
    }

    pub fn source_span_for_normalized_offset(&self, offset: usize) -> Option<Span> {
        self.normalized_mappings
            .iter()
            .find(|mapping| {
                mapping.cooked_span.start <= offset && offset < mapping.cooked_span.end
            })
            .map(|mapping| mapping.source_span)
    }

    pub fn source_span_for_normalized_range(&self, range: Span) -> Option<Span> {
        if range.start >= range.end {
            return None;
        }
        let mappings: Vec<_> = self
            .normalized_mappings
            .iter()
            .filter(|mapping| {
                mapping.cooked_span.start < range.end
                    && range.start < mapping.cooked_span.end
            })
            .collect();
        Some(Span::new(
            mappings.first()?.source_span.start,
            mappings.last()?.source_span.end,
        ))
    }

    pub fn source_span_for_cooked_range(&self, range: Span) -> Option<Span> {
        if range.start >= range.end {
            return None;
        }
        let mappings: Vec<_> = self
            .cooked_mappings
            .iter()
            .filter(|mapping| {
                mapping.cooked_span.start < range.end
                    && range.start < mapping.cooked_span.end
            })
            .collect();
        Some(Span::new(
            mappings.first()?.source_span.start,
            mappings.last()?.source_span.end,
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxSubspanKind {
    Escape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyntaxSubspan {
    pub kind: SyntaxSubspanKind,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookedMappingKind {
    SourceText,
    Escape,
    Normalization,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CookedSourceMapping {
    pub source_span: Span,
    pub cooked_span: Span,
    pub kind: CookedMappingKind,
}

/// A byte range not occupied by a significant token. It may contain spaces,
/// comments, directives, or other trivia and is never normalized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trivia {
    pub span: Span,
}

/// One item in the lossless lexical stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxElement {
    Token(usize),
    Trivia(usize),
}

/// A lossless lexical document. Concatenating its token and trivia slices in
/// element order reproduces the original UTF-8 source byte-for-byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxDocument {
    tokens: Vec<SyntaxToken>,
    trivia: Vec<Trivia>,
    elements: Vec<SyntaxElement>,
    source_len: usize,
    source_fingerprint: u64,
    security_warnings: Vec<crate::identifier_security::IdentifierSecurityIssue>,
}

// Stable non-cryptographic fingerprint used only to reject accidental use
// of a lossless span map with a different same-length source buffer.
fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn identifier_normalization_mappings(
    source: &str,
    token_span: Span,
    normalized: &str,
) -> Vec<CookedSourceMapping> {
    let Some(raw) = source.get(token_span.start..token_span.end) else {
        return Vec::new();
    };
    let mut mappings = Vec::new();
    let mut normalized_cursor = 0usize;
    let mut rebuilt = String::new();

    for (offset, grapheme) in raw.grapheme_indices(true) {
        let normalized_grapheme: String = grapheme.nfc().collect();
        let source_span = Span::new(
            token_span.start + offset,
            token_span.start + offset + grapheme.len(),
        );
        let kind = if grapheme == normalized_grapheme {
            CookedMappingKind::SourceText
        } else {
            CookedMappingKind::Normalization
        };
        for character in normalized_grapheme.chars() {
            let end = normalized_cursor + character.len_utf8();
            mappings.push(CookedSourceMapping {
                source_span,
                cooked_span: Span::new(normalized_cursor, end),
                kind,
            });
            normalized_cursor = end;
        }
        rebuilt.push_str(&normalized_grapheme);
    }

    if rebuilt != normalized {
        return vec![CookedSourceMapping {
            source_span: token_span,
            cooked_span: Span::new(0, normalized.len()),
            kind: CookedMappingKind::Normalization,
        }];
    }
    mappings
}

fn string_literal_mappings(
    source: &str,
    token_span: Span,
    cooked: &str,
) -> (Vec<SyntaxSubspan>, Vec<CookedSourceMapping>) {
    let Some(raw) = source.get(token_span.start..token_span.end) else {
        return (Vec::new(), Vec::new());
    };
    if !raw.starts_with('"') || !raw.ends_with('"') || raw.len() < 2 {
        return (Vec::new(), Vec::new());
    }

    let content_end = raw.len() - 1;
    let mut cursor = 1usize;
    let mut cooked_cursor = 0usize;
    let mut subspans = Vec::new();
    let mut mappings = Vec::new();

    while cursor < content_end {
        let source_start = cursor;
        let character = raw[cursor..].chars().next().expect("cursor is in source");
        let (source_end, kind) = if character == '\\' {
            let after_slash = cursor + 1;
            let escaped = raw.get(after_slash..).and_then(|tail| tail.chars().next());
            let end = match escaped {
                Some('x') => {
                    let mut end = after_slash + 1;
                    for _ in 0..2 {
                        if let Some(ch) = raw.get(end..).and_then(|tail| tail.chars().next()) {
                            end += ch.len_utf8();
                        }
                    }
                    end
                }
                Some('u') if raw.as_bytes().get(after_slash + 1) == Some(&b'{') => {
                    raw[after_slash + 2..]
                        .find('}')
                        .map(|offset| after_slash + 2 + offset + 1)
                        .unwrap_or(content_end)
                }
                Some(next) => after_slash + next.len_utf8(),
                None => content_end,
            };
            (source_end.min(content_end), CookedMappingKind::Escape)
        } else {
            (cursor + character.len_utf8(), CookedMappingKind::SourceText)
        };

        let Some(cooked_character) = cooked
            .get(cooked_cursor..)
            .and_then(|tail| tail.chars().next())
        else {
            break;
        };
        let source_span = Span::new(
            token_span.start + source_start,
            token_span.start + source_end,
        );
        let cooked_span = Span::new(
            cooked_cursor,
            cooked_cursor + cooked_character.len_utf8(),
        );
        mappings.push(CookedSourceMapping {
            source_span,
            cooked_span,
            kind,
        });
        if kind == CookedMappingKind::Escape {
            subspans.push(SyntaxSubspan {
                kind: SyntaxSubspanKind::Escape,
                span: source_span,
            });
        }

        cursor = source_end;
        cooked_cursor = cooked_span.end;
    }

    (subspans, mappings)
}

impl SyntaxDocument {
    /// Lex source and retain every source byte as either a token or trivia.
    /// EOF is represented by the stream boundary, not by a zero-width token.
    pub fn parse(source: &str) -> (Self, Vec<Diagnostic>) {
        Self::parse_with_limits(source, LexerLimits::default())
    }

    pub fn parse_with_limits(
        source: &str,
        limits: LexerLimits,
    ) -> (Self, Vec<Diagnostic>) {
        Self::parse_with_security_config(
            source,
            limits,
            crate::identifier_security::IdentifierSecurityConfig::default(),
        )
    }

    pub fn parse_with_security_config(
        source: &str,
        limits: LexerLimits,
        security_config: crate::identifier_security::IdentifierSecurityConfig,
    ) -> (Self, Vec<Diagnostic>) {
        let (raw_tokens, diagnostics, security_warnings) =
            Lexer::with_security_config(source, limits, security_config).tokenize_with_security();
        let (mut document, construction_diagnostics) =
            Self::from_tokens_checked(source, raw_tokens);
        document.security_warnings = security_warnings;
        let mut bounded_diagnostics = Vec::new();
        for diagnostic in diagnostics.into_iter().chain(construction_diagnostics) {
            push_bounded_diagnostic(&mut bounded_diagnostics, diagnostic);
        }
        (document, bounded_diagnostics)
    }

    /// Compatibility constructor for trusted lexer output.
    /// Callers handling untrusted token streams should use
    /// `from_tokens_checked` and inspect its diagnostics.
    pub fn from_tokens(source: &str, raw_tokens: Vec<Token>) -> Self {
        Self::from_tokens_checked(source, raw_tokens).0
    }

    /// Build a lossless document and report every malformed token span rather
    /// than silently accepting a partial source representation.
    pub fn from_tokens_checked(
        source: &str,
        raw_tokens: Vec<Token>,
    ) -> (Self, Vec<Diagnostic>) {
        let mut tokens = Vec::with_capacity(raw_tokens.len());
        let mut trivia = Vec::new();
        let mut elements = Vec::new();
        let mut diagnostics = Vec::new();
        let mut cursor = 0usize;
        let mut eof_seen = false;

        for token in raw_tokens {
            if matches!(&token.kind, TokenKind::Eof) {
                if eof_seen || token.span != Span::new(source.len(), source.len()) {
                    push_bounded_diagnostic(
                        &mut diagnostics,
                        Diagnostic::with_code(
                            "SYN0002",
                            "El stream léxico debe contener un único EOF al final de la fuente",
                            Span::new(cursor, cursor),
                        ),
                    );
                }
                eof_seen = true;
                continue;
            }
            if eof_seen {
                push_bounded_diagnostic(
                    &mut diagnostics,
                    Diagnostic::with_code(
                        "SYN0002",
                        "Se encontró un token significativo después del EOF",
                        Span::new(cursor, cursor),
                    ),
                );
                continue;
            }

            let span = token.span;
            if span.start < cursor
                || span.start >= span.end
                || span.end > source.len()
                || !source.is_char_boundary(span.start)
                || !source.is_char_boundary(span.end)
            {
                let reason = if span.start < cursor {
                    "Los spans de tokens están desordenados o se solapan"
                } else if span.start == span.end {
                    "Un token significativo no puede tener un span vacío"
                } else {
                    "El span del token está fuera de la fuente o corta un escalar UTF-8"
                };
                push_bounded_diagnostic(
                    &mut diagnostics,
                    Diagnostic::with_code("SYN0001", reason, Span::new(cursor, cursor)),
                );
                continue;
            }

            if cursor < span.start {
                let index = trivia.len();
                trivia.push(Trivia {
                    span: Span::new(cursor, span.start),
                });
                elements.push(SyntaxElement::Trivia(index));
            }

            let (subspans, cooked_mappings) = match &token.kind {
                TokenKind::String(cooked) => string_literal_mappings(source, span, cooked),
                _ => (Vec::new(), Vec::new()),
            };
            let normalized_mappings = match &token.kind {
                TokenKind::Identifier(normalized) => {
                    identifier_normalization_mappings(source, span, normalized)
                }
                _ => Vec::new(),
            };
            let index = tokens.len();
            tokens.push(SyntaxToken {
                kind: token.kind,
                span,
                subspans,
                cooked_mappings,
                normalized_mappings,
            });
            elements.push(SyntaxElement::Token(index));
            cursor = span.end;
        }

        if !eof_seen {
            push_bounded_diagnostic(
                &mut diagnostics,
                Diagnostic::with_code(
                    "SYN0002",
                    "El stream léxico no contiene el EOF obligatorio",
                    Span::new(cursor, cursor),
                ),
            );
        }

        if cursor < source.len() {
            let index = trivia.len();
            trivia.push(Trivia {
                span: Span::new(cursor, source.len()),
            });
            elements.push(SyntaxElement::Trivia(index));
        }

        (
            Self {
                tokens,
                trivia,
                elements,
                source_len: source.len(),
                source_fingerprint: fingerprint(source.as_bytes()),
                security_warnings: Vec::new(),
            },
            diagnostics,
        )
    }

    pub fn tokens(&self) -> &[SyntaxToken] {
        &self.tokens
    }

    /// Return parser-ready tokens, including the zero-width EOF sentinel that
    /// the lossless source model intentionally omits from its source elements.
    pub fn parser_tokens(&self) -> Vec<Token> {
        let mut tokens: Vec<_> = self
            .tokens
            .iter()
            .map(|token| Token {
                kind: token.kind.clone(),
                span: token.span,
            })
            .collect();
        tokens.push(Token {
            kind: TokenKind::Eof,
            span: Span::new(self.source_len, self.source_len),
        });
        tokens
    }

    pub fn trivia(&self) -> &[Trivia] {
        &self.trivia
    }

    pub fn elements(&self) -> &[SyntaxElement] {
        &self.elements
    }

    pub fn source_len(&self) -> usize {
        self.source_len
    }

    pub fn security_warnings(&self) -> &[crate::identifier_security::IdentifierSecurityIssue] {
        &self.security_warnings
    }

    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    /// Return the exact source slice for a token or trivia item.
    pub fn text<'a>(&self, source: &'a str, element: SyntaxElement) -> Option<&'a str> {
        if source.len() != self.source_len
            || fingerprint(source.as_bytes()) != self.source_fingerprint
        {
            return None;
        }
        let span = match element {
            SyntaxElement::Token(index) => self.tokens.get(index)?.span,
            SyntaxElement::Trivia(index) => self.trivia.get(index)?.span,
        };
        source.get(span.start..span.end)
    }

    /// Reconstruct the original input. This is intentionally a lossless
    /// operation, not a formatter: formatting is a separate syntax-aware pass.
    pub fn reconstruct(&self, source: &str) -> Option<String> {
        if source.len() != self.source_len
            || fingerprint(source.as_bytes()) != self.source_fingerprint
        {
            return None;
        }
        let mut output = String::with_capacity(self.source_len);
        for element in &self.elements {
            output.push_str(self.text(source, *element)?);
        }
        (output.len() == self.source_len).then_some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::{SyntaxDocument, SyntaxElement};
    use crate::{
        Span,
        lexer::{Token, TokenKind},
    };

    #[test]
    fn reconstruction_preserves_comments_whitespace_and_line_endings_byte_for_byte() {
        let source = "# directiva\r\nprincipal:\n    let valor = 1 /* inline\n       nested /* comment */ end */\r    retornar valor\n";
        let (document, diagnostics) = SyntaxDocument::parse(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert_eq!(document.reconstruct(source).as_deref(), Some(source));
        assert_eq!(document.source_len(), source.len());
        assert!(document.trivia().iter().any(|trivia| {
            source[trivia.span.start..trivia.span.end].contains("directiva")
        }));
        assert!(document.trivia().iter().any(|trivia| {
            source[trivia.span.start..trivia.span.end].contains("nested")
        }));
    }

    #[test]
    fn normalized_identifier_payload_does_not_change_raw_source() {
        let source = "cafe\u{301} = café";
        let (document, diagnostics) = SyntaxDocument::parse(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let identifier = document.tokens().first().expect("identifier");
        assert!(matches!(
            &identifier.kind,
            crate::lexer::TokenKind::Identifier(name) if name == "café"
        ));
        assert_eq!(&source[identifier.span.start..identifier.span.end], "cafe\u{301}");
        assert_eq!(document.reconstruct(source).as_deref(), Some(source));
    }

    #[test]
    fn syntax_elements_cover_all_nonempty_source_bytes_in_order() {
        let source = "  principal: # heading\n\tretornar 1  ";
        let (document, diagnostics) = SyntaxDocument::parse(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let mut previous_end = 0;
        for element in document.elements() {
            let span = match element {
                SyntaxElement::Token(index) => document.tokens()[*index].span,
                SyntaxElement::Trivia(index) => document.trivia()[*index].span,
            };
            assert_eq!(span.start, previous_end);
            assert!(span.end > span.start);
            previous_end = span.end;
        }
        assert_eq!(previous_end, source.len());
    }

    #[test]
    fn parser_token_view_adds_exactly_one_zero_width_eof() {
        let source = "valor + 1";
        let (document, diagnostics) = SyntaxDocument::parse(source);
        assert!(diagnostics.is_empty());
        let tokens = document.parser_tokens();
        assert_eq!(
            tokens.iter().filter(|token| matches!(&token.kind, TokenKind::Eof)).count(),
            1
        );
        let eof = tokens.last().expect("EOF token");
        assert!(matches!(&eof.kind, TokenKind::Eof));
        assert_eq!(eof.span, Span::new(source.len(), source.len()));
        assert_eq!(tokens.len(), document.tokens().len() + 1);
    }

    #[test]
    fn identifier_nfc_mapping_points_normalized_bytes_back_to_original_graphemes() {
        let source = "cafe\u{301}";
        let (document, diagnostics) = SyntaxDocument::parse(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let token = document.tokens().iter().find(|token| {
            matches!(&token.kind, TokenKind::Identifier(value) if value == "café")
        }).expect("normalized identifier");
        assert_eq!(token.normalized_mappings.len(), 4);
        assert_eq!(
            token.source_span_for_normalized_offset(3),
            Some(Span::new(3, source.len()))
        );
        assert_eq!(
            token.source_span_for_normalized_range(Span::new(3, 5)),
            Some(Span::new(3, source.len()))
        );
        assert_eq!(
            token.normalized_mappings[3].kind,
            CookedMappingKind::Normalization
        );
    }

    #[test]
    fn empty_source_has_a_valid_empty_lossless_document() {
        let (document, diagnostics) = SyntaxDocument::parse("");
        assert!(diagnostics.is_empty());
        assert!(document.is_empty());
        assert_eq!(document.reconstruct("").as_deref(), Some(""));
    }

    #[test]
    fn checked_constructor_reports_invalid_token_spans() {
        let tokens = vec![
            Token {
                kind: TokenKind::Identifier("x".into()),
                span: Span::new(1, 2),
            },
            Token {
                kind: TokenKind::Eof,
                span: Span::new(1, 1),
            },
        ];
        let (document, diagnostics) = SyntaxDocument::from_tokens_checked("x", tokens);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code.as_deref(), Some("SYN0001"));
        assert_eq!(document.reconstruct("x").as_deref(), Some("x"));
    }

    #[test]
    fn checked_constructor_rejects_overlapping_and_empty_significant_tokens() {
        let tokens = vec![
            Token {
                kind: TokenKind::Identifier("ab".into()),
                span: Span::new(0, 2),
            },
            Token {
                kind: TokenKind::Identifier("b".into()),
                span: Span::new(1, 2),
            },
            Token {
                kind: TokenKind::Identifier(String::new()),
                span: Span::new(2, 2),
            },
            Token {
                kind: TokenKind::Eof,
                span: Span::new(2, 2),
            },
        ];
        let (_, diagnostics) = SyntaxDocument::from_tokens_checked("ab", tokens);
        assert_eq!(diagnostics.len(), 2);
        assert!(diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code.as_deref() == Some("SYN0001")));
    }

    #[test]
    fn checked_constructor_bounds_diagnostics_for_adversarial_token_streams() {
        let mut tokens = vec![
            Token {
                kind: TokenKind::Identifier("x".into()),
                span: Span::new(1, 2),
            };
            1_200
        ];
        tokens.push(Token {
            kind: TokenKind::Eof,
            span: Span::new(1, 1),
        });
        let (_, diagnostics) = SyntaxDocument::from_tokens_checked("x", tokens);
        assert_eq!(diagnostics.len(), super::MAX_SYNTAX_DIAGNOSTICS);
        assert_eq!(
            diagnostics.last().and_then(|diagnostic| diagnostic.code.as_deref()),
            Some("SYN0003")
        );
    }

    #[test]
    fn checked_constructor_requires_one_final_eof_sentinel() {
        let missing = vec![Token {
            kind: TokenKind::Identifier("x".into()),
            span: Span::new(0, 1),
        }];
        let (_, missing_diagnostics) =
            SyntaxDocument::from_tokens_checked("x", missing);
        assert!(missing_diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.as_deref() == Some("SYN0002")));

        let misplaced = vec![
            Token {
                kind: TokenKind::Eof,
                span: Span::new(1, 1),
            },
            Token {
                kind: TokenKind::Identifier("x".into()),
                span: Span::new(0, 1),
            },
        ];
        let (_, misplaced_diagnostics) =
            SyntaxDocument::from_tokens_checked("x", misplaced);
        assert!(misplaced_diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.as_deref() == Some("SYN0002")));
    }

    #[test]
    fn reconstruction_rejects_a_different_source_buffer() {
        let (document, _) = SyntaxDocument::parse("principal:");
        assert!(document.reconstruct("principal;").is_none());
    }
}
