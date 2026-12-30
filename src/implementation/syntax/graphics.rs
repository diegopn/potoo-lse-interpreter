use super::*;
use crate::catalog::keyword as kw;

pub(super) fn parse_graphic_command(
    source: &str,
    line: usize,
) -> Result<Option<(String, Vec<Expr>)>, Vec<Diagnostic>> {
    let Some((name, rest)) = source.trim().split_once(char::is_whitespace) else {
        return Ok(None);
    };
    let expected = match name.to_ascii_uppercase().as_str() {
        kw::TRACE => 1,
        kw::INSERER => 2,
        kw::CADRER => 5,
        kw::TRANSFERER => 2,
        kw::MARGER => 5,
        kw::ALLUMER | kw::ETEINDRE | kw::NETTOYER => 1,
        kw::CIBLE => 2,
        _ => return Ok(None),
    };
    let parts = split_commas(rest.trim());
    if parts.len() != expected {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: format!("{name} attend {expected} paramètre(s)"),
        }]);
    }
    if name.eq_ignore_ascii_case(kw::CIBLE) {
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
