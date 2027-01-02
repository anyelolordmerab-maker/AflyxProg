//! Conservative, lossless-aware source formatter for the currently supported
//! indentation-based program grammar.
//!
//! The formatter normalizes indentation whitespace, token spacing, trailing
//! horizontal whitespace, blank-line whitespace, line endings, and final-newline
//! policy. It preserves token spelling, string contents, and comments; lines
//! containing block comments are conservatively retained to avoid relocating
//! comment text.

use crate::{
    Diagnostic,
    lexer::TokenKind,
    program::{ProgramLimits, parse_program_with_tokens},
    syntax::{SyntaxDocument, SyntaxToken},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
    Cr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatterConfig {
    /// Tab stop used to convert leading tabs into display-equivalent spaces.
    pub tab_width: usize,
    pub indent_width: usize,
    pub line_ending: LineEnding,
    pub ensure_final_newline: bool,
}

impl Default for FormatterConfig {
    fn default() -> Self {
        Self {
            tab_width: 4,
            indent_width: 4,
            line_ending: LineEnding::Lf,
            ensure_final_newline: true,
        }
    }
}

fn line_ending_text(ending: LineEnding) -> &'static str {
    match ending {
        LineEnding::Lf => "\n",
        LineEnding::CrLf => "\r\n",
        LineEnding::Cr => "\r",
    }
}

fn leading_width(prefix: &str, tab_width: usize) -> usize {
    let tab_width = tab_width.max(1);
    let mut column = 0usize;
    for character in prefix.chars() {
        match character {
            ' ' => column = column.saturating_add(1),
            '\t' => {
                let remainder = column % tab_width;
                column = column.saturating_add(tab_width - remainder);
            }
            _ => break,
        }
    }
    column
}

fn line_ranges(source: &str) -> Vec<(usize, &str)> {
    let bytes = source.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut cursor = 0usize;
    while cursor < bytes.len() {
        if matches!(bytes[cursor], b'\n' | b'\r') {
            lines.push((start, &source[start..cursor]));
            if bytes[cursor] == b'\r' && bytes.get(cursor + 1) == Some(&b'\n') {
                cursor += 2;
            } else {
                cursor += 1;
            }
            start = cursor;
        } else {
            cursor += 1;
        }
    }
    if start < source.len() {
        lines.push((start, &source[start..]));
    }
    lines
}

fn is_binary_operator(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Plus | TokenKind::Minus | TokenKind::Star | TokenKind::Slash
            | TokenKind::Percent | TokenKind::FloorDivide | TokenKind::PlusEqual
            | TokenKind::MinusEqual | TokenKind::StarEqual | TokenKind::SlashEqual
            | TokenKind::PercentEqual | TokenKind::AmpersandEqual | TokenKind::PipeEqual
            | TokenKind::CaretEqual
            | TokenKind::ShiftLeftEqual
            | TokenKind::ShiftRightEqual
            | TokenKind::FloorDivideEqual
            | TokenKind::Power
            | TokenKind::PowerEqual | TokenKind::Ampersand | TokenKind::Pipe
            | TokenKind::Caret | TokenKind::ShiftLeft | TokenKind::ShiftRight
            | TokenKind::Equal | TokenKind::EqualEqual | TokenKind::BangEqual
            | TokenKind::Less | TokenKind::LessEqual | TokenKind::Greater
            | TokenKind::GreaterEqual | TokenKind::Arrow | TokenKind::FatArrow
            | TokenKind::NullCoalesce | TokenKind::And | TokenKind::Or
            | TokenKind::Implies | TokenKind::Iff | TokenKind::ApproxEqual
            | TokenKind::Equivalent | TokenKind::Proportional | TokenKind::Union
            | TokenKind::Intersection | TokenKind::Subset | TokenKind::SubsetEqual
            | TokenKind::TensorProduct | TokenKind::DirectSum | TokenKind::InnerProduct
            | TokenKind::Divides | TokenKind::PlusMinus | TokenKind::MinusPlus
            | TokenKind::In | TokenKind::NotIn | TokenKind::Range | TokenKind::RangeInclusive
    )
}

fn is_unary_operator(tokens: &[&SyntaxToken], index: usize) -> bool {
    if index >= tokens.len() {
        return false;
    }
    if !matches!(
        tokens[index].kind,
        TokenKind::Minus | TokenKind::Bang | TokenKind::Tilde | TokenKind::SquareRoot
    ) {
        return false;
    }
    if index == 0 {
        return true;
    }
    if matches!(&tokens[index - 1].kind, TokenKind::Identifier(name)
        if matches!(
            name.as_str(),
            "retornar" | "si" | "mientras" | "let" | "var" | "requiere" | "garantiza"
        ))
    {
        return true;
    }
    matches!(
        tokens[index - 1].kind,
        TokenKind::LeftParen
            | TokenKind::LeftBracket
            | TokenKind::Comma
            | TokenKind::Colon
            | TokenKind::Equal
            | TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Star
            | TokenKind::Slash
            | TokenKind::Percent
            | TokenKind::FloorDivide
            | TokenKind::Power
            | TokenKind::Bang
            | TokenKind::And
            | TokenKind::Or
            | TokenKind::Arrow
    )
}

fn needs_space(
    previous: &SyntaxToken,
    current: &SyntaxToken,
    index: usize,
    tokens: &[&SyntaxToken],
) -> bool {
    use TokenKind::*;
    if matches!(
        current.kind,
        RightParen
            | RightBracket
            | RightBrace
            | Comma
            | Dot
            | OptionalDot
            | DoubleColon
            | Colon
            | Semicolon
    ) {
        return false;
    }
    if matches!(current.kind, LeftParen) {
        return match &previous.kind {
            Identifier(name)
                if matches!(
                    name.as_str(),
                    "si" | "mientras" | "retornar" | "requiere" | "garantiza"
                ) =>
            {
                true
            }
            Identifier(_)
            | RightParen
            | RightBracket
            | LeftParen
            | LeftBracket
            | Dot
            | OptionalDot => false,
            _ => true,
        };
    }
    if matches!(current.kind, LeftBracket) {
        return !matches!(
            previous.kind,
            Identifier(_)
                | RightParen
                | RightBracket
                | LeftParen
                | LeftBracket
                | Dot
                | OptionalDot
        );
    }
    if matches!(
        previous.kind,
        LeftParen | LeftBracket | LeftBrace | Dot | OptionalDot | DoubleColon
    ) {
        return false;
    }
    if matches!(previous.kind, Comma | Colon | Semicolon) {
        return true;
    }
    if is_unary_operator(tokens, index) {
        return !matches!(
            previous.kind,
            LeftParen | LeftBracket | Dot | OptionalDot
        );
    }
    if is_unary_operator(tokens, index - 1) {
        return false;
    }
    if is_binary_operator(&previous.kind) || is_binary_operator(&current.kind) {
        return true;
    }
    true
}

fn line_has_tokens(line_offset: usize, line: &str, tokens: &[SyntaxToken]) -> bool {
    let line_end = line_offset + line.len();
    tokens.iter().any(|token| {
        token.span.start >= line_offset
            && token.span.end <= line_end
            && !matches!(token.kind, TokenKind::Newline | TokenKind::Indent | TokenKind::Dedent)
    })
}

fn indentation_depths(
    lines: &[(usize, &str)],
    tokens: &[SyntaxToken],
    tab_width: usize,
) -> Vec<usize> {
    let mut levels = vec![0usize];
    let mut depths = Vec::with_capacity(lines.len());
    for (offset, line) in lines {
        if line_has_tokens(*offset, line, tokens) {
            let prefix_len = line
                .char_indices()
                .take_while(|(_, ch)| *ch == ' ' || *ch == '\t')
                .map(|(byte, ch)| byte + ch.len_utf8())
                .last()
                .unwrap_or(0);
            let width = leading_width(&line[..prefix_len], tab_width);
            if width > *levels.last().unwrap_or(&0) {
                levels.push(width);
            } else {
                while levels.len() > 1 && width < *levels.last().unwrap_or(&0) {
                    levels.pop();
                }
            }
        }
        depths.push(levels.len().saturating_sub(1));
    }
    depths
}

fn format_line(
    source: &str,
    line_offset: usize,
    line: &str,
    tokens: &[SyntaxToken],
    config: FormatterConfig,
    indent_depth: usize,
) -> String {
    let prefix_len = line
        .char_indices()
        .take_while(|(_, character)| *character == ' ' || *character == '\t')
        .map(|(offset, character)| offset + character.len_utf8())
        .last()
        .unwrap_or(0);
    let prefix = &line[..prefix_len];
    let body = &line[prefix_len..];
    let original_indent = " ".repeat(leading_width(prefix, config.tab_width));
    let canonical_indent = " ".repeat(indent_depth.saturating_mul(config.indent_width.max(1)));
    let line_end = line_offset + line.len();
    if body.is_empty() {
        return String::new();
    }
    if body.contains("/*") || body.contains("*/") {
        return format!(
            "{}{}",
            original_indent,
            body.trim_end_matches(|ch| ch == ' ' || ch == '\t')
        );
    }
    let line_tokens: Vec<_> = tokens
        .iter()
        .filter(|token| {
            token.span.start >= line_offset
                && token.span.end <= line_end
                && !matches!(token.kind, TokenKind::Newline | TokenKind::Indent | TokenKind::Dedent)
        })
        .collect();

    if line_tokens.is_empty() {
        let indentation = if body.starts_with('#') {
            canonical_indent
        } else {
            original_indent
        };
        return format!("{}{}", indentation, body.trim_end_matches(|ch| ch == ' ' || ch == '\t'));
    }

    let mut formatted = canonical_indent;
    let mut previous: Option<&SyntaxToken> = None;
    for (index, token) in line_tokens.iter().enumerate() {
        if let Some(previous_token) = previous {
            let gap = source.get(previous_token.span.end..token.span.start).unwrap_or("");
            if gap.contains("/*") || gap.contains("*/") {
                return format!(
                    "{}{}",
                    original_indent,
                    body.trim_end_matches(|ch| ch == ' ' || ch == '\t')
                );
            }
            if needs_space(previous_token, token, index, &line_tokens) {
                formatted.push(' ');
            }
        }
        formatted.push_str(source.get(token.span.start..token.span.end).unwrap_or(""));
        previous = Some(token);
    }

    if let Some(last) = previous {
        let trailing = source.get(last.span.end..line_end).unwrap_or("");
        if let Some(comment) = trailing.find('#') {
            formatted.push(' ');
            formatted.push_str(trailing[comment..].trim_end_matches(|ch| ch == ' ' || ch == '\t'));
        } else if trailing.contains("/*") || trailing.contains("*/") {
            return format!(
                "{}{}",
                original_indent,
                body.trim_end_matches(|ch| ch == ' ' || ch == '\t')
            );
        }
    }
    formatted
}

/// Format a syntactically valid Aflyx program without rewriting token or
/// comment contents. Invalid programs are returned as diagnostics.
pub fn format_program(
    source: &str,
    config: FormatterConfig,
    limits: ProgramLimits,
) -> Result<String, Vec<Diagnostic>> {
    let (document, lexical_diagnostics) =
        SyntaxDocument::parse_with_limits(source, limits.lexer);
    let (_, diagnostics) = parse_program_with_tokens(
        source,
        document.parser_tokens(),
        lexical_diagnostics,
        limits,
    );
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    format_program_with_document(source, &document, config, limits)
}

/// Format an already-tokenized and parser-validated source document.
pub(crate) fn format_program_with_document(
    source: &str,
    document: &SyntaxDocument,
    config: FormatterConfig,
    limits: ProgramLimits,
) -> Result<String, Vec<Diagnostic>> {
    let ending = line_ending_text(config.line_ending);
    let mut output = String::with_capacity(source.len());
    let lines = line_ranges(source);
    let depths = indentation_depths(&lines, document.tokens(), config.tab_width);
    for (index, (offset, line)) in lines.iter().enumerate() {
        output.push_str(&format_line(
            source,
            *offset,
            line,
            document.tokens(),
            config,
            depths[index],
        ));
        if index + 1 < lines.len() {
            output.push_str(ending);
        }
    }

    if config.ensure_final_newline && !source.is_empty() {
        output.push_str(ending);
    }

    // The formatter must preserve every non-layout token and produce a
    // program accepted by the same parser limits.
    let (formatted_document, lexical_diagnostics) =
        SyntaxDocument::parse_with_limits(&output, limits.lexer);
    let (_, formatted_diagnostics) = parse_program_with_tokens(
        &output,
        formatted_document.parser_tokens(),
        lexical_diagnostics,
        limits,
    );
    if !formatted_diagnostics.is_empty() {
        return Err(formatted_diagnostics);
    }
    if significant_tokens(source, document) != significant_tokens(&output, &formatted_document) {
        return Err(vec![Diagnostic::with_code(
            "FMT0003",
            "El formatter alteró la grafía o el tipo de un token significativo",
            crate::Span::new(0, source.len()),
        )]);
    }

    Ok(output)
}

fn significant_tokens(
    source: &str,
    document: &SyntaxDocument,
) -> Vec<(TokenKind, String)> {
    document
        .tokens()
        .iter()
        .filter(|token| !matches!(token.kind, TokenKind::Newline))
        .map(|token| {
            let spelling = source
                .get(token.span.start..token.span.end)
                .unwrap_or_default()
                .to_owned();
            (token.kind.clone(), spelling)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{FormatterConfig, LineEnding, format_program};
    use crate::program::ProgramLimits;

    #[test]
    fn normalizes_line_endings_tabs_and_trailing_whitespace() {
        let source = "principal:\r\n\tlet x = 1  \r\n\tretornar x\t\r\n";
        let formatted = format_program(
            source,
            FormatterConfig::default(),
            ProgramLimits::default(),
        )
        .expect("valid program");
        assert_eq!(formatted, "principal:\n    let x = 1\n    retornar x\n");
    }

    #[test]
    fn canonicalizes_indentation_from_block_structure() {
        let source = "principal:\n   let x=1\n   retornar x\n";
        let formatted = format_program(
            source,
            FormatterConfig::default(),
            ProgramLimits::default(),
        )
        .expect("valid program");
        assert_eq!(
            formatted,
            "principal:\n    let x = 1\n    retornar x\n"
        );
    }

    #[test]
    fn preserves_comments_and_token_spelling() {
        let source = "# encabezado  \nprincipal:\n    let nombre = \"á\" # comentario  \n    retornar nombre\n";
        let formatted = format_program(
            source,
            FormatterConfig::default(),
            ProgramLimits::default(),
        )
        .expect("valid program");
        assert!(formatted.starts_with("# encabezado\n"));
        assert!(formatted.contains("\"á\" # comentario\n"));
    }

    #[test]
    fn preserves_decomposed_identifier_spelling_during_formatting() {
        let identifier = "cafe\u{301}";
        let source = format!(
            "principal:\n    let {identifier}=1\n    retornar {identifier}\n"
        );
        let formatted = format_program(
            &source,
            FormatterConfig::default(),
            ProgramLimits::default(),
        )
        .expect("valid normalized identifier program");
        assert!(formatted.contains(identifier));
        assert!(!formatted.contains("let café"));
    }

    #[test]
    fn output_is_idempotent() {
        let source = "principal:\r    let x=1   \r    retornar x";
        let config = FormatterConfig {
            line_ending: LineEnding::CrLf,
            ..FormatterConfig::default()
        };
        let once = format_program(source, config, ProgramLimits::default()).unwrap();
        let twice = format_program(&once, config, ProgramLimits::default()).unwrap();
        assert_eq!(once, twice);
    }

    #[test]
    fn canonicalizes_operator_and_call_spacing_without_changing_literals() {
        let source = "funcion suma(x: Entero):\n    retornar x+1\nprincipal:\n    let y=suma(-3)\n";
        let formatted = format_program(
            source,
            FormatterConfig::default(),
            ProgramLimits::default(),
        )
        .expect("valid program");
        assert_eq!(
            formatted,
            "funcion suma(x: Entero):\n    retornar x + 1\nprincipal:\n    let y = suma(-3)\n"
        );
    }

    #[test]
    fn formats_unary_prefix_after_return_keyword_without_splitting_operator() {
        let source = "principal:\n    retornar -x\n";
        let formatted = format_program(
            source,
            FormatterConfig::default(),
            ProgramLimits::default(),
        )
        .expect("valid program");
        assert_eq!(formatted, "principal:\n    retornar -x\n");
    }

    #[test]
    fn preserves_multiline_block_comment_bytes() {
        let source = "principal:\n    /* keep  this\n       comment */\n    retornar 1\n";
        let formatted = format_program(
            source,
            FormatterConfig::default(),
            ProgramLimits::default(),
        )
        .expect("valid program");
        assert!(formatted.contains("/* keep  this\n"));
        assert!(formatted.contains("       comment */"));
    }

    #[test]
    fn supports_bare_cr_and_optional_final_newline() {
        let config = FormatterConfig {
            line_ending: LineEnding::Cr,
            ensure_final_newline: false,
            ..FormatterConfig::default()
        };
        let formatted = format_program(
            "principal:\r    retornar 1\r",
            config,
            ProgramLimits::default(),
        )
        .expect("valid program");
        assert_eq!(formatted, "principal:\r    retornar 1");
    }

    #[test]
    fn preserves_trailing_blank_line_count() {
        let formatted = format_program(
            "principal:\n    retornar 1\n\n",
            FormatterConfig::default(),
            ProgramLimits::default(),
        )
        .expect("valid program");
        assert!(formatted.ends_with("\n\n"));
    }

    #[test]
    fn invalid_program_is_not_rewritten() {
        let source = "principal:\n    retornar (1 +\n";
        let diagnostics = format_program(
            source,
            FormatterConfig::default(),
            ProgramLimits::default(),
        )
        .expect_err("invalid syntax must be rejected");
        assert!(!diagnostics.is_empty());
    }

    #[test]
    fn deterministic_program_corpus_is_idempotent() {
        let config = FormatterConfig::default();
        for value in 0..256u32 {
            let source = format!(
                "principal:\n    let resultado={value} + 1   \n    retornar resultado  \n"
            );
            let once = format_program(&source, config, ProgramLimits::default())
                .expect("generated source is valid");
            let twice = format_program(&once, config, ProgramLimits::default())
                .expect("formatted source remains valid");
            assert_eq!(once, twice, "value={value}");
        }
    }

    #[test]
    fn checked_in_program_examples_are_formatable_and_idempotent() {
        let config = FormatterConfig::default();
        for (name, source) in [
            ("hello", include_str!("../examples/hello.aflyx")),
            ("native_branch", include_str!("../examples/native_branch.aflyx")),
            (
                "native_branch_args",
                include_str!("../examples/native_branch_args.aflyx"),
            ),
            ("native_call", include_str!("../examples/native_call.aflyx")),
            ("native_leaf", include_str!("../examples/native_leaf.aflyx")),
        ] {
            let once = format_program(source, config, ProgramLimits::default())
                .unwrap_or_else(|diagnostics| panic!("{name}: {diagnostics:#?}"));
            let twice = format_program(&once, config, ProgramLimits::default())
                .unwrap_or_else(|diagnostics| panic!("{name} formatted output: {diagnostics:#?}"));
            assert_eq!(once, twice, "{name}");
        }
    }

    #[test]
    fn empty_source_stays_empty() {
        assert_eq!(
            format_program(
                "",
                FormatterConfig::default(),
                ProgramLimits::default()
            )
            .unwrap(),
            ""
        );
    }
}
