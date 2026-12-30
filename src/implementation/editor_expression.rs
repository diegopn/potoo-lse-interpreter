use std::collections::{HashMap, HashSet};

use super::model::{FormatOperation, Stmt};
use super::syntax::{
    assignment_position, find_format_end, numbered_source_lines, parse_statement, split_statements,
    strip_outer_parentheses,
};
use crate::catalog::keyword as kw;

/// Original source text for a recognized instruction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorExpression {
    pub text: Option<String>,
    pub target: Option<String>,
    /// Byte range of the first integer literal in `text`, excluding any sign.
    pub integer_range: Option<std::ops::Range<usize>>,
}

fn integer_range(text: &str) -> Option<std::ops::Range<usize>> {
    let offsets: Vec<_> = text
        .char_indices()
        .map(|(byte, _)| byte)
        .chain(std::iter::once(text.len()))
        .collect();
    let tokens = super::syntax::lex(text, 1).ok()?.into_iter().map(|token| {
        (
            token.column,
            matches!(token.kind, super::model::Tk::Real(_)),
        )
    });
    for (column, is_number) in tokens {
        if !is_number {
            continue;
        }
        let start = *offsets.get(column.checked_sub(1)?)?;
        let end = start
            + text
                .as_bytes()
                .get(start..)?
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
        if end == start || text.as_bytes().get(end) == Some(&b'.') {
            continue;
        }
        return Some(start..end);
    }
    None
}

fn nonempty(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn without_format(text: &str) -> Option<&str> {
    let text = text.trim();
    if text.starts_with('[') {
        Some(text.get(find_format_end(text)? + 1..)?.trim())
    } else {
        Some(text)
    }
}

fn parsed_statement_at(source: &str, line: usize, column: usize) -> Option<(String, Stmt)> {
    if column == 0 {
        return None;
    }
    let raw = source.lines().nth(line.checked_sub(1)?)?;
    let numbered = numbered_source_lines(raw).ok()?.pop()?;
    let body_at = raw.find(numbered.body.as_str())?;
    let mut offset = 0;
    for part in split_statements(&numbered.body) {
        let relative = numbered.body[offset..].find(part)?;
        let part_at = offset + relative;
        offset = part_at + part.len();
        let statement = part.trim();
        if statement.is_empty() {
            continue;
        }
        let trim_at = part.len() - part.trim_start().len();
        let start = raw[..body_at + part_at + trim_at].chars().count() + 1;
        let end = start + statement.chars().count();
        if column >= end {
            continue;
        }
        let mut strings = HashSet::new();
        let mut booleans = HashSet::new();
        let mut graphics = HashMap::new();
        let mut arrays = HashMap::new();
        let parsed = parse_statement(
            statement,
            line,
            &mut strings,
            &mut booleans,
            &mut graphics,
            &mut arrays,
        )
        .ok()?;
        return Some((statement.to_owned(), parsed));
    }
    None
}

/// Return whether output ends the line automatically. Return None when a format
/// can explicitly move the cursor, since a simple line-ending explanation is incomplete.
pub fn editor_output_line_break(source: &str, line: usize, column: usize) -> Option<bool> {
    match parsed_statement_at(source, line, column)?.1 {
        Stmt::Display {
            formats,
            implicit_newline,
            ..
        } if !formats.iter().any(|format| match &format.operation {
            FormatOperation::Newline
            | FormatOperation::CarriageReturn
            | FormatOperation::LineFeed => true,
            FormatOperation::Literal(text) => text.contains(['\n', '\r']),
            _ => false,
        }) =>
        {
            Some(implicit_newline)
        }
        _ => None,
    }
}

/// Return original source text at a one-based statement position.
pub fn editor_expression(source: &str, line: usize, column: usize) -> Option<EditorExpression> {
    let (statement, parsed) = parsed_statement_at(source, line, column)?;
    let statement = statement.as_str();
    let mut result = EditorExpression::default();
    match parsed {
        Stmt::Assign(..) | Stmt::ArrayAssign(..) => {
            let (at, length) = assignment_position(statement)?;
            result.target = nonempty(&statement[..at]);
            result.text = nonempty(&statement[at + length..]);
        }
        Stmt::If(..) => {
            let at = statement.to_ascii_uppercase().find(kw::surrounded::ALORS)?;
            result.text = nonempty(strip_outer_parentheses(&statement[kw::SI.len()..at]));
        }
        Stmt::For {
            condition: Some(_), ..
        } => {
            let at = statement
                .to_ascii_uppercase()
                .find(kw::surrounded::TANT_QUE)?;
            result.text = nonempty(&statement[at + kw::surrounded::TANT_QUE.len()..]);
        }
        Stmt::Read { .. } => {
            result.target = nonempty(without_format(&statement[kw::LIRE.len()..])?)
        }
        Stmt::Display { .. } => {
            result.text = nonempty(without_format(&statement[kw::AFFICHER.len()..])?)
        }
        Stmt::Return(Some(_)) => result.text = nonempty(&statement[kw::RESULTAT.len()..]),
        _ => return None,
    }
    result.integer_range = result.text.as_deref().and_then(integer_range);
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::{EditorExpression, editor_expression};

    #[test]
    fn source_fragments_follow_numbered_and_formatted_instructions() {
        let source = "10 T[1, 2] <- FOO('a,b', 3)\n20 SI (X > 0) ALORS X <- 1\n30 AFFICHER [2U] X, T[1,2]\n40 LIRE [X] X\n50 RESULTAT X + 1";
        assert_eq!(
            editor_expression(source, 1, 1),
            Some(EditorExpression {
                target: Some("T[1, 2]".into()),
                integer_range: Some(11..12),
                text: Some("FOO('a,b', 3)".into()),
            })
        );
        assert_eq!(
            editor_expression(source, 2, 1).unwrap().text.as_deref(),
            Some("X > 0")
        );
        assert_eq!(
            editor_expression(source, 3, 1).unwrap().text.as_deref(),
            Some("X, T[1,2]")
        );
        assert_eq!(
            editor_expression(source, 4, 1).unwrap().target.as_deref(),
            Some("X")
        );
        assert_eq!(
            editor_expression(source, 5, 1).unwrap().text.as_deref(),
            Some("X + 1")
        );
    }
}

#[cfg(test)]
mod integer_range_tests {
    use super::integer_range;
    #[test]
    fn skips_strings_and_reals_and_excludes_the_sign() {
        let text = "'é42' + 3.5 + (-12) + 7";
        let start = text.find("12").unwrap();
        assert_eq!(integer_range(text), Some(start..start + 2));
        assert_eq!(integer_range("'12' + 3.0"), None);
    }
}
