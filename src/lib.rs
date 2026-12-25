#![forbid(unsafe_code)]

pub mod lexer;
pub mod parser;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    pub message: String,
    pub span: Span,
}
pub mod program;

pub mod cfg;
pub mod contracts;
pub mod semantic;

pub mod congruence;
pub mod dataflow;
pub mod effects;
pub mod hir;
pub mod interval;
pub mod logic;
pub mod linear_algebra;
pub mod math;
pub mod symbols;

pub mod mir;
pub mod relational;
pub mod science;
pub mod symbolic;
pub mod units;
