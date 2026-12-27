#![forbid(unsafe_code)]

pub mod diagnostics;
pub mod identifier_security;
pub mod lexer;
pub mod parser;
pub mod source;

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
    pub message: String,
    pub span: Span,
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
pub mod formatter;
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
pub mod trait_solver;
pub mod type_engine;
pub mod typeck;
pub mod types;
pub mod units;
