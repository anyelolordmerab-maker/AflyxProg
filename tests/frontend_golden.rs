use aflyx::{
    cst::{
        ConcreteSyntaxTree, CstSyntaxKind, parse_program_concrete_syntax,
        parse_program_concrete_syntax_for_file,
    },
    formatter::{FormatterConfig, format_program},
    lexer::LexerLimits,
    program::ProgramLimits,
    source::SourceMap,
    syntax::SyntaxDocument,
};

const VALID: &str = include_str!("../fuzz/corpus/frontend_invariants/valid_minimal.aflyx");
const VALID_FORMATTED_GOLDEN: &str = include_str!("corpus/frontend/valid_minimal.formatted.golden");
const UNICODE: &str = include_str!("../fuzz/corpus/frontend_invariants/unicode_nfc.aflyx");
const COMMENTS: &str = include_str!("../fuzz/corpus/frontend_invariants/nested_comments.aflyx");
const BAD_STRING: &str = include_str!("../fuzz/corpus/frontend_invariants/malformed_string.aflyx");
const BAD_LAYOUT: &str = include_str!("../fuzz/corpus/frontend_invariants/malformed_layout.aflyx");
const BAD_DELIMITERS: &str =
    include_str!("../fuzz/corpus/frontend_invariants/mismatched_delimiters.txt");

fn assert_lossless(source: &str) {
    let (document, diagnostics) = SyntaxDocument::parse(source);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let tree = ConcreteSyntaxTree::from_document(&document);
    assert!(tree.preserves_document(&document));
    assert_eq!(document.reconstruct(source).as_deref(), Some(source));
    assert!(tree.errors.iter().all(|error| {
        error.span.start <= error.span.end && error.span.end <= source.len()
    }));
}

#[test]
fn valid_program_has_grammar_nodes_and_stable_formatter_output() {
    let (document, program, tree, diagnostics) =
        parse_program_concrete_syntax(VALID, ProgramLimits::default());
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert!(tree.preserves_document(&document));
    assert!(tree.grammar_spans_are_valid(&document));
    assert!(!program.items.is_empty());
    assert!(tree.grammar_nodes().iter().any(|node| node.kind == CstSyntaxKind::Principal));

    let once = format_program(VALID, FormatterConfig::default(), ProgramLimits::default())
        .expect("valid fixture");
    let twice = format_program(&once, FormatterConfig::default(), ProgramLimits::default())
        .expect("formatted fixture");
    assert_eq!(once, VALID_FORMATTED_GOLDEN);
    assert_eq!(once, twice);
}

#[test]
fn unicode_nfc_fixture_preserves_raw_identifier_mapping() {
    assert_lossless(UNICODE);
    let (document, diagnostics) = SyntaxDocument::parse(UNICODE);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let identifier = document.tokens().iter().find(|token| {
        matches!(&token.kind, aflyx::lexer::TokenKind::Identifier(name) if name == "café")
    }).expect("NFC identifier");
    assert!(!identifier.normalized_mappings.is_empty());
    assert!(identifier.source_span_for_normalized_offset(3).is_some());
}

#[test]
fn nested_comment_fixture_remains_lossless_and_valid() {
    let (document, _, tree, diagnostics) =
        parse_program_concrete_syntax(COMMENTS, ProgramLimits::default());
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert!(tree.preserves_document(&document));
    assert!(tree.grammar_spans_are_valid(&document));
}

#[test]
fn malformed_fixtures_recover_without_invalid_spans() {
    for source in [BAD_STRING, BAD_LAYOUT] {
        let (document, diagnostics) =
            parse_program_concrete_syntax(source, ProgramLimits::default());
        assert!(!diagnostics.is_empty());
        assert!(diagnostics.iter().all(|diagnostic| {
            diagnostic.span.start <= diagnostic.span.end
                && diagnostic.span.end <= source.len()
                && source.is_char_boundary(diagnostic.span.start)
                && source.is_char_boundary(diagnostic.span.end)
        }));
        let (_, _, tree, _) = parse_program_concrete_syntax(source, ProgramLimits::default());
        assert!(tree.preserves_document(&document));
        assert!(tree.grammar_spans_are_valid(&document));
    }
}

#[test]
fn file_aware_diagnostic_golden_keeps_file_identity_and_stable_codes() {
    let source = "principal:\n    let texto = \"sin cierre\n";
    let mut sources = SourceMap::new();
    let file = sources.add_source("broken.aflyx", source).expect("file id");
    let (_, _, _, diagnostics) =
        parse_program_concrete_syntax_for_file(source, file, ProgramLimits::default());
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.file == file && diagnostic.diagnostic.code == "LEX0031"
    }));
    assert!(diagnostics.iter().all(|diagnostic| diagnostic.file == file));
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.render(&sources).unwrap().contains("broken.aflyx")
    }));
}

#[test]
fn mismatched_delimiters_are_retained_as_structural_errors() {
    let (document, diagnostics) = SyntaxDocument::parse(BAD_DELIMITERS);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let tree = ConcreteSyntaxTree::from_document(&document);
    assert!(!tree.is_well_delimited());
    assert!(tree.preserves_document(&document));
}
