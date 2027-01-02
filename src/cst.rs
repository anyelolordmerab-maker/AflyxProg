//! Lossless concrete-syntax grouping and grammar projection.
//!
//! The lexical tree owns token/trivia references and delimiter recovery. A
//! separate grammar projection records productions represented by the current
//! parser AST, without duplicating source text or claiming unsupported syntax.

use crate::{
    Span,
    lexer::TokenKind,
    syntax::{SyntaxDocument, SyntaxElement},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delimiter {
    Parenthesis,
    Bracket,
    Brace,
}

impl Delimiter {
    fn opening(kind: &TokenKind) -> Option<Self> {
        match kind {
            TokenKind::LeftParen => Some(Self::Parenthesis),
            TokenKind::LeftBracket => Some(Self::Bracket),
            TokenKind::LeftBrace => Some(Self::Brace),
            _ => None,
        }
    }

    fn closing(kind: &TokenKind) -> Option<Self> {
        match kind {
            TokenKind::RightParen => Some(Self::Parenthesis),
            TokenKind::RightBracket => Some(Self::Bracket),
            TokenKind::RightBrace => Some(Self::Brace),
            _ => None,
        }
    }

    fn closing_spelling(self) -> &'static str {
        match self {
            Self::Parenthesis => ")",
            Self::Bracket => "]",
            Self::Brace => "}",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CstErrorKind {
    UnexpectedClosingDelimiter,
    MismatchedClosingDelimiter,
    MissingClosingDelimiter,
    NestingLimitExceeded,
    TooManyErrors,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CstError {
    pub kind: CstErrorKind,
    pub span: Span,
    pub expected: Option<Delimiter>,
    pub found: Option<Delimiter>,
    pub related_span: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CstElement {
    Token(usize),
    Trivia(usize),
    Node(Box<CstNode>),
    GrammarNode(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CstNodeKind {
    Root,
    Delimited {
        delimiter: Delimiter,
        closed: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstNode {
    pub kind: CstNodeKind,
    pub span: Span,
    pub elements: Vec<CstElement>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConcreteSyntaxTree {
    pub root: CstNode,
    pub errors: Vec<CstError>,
    pub grammar: Vec<CstGrammarNode>,
    pub parser_diagnostics: Vec<crate::Diagnostic>,
    pub lexer_diagnostics: Vec<crate::Diagnostic>,
    pub security_warnings: Vec<crate::identifier_security::IdentifierSecurityIssue>,
    pub parse_errors: Vec<CstParseError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CstParseError {
    pub code: String,
    pub message: String,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CstSyntaxKind {
    ModuleDeclaration,
    QualifiedName,
    Function,
    FunctionName,
    Parameter,
    ParameterName,
    VariableName,
    EffectName,
    ReturnType,
    TypeName,
    RequiresClause,
    GuaranteesClause,
    NumericClause,
    NumericSetting,
    ThenClause,
    ElseIfClause,
    WhileClause,
    ElseClause,
    Principal,
    Block,
    LetStatement,
    DeclareStatement,
    ReturnStatement,
    BreakStatement,
    ContinueStatement,
    AssignStatement,
    IfStatement,
    WhileStatement,
    NumberExpression,
    StringExpression,
    BooleanExpression,
    NameExpression,
    CallExpression,
    UnaryExpression,
    BinaryExpression,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CstGrammarNode {
    pub kind: CstSyntaxKind,
    pub span: Span,
    pub parent: Option<usize>,
    pub first_token: Option<usize>,
    pub last_token: Option<usize>,
}

impl CstGrammarNode {
    pub fn token_range(&self) -> Option<std::ops::RangeInclusive<usize>> {
        Some(self.first_token?..=self.last_token?)
    }
}

fn security_warning_code(
    kind: crate::identifier_security::IdentifierSecurityIssueKind,
) -> (&'static str, &'static str) {
    use crate::identifier_security::IdentifierSecurityIssueKind as Kind;
    match kind {
        Kind::NonAsciiDisallowed => (
            "SEC0001",
            "El perfil configurado no permite identificadores no ASCII",
        ),
        Kind::RestrictedCharacter => (
            "SEC0002",
            "Carácter restringido por el perfil de seguridad Unicode",
        ),
        Kind::MixedScript => (
            "SEC0003",
            "El identificador combina scripts Unicode distintos con posibles confusables",
        ),
        Kind::ConfusableSkeleton => (
            "SEC0004",
            "El skeleton UTS #39 difiere de la descomposición canónica",
        ),
        Kind::TooManyWarnings => (
            "SEC0005",
            "Se omitieron advertencias Unicode adicionales por el límite configurado",
        ),
        Kind::RestrictionLevel => (
            "SEC0006",
            "El identificador no alcanza el nivel mínimo de restricción UTS #39 configurado",
        ),
    }
}

fn security_warning_severity(
    kind: crate::identifier_security::IdentifierSecurityIssueKind,
) -> crate::diagnostics::Severity {
    use crate::identifier_security::IdentifierSecurityIssueKind as Kind;
    if matches!(kind, Kind::NonAsciiDisallowed | Kind::RestrictionLevel) {
        crate::diagnostics::Severity::Error
    } else {
        crate::diagnostics::Severity::Warning
    }
}

fn attach_parser_errors(
    tree: &mut ConcreteSyntaxTree,
    document: &SyntaxDocument,
    diagnostics: &[crate::Diagnostic],
    lexical_diagnostics: &[crate::Diagnostic],
) {
    tree.parser_diagnostics = diagnostics.to_vec();
    tree.lexer_diagnostics = lexical_diagnostics.to_vec();
    tree.parse_errors = diagnostics
        .iter()
        .map(|diagnostic| {
            let code = diagnostic.code.as_deref().unwrap_or("PAR0099");
            CstParseError {
                code: code.to_owned(),
                message: diagnostic.message.clone(),
                span: diagnostic.span,
            }
        })
        .collect();
    for error in &tree.parse_errors {
        let first = document
            .tokens()
            .partition_point(|token| token.span.end <= error.span.start);
        let last_exclusive = document
            .tokens()
            .partition_point(|token| token.span.start < error.span.end);
        let (first_token, last_token) = if first < last_exclusive {
            (Some(first), Some(last_exclusive - 1))
        } else {
            (None, None)
        };
        let parent = tree
            .grammar
            .iter()
            .enumerate()
            .filter(|(_, node)| {
                node.kind != CstSyntaxKind::Error
                    && node.span.start <= error.span.start
                    && error.span.end <= node.span.end
            })
            .min_by_key(|(_, node)| node.span.end.saturating_sub(node.span.start))
            .map(|(index, _)| index);
        let index = tree.grammar.len();
        tree.grammar.push(CstGrammarNode {
            kind: CstSyntaxKind::Error,
            span: error.span,
            parent,
            first_token,
            last_token,
        });
        if parent.is_none() {
            tree.root.elements.push(CstElement::GrammarNode(index));
        }
    }
}

pub fn parse_program_concrete_syntax(
    source: &str,
    limits: crate::program::ProgramLimits,
) -> (
    SyntaxDocument,
    crate::program::Program,
    ConcreteSyntaxTree,
    Vec<crate::Diagnostic>,
) {
    parse_program_concrete_syntax_with_security_config(
        source,
        limits,
        crate::identifier_security::IdentifierSecurityConfig::default(),
    )
}

pub fn parse_program_concrete_syntax_with_security_config(
    source: &str,
    limits: crate::program::ProgramLimits,
    security_config: crate::identifier_security::IdentifierSecurityConfig,
) -> (
    SyntaxDocument,
    crate::program::Program,
    ConcreteSyntaxTree,
    Vec<crate::Diagnostic>,
) {
    let (document, lexical_diagnostics) =
        SyntaxDocument::parse_with_security_config(source, limits.lexer, security_config);
    let tokens = document.parser_tokens();
    let (program, mut diagnostics) = crate::program::parse_program_with_tokens(
        source,
        tokens,
        lexical_diagnostics.clone(),
        limits,
    );
    let mut tree = ConcreteSyntaxTree::from_program(&document, &program);
    attach_parser_errors(&mut tree, &document, &diagnostics, &lexical_diagnostics);
    diagnostics.extend(
        tree.diagnostics()
            .iter()
            .map(crate::diagnostics::StructuredDiagnostic::to_legacy),
    );
    diagnostics.sort_by(|left, right| {
        left.span.start.cmp(&right.span.start)
            .then(left.span.end.cmp(&right.span.end))
            .then(left.message.cmp(&right.message))
    });
    (document, program, tree, diagnostics)
}

pub fn parse_program_concrete_syntax_for_file(
    source: &str,
    file: crate::source::FileId,
    limits: crate::program::ProgramLimits,
) -> (
    SyntaxDocument,
    crate::program::Program,
    ConcreteSyntaxTree,
    Vec<crate::diagnostics::SourceDiagnostic>,
) {
    parse_program_concrete_syntax_for_file_with_security_config(
        source,
        file,
        limits,
        crate::identifier_security::IdentifierSecurityConfig::default(),
    )
}

pub fn parse_program_concrete_syntax_for_file_with_security_config(
    source: &str,
    file: crate::source::FileId,
    limits: crate::program::ProgramLimits,
    security_config: crate::identifier_security::IdentifierSecurityConfig,
) -> (
    SyntaxDocument,
    crate::program::Program,
    ConcreteSyntaxTree,
    Vec<crate::diagnostics::SourceDiagnostic>,
) {
    use crate::diagnostics::{Severity, SourceDiagnostic, SourceDiagnosticBag, StructuredDiagnostic};

    let (document, program, tree, _) =
        parse_program_concrete_syntax_with_security_config(source, limits, security_config);
    let mut bag = SourceDiagnosticBag::new();

    for (diagnostic, parse_error) in tree.parser_diagnostics().iter().zip(tree.parse_errors()) {
        let structured = StructuredDiagnostic::new(
            parse_error.code.clone(),
            Severity::Error,
            diagnostic.message.clone(),
            diagnostic.span,
        );
        let structured = match crate::diagnostics::diagnostic_help(&parse_error.code) {
            Some(help) => structured.help(help),
            None => structured,
        };
        bag.push(SourceDiagnostic::new(file, structured));
    }
    for issue in tree.security_warnings() {
        let (code, message) = security_warning_code(issue.kind);
        let severity = security_warning_severity(issue.kind);
        let diagnostic = StructuredDiagnostic::new(code, severity, message, issue.span);
        bag.push(SourceDiagnostic::new(file, diagnostic));
    }
    for diagnostic in tree.source_diagnostics(file) {
        bag.push(diagnostic);
    }

    (document, program, tree, bag.into_sorted())
}

pub fn parse_expression_concrete_syntax(
    source: &str,
    lexer_limits: crate::lexer::LexerLimits,
    parser_limits: crate::parser::ParserLimits,
) -> (
    SyntaxDocument,
    Option<crate::parser::Expr>,
    ConcreteSyntaxTree,
    Vec<crate::Diagnostic>,
) {
    parse_expression_concrete_syntax_with_security_config(
        source,
        lexer_limits,
        parser_limits,
        crate::identifier_security::IdentifierSecurityConfig::default(),
    )
}

pub fn parse_expression_concrete_syntax_with_security_config(
    source: &str,
    lexer_limits: crate::lexer::LexerLimits,
    parser_limits: crate::parser::ParserLimits,
    security_config: crate::identifier_security::IdentifierSecurityConfig,
) -> (
    SyntaxDocument,
    Option<crate::parser::Expr>,
    ConcreteSyntaxTree,
    Vec<crate::Diagnostic>,
) {
    let (document, lexical_diagnostics) =
        SyntaxDocument::parse_with_security_config(source, lexer_limits, security_config);
    let tokens = document.parser_tokens();
    let (expression, parser_diagnostics) =
        crate::parser::parse_expression_with_tokens(tokens, parser_limits);
    let mut diagnostics = lexical_diagnostics.clone();
    diagnostics.extend(parser_diagnostics);
    let mut tree = ConcreteSyntaxTree::from_expression(&document, expression.as_ref());
    attach_parser_errors(&mut tree, &document, &diagnostics, &lexical_diagnostics);
    diagnostics.extend(
        tree.diagnostics()
            .iter()
            .map(crate::diagnostics::StructuredDiagnostic::to_legacy),
    );
    diagnostics.sort_by(|left, right| {
        left.span.start.cmp(&right.span.start)
            .then(left.span.end.cmp(&right.span.end))
            .then(left.message.cmp(&right.message))
    });
    (document, expression, tree, diagnostics)
}

pub fn parse_expression_concrete_syntax_for_file(
    source: &str,
    file: crate::source::FileId,
    lexer_limits: crate::lexer::LexerLimits,
    parser_limits: crate::parser::ParserLimits,
) -> (
    SyntaxDocument,
    Option<crate::parser::Expr>,
    ConcreteSyntaxTree,
    Vec<crate::diagnostics::SourceDiagnostic>,
) {
    parse_expression_concrete_syntax_for_file_with_security_config(
        source,
        file,
        lexer_limits,
        parser_limits,
        crate::identifier_security::IdentifierSecurityConfig::default(),
    )
}

pub fn parse_expression_concrete_syntax_for_file_with_security_config(
    source: &str,
    file: crate::source::FileId,
    lexer_limits: crate::lexer::LexerLimits,
    parser_limits: crate::parser::ParserLimits,
    security_config: crate::identifier_security::IdentifierSecurityConfig,
) -> (
    SyntaxDocument,
    Option<crate::parser::Expr>,
    ConcreteSyntaxTree,
    Vec<crate::diagnostics::SourceDiagnostic>,
) {
    use crate::diagnostics::{Severity, SourceDiagnostic, SourceDiagnosticBag, StructuredDiagnostic};

    let (document, expression, tree, _) = parse_expression_concrete_syntax_with_security_config(
        source,
        lexer_limits,
        parser_limits,
        security_config,
    );
    let mut bag = SourceDiagnosticBag::new();

    for (diagnostic, parse_error) in tree.parser_diagnostics().iter().zip(tree.parse_errors()) {
        bag.push(SourceDiagnostic::new(
            file,
            StructuredDiagnostic::new(
                parse_error.code.clone(),
                Severity::Error,
                diagnostic.message.clone(),
                diagnostic.span,
            ),
        ));
    }
    for issue in tree.security_warnings() {
        let (code, message) = security_warning_code(issue.kind);
        let severity = security_warning_severity(issue.kind);
        bag.push(SourceDiagnostic::new(
            file,
            StructuredDiagnostic::new(code, severity, message, issue.span),
        ));
    }
    for diagnostic in tree.source_diagnostics(file) {
        bag.push(diagnostic);
    }

    (document, expression, tree, bag.into_sorted())
}

struct OpenNode {
    delimiter: Delimiter,
    start: usize,
    opener_token: usize,
    elements: Vec<CstElement>,
}

impl ConcreteSyntaxTree {
    /// Build a delimiter-structured CST from a lossless lexical document.
    /// All source-bearing elements remain references into that document.
    pub fn from_document(document: &SyntaxDocument) -> Self {
        let mut root = CstNode {
            kind: CstNodeKind::Root,
            span: Span::new(0, document.source_len()),
            elements: Vec::new(),
        };
        let mut stack: Vec<OpenNode> = Vec::new();
        let mut errors = Vec::new();
        let mut errors_truncated = false;
        let mut suppressed_depth = 0usize;
        const MAX_CST_DEPTH: usize = 256;

        for element in document.elements() {
            if suppressed_depth > 0 {
                match *element {
                    SyntaxElement::Trivia(index) => {
                        if let Some(open) = stack.last_mut() {
                            open.elements.push(CstElement::Trivia(index));
                        } else {
                            root.elements.push(CstElement::Trivia(index));
                        }
                    }
                    SyntaxElement::Token(index) => {
                        let kind = &document.tokens()[index].kind;
                        if Delimiter::opening(kind).is_some() {
                            suppressed_depth = suppressed_depth.saturating_add(1);
                        } else if Delimiter::closing(kind).is_some() {
                            suppressed_depth = suppressed_depth.saturating_sub(1);
                        }
                        if let Some(open) = stack.last_mut() {
                            open.elements.push(CstElement::Token(index));
                        } else {
                            root.elements.push(CstElement::Token(index));
                        }
                    }
                }
                continue;
            }

            match *element {
                SyntaxElement::Trivia(index) => {
                    let target = stack.last_mut();
                    if let Some(open) = target {
                        open.elements.push(CstElement::Trivia(index));
                    } else {
                        root.elements.push(CstElement::Trivia(index));
                    }
                }
                SyntaxElement::Token(index) => {
                    let token = &document.tokens()[index];
                    if let Some(delimiter) = Delimiter::opening(&token.kind) {
                        if stack.len() >= MAX_CST_DEPTH {
                            let error = CstError {
                                kind: CstErrorKind::NestingLimitExceeded,
                                span: token.span,
                                expected: None,
                                found: None,
                                related_span: None,
                            };
                            record_error(&mut errors, error, &mut errors_truncated);
                            if let Some(open) = stack.last_mut() {
                                open.elements.push(CstElement::Token(index));
                            } else {
                                root.elements.push(CstElement::Token(index));
                            }
                            suppressed_depth = 1;
                        } else {
                            stack.push(OpenNode {
                                delimiter,
                                start: token.span.start,
                                opener_token: index,
                                elements: vec![CstElement::Token(index)],
                            });
                        }
                        continue;
                    }

                    if let Some(found) = Delimiter::closing(&token.kind) {
                        match stack.last() {
                            Some(open) if open.delimiter == found => {
                                let open = stack.pop().expect("stack was checked");
                                let node = CstNode {
                                    kind: CstNodeKind::Delimited {
                                        delimiter: open.delimiter,
                                        closed: true,
                                    },
                                    span: Span::new(open.start, token.span.end),
                                    elements: {
                                        let mut elements = open.elements;
                                        elements.push(CstElement::Token(index));
                                        elements
                                    },
                                };
                                push_node(&mut root, &mut stack, node);
                            }
                            Some(open) => {
                                let error = CstError {
                                    kind: CstErrorKind::MismatchedClosingDelimiter,
                                    span: token.span,
                                    expected: Some(open.delimiter),
                                    found: Some(found),
                                    related_span: Some(document.tokens()[open.opener_token].span),
                                };
                                record_error(&mut errors, error, &mut errors_truncated);
                                if let Some(open) = stack.last_mut() {
                                    open.elements.push(CstElement::Token(index));
                                } else {
                                    root.elements.push(CstElement::Token(index));
                                }
                            }
                            None => {
                                let error = CstError {
                                    kind: CstErrorKind::UnexpectedClosingDelimiter,
                                    span: token.span,
                                    expected: None,
                                    found: Some(found),
                                    related_span: None,
                                };
                                record_error(&mut errors, error, &mut errors_truncated);
                                root.elements.push(CstElement::Token(index));
                            }
                        }
                        continue;
                    }

                    if let Some(open) = stack.last_mut() {
                        open.elements.push(CstElement::Token(index));
                    } else {
                        root.elements.push(CstElement::Token(index));
                    }
                }
            }
        }

        while let Some(open) = stack.pop() {
            let opener_span = document.tokens()[open.opener_token].span;
            let error = CstError {
                kind: CstErrorKind::MissingClosingDelimiter,
                span: opener_span,
                expected: Some(open.delimiter),
                found: None,
                related_span: None,
            };
            record_error(&mut errors, error, &mut errors_truncated);
            let node = CstNode {
                kind: CstNodeKind::Delimited {
                    delimiter: open.delimiter,
                    closed: false,
                },
                span: Span::new(open.start, document.source_len()),
                elements: open.elements,
            };
            push_node(&mut root, &mut stack, node);
        }

        Self {
            root,
            errors,
            grammar: Vec::new(),
            parser_diagnostics: Vec::new(),
            lexer_diagnostics: Vec::new(),
            security_warnings: document.security_warnings().to_vec(),
            parse_errors: Vec::new(),
        }
    }

    pub fn from_program(
        document: &SyntaxDocument,
        program: &crate::program::Program,
    ) -> Self {
        let mut tree = Self::from_document(document);
        let mut builder = GrammarBuilder { nodes: Vec::new(), tokens: document.tokens() };
        builder.module(program.module.as_deref());
        for item in &program.items {
            match item {
                crate::program::Item::Function(function) => {
                    let parent = builder.push(CstSyntaxKind::Function, function.span, None);
                    let header_span = Span::new(
                        function.span.start,
                        function.body
                            .span
                            .start
                            .max(function.span.start)
                            .min(function.span.end),
                    );
                    if let Some(name_span) =
                        builder.identifier_after_keyword(header_span, "funcion")
                    {
                        builder.push(CstSyntaxKind::FunctionName, name_span, Some(parent));
                    }
                    for parameter in &function.parameters {
                        let parameter_node =
                            builder.push(CstSyntaxKind::Parameter, parameter.span, Some(parent));
                        if let Some(name_span) = builder.first_identifier(parameter.span) {
                            builder.push(
                                CstSyntaxKind::ParameterName,
                                name_span,
                                Some(parameter_node),
                            );
                        }
                        if let Some(type_span) = builder.type_span_after_colon(parameter.span) {
                            builder.push(CstSyntaxKind::TypeName, type_span, Some(parameter_node));
                        }
                    }
                    if function.return_type.is_some() {
                        if let Some(return_span) = builder.span_after_token(header_span, |kind| {
                            matches!(kind, TokenKind::Arrow)
                        }) {
                            builder.push(CstSyntaxKind::ReturnType, return_span, Some(parent));
                        }
                    }
                    if let Some(numeric_span) = builder.numeric_clause_span(header_span) {
                        let numeric_clause =
                            builder.push(CstSyntaxKind::NumericClause, numeric_span, Some(parent));
                        for setting_span in builder.numeric_setting_spans(numeric_span) {
                            builder.push(
                                CstSyntaxKind::NumericSetting,
                                setting_span,
                                Some(numeric_clause),
                            );
                        }
                    }
                    for effect in function
                        .required_capabilities
                        .iter()
                        .chain(&function.possible_failures)
                    {
                        builder.push(CstSyntaxKind::EffectName, effect.span, Some(parent));
                    }
                    builder.block(&function.body, Some(parent));
                    for expression in &function.preconditions {
                        if let Some(clause_span) =
                            builder.contract_clause_span(expression.span(), "requiere")
                        {
                            let clause =
                                builder.push(
                                    CstSyntaxKind::RequiresClause,
                                    clause_span,
                                    Some(parent),
                                );
                            builder.expression(expression, Some(clause));
                        } else {
                            builder.expression(expression, Some(parent));
                        }
                    }
                    for expression in &function.postconditions {
                        if let Some(clause_span) =
                            builder.contract_clause_span(expression.span(), "garantiza")
                        {
                            let clause =
                                builder.push(
                                    CstSyntaxKind::GuaranteesClause,
                                    clause_span,
                                    Some(parent),
                                );
                            builder.expression(expression, Some(clause));
                        } else {
                            builder.expression(expression, Some(parent));
                        }
                    }
                }
                crate::program::Item::Principal(block) => {
                    let parent = builder.push(CstSyntaxKind::Principal, block.span, None);
                    builder.block(block, Some(parent));
                }
            }
        }
        tree.grammar = builder.nodes;
        tree
    }

    pub fn from_expression(
        document: &SyntaxDocument,
        expression: Option<&crate::parser::Expr>,
    ) -> Self {
        let mut tree = Self::from_document(document);
        let mut builder = GrammarBuilder { nodes: Vec::new(), tokens: document.tokens() };
        if let Some(expression) = expression {
            builder.expression(expression, None);
        }
        tree.grammar = builder.nodes;
        for (index, node) in tree.grammar.iter().enumerate() {
            if node.parent.is_none() {
                tree.root.elements.push(CstElement::GrammarNode(index));
            }
        }
        tree
    }

    pub fn grammar_nodes(&self) -> &[CstGrammarNode] {
        &self.grammar
    }

    pub fn parser_diagnostics(&self) -> &[crate::Diagnostic] {
        &self.parser_diagnostics
    }

    pub fn lexer_diagnostics(&self) -> &[crate::Diagnostic] {
        &self.lexer_diagnostics
    }

    pub fn security_warnings(&self) -> &[crate::identifier_security::IdentifierSecurityIssue] {
        &self.security_warnings
    }

    pub fn parse_errors(&self) -> &[CstParseError] {
        &self.parse_errors
    }

    pub fn grammar_spans_are_valid(&self, document: &SyntaxDocument) -> bool {
        self.grammar.iter().all(|node| {
            let span_valid = node.span.start <= node.span.end
                && node.span.end <= document.source_len();
            let tokens_valid = match (node.first_token, node.last_token) {
                (Some(first), Some(last)) if first <= last => {
                    document.tokens().get(first).is_some_and(|token| {
                        token.span.start >= node.span.start
                    }) && document.tokens().get(last).is_some_and(|token| {
                        token.span.end <= node.span.end
                    })
                }
                (None, None) => true,
                _ => false,
            };
            span_valid
                && tokens_valid
                && node.parent.is_none_or(|parent| {
                    self.grammar.get(parent).is_some_and(|parent_node| {
                        parent_node.span.start <= node.span.start
                            && node.span.end <= parent_node.span.end
                    })
                })
        })
    }

    pub fn is_well_delimited(&self) -> bool {
        self.errors.is_empty()
    }

    /// Verify that the tree references every lexical token and trivia item
    /// exactly once. This catches accidental loss or duplication during
    /// delimiter recovery without needing to copy source text into the tree.
    pub fn preserves_document(&self, document: &SyntaxDocument) -> bool {
        fn visit(
            node: &CstNode,
            token_counts: &mut [usize],
            trivia_counts: &mut [usize],
            flattened: &mut Vec<SyntaxElement>,
        ) {
            for element in &node.elements {
                match element {
                    CstElement::Token(index) => {
                        if let Some(count) = token_counts.get_mut(*index) {
                            *count += 1;
                        }
                        flattened.push(SyntaxElement::Token(*index));
                    }
                    CstElement::Trivia(index) => {
                        if let Some(count) = trivia_counts.get_mut(*index) {
                            *count += 1;
                        }
                        flattened.push(SyntaxElement::Trivia(*index));
                    }
                    CstElement::Node(child) => {
                        visit(child, token_counts, trivia_counts, flattened);
                    }
                    CstElement::GrammarNode(_) => {}
                }
            }
        }

        let mut token_counts = vec![0usize; document.tokens().len()];
        let mut trivia_counts = vec![0usize; document.trivia().len()];
        let mut flattened = Vec::with_capacity(document.elements().len());
        visit(
            &self.root,
            &mut token_counts,
            &mut trivia_counts,
            &mut flattened,
        );
        flattened == document.elements()
            && token_counts.iter().all(|count| *count == 1)
            && trivia_counts.iter().all(|count| *count == 1)
    }

    pub fn error_count(&self) -> usize {
        self.errors.len()
    }

    /// Attach diagnostics to a canonical source identity for multi-file
    /// compiler pipelines and renderers.
    pub fn source_diagnostics(
        &self,
        file: crate::source::FileId,
    ) -> Vec<crate::diagnostics::SourceDiagnostic> {
        self.diagnostics()
            .into_iter()
            .map(|diagnostic| crate::diagnostics::SourceDiagnostic::new(file, diagnostic))
            .collect()
    }

    /// Convert structural recovery errors into the shared structured diagnostic
    /// model. The opener is a secondary label when a closer is mismatched.
    pub fn diagnostics(&self) -> Vec<crate::diagnostics::StructuredDiagnostic> {
        use crate::diagnostics::{Severity, StructuredDiagnostic};

        self.errors
            .iter()
            .map(|error| {
                let (code, message) = match error.kind {
                    CstErrorKind::UnexpectedClosingDelimiter => (
                        "E0101",
                        "Delimitador de cierre sin apertura correspondiente",
                    ),
                    CstErrorKind::MismatchedClosingDelimiter => (
                        "E0102",
                        "El delimitador de cierre no coincide con la apertura",
                    ),
                    CstErrorKind::MissingClosingDelimiter => (
                        "E0103",
                        "Falta el delimitador de cierre",
                    ),
                    CstErrorKind::NestingLimitExceeded => (
                        "E0104",
                        "La profundidad de delimitadores supera el límite del CST",
                    ),
                    CstErrorKind::TooManyErrors => (
                        "E0105",
                        "Se omitieron errores adicionales por el límite del CST",
                    ),
                };
                let diagnostic = StructuredDiagnostic::new(
                    code,
                    Severity::Error,
                    message,
                    error.span,
                );
                let diagnostic = if let Some(expected) = error.expected {
                    diagnostic.help(format!(
                        "Se esperaba el delimitador `{}`.",
                        expected.closing_spelling()
                    ))
                } else {
                    diagnostic
                };
                if let Some(related) = error.related_span {
                    diagnostic.label(related, "delimitador de apertura relacionado")
                } else {
                    diagnostic
                }
            })
            .collect()
    }
}

struct GrammarBuilder<'a> {
    nodes: Vec<CstGrammarNode>,
    tokens: &'a [crate::syntax::SyntaxToken],
}

impl GrammarBuilder<'_> {

    fn module(&mut self, module_name: Option<&str>) {
        if module_name.is_none() {
            return;
        }
        let Some(start) = self.tokens.iter().position(|token| {
            matches!(&token.kind, TokenKind::Identifier(name) if name == "modulo")
        }) else {
            return;
        };
        let end = self.tokens[start + 1..]
            .iter()
            .take_while(|token| !matches!(token.kind, TokenKind::Newline))
            .last()
            .map_or(self.tokens[start].span.end, |token| token.span.end);
        let declaration = self.push(
            CstSyntaxKind::ModuleDeclaration,
            Span::new(self.tokens[start].span.start, end),
            None,
        );
        if let Some(name_start) = self.tokens.get(start + 1).map(|token| token.span.start) {
            self.push(
                CstSyntaxKind::QualifiedName,
                Span::new(name_start, end),
                Some(declaration),
            );
        }
    }

    fn identifier_after_keyword(&self, within: Span, keyword: &str) -> Option<Span> {
        let marker = self.tokens.iter().find(|token| {
            token.span.start >= within.start
                && token.span.end <= within.end
                && matches!(&token.kind, TokenKind::Identifier(name) if name == keyword)
        })?;
        self.tokens.iter().find(|token| {
            token.span.start >= marker.span.end
                && token.span.end <= within.end
                && matches!(token.kind, TokenKind::Identifier(_))
        }).map(|token| token.span)
    }

    fn first_identifier(&self, within: Span) -> Option<Span> {
        self.tokens.iter().find(|token| {
            token.span.start >= within.start
                && token.span.end <= within.end
                && matches!(token.kind, TokenKind::Identifier(_))
        }).map(|token| token.span)
    }

    fn keyword_before(
        &self,
        before: usize,
        within: Span,
        keyword: &str,
    ) -> Option<Span> {
        self.tokens
            .iter()
            .rev()
            .find(|token| {
                token.span.start >= within.start
                    && token.span.end <= before
                    && matches!(&token.kind, TokenKind::Identifier(name) if name == keyword)
            })
            .map(|token| token.span)
    }

    fn type_span_after_colon(&self, within: Span) -> Option<Span> {
        let colon = self.tokens.iter().find(|token| {
            token.span.start >= within.start
                && token.span.end <= within.end
                && matches!(token.kind, TokenKind::Colon)
        })?;
        self.tokens.iter().find(|token| {
            token.span.start >= colon.span.end
                && token.span.end <= within.end
                && matches!(token.kind, TokenKind::Identifier(_))
        }).map(|token| token.span)
    }

    fn span_after_token(
        &self,
        within: Span,
        predicate: impl Fn(&TokenKind) -> bool,
    ) -> Option<Span> {
        let marker = self.tokens.iter().find(|token| {
            token.span.start >= within.start
                && token.span.end <= within.end
                && predicate(&token.kind)
        })?;
        self.tokens.iter().find(|token| {
            token.span.start >= marker.span.end
                && token.span.end <= within.end
                && matches!(token.kind, TokenKind::Identifier(_))
        }).map(|token| token.span)
    }

    fn numeric_clause_span(&self, within: Span) -> Option<Span> {
        let start = self.tokens.iter().find(|token| {
            token.span.start >= within.start
                && token.span.end <= within.end
                && matches!(&token.kind, TokenKind::Identifier(name) if name == "numerico")
        })?;
        let end = self.tokens.iter()
            .skip_while(|token| token.span.start < start.span.end)
            .take_while(|token| {
                !matches!(token.kind, TokenKind::Newline | TokenKind::Colon)
                    && !matches!(
                        &token.kind,
                        TokenKind::Identifier(name) if matches!(name.as_str(), "necesita" | "falla")
                    )
            })
            .last()
            .map_or(start.span.end, |token| token.span.end);
        Some(Span::new(start.span.start, end))
    }

    fn numeric_setting_spans(&self, within: Span) -> Vec<Span> {
        let tokens: Vec<_> = self.tokens.iter().filter(|token| {
            token.span.start >= within.start
                && token.span.end <= within.end
                && !matches!(token.kind, TokenKind::Newline)
        }).collect();
        let mut spans = Vec::new();
        let mut index = 1usize;
        while index + 1 < tokens.len() {
            if matches!(tokens[index].kind, TokenKind::Identifier(_))
                && matches!(tokens[index + 1].kind, TokenKind::Equal)
            {
                let start = tokens[index].span.start;
                let mut end_index = index + 2;
                while end_index < tokens.len() {
                    if matches!(tokens[end_index].kind, TokenKind::Comma | TokenKind::Colon) {
                        break;
                    }
                    if end_index + 1 < tokens.len()
                        && matches!(tokens[end_index].kind, TokenKind::Identifier(_))
                        && matches!(tokens[end_index + 1].kind, TokenKind::Equal)
                    {
                        break;
                    }
                    end_index += 1;
                }
                let end = tokens[end_index.saturating_sub(1)].span.end;
                spans.push(Span::new(start, end));
                index = end_index.max(index + 2);
            } else {
                index += 1;
            }
        }
        spans
    }

    fn contract_clause_span(&self, expression: Span, keyword: &str) -> Option<Span> {
        let marker = self.tokens.iter().rev().find(|token| {
            token.span.end <= expression.start
                && matches!(&token.kind, TokenKind::Identifier(name) if name == keyword)
        })?;
        Some(Span::new(marker.span.start, expression.end))
    }

    fn push(&mut self, kind: CstSyntaxKind, span: Span, parent: Option<usize>) -> usize {
        let index = self.nodes.len();
        let first_index = self
            .tokens
            .partition_point(|token| token.span.end <= span.start);
        let last_exclusive = self
            .tokens
            .partition_point(|token| token.span.start < span.end);
        let (first_token, last_token) = if first_index < last_exclusive {
            (Some(first_index), Some(last_exclusive - 1))
        } else {
            (None, None)
        };
        self.nodes.push(CstGrammarNode {
            kind,
            span,
            parent,
            first_token,
            last_token,
        });
        index
    }

    fn block(&mut self, block: &crate::program::Block, parent: Option<usize>) {
        let index = self.push(CstSyntaxKind::Block, block.span, parent);
        for statement in &block.statements {
            self.statement(statement, Some(index));
        }
    }

    fn statement(&mut self, statement: &crate::program::Statement, parent: Option<usize>) {
        use crate::program::Statement;
        let (kind, span) = match statement {
            Statement::Let { span, .. } => (CstSyntaxKind::LetStatement, *span),
            Statement::Declare { span, .. } => (CstSyntaxKind::DeclareStatement, *span),
            Statement::Return { span, .. } => (CstSyntaxKind::ReturnStatement, *span),
            Statement::Break { span } => (CstSyntaxKind::BreakStatement, *span),
            Statement::Continue { span } => (CstSyntaxKind::ContinueStatement, *span),
            Statement::Assign { span, .. } => (CstSyntaxKind::AssignStatement, *span),
            Statement::If { span, .. } => (CstSyntaxKind::IfStatement, *span),
            Statement::While { span, .. } => (CstSyntaxKind::WhileStatement, *span),
        };
        let index = self.push(kind, span, parent);
        match statement {
            Statement::Let { value, type_name, .. } => {
                let span = statement_span(statement);
                if let Some(name_span) = self
                    .identifier_after_keyword(span, "let")
                    .or_else(|| self.identifier_after_keyword(span, "var"))
                {
                    self.push(CstSyntaxKind::VariableName, name_span, Some(index));
                }
                if type_name.is_some() {
                    if let Some(type_span) = self.type_span_after_colon(span) {
                        self.push(CstSyntaxKind::TypeName, type_span, Some(index));
                    }
                }
                self.expression(value, Some(index));
            }
            Statement::Declare { type_name: _, .. } => {
                if let Some(name_span) =
                    self.identifier_after_keyword(statement_span(statement), "declarar")
                {
                    self.push(CstSyntaxKind::VariableName, name_span, Some(index));
                }
                if let Some(type_span) = self.type_span_after_colon(statement_span(statement)) {
                    self.push(CstSyntaxKind::TypeName, type_span, Some(index));
                }
            }
            Statement::Assign { value, .. } => {
                if let Some(name_span) = self.first_identifier(statement_span(statement)) {
                    self.push(CstSyntaxKind::VariableName, name_span, Some(index));
                }
                self.expression(value, Some(index));
            }
            Statement::Return { value, .. } => {
                if let Some(value) = value { self.expression(value, Some(index)); }
            }
            Statement::If {
                condition,
                then_branch,
                else_branch,
                else_if_branches,
                ..
            } => {
                let span = statement_span(statement);
                let condition_span = condition.span();
                let then_start = self
                    .keyword_before(condition_span.start, span, "si")
                    .map_or(condition_span.start, |keyword| keyword.start);
                let then_clause = self.push(
                    CstSyntaxKind::ThenClause,
                    Span::new(then_start, then_branch.span.end),
                    Some(index),
                );
                self.expression(condition, Some(then_clause));
                self.block(then_branch, Some(then_clause));

                for (condition, block) in else_if_branches {
                    let condition_span = condition.span();
                    let clause_start = self
                        .keyword_before(condition_span.start, span, "sino")
                        .map_or(condition_span.start, |keyword| keyword.start);
                    let clause_span = Span::new(clause_start, block.span.end);
                    let clause =
                        self.push(CstSyntaxKind::ElseIfClause, clause_span, Some(index));
                    self.expression(condition, Some(clause));
                    self.block(block, Some(clause));
                }
                if let Some(block) = else_branch {
                    let clause_start = self
                        .keyword_before(block.span.start, span, "sino")
                        .map_or(block.span.start, |keyword| keyword.start);
                    let clause_span = Span::new(clause_start, block.span.end);
                    let clause =
                        self.push(CstSyntaxKind::ElseClause, clause_span, Some(index));
                    self.block(block, Some(clause));
                }
            }
            Statement::While { condition, body, .. } => {
                let span = statement_span(statement);
                let condition_span = condition.span();
                let clause_start = self
                    .keyword_before(condition_span.start, span, "mientras")
                    .map_or(condition_span.start, |keyword| keyword.start);
                let clause = self.push(
                    CstSyntaxKind::WhileClause,
                    Span::new(clause_start, body.span.end),
                    Some(index),
                );
                self.expression(condition, Some(clause));
                self.block(body, Some(clause));
            }
            Statement::Break { .. } | Statement::Continue { .. } => {}
        }
    }

    fn expression(&mut self, expression: &crate::parser::Expr, parent: Option<usize>) {
        use crate::parser::Expr;
        let (kind, span) = match expression {
            Expr::Number(_, span) => (CstSyntaxKind::NumberExpression, *span),
            Expr::String(_, span) => (CstSyntaxKind::StringExpression, *span),
            Expr::Bool(_, span) => (CstSyntaxKind::BooleanExpression, *span),
            Expr::Name(_, span) => (CstSyntaxKind::NameExpression, *span),
            Expr::Call { span, .. } => (CstSyntaxKind::CallExpression, *span),
            Expr::Unary { span, .. } => (CstSyntaxKind::UnaryExpression, *span),
            Expr::Binary { span, .. } => (CstSyntaxKind::BinaryExpression, *span),
        };
        let index = self.push(kind, span, parent);
        match expression {
            Expr::Call { callee, arguments, .. } => {
                self.expression(callee, Some(index));
                for argument in arguments { self.expression(argument, Some(index)); }
            }
            Expr::Unary { operand, .. } => self.expression(operand, Some(index)),
            Expr::Binary { left, right, .. } => {
                self.expression(left, Some(index));
                self.expression(right, Some(index));
            }
            Expr::Number(..) | Expr::String(..) | Expr::Bool(..) | Expr::Name(..) => {}
        }
    }
}

fn record_error(errors: &mut Vec<CstError>, error: CstError, truncated: &mut bool) {
    const MAX_CST_ERRORS: usize = 1_000;

    if errors.len() < MAX_CST_ERRORS {
        errors.push(error);
    } else if !*truncated {
        if let Some(last) = errors.last_mut() {
            *last = CstError {
                kind: CstErrorKind::TooManyErrors,
                span: error.span,
                expected: None,
                found: None,
                related_span: None,
            };
        }
        *truncated = true;
    }
}

fn statement_span(statement: &crate::program::Statement) -> Span {
    match statement {
        crate::program::Statement::Let { span, .. }
        | crate::program::Statement::Declare { span, .. }
        | crate::program::Statement::Return { span, .. }
        | crate::program::Statement::Assign { span, .. }
        | crate::program::Statement::If { span, .. }
        | crate::program::Statement::While { span, .. } => *span,
        crate::program::Statement::Break { span }
        | crate::program::Statement::Continue { span } => *span,
    }
}

fn push_node(root: &mut CstNode, stack: &mut [OpenNode], node: CstNode) {
    if let Some(parent) = stack.last_mut() {
        parent.elements.push(CstElement::Node(Box::new(node)));
    } else {
        root.elements.push(CstElement::Node(Box::new(node)));
    }
}

#[cfg(test)]
mod tests {
    use super::{CstElement, CstErrorKind, CstNodeKind, ConcreteSyntaxTree};
    use crate::syntax::SyntaxDocument;

    #[test]
    fn legacy_diagnostic_adapter_assigns_stable_category_codes() {
        assert_eq!(crate::diagnostics::lexer_diagnostic_code("Cadena sin cerrar"), "LEX0030");
        assert_eq!(
            crate::diagnostics::lexer_diagnostic_code("Dígito o separador no válido para base 16"),
            "LEX0023"
        );
        assert_eq!(
            crate::diagnostics::lexer_diagnostic_code(
                "El archivo supera el número máximo de tokens configurado"
            ),
            "LEX0005"
        );
        assert_eq!(
            crate::diagnostics::layout_diagnostic_code(
                "La indentación debe utilizar espacios, no tabulaciones",
            ),
            "LAY0003"
        );
        assert_eq!(
            crate::diagnostics::parser_diagnostic_code("Se excedió la profundidad máxima de bloques"),
            "PAR0002"
        );
        assert_eq!(
            crate::diagnostics::parser_diagnostic_code("Política numérica duplicada"),
            "PAR0008"
        );
        assert_eq!(
            crate::diagnostics::lexer_diagnostic_code(
                "El escape Unicode no representa un escalar Unicode válido"
            ),
            "LEX0034"
        );
        assert_eq!(
            crate::diagnostics::lexer_diagnostic_code("Escape no reconocido: \\q"),
            "LEX0035"
        );
        assert_eq!(
            crate::diagnostics::parser_diagnostic_code(
                "La cláusula de contrato requiere una expresión"
            ),
            "PAR0007"
        );
        assert_eq!(
            crate::diagnostics::parser_diagnostic_code("Sentencia no reconocida: otro"),
            "PAR0010"
        );
        assert_eq!(
            crate::diagnostics::parser_diagnostic_code(
                "Contenido inesperado después de la expresión"
            ),
            "PAR0011"
        );
    }

    #[test]
    fn groups_nested_delimiters_without_losing_lexical_elements() {
        let source = "funcion f(x): retornar g([x, (2)])\n";
        let (document, diagnostics) = SyntaxDocument::parse(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let tree = ConcreteSyntaxTree::from_document(&document);
        assert!(tree.is_well_delimited());
        assert!(tree.preserves_document(&document));
        assert_eq!(tree.root.span.end, source.len());
        assert!(tree.root.elements.iter().any(|element| {
            matches!(element, CstElement::Node(node)
                if matches!(node.kind, CstNodeKind::Delimited { closed: true, .. }))
        }));
    }

    #[test]
    fn grammar_cst_covers_module_function_signature_effects_and_contracts() {
        let source = r#"modulo demo

funcion calcular(x: Entero64) -> Entero64 numerico overflow=checked, precision=64 necesita Fs falla IoError:
    requiere x >= 0
    garantiza resultado >= 0
    mientras x < 0:
        romper
    si x > 0:
        retornar x * 2
    sino si x == 0:
        retornar 1
    sino:
        retornar 0

principal:
    let valor = calcular(4)
"#;
        let (document, _, tree, diagnostics) =
            super::parse_program_concrete_syntax(source, crate::program::ProgramLimits::default());
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let kinds: Vec<_> = tree.grammar_nodes().iter().map(|node| node.kind).collect();
        for kind in [
            super::CstSyntaxKind::ModuleDeclaration,
            super::CstSyntaxKind::QualifiedName,
            super::CstSyntaxKind::Function,
            super::CstSyntaxKind::FunctionName,
            super::CstSyntaxKind::Parameter,
            super::CstSyntaxKind::ParameterName,
            super::CstSyntaxKind::VariableName,
            super::CstSyntaxKind::TypeName,
            super::CstSyntaxKind::ReturnType,
            super::CstSyntaxKind::EffectName,
            super::CstSyntaxKind::NumericClause,
            super::CstSyntaxKind::NumericSetting,
            super::CstSyntaxKind::RequiresClause,
            super::CstSyntaxKind::GuaranteesClause,
            super::CstSyntaxKind::ThenClause,
            super::CstSyntaxKind::ElseIfClause,
            super::CstSyntaxKind::ElseClause,
            super::CstSyntaxKind::WhileClause,
            super::CstSyntaxKind::BreakStatement,
            super::CstSyntaxKind::Principal,
        ] {
            assert!(kinds.contains(&kind), "missing {kind:?}");
        }
        assert!(tree.grammar_spans_are_valid(&document));
        for (kind, keyword) in [
            (super::CstSyntaxKind::ThenClause, "si"),
            (super::CstSyntaxKind::ElseIfClause, "sino"),
            (super::CstSyntaxKind::ElseClause, "sino"),
            (super::CstSyntaxKind::WhileClause, "mientras"),
        ] {
            let node = tree
                .grammar_nodes()
                .iter()
                .find(|node| node.kind == kind)
                .expect("grammar clause");
            let first = node.first_token.expect("clause keyword token");
            let token = &document.tokens()[first];
            assert_eq!(&source[token.span.start..token.span.end], keyword);
        }
        assert!(tree.grammar_nodes().iter().all(|node| {
            (node.kind == super::CstSyntaxKind::Error && node.span.start == node.span.end)
                || node.token_range().is_some()
        }));
        assert!(tree
            .root
            .elements
            .iter()
            .any(|element| matches!(element, super::CstElement::GrammarNode(_))));
        assert!(tree.preserves_document(&document));
    }

    #[test]
    fn program_cst_contains_nested_grammar_productions_with_parent_links() {
        let source = "funcion suma(x: Entero):\n    si x > 0:\n        retornar x + 1\nprincipal:\n    let y = suma(2)\n";
        let (document, program, tree, diagnostics) =
            super::parse_program_concrete_syntax(source, crate::program::ProgramLimits::default());
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert!(tree.preserves_document(&document));
        assert!(tree
            .grammar_nodes()
            .iter()
            .any(|node| node.kind == super::CstSyntaxKind::Function));
        assert!(tree
            .grammar_nodes()
            .iter()
            .any(|node| node.kind == super::CstSyntaxKind::IfStatement));
        assert!(tree
            .grammar_nodes()
            .iter()
            .any(|node| node.kind == super::CstSyntaxKind::BinaryExpression));
        assert!(tree.grammar_nodes().iter().all(|node| {
            node.parent.is_none_or(|parent| parent < tree.grammar_nodes().len())
        }));
        assert!(tree.grammar_spans_are_valid(&document));
        assert!(tree.parser_diagnostics().is_empty());
        assert_eq!(program.items.len(), 2);
    }

    #[test]
    fn grammar_projection_covers_every_supported_statement_and_expression_kind() {
        let source = concat!(
            "funcion flujo(x: Entero):\n",
            "    var pendiente: Entero\n",
            "    let texto = \"hola\"\n",
            "    var contador: Entero = 0\n",
            "    contador = contador + x\n",
            "    si verdadero:\n",
            "        romper\n",
            "    sino:\n",
            "        continuar\n",
            "    mientras falso:\n",
            "        retornar -contador\n",
            "principal:\n",
            "    let resultado = flujo(1)\n",
        );
        let (document, _, tree, diagnostics) =
            super::parse_program_concrete_syntax(source, crate::program::ProgramLimits::default());
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let kinds: Vec<_> = tree.grammar_nodes().iter().map(|node| node.kind).collect();
        for kind in [
            super::CstSyntaxKind::DeclareStatement,
            super::CstSyntaxKind::LetStatement,
            super::CstSyntaxKind::AssignStatement,
            super::CstSyntaxKind::IfStatement,
            super::CstSyntaxKind::WhileStatement,
            super::CstSyntaxKind::ReturnStatement,
            super::CstSyntaxKind::BreakStatement,
            super::CstSyntaxKind::ContinueStatement,
            super::CstSyntaxKind::NumberExpression,
            super::CstSyntaxKind::StringExpression,
            super::CstSyntaxKind::BooleanExpression,
            super::CstSyntaxKind::NameExpression,
            super::CstSyntaxKind::CallExpression,
            super::CstSyntaxKind::UnaryExpression,
            super::CstSyntaxKind::BinaryExpression,
        ] {
            assert!(kinds.contains(&kind), "missing {kind:?}");
        }
        assert!(tree.grammar_spans_are_valid(&document));
        assert!(tree.grammar_nodes().iter().all(|node| {
            (node.kind == super::CstSyntaxKind::Error && node.span.start == node.span.end)
                || node.token_range().is_some()
        }));
        assert!(tree.preserves_document(&document));
    }

    #[test]
    fn expression_cst_contains_nested_expression_productions() {
        let source = "suma(1 + 2, -3)";
        let (document, expression, tree, diagnostics) = super::parse_expression_concrete_syntax(
            source,
            crate::lexer::LexerLimits::default(),
            crate::parser::ParserLimits::default(),
        );
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert!(expression.is_some());
        assert!(tree.preserves_document(&document));
        assert!(tree
            .grammar_nodes()
            .iter()
            .any(|node| node.kind == super::CstSyntaxKind::CallExpression));
        assert!(tree
            .grammar_nodes()
            .iter()
            .any(|node| node.kind == super::CstSyntaxKind::UnaryExpression));
        assert!(tree
            .grammar_nodes()
            .iter()
            .any(|node| node.kind == super::CstSyntaxKind::BinaryExpression));
        assert!(tree.grammar_spans_are_valid(&document));
        assert!(tree.parser_diagnostics().is_empty());
    }

    #[test]
    fn malformed_program_cst_retains_parser_diagnostics() {
        let source = "principal:\n    retornar (1 +\n";
        let (document, _, tree, diagnostics) = super::parse_program_concrete_syntax(
            source,
            crate::program::ProgramLimits::default(),
        );
        assert!(!diagnostics.is_empty());
        assert!(!tree.parse_errors().is_empty());
        assert!(tree.grammar_nodes().iter().any(|node| node.kind == super::CstSyntaxKind::Error));
        assert!(tree.grammar_nodes().iter().any(|node| {
            node.kind == super::CstSyntaxKind::Error && node.parent.is_some()
        }));
        assert_eq!(tree.parse_errors().len(), tree.parser_diagnostics().len());
        assert!(tree
            .parser_diagnostics()
            .iter()
            .all(|diagnostic| diagnostics.contains(diagnostic)));
        assert!(tree.grammar_spans_are_valid(&document));
        assert!(tree.preserves_document(&document));
    }

    #[test]
    fn delimiters_inside_strings_and_comments_are_not_structural_tokens() {
        let source = "let texto = \"([{}])\" # ] } )\n/* ) ] } */ retornar f([1])";
        let (document, diagnostics) = SyntaxDocument::parse(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let tree = ConcreteSyntaxTree::from_document(&document);
        assert!(tree.is_well_delimited(), "{:#?}", tree.errors);
        assert!(tree.preserves_document(&document));
    }

    #[test]
    fn preserves_unexpected_mismatched_and_missing_closers_as_errors() {
        let (document, _) = SyntaxDocument::parse("([)] } ) } (");
        let tree = ConcreteSyntaxTree::from_document(&document);
        assert_eq!(tree.error_count(), 4);
        assert!(tree.preserves_document(&document));
        assert!(tree.errors.iter().any(|error| {
            error.kind == CstErrorKind::MismatchedClosingDelimiter
        }));
        assert!(tree.errors.iter().any(|error| {
            error.kind == CstErrorKind::UnexpectedClosingDelimiter
        }));
        assert!(tree.errors.iter().any(|error| {
            error.kind == CstErrorKind::MissingClosingDelimiter
        }));
        let diagnostics = tree.diagnostics();
        assert_eq!(diagnostics.len(), 4);
        assert!(diagnostics.iter().all(|diagnostic| {
            diagnostic.severity == crate::diagnostics::Severity::Error
        }));
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "E0102" && diagnostic.labels.len() == 2
        }));
    }

    #[test]
    fn bounded_frontend_entry_point_combines_lexical_and_cst_diagnostics() {
        let (_, tree, diagnostics) = super::parse_concrete_syntax("([)]");
        assert!(!tree.is_well_delimited());
        assert_eq!(diagnostics.len(), tree.error_count());
        assert!(diagnostics.iter().all(|diagnostic| {
            diagnostic.message.starts_with("error[E010")
        }));
    }

    #[test]
    fn file_aware_entry_point_unifies_lexer_and_cst_diagnostics() {
        let mut sources = crate::source::SourceMap::new();
        let file = sources.add_source("invalid.aflyx", "$]").expect("source");
        let (_, _, diagnostics) = super::parse_concrete_syntax_for_file(
            "$]",
            file,
            crate::lexer::LexerLimits::default(),
        );
        assert_eq!(diagnostics.len(), 2);
        assert!(diagnostics.iter().all(|diagnostic| diagnostic.file == file));
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.diagnostic.code == "LEX0001"
        }));
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.diagnostic.code == "E0101"
        }));
        assert!(diagnostics.windows(2).all(|pair| {
            pair[0].diagnostic.primary_span().start
                <= pair[1].diagnostic.primary_span().start
        }));
    }

    #[test]
    fn program_frontend_file_api_unifies_lexer_parser_layout_and_cst_errors() {
        let source = "principal:\n    retornar (1 +\n";
        let mut sources = crate::source::SourceMap::new();
        let file = sources.add_source("bad.aflyx", source).expect("source");
        let (_, _, tree, diagnostics) = super::parse_program_concrete_syntax_for_file(
            source,
            file,
            crate::program::ProgramLimits::default(),
        );
        assert!(!tree.parser_diagnostics().is_empty());
        assert!(!diagnostics.is_empty());
        assert!(diagnostics.iter().all(|diagnostic| diagnostic.file == file));
        assert!(diagnostics.iter().all(|diagnostic| {
            matches!(
                diagnostic.diagnostic.code.as_str(),
                "LEX0001"
                    | "LAY0001"
                    | "PAR0001"
                    | "E0101"
                    | "E0102"
                    | "E0103"
                    | "E0104"
                    | "E0105"
                    | "SEC0006"
            )
        }));
    }

    #[test]
    fn unicode_security_warnings_flow_into_file_diagnostics_without_becoming_errors() {
        let source = "principal:\n    let pаypal = 1\n";
        let mut sources = crate::source::SourceMap::new();
        let file = sources.add_source("unicode.aflyx", source).expect("source");
        let (_, _, tree, diagnostics) = super::parse_program_concrete_syntax_for_file(
            source,
            file,
            crate::program::ProgramLimits::default(),
        );
        assert!(!tree.security_warnings().is_empty());
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.diagnostic.code == "SEC0003"
                && diagnostic.diagnostic.severity == crate::diagnostics::Severity::Warning
        }));
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.diagnostic.code == "SEC0004"
                && diagnostic.diagnostic.severity == crate::diagnostics::Severity::Warning
        }));
        assert!(diagnostics.iter().all(|diagnostic| diagnostic.file == file));
    }

    #[test]
    fn project_ascii_only_policy_is_configurable_and_enforced_as_error() {
        let source = "principal:\n    let café = 1\n";
        let mut sources = crate::source::SourceMap::new();
        let file = sources.add_source("ascii.aflyx", source).expect("source");
        let policy = crate::identifier_security::IdentifierSecurityConfig {
            ascii_only: true,
            ..crate::identifier_security::IdentifierSecurityConfig::default()
        };
        let (_, _, tree, diagnostics) =
            super::parse_program_concrete_syntax_for_file_with_security_config(
                source,
                file,
                crate::program::ProgramLimits::default(),
                policy,
            );
        assert!(!tree.security_warnings().is_empty());
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.diagnostic.code == "SEC0001"
                && diagnostic.diagnostic.severity == crate::diagnostics::Severity::Error
        }));
    }

    #[test]
    fn configured_uts39_restriction_level_becomes_a_stable_error() {
        let source = "principal:\n    let pаypal = 1\n";
        let mut sources = crate::source::SourceMap::new();
        let file = sources.add_source("restricted.aflyx", source).expect("source");
        let policy = crate::identifier_security::IdentifierSecurityConfig {
            minimum_restriction_level: Some(
                crate::identifier_security::RestrictionLevel::HighlyRestrictive,
            ),
            ..crate::identifier_security::IdentifierSecurityConfig::default()
        };
        let (_, _, _, diagnostics) =
            super::parse_program_concrete_syntax_for_file_with_security_config(
                source,
                file,
                crate::program::ProgramLimits::default(),
                policy,
            );
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.diagnostic.code == "SEC0006"
                && diagnostic.diagnostic.severity == crate::diagnostics::Severity::Error
        }));
    }

    #[test]
    fn diagnostics_retain_file_identity_for_multi_file_reporting() {
        let (document, _) = SyntaxDocument::parse("]");
        let tree = ConcreteSyntaxTree::from_document(&document);
        let mut sources = crate::source::SourceMap::new();
        let file = sources.add_source("broken.aflyx", "]").expect("source");
        let diagnostics = tree.source_diagnostics(file);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].primary_file_span().file, file);
        assert!(diagnostics[0]
            .render(&sources)
            .unwrap()
            .contains("broken.aflyx"));
    }

    #[test]
    fn excessive_delimiter_depth_is_bounded_and_lossless() {
        let source = format!("{}{}", "(".repeat(300), ")".repeat(300));
        let (document, diagnostics) = SyntaxDocument::parse(&source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let tree = ConcreteSyntaxTree::from_document(&document);
        assert_eq!(tree.error_count(), 1);
        assert_eq!(tree.errors[0].kind, CstErrorKind::NestingLimitExceeded);
        assert!(tree.preserves_document(&document));
    }

    #[test]
    fn excessive_recovery_errors_are_bounded() {
        let source = ")".repeat(1_200);
        let (document, diagnostics) = SyntaxDocument::parse(&source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let tree = ConcreteSyntaxTree::from_document(&document);
        assert_eq!(tree.error_count(), 1_000);
        assert_eq!(
            tree.errors.last().unwrap().kind,
            CstErrorKind::TooManyErrors
        );
        assert!(tree.preserves_document(&document));
    }

    #[test]
    fn generated_delimiter_streams_preserve_all_lexical_elements() {
        const ALPHABET: &[u8] = b"()[]{} abc\n";
        let mut state = 0x9e37_79b9_u32;

        for _case in 0..512 {
            let mut source = String::new();
            for _ in 0..96 {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                source.push(ALPHABET[(state as usize) % ALPHABET.len()] as char);
            }

            let (document, lexical_diagnostics) = SyntaxDocument::parse(&source);
            assert!(lexical_diagnostics.is_empty(), "{lexical_diagnostics:#?}");
            let tree = ConcreteSyntaxTree::from_document(&document);
            assert!(tree.preserves_document(&document), "source={source:?}");
            assert!(tree.errors.iter().all(|error| {
                error.span.start <= error.span.end && error.span.end <= source.len()
            }));
        }
    }

    #[test]
    fn empty_source_has_empty_root() {
        let (document, diagnostics) = SyntaxDocument::parse("");
        assert!(diagnostics.is_empty());
        let tree = ConcreteSyntaxTree::from_document(&document);
        assert!(tree.is_well_delimited());
        assert!(tree.preserves_document(&document));
        assert!(tree.root.elements.is_empty());
    }
}
