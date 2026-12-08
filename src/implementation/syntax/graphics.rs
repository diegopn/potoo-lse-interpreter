use super::*;

pub(super) fn parse_graphic_command(
    source: &str,
    line: usize,
) -> Result<Option<(String, Vec<Expr>)>, Vec<Diagnostic>> {
    let Some((name, rest)) = source.trim().split_once(char::is_whitespace) else {
        return Ok(None);
    };
    let expected = match name.to_ascii_uppercase().as_str() {
        "TRACE" => 1,
        "INSERER" => 2,
        "CADRER" => 5,
        "TRANSFERER" => 2,
        "MARGER" => 5,
        "ALLUMER" | "ETEINDRE" | "NETTOYER" => 1,
        "CIBLE" => 2,
        _ => return Ok(None),
    };
    let parts = split_commas(rest.trim());
    if parts.len() != expected {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: format!("{name} attend {expected} paramètre(s)"),
        }]);
    }
    if name.eq_ignore_ascii_case("CIBLE") {
        let identifiers = parts
            .into_iter()
            .map(str::trim)
            .map(|identifier| {
                if valid_identifier(identifier) {
                    Ok(Expr::Text(identifier.to_ascii_lowercase()))
                } else {
                    Err(Diagnostic {
                        span: Span { line, column: 1 },
                        message: format!("identificateur attendu dans CIBLE: `{identifier}`"),
                    })
                }
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|diagnostic| vec![diagnostic])?;
        return Ok(Some((name.to_ascii_uppercase(), identifiers)));
    }
    let arguments = parts
        .into_iter()
        .map(|part| ExprParser::parse(part.trim(), line))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|diagnostic| vec![diagnostic])?;
    Ok(Some((name.to_ascii_uppercase(), arguments)))
}
