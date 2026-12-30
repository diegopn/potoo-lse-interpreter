use std::collections::{HashMap, HashSet};

use super::editor_regions;
use super::model::{Expr, Stmt};
use super::syntax::{numbered_source_lines, parse_statement, split_statements};
use crate::catalog::keyword as kw;

/// A condition whose expression is a direct boolean literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstantCondition {
    pub value: bool,
    pub line: usize,
    pub column: usize,
}

fn find_literal(chars: &[char], start: usize, literal: &str) -> Option<usize> {
    let literal: Vec<_> = literal.chars().collect();
    (start..chars.len()).find(|&index| {
        chars
            .get(index..index + literal.len())
            .is_some_and(|candidate| {
                candidate
                    .iter()
                    .zip(&literal)
                    .all(|(a, b)| a.eq_ignore_ascii_case(b))
            })
    })
}

/// Inspect direct boolean conditions without evaluating the program.
pub fn constant_conditions(source: &str) -> Vec<ConstantCondition> {
    let mut result = Vec::new();
    for (index, raw) in source.lines().enumerate() {
        let line = index + 1;
        let Ok(mut numbered) = numbered_source_lines(raw) else {
            continue;
        };
        let Some(numbered) = numbered.pop() else {
            continue;
        };
        let Some(body_at) = raw.find(numbered.body.as_str()) else {
            continue;
        };
        let mut masked: Vec<_> = raw.chars().collect();
        if let Some(regions) = editor_regions(raw, &|| false) {
            for region in regions {
                for character in masked.get_mut(region.range).into_iter().flatten() {
                    *character = ' ';
                }
            }
        }
        let mut offset = 0;
        for part in split_statements(&numbered.body) {
            let Some(relative) = numbered.body[offset..].find(part) else {
                break;
            };
            let part_at = offset + relative;
            offset = part_at + part.len();
            let statement = part.trim();
            if statement.is_empty() {
                continue;
            }
            let trim_at = part.len() - part.trim_start().len();
            let start = raw[..body_at + part_at + trim_at].chars().count();
            let end = start + statement.chars().count();
            let mut strings = HashSet::new();
            let mut booleans = HashSet::new();
            let mut graphics = HashMap::new();
            let mut arrays = HashMap::new();
            let Ok(statement) = parse_statement(
                statement,
                line,
                &mut strings,
                &mut booleans,
                &mut graphics,
                &mut arrays,
            ) else {
                continue;
            };
            let (value, marker) = match statement {
                Stmt::If(Expr::Boolean(value), ..) => (value, kw::SI),
                Stmt::For {
                    condition: Some(Expr::Boolean(value)),
                    ..
                } => (value, kw::TANT_QUE),
                _ => continue,
            };
            let literal = if value { kw::VRAI } else { kw::FAUX };
            let Some(marker_at) = find_literal(&masked[..end], start, marker) else {
                continue;
            };
            if let Some(column) =
                find_literal(&masked[..end], marker_at + marker.chars().count(), literal)
            {
                result.push(ConstantCondition {
                    value,
                    line,
                    column: column + 1,
                });
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{ConstantCondition, constant_conditions};
    #[test]
    fn direct_conditions_are_distinguished_from_expressions_and_text() {
        let source = "10 SI .VRAI. ALORS X <- 1\n20 SI (.FAUX.) ALORS X <- 2\n30 SI X = .VRAI. ALORS X <- 3\n40 AFFICHER '.VRAI.'";
        assert_eq!(
            constant_conditions(source),
            vec![
                ConstantCondition {
                    value: true,
                    line: 1,
                    column: 7
                },
                ConstantCondition {
                    value: false,
                    line: 2,
                    column: 8
                },
            ]
        );
    }
}
