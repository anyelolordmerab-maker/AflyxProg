#![forbid(unsafe_code)]

pub mod diagnostics;
pub mod lexer;
pub mod parser;
pub mod source;
pub mod syntax;
pub mod cst;
pub mod formatter;
#[path = "unicode_security.rs"]
pub mod identifier_security;
pub mod unicode_data;
pub mod frontend;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Stable machine-readable diagnostic code, when assigned by a frontend stage.
    pub code: Option<String>,
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            code: None,
            message: message.into(),
            span,
        }
    }

    pub fn with_code(
        code: impl Into<String>,
        message: impl Into<String>,
        span: Span,
    ) -> Self {
        Self {
            code: Some(code.into()),
            message: message.into(),
            span,
        }
    }
}

pub mod program;

pub mod autodiff;
pub mod backend;
pub mod cfg;
pub mod contracts;
pub mod semantic;

pub mod congruence;
pub mod dataflow;
pub mod effects;
pub mod hir;
pub mod interval;
pub mod linear_algebra;
pub mod logic;
pub mod math;
pub mod numeric;
pub mod numeric_runtime;
pub mod optimization;
pub mod symbols;

pub mod mir;
pub mod relational;
pub mod science;
pub mod statistics;
pub mod symbolic;
pub mod typeck;
pub mod types;
pub mod units;
