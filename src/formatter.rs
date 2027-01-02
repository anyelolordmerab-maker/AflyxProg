//! Conservative, lossless-aware source formatter for the currently supported
//! indentation-based program grammar.
//!
//! The formatter normalizes indentation whitespace, trailing horizontal
//! whitespace, blank-line whitespace, line endings, and final-newline policy.
//! It deliberately preserves token spelling, comments, directives, and all
//! interior spacing; expression-level pretty printing is a separate future
//! style layer and must not be inferred from the semantic AST.

use crate::{
    Diagnostic,
    program::{ProgramLimits, parse_program_with_limits},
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
    pub line_ending: LineEnding,
    pub ensure_final_newline: bool,
}

impl Default for FormatterConfig {
    fn default() -> Self {
        Self {
            tab_width: 4,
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

fn source_lines(source: &str) -> Vec<&str> {
    let bytes = source.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut cursor = 0usize;

    while cursor < bytes.len() {
        match bytes[cursor] {
            b'\n' | b'\r' => {
                lines.push(&source[start..cursor]);
                if bytes[cursor] == b'\r' && bytes.get(cursor + 1) == Some(&b'\n') {
                    cursor += 2;
                } else {
                    cursor += 1;
                }
                start = cursor;
            }
            _ => cursor += 1,
        }
    }

    if start < source.len() {
        lines.push(&source[start..]);
    }
    lines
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

/// Format a syntactically valid Aflyx program without rewriting token or
/// comment contents. Invalid programs are returned unchanged as diagnostics.
pub fn format_program(
    source: &str,
    config: FormatterConfig,
    limits: ProgramLimits,
) -> Result<String, Vec<Diagnostic>> {
    let (_, diagnostics) = parse_program_with_limits(source, limits);
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    let ending = line_ending_text(config.line_ending);
    let mut output = String::with_capacity(source.len());
    let lines = source_lines(source);

    for (index, line) in lines.iter().enumerate() {
        let prefix_len = line
            .char_indices()
            .take_while(|(_, character)| matches!(character, ' ' | '\t'))
            .map(|(offset, character)| offset + character.len_utf8())
            .last()
            .unwrap_or(0);
        let prefix = &line[..prefix_len];
        let body = line[prefix_len..].trim_end_matches([' ', '\t']);
        if !body.is_empty() {
            output.push_str(&" ".repeat(leading_width(prefix, config.tab_width)));
            output.push_str(body);
        }
        let has_next_line = index + 1 < lines.len();
        if has_next_line {
            output.push_str(ending);
        }
    }

    let source_has_final_newline = source.ends_with('\n') || source.ends_with('\r');
    if config.ensure_final_newline && !output.is_empty() && !source_has_final_newline {
        output.push_str(ending);
    }
    if !config.ensure_final_newline && source_has_final_newline {
        while output.ends_with('\n') || output.ends_with('\r') {
            if config.line_ending == LineEnding::CrLf && output.ends_with("\r\n") {
                output.truncate(output.len() - 2);
            } else {
                output.pop();
            }
        }
    }

    // The formatter is required to be idempotent and semantics-preserving for
    // this normalization profile. Refuse an output that the parser rejects.
    let (_, formatted_diagnostics) = parse_program_with_limits(&output, limits);
    if !formatted_diagnostics.is_empty() {
        return Err(formatted_diagnostics);
    }

    Ok(output)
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
