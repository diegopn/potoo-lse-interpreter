use super::*;
use crate::catalog::keyword as kw;

pub(super) fn parse_for_statement(source: &str, line: usize) -> Result<Stmt, Vec<Diagnostic>> {
    let rest = source[kw::trailing::FAIRE.len()..].trim();
    let Some((target, header)) = rest.split_once(char::is_whitespace) else {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: "étiquette attendue après FAIRE".into(),
        }]);
    };
    let end_label = target.trim().parse().map_err(|_| {
        vec![Diagnostic {
            span: Span { line, column: 7 },
            message: "étiquette numérique attendue après FAIRE".into(),
        }]
    })?;
    if !(1..=32_767).contains(&end_label) {
        return Err(vec![Diagnostic {
            span: Span { line, column: 7 },
            message: "le numéro de ligne doit être compris entre 1 et 32767".into(),
        }]);
    }
    let header = header.trim();
    if !header.to_ascii_uppercase().starts_with(kw::trailing::POUR) {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: "POUR attendu dans l'instruction FAIRE".into(),
        }]);
    }
    let header = header[kw::trailing::POUR.len()..].trim();
    let Some(arrow) = for_assignment_position(header) else {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: "affectation de variable attendue après POUR".into(),
        }]);
    };
    let variable = header[..arrow].trim();
    if !valid_identifier(variable) {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: "variable de boucle invalide".into(),
        }]);
    }
    let after_assignment = if header[arrow..].starts_with('←') {
        &header[arrow + '←'.len_utf8()..]
    } else if header[arrow..].starts_with("<-") {
        &header[arrow + 2..]
    } else {
        &header[arrow + 1..]
    }
    .trim();
    let upper_after = after_assignment.to_ascii_uppercase();
    let pas_at = upper_after.find(kw::surrounded::PAS);
    let (start_text, step_expression, clause_source, clause_is_until) =
        if let Some(step_at) = pas_at {
            let clause = &after_assignment[step_at + kw::surrounded::PAS.len()..];
            let (clause_at, clause_len, is_until) = find_loop_clause(clause).ok_or_else(|| {
                vec![Diagnostic {
                    span: Span { line, column: 1 },
                    message: "JUSQUA ou TANT QUE attendu après le pas".into(),
                }]
            })?;
            (
                &after_assignment[..step_at],
                ExprParser::parse(clause[..clause_at].trim(), line).map_err(|error| vec![error])?,
                &clause[clause_at + clause_len..],
                is_until,
            )
        } else {
            let (clause_at, clause_len, is_until) =
                find_loop_clause(after_assignment).ok_or_else(|| {
                    vec![Diagnostic {
                        span: Span { line, column: 1 },
                        message: "JUSQUA ou TANT QUE attendu après POUR".into(),
                    }]
                })?;
            (
                &after_assignment[..clause_at],
                Expr::Real(1.0),
                &after_assignment[clause_at + clause_len..],
                is_until,
            )
        };
    let start = ExprParser::parse(start_text.trim(), line).map_err(|error| vec![error])?;
    let (limit, condition) = if clause_is_until {
        (
            Some(ExprParser::parse(clause_source.trim(), line).map_err(|error| vec![error])?),
            None,
        )
    } else {
        (
            None,
            Some(ExprParser::parse(clause_source.trim(), line).map_err(|error| vec![error])?),
        )
    };
    Ok(Stmt::For {
        end_label,
        variable: variable.to_owned(),
        start,
        step: step_expression,
        limit,
        condition,
    })
}

fn find_loop_clause(source: &str) -> Option<(usize, usize, bool)> {
    let upper = source.to_ascii_uppercase();
    let until = upper
        .find(kw::surrounded::JUSQUA)
        .map(|index| (index, kw::surrounded::JUSQUA.len(), true));
    let while_clause = upper
        .find(kw::surrounded::TANT_QUE)
        .map(|index| (index, kw::surrounded::TANT_QUE.len(), false));
    match (until, while_clause) {
        (Some(until), Some(while_clause)) => Some(if until.0 <= while_clause.0 {
            until
        } else {
            while_clause
        }),
        (Some(clause), None) | (None, Some(clause)) => Some(clause),
        (None, None) => None,
    }
}

pub(super) fn valid_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && name.len() <= 5
        && characters.all(|character| character.is_ascii_alphanumeric())
}

fn for_assignment_position(source: &str) -> Option<usize> {
    assignment_position(source).map(|(position, _)| position)
}
