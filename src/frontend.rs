//! Unified frontend service.
//!
//! The service owns one project-level configuration and routes source mapping,
//! lexing, parsing, CST construction, diagnostics, Unicode policy and formatting
//! through the same set of limits and policies.

use crate::{
    Diagnostic,
    cst::{
        ConcreteSyntaxTree, parse_expression_concrete_syntax_for_file_with_security_config,
        parse_program_concrete_syntax_for_file_with_security_config,
    },
    diagnostics::SourceDiagnostic,
    formatter::{FormatterConfig, format_program_with_document},
    identifier_security::IdentifierSecurityConfig,
    lexer::LexerLimits,
    parser::{Expr, ParserLimits},
    program::{Program, ProgramLimits},
    source::{FileId, SourceMap, SourceMapConfig},
    syntax::SyntaxDocument,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrontendConfig {
    pub source_map: SourceMapConfig,
    pub program: ProgramLimits,
    pub expression_lexer: LexerLimits,
    pub expression_parser: ParserLimits,
    pub formatter: FormatterConfig,
    pub identifier_security: IdentifierSecurityConfig,
}

impl Default for FrontendConfig {
    fn default() -> Self {
        let program = ProgramLimits::default();
        Self {
            source_map: SourceMapConfig::default(),
            program,
            expression_lexer: program.lexer,
            expression_parser: ParserLimits::default(),
            formatter: FormatterConfig::default(),
            identifier_security: IdentifierSecurityConfig::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProgramFrontendResult {
    pub file: FileId,
    pub document: SyntaxDocument,
    pub program: Program,
    pub cst: ConcreteSyntaxTree,
    pub diagnostics: Vec<SourceDiagnostic>,
}

#[derive(Debug, Clone)]
pub struct ExpressionFrontendResult {
    pub file: FileId,
    pub document: SyntaxDocument,
    pub expression: Option<Expr>,
    pub cst: ConcreteSyntaxTree,
    pub diagnostics: Vec<SourceDiagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrontendService {
    config: FrontendConfig,
}

impl FrontendService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_config(mut config: FrontendConfig) -> Self {
        config.formatter.tab_width = config.source_map.tab_width.max(1);
        Self { config }
    }

    pub fn config(&self) -> FrontendConfig {
        self.config
    }

    pub fn new_source_map(&self) -> SourceMap {
        SourceMap::new_with_config(self.config.source_map)
    }

    pub fn add_source(
        &self,
        sources: &mut SourceMap,
        name: impl Into<std::sync::Arc<str>>,
        text: impl Into<std::sync::Arc<str>>,
    ) -> Option<FileId> {
        sources.add_source(name, text)
    }

    pub fn parse_program(
        &self,
        source: &str,
        file: FileId,
    ) -> ProgramFrontendResult {
        let (document, program, cst, diagnostics) =
            parse_program_concrete_syntax_for_file_with_security_config(
                source,
                file,
                self.config.program,
                self.config.identifier_security,
            );
        ProgramFrontendResult {
            file,
            document,
            program,
            cst,
            diagnostics,
        }
    }

    pub fn parse_program_file(
        &self,
        sources: &SourceMap,
        file: FileId,
    ) -> Option<ProgramFrontendResult> {
        let source = sources.file(file)?.text();
        Some(self.parse_program(source, file))
    }

    pub fn parse_expression(
        &self,
        source: &str,
        file: FileId,
    ) -> ExpressionFrontendResult {
        let (document, expression, cst, diagnostics) =
            parse_expression_concrete_syntax_for_file_with_security_config(
                source,
                file,
                self.config.expression_lexer,
                self.config.expression_parser,
                self.config.identifier_security,
            );
        ExpressionFrontendResult {
            file,
            document,
            expression,
            cst,
            diagnostics,
        }
    }

    pub fn parse_expression_file(
        &self,
        sources: &SourceMap,
        file: FileId,
    ) -> Option<ExpressionFrontendResult> {
        let source = sources.file(file)?.text();
        Some(self.parse_expression(source, file))
    }

    pub fn format_program(&self, source: &str) -> Result<String, Vec<Diagnostic>> {
        let (document, lexical_diagnostics) = SyntaxDocument::parse_with_security_config(
            source,
            self.config.program.lexer,
            self.config.identifier_security,
        );
        let (_, mut diagnostics) = crate::program::parse_program_with_tokens(
            source,
            document.parser_tokens(),
            lexical_diagnostics,
            self.config.program,
        );
        for issue in document.security_warnings() {
            let message = match issue.kind {
                crate::identifier_security::IdentifierSecurityIssueKind::NonAsciiDisallowed => {
                    Some((
                        "SEC0001",
                        "El perfil configurado no permite identificadores no ASCII",
                    ))
                }
                crate::identifier_security::IdentifierSecurityIssueKind::RestrictionLevel => {
                    Some((
                        "SEC0006",
                        "El identificador no alcanza el nivel mínimo de restricción UTS #39 configurado",
                    ))
                }
                _ => None,
            };
            if let Some((code, message)) = message {
                diagnostics.push(Diagnostic::with_code(code, message, issue.span));
            }
        }
        diagnostics.sort_by(|left, right| {
            left.span.start.cmp(&right.span.start)
                .then(left.span.end.cmp(&right.span.end))
                .then(left.message.cmp(&right.message))
        });
        if !diagnostics.is_empty() {
            return Err(diagnostics);
        }
        format_program_with_document(source, &document, self.config.formatter, self.config.program)
    }

    pub fn format_file(
        &self,
        sources: &SourceMap,
        file: FileId,
    ) -> Option<Result<String, Vec<SourceDiagnostic>>> {
        let parsed = self.parse_program_file(sources, file)?;
        self.format_parsed_file(sources, file, &parsed)
    }

    pub fn format_parsed_file(
        &self,
        sources: &SourceMap,
        file: FileId,
        parsed: &ProgramFrontendResult,
    ) -> Option<Result<String, Vec<SourceDiagnostic>>> {
        use crate::diagnostics::{
            Severity, SourceDiagnostic, SourceDiagnosticBag, StructuredDiagnostic,
        };

        let source = sources.file(file)?.text();
        if parsed.file != file || parsed.document.reconstruct(source).is_none() {
            let diagnostic = StructuredDiagnostic::new(
                "FMT0002",
                Severity::Error,
                "El documento CST pertenece a otro buffer de fuente",
                crate::Span::new(0, source.len()),
            );
            let diagnostic = match crate::diagnostics::diagnostic_help("FMT0002") {
                Some(help) => diagnostic.help(help),
                None => diagnostic,
            };
            return Some(Err(vec![SourceDiagnostic::new(file, diagnostic)]));
        }

        let errors: Vec<_> = parsed
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.diagnostic.severity == Severity::Error)
            .cloned()
            .collect();
        if !errors.is_empty() {
            return Some(Err(errors));
        }

        let formatted = format_program_with_document(
            source,
            &parsed.document,
            self.config.formatter,
            self.config.program,
        );
        Some(formatted.map_err(|diagnostics| {
            let mut bag = SourceDiagnosticBag::new();
            for diagnostic in diagnostics {
                let code = diagnostic.code.unwrap_or_else(|| "FMT0001".to_owned());
                let structured = StructuredDiagnostic::new(
                    code.clone(),
                    Severity::Error,
                    diagnostic.message,
                    diagnostic.span,
                );
                let structured = match crate::diagnostics::diagnostic_help(&code) {
                    Some(help) => structured.help(help),
                    None => structured,
                };
                bag.push(SourceDiagnostic::new(file, structured));
            }
            bag.into_sorted()
        }))
    }

    pub fn render_diagnostic(
        &self,
        diagnostic: &SourceDiagnostic,
        sources: &SourceMap,
    ) -> Option<String> {
        diagnostic.render_with_tab_width(sources, self.config.source_map.tab_width)
    }
}

#[cfg(test)]
mod tests {
    use super::{FrontendConfig, FrontendService};
    use crate::{
        formatter::LineEnding,
        identifier_security::IdentifierSecurityConfig,
        source::SourceMapConfig,
    };

    #[test]
    fn one_project_config_drives_sources_parse_diagnostics_and_formatting() {
        let service = FrontendService::with_config(FrontendConfig {
            source_map: SourceMapConfig { tab_width: 8 },
            formatter: crate::formatter::FormatterConfig {
                indent_width: 2,
                line_ending: LineEnding::Lf,
                ..crate::formatter::FormatterConfig::default()
            },
            ..FrontendConfig::default()
        });
        assert_eq!(service.config().formatter.tab_width, 8);
        let mut sources = service.new_source_map();
        let file = service
            .add_source(
                &mut sources,
                "project.aflyx",
                "principal:\n    let pаypal=1\n    retornar pаypal\n",
            )
            .expect("file id");
        let tab_file = service
            .add_source(&mut sources, "tabs.txt", "a\tb")
            .expect("tab file id");
        let location = sources.location(crate::source::FileSpan::new(
            tab_file,
            crate::Span::new(2, 3),
        )).expect("source location");
        assert_eq!(location.display_column, 9);

        let parsed = service.parse_program_file(&sources, file).expect("parsed file");
        assert!(parsed.cst.preserves_document(&parsed.document));
        assert!(parsed.diagnostics.iter().any(|diagnostic| {
            diagnostic.diagnostic.code == "SEC0003"
        }));

        let formatted = service.format_file(&sources, file).expect("file").unwrap();
        assert!(formatted.contains("  let pаypal = 1"));
        assert!(formatted.ends_with('\n'));
    }

    #[test]
    fn parser_codes_survive_file_aware_frontend_adapter() {
        let service = FrontendService::new();
        let mut sources = service.new_source_map();
        let file = service
            .add_source(&mut sources, "parser-error.aflyx", "principal:\n    let x =\n")
            .expect("file id");
        let parsed = service.parse_program_file(&sources, file).expect("parsed");
        let diagnostic = parsed
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.diagnostic.code == "PAR0004")
            .expect("parser diagnostic");
        assert_eq!(diagnostic.file, file);
        assert!(diagnostic
            .diagnostic
            .helps
            .iter()
            .any(|help| help.contains("expresión válida")));
    }

    #[test]
    fn formatter_file_errors_keep_their_source_identity() {
        let service = FrontendService::new();
        let mut sources = service.new_source_map();
        let file = service
            .add_source(&mut sources, "broken.aflyx", "principal:\n    let x = \"open\n")
            .expect("file id");
        let diagnostics = service
            .format_file(&sources, file)
            .expect("file")
            .expect_err("invalid program must not be formatted");
        assert!(!diagnostics.is_empty());
        assert!(diagnostics.iter().all(|diagnostic| diagnostic.file == file));
        let diagnostic = diagnostics
            .iter()
            .find(|diagnostic| diagnostic.diagnostic.code == "LEX0031")
            .expect("newline-in-string diagnostic");
        assert!(diagnostic
            .diagnostic
            .helps
            .iter()
            .any(|help| help.contains("\\n")));
    }

    #[test]
    fn formatter_rejects_a_parse_result_from_another_file() {
        let service = FrontendService::new();
        let mut sources = service.new_source_map();
        let first = service
            .add_source(&mut sources, "first.aflyx", "principal:\n    retornar 1\n")
            .expect("first file");
        let second = service
            .add_source(&mut sources, "second.aflyx", "principal:\n    retornar 1\n")
            .expect("second file");
        let parsed = service.parse_program_file(&sources, first).expect("parsed");
        let diagnostics = service
            .format_parsed_file(&sources, second, &parsed)
            .expect("second file")
            .expect_err("cross-file parse result must be rejected");
        assert_eq!(diagnostics[0].diagnostic.code, "FMT0002");
        assert_eq!(diagnostics[0].file, second);
        assert!(!diagnostics[0].diagnostic.helps.is_empty());
    }

    #[test]
    fn formatter_rejects_a_parse_document_from_a_different_same_id_buffer() {
        let service = FrontendService::new();
        let mut sources = service.new_source_map();
        let file = service
            .add_source(&mut sources, "source.aflyx", "principal:\n    retornar 1\n")
            .expect("file id");
        let parsed = service.parse_program(
            "principal:\n    retornar 2\n",
            file,
        );
        let diagnostics = service
            .format_parsed_file(&sources, file, &parsed)
            .expect("source exists")
            .expect_err("same FileId with a different buffer must be rejected");
        assert_eq!(diagnostics[0].diagnostic.code, "FMT0002");
    }

    #[test]
    fn project_can_enforce_ascii_and_expression_file_identity() {
        let service = FrontendService::with_config(FrontendConfig {
            identifier_security: IdentifierSecurityConfig {
                ascii_only: true,
                ..IdentifierSecurityConfig::default()
            },
            ..FrontendConfig::default()
        });
        let mut sources = service.new_source_map();
        let file = service
            .add_source(&mut sources, "expr.aflyx", "café + 1")
            .expect("file id");
        let parsed = service.parse_expression_file(&sources, file).expect("expression");
        assert!(parsed.expression.is_some());
        assert!(parsed.diagnostics.iter().any(|diagnostic| {
            diagnostic.file == file
                && diagnostic.diagnostic.code == "SEC0001"
                && diagnostic.diagnostic.severity == crate::diagnostics::Severity::Error
        }));
    }
}
