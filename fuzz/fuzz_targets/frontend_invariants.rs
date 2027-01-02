#![no_main]

use aflyx::{
    cst::{ConcreteSyntaxTree, parse_program_concrete_syntax},
    formatter::{FormatterConfig, format_program},
    lexer::LexerLimits,
    parser::{ParserLimits, parse_expression_with_limits},
    program::ProgramLimits,
    syntax::SyntaxDocument,
};
use libfuzzer_sys::fuzz_target;

const MAX_INPUT_BYTES: usize = 64 * 1024;

fn valid_span(source: &str, span: aflyx::Span) -> bool {
    span.start <= span.end
        && span.end <= source.len()
        && source.is_char_boundary(span.start)
        && source.is_char_boundary(span.end)
}

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_INPUT_BYTES {
        return;
    }
    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };

    let lexer_limits = LexerLimits {
        max_tokens: 8_192,
        max_token_bytes: 16_384,
        max_diagnostics: 256,
    };
    let parser_limits = ParserLimits {
        max_expression_depth: 256,
        max_diagnostics: 256,
    };
    let program_limits = ProgramLimits {
        lexer: lexer_limits,
        max_block_depth: 256,
        max_diagnostics: 256,
    };

    let (document, lexical_diagnostics) =
        SyntaxDocument::parse_with_limits(source, lexer_limits);
    let lexical_tree = ConcreteSyntaxTree::from_document(&document);
    assert!(lexical_tree.preserves_document(&document));
    assert!(lexical_tree.errors.iter().all(|error| valid_span(source, error.span)));
    assert!(lexical_diagnostics.iter().all(|diagnostic| valid_span(source, diagnostic.span)));

    let (expression, expression_diagnostics) =
        parse_expression_with_limits(source, lexer_limits, parser_limits);
    assert!(expression_diagnostics.iter().all(|diagnostic| valid_span(source, diagnostic.span)));
    if let Some(expression) = expression {
        assert!(valid_span(source, expression.span()));
    }

    let (program_document, program, program_tree, program_diagnostics) =
        parse_program_concrete_syntax(source, program_limits);
    assert!(program_tree.preserves_document(&program_document));
    assert!(program_tree.grammar_spans_are_valid(&program_document));
    assert!(program_diagnostics.iter().all(|diagnostic| valid_span(source, diagnostic.span)));
    let _ = program;

    if let Ok(formatted) = format_program(source, FormatterConfig::default(), program_limits) {
        let formatted_again =
            format_program(&formatted, FormatterConfig::default(), program_limits)
                .expect("formatted valid source must remain formattable");
        assert_eq!(formatted, formatted_again);
    }
});
