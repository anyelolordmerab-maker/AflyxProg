//! Canonical formatting for parsed Aflyx expressions.
//!
//! The expression formatter preserves the AST's operator tree, including
//! associativity, and emits deterministic whitespace and string escapes.
//! Program-level formatting remains a separate acceptance gate.

use std::fmt::Write as _;

use crate::parser::Expr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatLimits {
    pub max_depth: usize,
    pub max_output_bytes: usize,
}

impl Default for FormatLimits {
    fn default() -> Self {
        Self {
            max_depth: 256,
            max_output_bytes: 1_048_576,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatError {
    NestingLimit,
    OutputLimit,
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NestingLimit => formatter.write_str("expression formatting depth limit exceeded"),
            Self::OutputLimit => formatter.write_str("formatted expression exceeds output limit"),
        }
    }
}

impl std::error::Error for FormatError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

fn precedence(expression: &Expr) -> u8 {
    match expression {
        Expr::Binary { operator, .. } => match operator.as_str() {
            "o" => 1,
            "y" => 2,
            "|" => 3,
            "^" => 4,
            "&" => 5,
            "==" | "!=" => 6,
            "<" | "<=" | ">" | ">=" => 7,
            "<<" | ">>" => 8,
            "+" | "-" => 9,
            "*" | "/" | "//" | "%" => 10,
            "**" => 11,
            _ => 0,
        },
        Expr::Unary { .. } => 11,
        Expr::Call { .. } => 12,
        Expr::Number(..) | Expr::String(..) | Expr::Bool(..) | Expr::Name(..) => 13,
    }
}

fn needs_parentheses(
    expression: &Expr,
    parent_precedence: u8,
    parent_operator: &str,
    side: Side,
) -> bool {
    let own_precedence = precedence(expression);
    own_precedence < parent_precedence
        || (own_precedence == parent_precedence
            && ((parent_operator == "**" && side == Side::Left)
                || (parent_operator != "**"
                    && parent_operator != "unary"
                    && side == Side::Right)))
}

fn quote_string(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for character in value.chars() {
        match character {
            '\0' => output.push_str("\\0"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            character if character.is_control() => {
                let _ = write!(output, "\\u{{{:x}}}", character as u32);
            }
            character => output.push(character),
        }
    }
    output.push('"');
    output
}

fn render(
    expression: &Expr,
    parent: Option<(u8, &'static str, Side)>,
    depth: usize,
    limits: FormatLimits,
) -> Result<String, FormatError> {
    if depth > limits.max_depth {
        return Err(FormatError::NestingLimit);
    }

    let output = match expression {
        Expr::Number(value, _) => value.clone(),
        Expr::String(value, _) => quote_string(value),
        Expr::Bool(true, _) => "verdadero".to_owned(),
        Expr::Bool(false, _) => "falso".to_owned(),
        Expr::Name(name, _) => name.clone(),
        Expr::Call {
            callee, arguments, ..
        } => {
            let callee = render(callee, Some((12, "", Side::Left)), depth + 1, limits)?;
            let arguments = arguments
                .iter()
                .map(|argument| render(argument, None, depth + 1, limits))
                .collect::<Result<Vec<_>, _>>()?
                .join(", ");
            format!("{callee}({arguments})")
        }
        Expr::Unary {
            operator, operand, ..
        } => {
            let operand = render(
                operand,
                Some((11, "unary", Side::Right)),
                depth + 1,
                limits,
            )?;
            match operator.as_str() {
                "!" => format!("no {operand}"),
                "-" => format!("-{operand}"),
                other => format!("{other}{operand}"),
            }
        }
        Expr::Binary {
            left,
            operator,
            right,
            ..
        } => {
            let own_precedence = precedence(expression);
            let left = render(
                left,
                Some((own_precedence, operator, Side::Left)),
                depth + 1,
                limits,
            )?;
            let right = render(
                right,
                Some((own_precedence, operator, Side::Right)),
                depth + 1,
                limits,
            )?;
            format!("{left} {operator} {right}")
        }
    };

    let output = if let Some((parent_precedence, parent_operator, side)) = parent
        && needs_parentheses(expression, parent_precedence, parent_operator, side)
    {
        format!("({output})")
    } else {
        output
    };
    if output.len() > limits.max_output_bytes {
        return Err(FormatError::OutputLimit);
    }
    Ok(output)
}

/// Format an expression using Aflyx's canonical spacing and parenthesization.
pub fn format_expression(expression: &Expr) -> Result<String, FormatError> {
    format_expression_with_limits(expression, FormatLimits::default())
}

/// Format an expression with explicit recursion and output budgets.
pub fn format_expression_with_limits(
    expression: &Expr,
    limits: FormatLimits,
) -> Result<String, FormatError> {
    let output = render(expression, None, 0, limits)?;
    if output.len() > limits.max_output_bytes {
        return Err(FormatError::OutputLimit);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::{FormatError, FormatLimits, format_expression, format_expression_with_limits};
    use crate::parser::parse_expression;

    fn shape(expression: &crate::parser::Expr) -> String {
        use crate::parser::Expr;
        match expression {
            Expr::Number(value, _) => format!("number:{value}"),
            Expr::String(value, _) => format!("string:{value:?}"),
            Expr::Bool(value, _) => format!("bool:{value}"),
            Expr::Name(name, _) => format!("name:{name}"),
            Expr::Call {
                callee, arguments, ..
            } => format!(
                "call:{}({})",
                shape(callee),
                arguments.iter().map(shape).collect::<Vec<_>>().join(",")
            ),
            Expr::Unary {
                operator, operand, ..
            } => format!("unary:{operator}({})", shape(operand)),
            Expr::Binary {
                left,
                operator,
                right,
                ..
            } => format!(
                "binary:{operator}({},{})",
                shape(left),
                shape(right)
            ),
        }
    }

    fn assert_idempotent(source: &str) {
        let (first, diagnostics) = parse_expression(source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let first = first.expect("valid expression");
        let formatted = format_expression(&first).unwrap();

        let (second, diagnostics) = parse_expression(&formatted);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let second = second.expect("formatted expression parses");
        assert_eq!(shape(&first), shape(&second), "formatter changed expression tree");
        assert_eq!(format_expression(&second).unwrap(), formatted);
    }

    #[test]
    fn formatting_is_idempotent_for_precedence_and_associativity() {
        for source in [
            "a+(b-c)",
            "(a**b)**c",
            "a**b**c",
            "a+(b*c)",
            "no (a y b)",
            "f(a+1, g(b))",
            "a << (b + 1)",
            "-a**b",
            "(-a)**b",
            "a**-b",
            "no a**b",
        ] {
            assert_idempotent(source);
        }
    }

    #[test]
    fn formatting_preserves_string_values_with_canonical_escapes() {
        assert_idempotent(r#""línea\n\t\\""#);
        let (expression, diagnostics) = parse_expression(r#""a\0b""#);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let formatted = format_expression(&expression.unwrap()).unwrap();
        assert_eq!(formatted, r#""a\0b""#);
    }

    #[test]
    fn formatting_obeys_depth_and_output_limits() {
        let (expression, diagnostics) = parse_expression("f(a)");
        assert!(diagnostics.is_empty());
        let expression = expression.unwrap();
        assert_eq!(
            format_expression_with_limits(
                &expression,
                FormatLimits {
                    max_depth: 0,
                    max_output_bytes: 100,
                },
            ),
            Err(FormatError::NestingLimit)
        );
        assert_eq!(
            format_expression_with_limits(
                &expression,
                FormatLimits {
                    max_depth: 8,
                    max_output_bytes: 2,
                },
            ),
            Err(FormatError::OutputLimit)
        );
    }
}
