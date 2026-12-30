use super::*;
use crate::catalog::keyword as kw;

pub(super) fn parse_array_declaration(
    source: &str,
    line: usize,
    strings: &HashSet<String>,
    booleans: &HashSet<String>,
    graphics: &HashMap<String, GraphicType>,
    arrays: &mut HashMap<String, VariableKind>,
) -> Result<Stmt, Vec<Diagnostic>> {
    let mut rest = source[kw::TABLEAU.len()..].trim_start();
    let upper = rest.to_ascii_uppercase();
    let (kind, length) = if upper.starts_with(kw::CHAINE)
        && upper[kw::CHAINE.len()..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
    {
        (VariableKind::Text, kw::CHAINE.len())
    } else if upper.starts_with(kw::BOOLEEN)
        && upper[kw::BOOLEEN.len()..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
    {
        (VariableKind::Boolean, kw::BOOLEEN.len())
    } else if upper.starts_with(kw::FORME)
        && upper[kw::FORME.len()..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
    {
        (VariableKind::Graphic, kw::FORME.len())
    } else {
        (VariableKind::Real, 0)
    };
    rest = rest[length..].trim();
    let mut declarations = Vec::new();
    for part in split_commas(rest) {
        let part = part.trim();
        let Some(open) = part.find('[') else {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: "each TABLEAU name requires one or more dimensions".into(),
            }]);
        };
        if !part.ends_with(']') || part[open + 1..part.len() - 1].contains('[') {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: "malformed TABLEAU dimensions".into(),
            }]);
        }
        let name = part[..open].trim();
        if !valid_identifier(name) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: format!("identificateur de tableau invalide `{name}`"),
            }]);
        }
        let key = name.to_ascii_lowercase();
        if strings.contains(&key)
            || booleans.contains(&key)
            || graphics.contains_key(&key)
            || arrays.contains_key(&key)
        {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: format!("`{name}` est déjà déclaré"),
            }]);
        }
        let dimension_sources = split_commas(&part[open + 1..part.len() - 1]);
        if dimension_sources.is_empty() || dimension_sources.len() > 7 {
            return Err(vec![Diagnostic {
                span: Span {
                    line,
                    column: open + 2,
                },
                message: "a LSE table must have between one and seven dimensions".into(),
            }]);
        }
        let mut dimensions = Vec::new();
        for dimension in dimension_sources {
            dimensions
                .push(ExprParser::parse(dimension.trim(), line).map_err(|error| vec![error])?);
        }
        arrays.insert(key, kind);
        declarations.push(ArrayDeclaration {
            name: name.to_owned(),
            kind,
            dimensions,
        });
    }
    if declarations.is_empty() {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: "TABLEAU requires at least one declared name".into(),
        }]);
    }
    Ok(Stmt::ArrayDeclaration(declarations))
}
