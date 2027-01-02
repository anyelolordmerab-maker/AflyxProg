use std::collections::HashSet;

use crate::lexer::{Lexer, Token, TokenKind};
use crate::parser::{Expr, parse_expression};
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub module: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Function(Function),
    Principal(Block),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub return_type: Option<String>,
    pub required_capabilities: Vec<EffectName>,
    pub possible_failures: Vec<EffectName>,
    pub numeric_policy: Box<crate::numeric::NumericPolicy>,
    pub preconditions: Vec<Expr>,
    pub postconditions: Vec<Expr>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectName {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: String,
    pub type_name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub statements: Vec<Statement>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Let {
        name: String,
        value: Expr,
        type_name: Option<String>,
        mutable: bool,
        span: Span,
    },
    Declare {
        name: String,
        type_name: String,
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
    Assign {
        name: String,
        value: Expr,
        span: Span,
    },
    If {
        condition: Expr,
        then_branch: Block,
        else_branch: Option<Block>,
        else_if_branches: Vec<(Expr, Block)>,
        span: Span,
    },
    While {
        condition: Expr,
        body: Block,
        span: Span,
    },
}

fn indentation(source: &str, offset: usize) -> (usize, bool) {
    let start = source[..offset.min(source.len())]
        .rfind(['\n', '\r'])
        .map_or(0, |p| p + 1);

    let prefix = &source[start..offset.min(source.len())];
    let mut width = 0;
    let mut has_tab = false;

    for ch in prefix.chars() {
        match ch {
            ' ' => width += 1,
            '\t' => {
                has_tab = true;
                width += 4;
            }
            _ => break,
        }
    }

    (width, has_tab)
}

fn apply_layout(source: &str, tokens: Vec<Token>) -> (Vec<Token>, Vec<Diagnostic>) {
    let mut output = Vec::with_capacity(tokens.len() + 16);
    let mut diagnostics = Vec::new();
    let mut levels = vec![0usize];
    let mut previous_line = 0usize;
    let mut saw_code_line = false;
    let mut source_cursor = 0usize;
    let mut current_line = 1usize;
    let source_bytes = source.as_bytes();

    for token in tokens {
        // Token spans are monotonic: count each source newline once.
        let token_start = token.span.start.min(source.len());
        while source_cursor < token_start {
            match source_bytes[source_cursor] {
                b'\r' if source_bytes.get(source_cursor + 1) == Some(&b'\n') => {
                    current_line += 1;
                    source_cursor += 2;
                }
                b'\r' | b'\n' => {
                    current_line += 1;
                    source_cursor += 1;
                }
                _ => source_cursor += 1,
            }
        }
        if matches!(token.kind, TokenKind::Eof) {
            while levels.len() > 1 {
                levels.pop();
                output.push(Token {
                    kind: TokenKind::Dedent,
                    span: token.span,
                });
            }

            output.push(token);
            break;
        }

        if matches!(token.kind, TokenKind::Newline) {
            output.push(token);
            continue;
        }

        let line = current_line;

        if line != previous_line {
            previous_line = line;
            let (mut width, has_tab) = indentation(source, token.span.start);

            if !saw_code_line {
                saw_code_line = true;
                if width != 0 {
                    diagnostics.push(Diagnostic::with_code(
                        "LAY0002",
                        "El primer elemento del archivo no puede tener indentación",
                        token.span,
                    ));
                    // Recover as a top-level line so the parser can continue.
                    width = 0;
                }
            }

            if has_tab {
                diagnostics.push(Diagnostic::with_code(
                    "LAY0003",
                    "La indentación debe utilizar espacios, no tabulaciones",
                    token.span,
                ));
            }

            let current = *levels.last().unwrap_or(&0);

            if width > current {
                levels.push(width);
                output.push(Token {
                    kind: TokenKind::Indent,
                    span: token.span,
                });
            } else if width < current {
                while levels.len() > 1 && width < *levels.last().unwrap_or(&0) {
                    levels.pop();
                    output.push(Token {
                        kind: TokenKind::Dedent,
                        span: token.span,
                    });
                }

                if width != *levels.last().unwrap_or(&0) {
                    diagnostics.push(Diagnostic::with_code(
                        "LAY0004",
                        "Nivel de indentación inconsistente",
                        token.span,
                    ));
                }
            }
        }

        output.push(token);
    }

    (output, diagnostics)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramLimits {
    pub lexer: crate::lexer::LexerLimits,
    pub max_block_depth: usize,
    pub max_diagnostics: usize,
}

impl Default for ProgramLimits {
    fn default() -> Self {
        Self {
            lexer: crate::lexer::LexerLimits::default(),
            max_block_depth: 128,
            max_diagnostics: 1_000,
        }
    }
}

#[derive(Default)]
struct FunctionContractState {
    preconditions: Vec<Expr>,
    postconditions: Vec<Expr>,
    saw_statement: bool,
}

struct ProgramParser<'a> {
    source: &'a str,
    tokens: Vec<Token>,
    current: usize,
    block_depth: usize,
    diagnostics: Vec<Diagnostic>,
    function_contracts: Option<FunctionContractState>,
    limits: ProgramLimits,
    diagnostics_truncated: bool,
}

impl<'a> ProgramParser<'a> {
    fn new(
        source: &'a str,
        tokens: Vec<Token>,
        diagnostics: Vec<Diagnostic>,
        limits: ProgramLimits,
    ) -> Self {
        Self {
            source,
            tokens,
            current: 0,
            block_depth: 0,
            diagnostics,
            function_contracts: None,
            limits,
            diagnostics_truncated: false,
        }
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.current.min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> Token {
        let index = self.current.min(self.tokens.len() - 1);
        if matches!(self.tokens[index].kind, TokenKind::Eof) {
            return self.tokens[index].clone();
        }

        let span = self.tokens[index].span;
        let token = std::mem::replace(
            &mut self.tokens[index],
            Token {
                kind: TokenKind::Eof,
                span,
            },
        );
        self.current += 1;
        token
    }

    fn error(&mut self, message: impl Into<String>, span: Span) {
        if self.limits.max_diagnostics == 0 || self.diagnostics_truncated {
            return;
        }
        let message = message.into();
        let code = if message.contains("Dedent inesperado") {
            crate::diagnostics::layout_diagnostic_code(&message)
        } else {
            crate::diagnostics::parser_diagnostic_code(&message)
        };
        let diagnostic = Diagnostic::with_code(code, message, span);
        if self.diagnostics.len() < self.limits.max_diagnostics {
            self.diagnostics.push(diagnostic);
        } else {
            if let Some(last) = self.diagnostics.last_mut() {
                last.code = Some("PAR0099".into());
                last.message =
                    "Se omitieron diagnósticos adicionales por el límite configurado".into();
                last.span = diagnostic.span;
            }
            self.diagnostics_truncated = true;
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn take_line(&mut self) -> Vec<Token> {
        let mut line = Vec::new();

        while !matches!(
            self.peek().kind,
            TokenKind::Newline | TokenKind::Eof | TokenKind::Dedent
        ) {
            line.push(self.advance());
        }

        if matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }

        line
    }

    fn identifier(token: &Token) -> Option<&str> {
        match &token.kind {
            TokenKind::Identifier(value) => Some(value),
            _ => None,
        }
    }

    fn expression_from(&mut self, start: usize, end: usize) -> Option<Expr> {
        if start >= end || end > self.source.len() {
            self.error(
                "Se esperaba una expresión",
                Span::new(start.min(self.source.len()), start.min(self.source.len())),
            );
            return None;
        }

        let source = &self.source[start..end];
        let (mut expr, errors) = parse_expression(source);

        for diagnostic in errors {
            self.error(
                diagnostic.message,
                Span::new(start + diagnostic.span.start, start + diagnostic.span.end),
            );
        }

        if let Some(expression) = &mut expr {
            expression.shift_spans(start);
        }

        expr
    }

    fn parse_statement(&mut self, line: &[Token]) -> Option<Statement> {
        let first = line.first()?;
        let keyword = Self::identifier(first)?;

        if keyword == "si" {
            return self.parse_if(line);
        }
        if keyword == "mientras" {
            return self.parse_while(line);
        }

        match keyword {
            "romper" | "continuar" => {
                if line.len() != 1 {
                    self.error("Esta sentencia no admite argumentos", first.span);
                    return None;
                }
                let span = first.span;
                if keyword == "romper" {
                    Some(Statement::Break { span })
                } else {
                    Some(Statement::Continue { span })
                }
            }
            "let" | "var" => {
                if line.len() == 4 && matches!(line[2].kind, TokenKind::Colon) {
                    let Some(name) = Self::identifier(&line[1]) else {
                        self.error("Se esperaba un identificador", line[1].span);
                        return None;
                    };
                    let Some(type_name) = Self::identifier(&line[3]) else {
                        self.error("Se esperaba un nombre de tipo después de ':'", line[3].span);
                        return None;
                    };
                    if keyword == "let" {
                        self.error(
                            "'let' requiere un inicializador; usa 'var' para declarar sin valor",
                            first.span,
                        );
                        return None;
                    }
                    return Some(Statement::Declare {
                        name: name.to_owned(),
                        type_name: type_name.to_owned(),
                        span: Span::new(first.span.start, line[3].span.end),
                    });
                }

                if line.len() < 4 {
                    self.error(
                        "Declaración incompleta: se esperaba nombre = expresión o nombre: Tipo = expresión",
                        first.span,
                    );
                    return None;
                }
                let Some(name) = Self::identifier(&line[1]) else {
                    self.error("Se esperaba un identificador", line[1].span);
                    return None;
                };

                let (type_name, assignment_index) = if matches!(line[2].kind, TokenKind::Colon) {
                    if line.len() < 6 {
                        self.error(
                            "Anotación incompleta: se esperaba nombre: Tipo = expresión",
                            line[2].span,
                        );
                        return None;
                    }
                    let Some(type_name) = Self::identifier(&line[3]) else {
                        self.error("Se esperaba un nombre de tipo después de ':'", line[3].span);
                        return None;
                    };
                    if !matches!(line[4].kind, TokenKind::Equal) {
                        self.error("Se esperaba '=' después del tipo", line[4].span);
                        return None;
                    }
                    (Some(type_name.to_owned()), 5)
                } else if matches!(line[2].kind, TokenKind::Equal) {
                    (None, 3)
                } else {
                    self.error("Se esperaba '=' o ':' después del nombre", line[2].span);
                    return None;
                };

                if line.len() <= assignment_index {
                    self.error(
                        "Se esperaba una expresión después de '='",
                        line.last()?.span,
                    );
                    return None;
                }
                let start = line[assignment_index].span.start;
                let end = line.last()?.span.end;
                let value = self.expression_from(start, end)?;
                Some(Statement::Let {
                    name: name.to_owned(),
                    value,
                    type_name,
                    mutable: keyword == "var",
                    span: Span::new(first.span.start, end),
                })
            }
            "retornar" => {
                let value = if line.len() > 1 {
                    Some(self.expression_from(line[1].span.start, line.last()?.span.end)?)
                } else {
                    None
                };
                let end = line.last().map_or(first.span.end, |t| t.span.end);
                Some(Statement::Return {
                    value,
                    span: Span::new(first.span.start, end),
                })
            }
            other => {
                if line.len() >= 3
                    && matches!(line[0].kind, TokenKind::Identifier(_))
                    && matches!(line[1].kind, TokenKind::Equal)
                {
                    let end = line.last()?.span.end;
                    let value = self.expression_from(line[2].span.start, end)?;
                    Some(Statement::Assign {
                        name: other.to_owned(),
                        value,
                        span: Span::new(first.span.start, end),
                    })
                } else {
                    self.error(format!("Sentencia no reconocida: {other}"), first.span);
                    None
                }
            }
        }
    }

    fn parse_if(&mut self, line: &[Token]) -> Option<Statement> {
        let first = line.first()?;
        let colon = line.last()?;

        if line.len() < 3 || !matches!(colon.kind, TokenKind::Colon) {
            self.error("Se esperaba 'si condición:'", first.span);
            return None;
        }

        let condition = self.expression_from(line[1].span.start, colon.span.start)?;
        let parent_indent = indentation(self.source, first.span.start).0;
        let then_branch = self.parse_block(Span::new(first.span.start, colon.span.end));

        let mut else_if_branches = Vec::new();
        let mut else_branch = None;
        let mut end = then_branch.span.end;

        loop {
            self.skip_newlines();

            if Self::identifier(self.peek()) != Some("sino")
                || indentation(self.source, self.peek().span.start).0 != parent_indent
            {
                break;
            }

            let else_line = self.take_line();
            if else_line.len() >= 4
                && Self::identifier(&else_line[1]) == Some("si")
                && matches!(else_line.last()?.kind, TokenKind::Colon)
            {
                let branch_colon = else_line.last()?;
                let branch_condition =
                    self.expression_from(else_line[2].span.start, branch_colon.span.start)?;
                let branch =
                    self.parse_block(Span::new(else_line[0].span.start, branch_colon.span.end));
                end = branch.span.end;
                else_if_branches.push((branch_condition, branch));
                continue;
            }

            if else_line.len() == 2 && matches!(else_line[1].kind, TokenKind::Colon) {
                let branch =
                    self.parse_block(Span::new(else_line[0].span.start, else_line[1].span.end));
                end = branch.span.end;
                else_branch = Some(branch);
                break;
            }

            self.error(
                "Se esperaba 'sino si condición:' o 'sino:'",
                else_line[0].span,
            );
            return None;
        }

        Some(Statement::If {
            condition,
            then_branch,
            else_branch,
            else_if_branches,
            span: Span::new(first.span.start, end),
        })
    }

    fn parse_while(&mut self, line: &[Token]) -> Option<Statement> {
        let first = line.first()?;
        let colon = line.last()?;

        if line.len() < 3 || !matches!(colon.kind, TokenKind::Colon) {
            self.error("Se esperaba 'mientras condición:'", first.span);
            return None;
        }

        let condition = self.expression_from(line[1].span.start, colon.span.start)?;
        let body = self.parse_block(Span::new(first.span.start, colon.span.end));
        let end = body.span.end;

        Some(Statement::While {
            condition,
            body,
            span: Span::new(first.span.start, end),
        })
    }

    fn parse_block(&mut self, header_span: Span) -> Block {
        self.skip_newlines();
        if self.block_depth >= self.limits.max_block_depth {
            self.error(
                "Se excedió la profundidad máxima de anidamiento de bloques",
                header_span,
            );
            self.skip_indented_block();
            return Block {
                statements: Vec::new(),
                span: header_span,
            };
        }

        self.block_depth += 1;
        let block = self.parse_block_inner(header_span);
        self.block_depth -= 1;
        block
    }

    fn skip_indented_block(&mut self) {
        self.skip_newlines();
        if !matches!(self.peek().kind, TokenKind::Indent) {
            return;
        }
        let mut depth = 0usize;
        loop {
            match self.peek().kind {
                TokenKind::Indent => {
                    depth += 1;
                    self.advance();
                }
                TokenKind::Dedent => {
                    depth = depth.saturating_sub(1);
                    self.advance();
                    if depth == 0 {
                        break;
                    }
                }
                TokenKind::Eof => break,
                _ => {
                    self.advance();
                }
            }
        }
    }

    fn parse_block_inner(&mut self, header_span: Span) -> Block {
        self.skip_newlines();

        if !matches!(self.peek().kind, TokenKind::Indent) {
            self.error(
                "Se esperaba un bloque indentado después de ':'",
                self.peek().span,
            );

            return Block {
                statements: Vec::new(),
                span: header_span,
            };
        }

        let indent = self.advance();
        let mut statements = Vec::new();
        let mut end = indent.span.end;

        loop {
            self.skip_newlines();

            if matches!(self.peek().kind, TokenKind::Dedent) {
                end = self.advance().span.end;
                break;
            }

            if matches!(self.peek().kind, TokenKind::Eof) {
                break;
            }

            let line = self.take_line();

            if line.is_empty() {
                continue;
            }

            end = line.last().map_or(end, |t| t.span.end);

            if self.block_depth == 1 && self.function_contracts.is_some() {
                let keyword = Self::identifier(&line[0]);
                if matches!(keyword, Some("requiere" | "garantiza")) {
                    if self
                        .function_contracts
                        .as_ref()
                        .is_some_and(|contracts| contracts.saw_statement)
                    {
                        self.error(
                            "Las cláusulas 'requiere' y 'garantiza' deben preceder al cuerpo",
                            line[0].span,
                        );
                        continue;
                    }
                    if line.len() < 2 {
                        self.error(
                            "La cláusula de contrato requiere una expresión",
                            line[0].span,
                        );
                        continue;
                    }
                    let expression =
                        self.expression_from(line[1].span.start, line.last().unwrap().span.end);
                    if let Some(expression) = expression {
                        let contracts = self.function_contracts.as_mut().expect("contract state");
                        if keyword == Some("requiere") {
                            contracts.preconditions.push(expression);
                        } else {
                            contracts.postconditions.push(expression);
                        }
                    }
                    continue;
                }
            }

            if let Some(statement) = self.parse_statement(&line) {
                if self.block_depth == 1
                    && let Some(contracts) = self.function_contracts.as_mut()
                {
                    contracts.saw_statement = true;
                }
                statements.push(statement);
            }
        }

        Block {
            statements,
            span: Span::new(header_span.start, end),
        }
    }

    fn parse_effect_names(&mut self, line: &[Token], index: &mut usize) -> Vec<EffectName> {
        let mut effects = Vec::new();

        loop {
            if *index >= line.len() {
                break;
            }

            let token = &line[*index];
            let Some(name) = Self::identifier(token) else {
                self.error("Se esperaba un nombre de efecto", token.span);
                break;
            };

            if matches!(name, "necesita" | "falla" | "numerico") {
                self.error(
                    "Falta el nombre de efecto después de la cláusula",
                    token.span,
                );
                break;
            }

            effects.push(EffectName {
                name: name.to_owned(),
                span: token.span,
            });
            *index += 1;

            if *index < line.len() && matches!(line[*index].kind, TokenKind::Comma) {
                *index += 1;
                continue;
            }

            break;
        }

        if effects.is_empty() && *index < line.len() {
            self.error(
                "La cláusula de efectos no puede estar vacía",
                line[*index].span,
            );
        }

        effects
    }

    fn parse_numeric_policy(
        &mut self,
        line: &[Token],
        index: &mut usize,
        policy: &mut crate::numeric::NumericPolicy,
    ) {
        let start_index = *index;
        while *index < line.len()
            && !matches!(line[*index].kind, TokenKind::Colon)
            && !matches!(Self::identifier(&line[*index]), Some("necesita" | "falla"))
        {
            if matches!(line[*index].kind, TokenKind::Comma) {
                *index += 1;
                continue;
            }

            let key_token = &line[*index];
            let Some(key) = Self::identifier(key_token) else {
                self.error("Se esperaba una clave de política numérica", key_token.span);
                return;
            };
            *index += 1;

            if *index >= line.len() || !matches!(line[*index].kind, TokenKind::Equal) {
                self.error(
                    "Se esperaba '=' después de la clave numérica",
                    key_token.span,
                );
                return;
            }
            *index += 1;

            if *index >= line.len() {
                self.error("Falta el valor de la política numérica", key_token.span);
                return;
            }

            let value_token = &line[*index];
            let value = Self::identifier(value_token);
            let mut consumed = 1;
            let parse_signed_integer = |tokens: &[Token], start: usize| {
                let (negative, number_index) =
                    if matches!(&tokens.get(start)?.kind, TokenKind::Minus) {
                        (true, start + 1)
                    } else {
                        (false, start)
                    };
                let TokenKind::Number(raw) = &tokens.get(number_index)?.kind else {
                    return None;
                };
                let magnitude = crate::numeric::parse_integer_literal(raw)?;
                let value = if negative {
                    if magnitude == (1_u128 << 127) {
                        i128::MIN
                    } else {
                        -i128::try_from(magnitude).ok()?
                    }
                } else {
                    i128::try_from(magnitude).ok()?
                };
                Some((value, number_index - start + 1))
            };
            let parse_integer_bound = |tokens: &[Token], start: usize| {
                let (negative, number_index) =
                    if matches!(&tokens.get(start)?.kind, TokenKind::Minus) {
                        (true, start + 1)
                    } else {
                        (false, start)
                    };
                let TokenKind::Number(raw) = &tokens.get(number_index)?.kind else {
                    return None;
                };
                let magnitude = crate::numeric::parse_integer_literal(raw)?;
                let bound = if negative {
                    let value = if magnitude == (1_u128 << 127) {
                        i128::MIN
                    } else {
                        -i128::try_from(magnitude).ok()?
                    };
                    crate::numeric::IntegerBound::Signed(value)
                } else {
                    crate::numeric::IntegerBound::Unsigned(magnitude)
                };
                Some((bound, number_index - start + 1))
            };
            let parsed = match (key, value) {
                ("overflow", Some("checked")) => Some(
                    policy
                        .overflow
                        .replace(crate::numeric::OverflowMode::Checked)
                        .is_none(),
                ),
                ("overflow", Some("wrapping")) => Some(
                    policy
                        .overflow
                        .replace(crate::numeric::OverflowMode::Wrapping)
                        .is_none(),
                ),
                ("overflow", Some("saturating")) => Some(
                    policy
                        .overflow
                        .replace(crate::numeric::OverflowMode::Saturating)
                        .is_none(),
                ),
                ("overflow", Some("trap")) => Some(
                    policy
                        .overflow
                        .replace(crate::numeric::OverflowMode::Trap)
                        .is_none(),
                ),
                ("acumulacion", Some(name)) | ("accumulation", Some(name)) => {
                    crate::numeric::NumericType::from_source_name(name)
                        .map(|ty| policy.accumulation_type.replace(ty).is_none())
                }
                ("resultado", Some(name)) | ("result_type", Some(name)) => {
                    crate::numeric::NumericType::from_source_name(name)
                        .map(|ty| policy.result_type.replace(ty).is_none())
                }
                ("precision", _) | ("precision_decimal", _) => match &value_token.kind {
                    TokenKind::Number(value) => value
                        .parse::<u32>()
                        .ok()
                        .map(|precision| policy.decimal_precision.replace(precision).is_none()),
                    _ => None,
                },
                ("rounding", Some("outward")) => Some(
                    policy
                        .rounding
                        .replace(crate::numeric::RoundingMode::Outward)
                        .is_none(),
                ),
                ("rounding", Some("ties_to_even")) => Some(
                    policy
                        .rounding
                        .replace(crate::numeric::RoundingMode::TiesToEven)
                        .is_none(),
                ),
                ("rounding", Some("ties_away")) => Some(
                    policy
                        .rounding
                        .replace(crate::numeric::RoundingMode::TiesAway)
                        .is_none(),
                ),
                ("rounding", Some("toward_zero")) => Some(
                    policy
                        .rounding
                        .replace(crate::numeric::RoundingMode::TowardZero)
                        .is_none(),
                ),
                ("rounding", Some("toward_positive")) => Some(
                    policy
                        .rounding
                        .replace(crate::numeric::RoundingMode::TowardPositive)
                        .is_none(),
                ),
                ("rounding", Some("toward_negative")) => Some(
                    policy
                        .rounding
                        .replace(crate::numeric::RoundingMode::TowardNegative)
                        .is_none(),
                ),
                ("division", Some("truncating")) => Some(
                    policy
                        .division
                        .replace(crate::numeric::DivisionMode::Truncating)
                        .is_none(),
                ),
                ("division", Some("euclidean")) => Some(
                    policy
                        .division
                        .replace(crate::numeric::DivisionMode::Euclidean)
                        .is_none(),
                ),
                ("division", Some("exact")) => Some(
                    policy
                        .division
                        .replace(crate::numeric::DivisionMode::Exact)
                        .is_none(),
                ),
                ("division", Some("rounded")) => Some(
                    policy
                        .division
                        .replace(crate::numeric::DivisionMode::Rounded)
                        .is_none(),
                ),
                ("division", Some("ieee754")) => Some(
                    policy
                        .division
                        .replace(crate::numeric::DivisionMode::Ieee754)
                        .is_none(),
                ),
                ("division", Some("directed")) => Some(
                    policy
                        .division
                        .replace(crate::numeric::DivisionMode::Directed)
                        .is_none(),
                ),
                ("error_abs", _)
                | ("absolute_error", _)
                | ("error_rel", _)
                | ("relative_error", _) => {
                    let numerator = match &value_token.kind {
                        TokenKind::Number(raw) => crate::numeric::parse_integer_literal(raw),
                        _ => None,
                    };
                    if let Some(numerator) = numerator {
                        let denominator = if matches!(
                            line.get(*index + 1).map(|token| &token.kind),
                            Some(TokenKind::Slash)
                        ) {
                            consumed = 3;
                            match line.get(*index + 2).map(|token| &token.kind) {
                                Some(TokenKind::Number(raw)) => {
                                    crate::numeric::parse_integer_literal(raw)
                                }
                                _ => None,
                            }
                        } else {
                            Some(1)
                        };
                        if let Some(tolerance) = denominator.and_then(|denominator| {
                            crate::numeric::RationalTolerance::new(numerator, denominator)
                        }) {
                            if key == "error_abs" || key == "absolute_error" {
                                Some(policy.absolute_error.replace(tolerance).is_none())
                            } else {
                                Some(policy.relative_error.replace(tolerance).is_none())
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                ("rango", _) | ("range", _) => {
                    let Some((minimum, minimum_tokens)) = parse_integer_bound(line, *index) else {
                        return self.error("Rango numérico inválido", value_token.span);
                    };
                    let range_index = *index + minimum_tokens;
                    let range_kind = line.get(range_index).map(|token| &token.kind);
                    let inclusive = matches!(range_kind, Some(TokenKind::RangeInclusive));
                    if !matches!(
                        range_kind,
                        Some(TokenKind::Range | TokenKind::RangeInclusive)
                    ) {
                        None
                    } else {
                        let maximum_index = range_index + 1;
                        let maximum = parse_integer_bound(line, maximum_index).and_then(
                            |(maximum, maximum_tokens)| {
                                let maximum = if inclusive {
                                    Some(maximum)
                                } else {
                                    match maximum {
                                        crate::numeric::IntegerBound::Signed(value) => value
                                            .checked_sub(1)
                                            .map(crate::numeric::IntegerBound::Signed),
                                        crate::numeric::IntegerBound::Unsigned(value) => value
                                            .checked_sub(1)
                                            .map(crate::numeric::IntegerBound::Unsigned),
                                    }
                                }?;
                                Some((maximum, maximum_tokens))
                            },
                        );
                        if let Some((maximum, maximum_tokens)) = maximum {
                            consumed = minimum_tokens + 1 + maximum_tokens;
                            Some(
                                policy
                                    .integer_range
                                    .replace(crate::numeric::IntegerRange { minimum, maximum })
                                    .is_none(),
                            )
                        } else {
                            None
                        }
                    }
                }
                ("escala_salida", _) | ("quantized_scale", _) => {
                    let scale = match &value_token.kind {
                        TokenKind::Number(raw) => raw.parse::<f32>().ok(),
                        _ => None,
                    };
                    scale.and_then(|scale| {
                        crate::numeric::QuantizedOutputScale::new(scale)
                            .ok()
                            .map(|scale| policy.quantized_output_scale.replace(scale).is_none())
                    })
                }
                ("punto_cero", _) | ("zero_point", _) => parse_signed_integer(line, *index)
                    .and_then(|(value, token_count)| {
                        consumed = token_count;
                        i16::try_from(value).ok().map(|value| {
                            policy.quantized_output_zero_point.replace(value).is_none()
                        })
                    }),
                ("finito", _) | ("trampa_fp", _) => {
                    let boolean = match &value_token.kind {
                        TokenKind::True => Some(true),
                        TokenKind::False => Some(false),
                        _ => None,
                    };
                    if let Some(value) = boolean {
                        if key == "finito" {
                            Some(policy.require_finite.replace(value).is_none())
                        } else {
                            Some(policy.trap_fp_exceptions.replace(value).is_none())
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            };

            match parsed {
                Some(true) => {}
                Some(false) => self.error("Política numérica duplicada", key_token.span),
                None => self.error(
                    "Clave o valor de política numérica no reconocido",
                    value_token.span,
                ),
            }
            *index += consumed;
        }

        if *index == start_index {
            self.error(
                "La cláusula 'numerico' no puede estar vacía",
                line[start_index.saturating_sub(1)].span,
            );
        }
    }

    fn parse_function(&mut self, line: &[Token]) -> Option<Function> {
        if line.len() < 5 {
            self.error("Cabecera de función incompleta", line[0].span);
            return None;
        }

        let name = Self::identifier(&line[1])?.to_owned();

        if !matches!(line[2].kind, TokenKind::LeftParen) {
            self.error("Se esperaba '(' después del nombre", line[2].span);
            return None;
        }

        let mut index = 3;
        let mut parameters = Vec::new();

        while index < line.len() && !matches!(line[index].kind, TokenKind::RightParen) {
            if index + 2 >= line.len() {
                self.error("Parámetro incompleto", line[index].span);
                return None;
            }

            let Some(param_name) = Self::identifier(&line[index]) else {
                self.error(
                    format!(
                        "Nombre de parámetro inválido: token inesperado {:?}",
                        line[index].kind
                    ),
                    line[index].span,
                );
                return None;
            };

            if !matches!(line[index + 1].kind, TokenKind::Colon) {
                self.error("Se esperaba ':' en el parámetro", line[index + 1].span);
                return None;
            }

            let Some(type_name) = Self::identifier(&line[index + 2]) else {
                self.error("Se esperaba el tipo del parámetro", line[index + 2].span);
                return None;
            };

            parameters.push(Parameter {
                name: param_name.to_owned(),
                type_name: type_name.to_owned(),
                span: Span::new(line[index].span.start, line[index + 2].span.end),
            });

            index += 3;

            if index < line.len() && matches!(line[index].kind, TokenKind::Comma) {
                index += 1;
            } else if index < line.len() && !matches!(line[index].kind, TokenKind::RightParen) {
                self.error("Se esperaba ',' o ')'", line[index].span);
                return None;
            }
        }

        if index >= line.len() || !matches!(line[index].kind, TokenKind::RightParen) {
            self.error("Falta ')' en la función", line[0].span);
            return None;
        }

        index += 1;
        let mut return_type = None;

        if index < line.len() && matches!(line[index].kind, TokenKind::Arrow) {
            index += 1;

            if index >= line.len() {
                self.error("Falta el tipo de retorno", line[0].span);
                return None;
            }

            return_type = Some(Self::identifier(&line[index])?.to_owned());
            index += 1;
        }

        let mut required_capabilities = Vec::new();
        let mut possible_failures = Vec::new();
        let mut saw_necesita = false;
        let mut saw_falla = false;
        let mut saw_numeric_policy = false;
        let mut numeric_policy = crate::numeric::NumericPolicy::default();

        while index < line.len() && !matches!(line[index].kind, TokenKind::Colon) {
            match Self::identifier(&line[index]) {
                Some("necesita") => {
                    if saw_necesita {
                        self.error("La cláusula 'necesita' está duplicada", line[index].span);
                    }
                    saw_necesita = true;
                    index += 1;
                    required_capabilities.extend(self.parse_effect_names(line, &mut index));
                }
                Some("numerico") => {
                    if saw_numeric_policy {
                        self.error("La cláusula 'numerico' está duplicada", line[index].span);
                    }
                    saw_numeric_policy = true;
                    index += 1;
                    self.parse_numeric_policy(line, &mut index, &mut numeric_policy);
                }
                Some("falla") => {
                    if saw_falla {
                        self.error("La cláusula 'falla' está duplicada", line[index].span);
                    }
                    saw_falla = true;
                    index += 1;
                    possible_failures.extend(self.parse_effect_names(line, &mut index));
                }
                _ => {
                    self.error(
                        "Se esperaba 'necesita', 'falla', 'numerico' o ':' en la cabecera",
                        line[index].span,
                    );
                    return None;
                }
            }
        }

        if index + 1 != line.len() || !matches!(line[index].kind, TokenKind::Colon) {
            self.error("Se esperaba ':' al final de la cabecera", line[0].span);
            return None;
        }

        let header_span = Span::new(line[0].span.start, line.last()?.span.end);

        self.function_contracts = Some(FunctionContractState::default());
        let body = self.parse_block(header_span);
        let contracts = self.function_contracts.take().unwrap_or_default();
        let span = Span::new(header_span.start, body.span.end);

        Some(Function {
            name,
            parameters,
            return_type,
            required_capabilities,
            possible_failures,
            numeric_policy: Box::new(numeric_policy),
            preconditions: contracts.preconditions,
            postconditions: contracts.postconditions,
            body,
            span,
        })
    }

    fn parse(mut self) -> (Program, Vec<Diagnostic>) {
        let mut module = None;
        let mut items = Vec::new();

        self.skip_newlines();

        if Self::identifier(self.peek()) == Some("modulo") {
            let line = self.take_line();

            let mut segments = Vec::new();
            let mut expect_identifier = true;
            let mut valid = line.len() > 1;

            for token in &line[1..] {
                if expect_identifier {
                    if let Some(segment) = Self::identifier(token) {
                        segments.push(segment);
                    } else {
                        self.error(
                            "Se esperaba un segmento identificador en el nombre del módulo",
                            token.span,
                        );
                        valid = false;
                        break;
                    }
                } else if !matches!(token.kind, TokenKind::Dot) {
                    self.error("Se esperaba '.' entre los segmentos del módulo", token.span);
                    valid = false;
                    break;
                }

                expect_identifier = !expect_identifier;
            }

            if valid && line.len() > 1 && expect_identifier {
                let span = line.last().map_or(line[0].span, |token| token.span);
                self.error("El nombre del módulo no puede terminar en '.'", span);
                valid = false;
            }

            if valid && !segments.is_empty() {
                module = Some(segments.join("."));
            } else if line.len() == 1 {
                self.error(
                    "La declaración de módulo debe tener un nombre",
                    line[0].span,
                );
            }
        }

        loop {
            self.skip_newlines();

            if matches!(self.peek().kind, TokenKind::Eof) {
                break;
            }

            if matches!(self.peek().kind, TokenKind::Dedent) {
                let token = self.advance();
                self.error("Dedent inesperado fuera de un bloque", token.span);
                continue;
            }

            let line = self.take_line();

            if line.is_empty() {
                continue;
            }

            match Self::identifier(&line[0]) {
                Some("funcion") => {
                    if let Some(function) = self.parse_function(&line) {
                        items.push(Item::Function(function));
                    }
                }
                Some("principal") => {
                    if line.len() != 2 || !matches!(line[1].kind, TokenKind::Colon) {
                        self.error("Se esperaba 'principal:'", line[0].span);
                        continue;
                    }

                    let span = Span::new(line[0].span.start, line[1].span.end);
                    let body = self.parse_block(span);
                    items.push(Item::Principal(body));
                }
                Some("modulo") => {
                    self.error(
                        "La declaración de módulo debe aparecer al principio",
                        line[0].span,
                    );
                }
                _ => {
                    self.error(
                        "Se esperaba una declaración de función o principal",
                        line[0].span,
                    );
                }
            }
        }

        (Program { module, items }, self.diagnostics)
    }
}

pub fn parse_program(source: &str) -> (Program, Vec<Diagnostic>) {
    parse_program_with_limits(source, ProgramLimits::default())
}

/// Parse a complete source file with explicit resource and recovery limits.
/// These limits protect compiler resources; they do not restrict the language's
/// semantic type or ABI model.
pub fn parse_program_with_limits(
    source: &str,
    limits: ProgramLimits,
) -> (Program, Vec<Diagnostic>) {
    let (tokens, diagnostics) = Lexer::with_limits(source, limits.lexer).tokenize();
    parse_program_with_tokens(source, tokens, diagnostics, limits)
}

/// Parse tokens produced by the shared lossless source model without lexing the
/// source a second time.
pub(crate) fn parse_program_with_tokens(
    source: &str,
    tokens: Vec<Token>,
    mut diagnostics: Vec<Diagnostic>,
    limits: ProgramLimits,
) -> (Program, Vec<Diagnostic>) {
    let (tokens, layout_diagnostics) = apply_layout(source, tokens);
    diagnostics.extend(layout_diagnostics);
    if diagnostics.len() > limits.max_diagnostics {
        diagnostics.truncate(limits.max_diagnostics);
        if let Some(last) = diagnostics.last_mut() {
            last.code = Some("FRN0001".into());
            last.message = "Se omitieron diagnósticos adicionales por el límite configurado".into();
        }
    }

    let (program, mut diagnostics) =
        ProgramParser::new(source, tokens, diagnostics, limits).parse();
    let mut seen = HashSet::with_capacity(diagnostics.len());
    diagnostics.retain(|diagnostic| {
        seen.insert((
            diagnostic.message.clone(),
            diagnostic.span.start,
            diagnostic.span.end,
        ))
    });
    if diagnostics.len() > limits.max_diagnostics {
        diagnostics.truncate(limits.max_diagnostics);
        if let Some(last) = diagnostics.last_mut() {
            last.code = Some("FRN0001".into());
            last.message = "Se omitieron diagnósticos adicionales por el límite configurado".into();
        }
    }
    (program, diagnostics)
}

#[cfg(test)]
mod layout_tests {
    use super::apply_layout;
    use crate::lexer::{Lexer, TokenKind};

    #[test]
    fn layout_and_program_parser_support_lf_crlf_and_bare_cr() {
        use super::parse_program;

        let sources = [
            "principal:\n    let valor = 1\n",
            "principal:\r\n    let valor = 1\r\n",
            "principal:\r    let valor = 1\r",
            "principal:\r\n    let primero = 1\r    let segundo = 2\r\n",
        ];

        for source in sources {
            let (program, diagnostics) = parse_program(source);
            assert!(diagnostics.is_empty(), "source={source:?}: {diagnostics:#?}");
            assert_eq!(program.items.len(), 1);
        }
    }

    #[test]
    fn layout_tracks_blank_lines_in_one_forward_pass() {
        let source = "principal:\n\n    let primero = 1\n    let segundo = 2\n";
        let (tokens, lexical_errors) = Lexer::new(source).tokenize();
        assert!(lexical_errors.is_empty(), "{lexical_errors:#?}");
        let (tokens, layout_errors) = apply_layout(source, tokens);
        assert!(layout_errors.is_empty(), "{layout_errors:#?}");
        assert_eq!(
            tokens
                .iter()
                .filter(|t| matches!(t.kind, TokenKind::Indent))
                .count(),
            1
        );
        assert_eq!(
            tokens
                .iter()
                .filter(|t| matches!(t.kind, TokenKind::Dedent))
                .count(),
            1
        );
    }

    #[test]
    fn layout_rejects_indentation_on_first_code_line_after_blank_lines() {
        let source = "\n\n    principal:\n        decir(1)\n";
        let (tokens, lexical_errors) = Lexer::new(source).tokenize();
        assert!(lexical_errors.is_empty(), "{lexical_errors:#?}");

        let (tokens, layout_errors) = apply_layout(source, tokens);
        assert_eq!(layout_errors.len(), 1, "{layout_errors:#?}");
        assert!(layout_errors[0].message.contains("primer elemento"));

        // Recovery keeps the top-level declaration parseable.
        assert!(!matches!(
            tokens
                .iter()
                .find(|token| !matches!(token.kind, TokenKind::Newline))
                .map(|token| &token.kind),
            Some(TokenKind::Indent)
        ));
        assert!(tokens.iter().any(
            |token| matches!(token.kind, TokenKind::Identifier(ref name) if name == "principal")
        ));
    }

    #[test]
    fn layout_preserves_nested_indentation_transitions() {
        let source = "principal:\n    si verdadero:\n        let valor = 1\n    let final = 2\n";
        let (tokens, lexical_errors) = Lexer::new(source).tokenize();
        assert!(lexical_errors.is_empty(), "{lexical_errors:#?}");
        let (tokens, layout_errors) = apply_layout(source, tokens);
        assert!(layout_errors.is_empty(), "{layout_errors:#?}");
        assert_eq!(
            tokens
                .iter()
                .filter(|t| matches!(t.kind, TokenKind::Indent))
                .count(),
            2
        );
        assert_eq!(
            tokens
                .iter()
                .filter(|t| matches!(t.kind, TokenKind::Dedent))
                .count(),
            2
        );
    }
}

#[cfg(test)]
mod token_ownership_tests {
    use super::{Item, parse_program};

    #[test]
    fn moving_tokens_preserves_owned_names_and_ast_content() {
        let source = "funcion eco(valor: Entero64) -> Entero64:\n    retornar valor\n\nprincipal:\n    let resultado = eco(7)\n";
        let (program, diagnostics) = parse_program(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let Some(Item::Function(function)) = program.items.first() else {
            panic!("expected function declaration");
        };
        assert_eq!(function.name, "eco");
        assert_eq!(function.parameters[0].name, "valor");
    }
}

#[cfg(test)]
mod parser_recovery_tests {
    use super::{Item, parse_program};

    #[test]
    fn program_parser_uses_stable_code_when_diagnostics_are_truncated() {
        let limits = super::ProgramLimits {
            max_diagnostics: 1,
            ..super::ProgramLimits::default()
        };
        let source = "principal:\n    let =\n    let =\n    let =\n";
        let (_, diagnostics) = super::parse_program_with_limits(source, limits);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code.as_deref(), Some("PAR0099"));
    }

    #[test]
    fn program_limits_bound_block_depth_and_diagnostic_volume() {
        use super::{ProgramLimits, parse_program_with_limits};
        use crate::lexer::LexerLimits;

        let source = r#"principal:
    si verdadero:
        mientras verdadero:
            si falso:
                retornar
"#;
        let (program, diagnostics) = parse_program_with_limits(
            source,
            ProgramLimits {
                lexer: LexerLimits::default(),
                max_block_depth: 2,
                max_diagnostics: 2,
            },
        );
        assert!(diagnostics.len() <= 2);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| { diagnostic.message.contains("profundidad máxima") })
        );
        assert!(
            program
                .items
                .iter()
                .any(|item| matches!(item, Item::Principal(_)))
        );
    }

    #[test]
    fn statement_recovery_keeps_later_valid_lines_after_a_malformed_statement() {
        let source = "principal:\n    let =\n    let valido = 7\n";
        let (program, diagnostics) = parse_program(source);
        assert!(!diagnostics.is_empty());
        let Some(Item::Principal(block)) = program.items.first() else {
            panic!("principal block must survive statement recovery");
        };
        assert!(block.statements.iter().any(|statement| {
            matches!(
                statement,
                super::Statement::Let { name, .. } if name == "valido"
            )
        }));
    }

    #[test]
    fn truncated_program_prefixes_never_panic() {
        let source = r#"modulo demo

funcion calcular(x: Entero64) -> Entero64 necesita Fs falla IoError:
    requiere x >= 0
    garantiza resultado >= 0
    si x > 0:
        retornar x * 2
    sino:
        retornar 0

principal:
    let valor = calcular(4)
"#;
        for end in source
            .char_indices()
            .map(|(index, ch)| index + ch.len_utf8())
            .chain(std::iter::once(0))
        {
            let _ = parse_program(&source[..end]);
        }
    }

    #[test]
    fn malformed_return_expression_does_not_create_a_valid_return_node() {
        let (program, diagnostics) = parse_program("principal:\n    retornar (\n");
        assert!(!diagnostics.is_empty());
        let Some(Item::Principal(block)) = program.items.first() else {
            panic!("expected principal block");
        };
        assert!(block.statements.is_empty());
    }

    #[test]
    fn independent_statement_errors_are_reported_together() {
        let source = "principal:\n    let primero =\n    let segundo = 1 +\n    retornar (\n";
        let (_, diagnostics) = parse_program(source);
        assert!(diagnostics.len() >= 3, "{diagnostics:#?}");
    }
}
