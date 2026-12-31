use super::*;
use crate::catalog::keyword as kw;

mod inspection;
pub(in crate::implementation) use inspection::inspect_line;
pub use inspection::{SourceConstruct, SourceLineInfo, SourceSymbol, inspect_source};

#[derive(Clone, Debug)]
pub(in crate::implementation) struct RawProgramLine {
    label: i64,
    source_line: usize,
    pub(in crate::implementation) body_column: usize,
    pub(in crate::implementation) body: String,
}

impl RawProgramLine {
    fn column_of(&self, part: &str) -> usize {
        let offset = part.as_ptr() as usize - self.body.as_ptr() as usize;
        self.body_column + self.body[..offset].chars().count()
    }
}

#[derive(Clone, Debug)]
struct ProcedureHeader {
    name: String,
    parameters: Vec<String>,
    by_value: HashSet<String>,
    procedure_parameters: HashSet<String>,
    locals: HashSet<String>,
}

// Comments are recognized before parsing numbered instructions.
pub(in crate::implementation) fn comment_start(raw: &str) -> Option<usize> {
    let text = trim_source_line(raw);
    let star = text.find('*')?;
    let before = &text[..star];
    let comment = before.trim().is_empty()
        || before.trim().parse::<i64>().is_ok()
        || before.strip_prefix('?').is_some_and(|prefix| {
            prefix.ends_with(char::is_whitespace)
                && prefix
                    .trim()
                    .parse::<i64>()
                    .is_ok_and(|label| (1..=32_767).contains(&label))
        });
    comment.then(|| raw.find('*').expect("star exists"))
}

pub(in crate::implementation) fn numbered_source_lines(
    source: &str,
) -> Result<Vec<RawProgramLine>, Vec<Diagnostic>> {
    let mut lines = Vec::new();
    for (index, raw) in source.lines().enumerate() {
        let source_line = index + 1;
        let mut text = trim_source_line(raw);
        if text.is_empty() || comment_start(raw).is_some() {
            continue;
        }
        if let Some(rest) = text.strip_prefix('?') {
            text = rest.trim();
        }
        let (prefix, body) = text
            .split_once(char::is_whitespace)
            .map_or((text, ""), |(prefix, rest)| (prefix, rest.trim()));
        let label = prefix.parse::<i64>().map_err(|_| {
            vec![Diagnostic {
                span: Span {
                    line: source_line,
                    column: 1,
                },
                message: "un numéro de ligne est requis avant chaque instruction".into(),
            }]
        })?;
        if !(1..=32_767).contains(&label) {
            return Err(vec![Diagnostic {
                span: Span {
                    line: source_line,
                    column: 1,
                },
                message: "le numéro de ligne doit être compris entre 1 et 32767".into(),
            }]);
        }
        if body.starts_with('*') {
            continue;
        }
        lines.push(RawProgramLine {
            label,
            source_line,
            body_column: if body.is_empty() {
                raw.chars().count() + 1
            } else {
                raw[..body.as_ptr() as usize - raw.as_ptr() as usize]
                    .chars()
                    .count()
                    + 1
            },
            body: body.to_owned(),
        });
    }
    Ok(lines)
}

fn trim_source_line(source: &str) -> &str {
    let bytes = source.as_bytes();
    let has_ascii_whitespace_at_edge = bytes.first().is_some_and(|byte| byte.is_ascii_whitespace())
        || bytes.last().is_some_and(|byte| byte.is_ascii_whitespace());

    if has_ascii_whitespace_at_edge {
        source.trim_ascii().trim()
    } else {
        source.trim()
    }
}

#[cfg(test)]
mod whitespace_tests {
    use super::trim_source_line;

    #[test]
    fn line_trimming_matches_unicode_whitespace_semantics() {
        for source in [
            " 10 AFFICHER 1 \r\n",
            "\u{2003}10 AFFICHER 1\u{00a0}",
            " \u{2003}10 AFFICHER 1\u{00a0}\t",
            "\u{2003} \t",
        ] {
            assert_eq!(trim_source_line(source), source.trim());
        }
    }
}

pub(in crate::implementation) fn is_procedure_header(source: &str) -> bool {
    let source = source.trim_start();
    source
        .get(..9)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(kw::PROCEDURE))
        && source
            .get(9..)
            .and_then(|suffix| suffix.chars().next())
            .is_some_and(char::is_whitespace)
}

fn parse_procedure_header(source: &str, line: usize) -> Result<ProcedureHeader, Vec<Diagnostic>> {
    let mut rest = source.trim()[kw::PROCEDURE.len()..].trim_start();
    let Some(rest_after_ampersand) = rest.strip_prefix('&') else {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: "un nom de procédure précédé de & est attendu".into(),
        }]);
    };
    rest = rest_after_ampersand;
    let Some(open) = rest.find('(') else {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: "une liste de paramètres entre parenthèses est attendue".into(),
        }]);
    };
    let name = rest[..open].trim();
    if !valid_identifier(name) {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: format!("identificateur de procédure invalide `{name}`"),
        }]);
    }
    let Some(close) = rest[open + 1..].find(')').map(|index| open + 1 + index) else {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: ") attendu dans la déclaration de procédure".into(),
        }]);
    };
    let mut parameters = Vec::new();
    let mut procedure_parameters = HashSet::new();
    for parameter in split_commas(&rest[open + 1..close]) {
        let parameter = parameter.trim();
        if parameter.is_empty() {
            continue;
        }
        let is_procedure = parameter.starts_with('&');
        let name = parameter.trim_start_matches('&').trim();
        if !valid_identifier(name) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: format!("paramètre de procédure invalide `{parameter}`"),
            }]);
        }
        let key = name.to_ascii_lowercase();
        if parameters.contains(&key) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: format!("paramètre `{name}` déclaré plusieurs fois"),
            }]);
        }
        if is_procedure {
            procedure_parameters.insert(key.clone());
        }
        parameters.push(key);
    }
    let trailing = rest[close + 1..].trim();
    let mut locals = HashSet::new();
    if !trailing.is_empty() {
        let Some(local_list) = trailing
            .get(..5)
            .filter(|prefix| prefix.eq_ignore_ascii_case(kw::LOCAL))
            .and_then(|_| trailing.get(5..))
            .filter(|suffix| suffix.starts_with(char::is_whitespace))
        else {
            return Err(vec![Diagnostic {
                span: Span {
                    line,
                    column: close + 2,
                },
                message: "seule une liste LOCAL est admise après les paramètres".into(),
            }]);
        };
        for local in split_commas(local_list) {
            let local = local.trim();
            if local.is_empty() {
                continue;
            }
            if !valid_identifier(local) {
                return Err(vec![Diagnostic {
                    span: Span {
                        line,
                        column: close + 2,
                    },
                    message: format!("identificateur local invalide `{local}`"),
                }]);
            }
            locals.insert(local.to_ascii_lowercase());
        }
    }
    let by_value = parameters
        .iter()
        .filter(|parameter| locals.contains(*parameter))
        .cloned()
        .collect();
    locals.extend(parameters.iter().cloned());
    Ok(ProcedureHeader {
        name: name.to_ascii_lowercase(),
        parameters,
        by_value,
        procedure_parameters,
        locals,
    })
}

fn label_map(lines: &[ProgramLine]) -> Result<HashMap<i64, usize>, Vec<Diagnostic>> {
    let mut labels = HashMap::new();
    for (index, line) in lines.iter().enumerate() {
        if labels.insert(line.label, index).is_some() {
            return Err(vec![Diagnostic {
                span: Span {
                    line: line.source_line,
                    column: 1,
                },
                message: format!("étiquette {} déclarée deux fois", line.label),
            }]);
        }
    }
    Ok(labels)
}

fn parse_procedures(
    raw_lines: &[RawProgramLine],
) -> Result<(HashMap<String, Procedure>, HashSet<usize>), Vec<Diagnostic>> {
    let mut procedures = HashMap::new();
    let mut definition_lines = HashSet::new();
    let mut index = 0;
    while index < raw_lines.len() {
        if !is_procedure_header(&raw_lines[index].body) {
            index += 1;
            continue;
        }
        let header_line = &raw_lines[index];
        let header = parse_procedure_header(&header_line.body, header_line.source_line)?;
        if procedures.contains_key(&header.name) {
            return Err(vec![Diagnostic {
                span: Span {
                    line: header_line.source_line,
                    column: 1,
                },
                message: format!("procédure `&{}` déclarée deux fois", header.name),
            }]);
        }
        definition_lines.insert(header_line.source_line);
        index += 1;
        let mut body = Vec::new();
        while index < raw_lines.len() && !is_procedure_header(&raw_lines[index].body) {
            let line = raw_lines[index].clone();
            definition_lines.insert(line.source_line);
            let ends_procedure = line.body.trim().eq_ignore_ascii_case(kw::RETOUR);
            body.push(line);
            index += 1;
            if ends_procedure {
                break;
            }
        }
        let mut strings = HashSet::new();
        let mut booleans = HashSet::new();
        let mut graphics = HashMap::new();
        let mut arrays = HashMap::new();
        let mut lines = Vec::new();
        for raw in body {
            let mut statements = Vec::new();
            for part in split_statements(&raw.body) {
                if part.trim().is_empty() {
                    continue;
                }
                statements.push(parse_located_statement(
                    part.trim(),
                    raw.source_line,
                    raw.column_of(part.trim()),
                    &mut strings,
                    &mut booleans,
                    &mut graphics,
                    &mut arrays,
                )?);
            }
            lines.push(ProgramLine {
                label: raw.label,
                source_line: raw.source_line,
                statements,
            });
        }
        lines.sort_by_key(|line| line.label);
        let labels = label_map(&lines)?;
        let mut locals = header.locals;
        locals.extend(strings.iter().cloned());
        locals.extend(booleans.iter().cloned());
        locals.extend(graphics.keys().cloned());
        locals.extend(arrays.keys().cloned());
        procedures.insert(
            header.name.clone(),
            Procedure {
                name: header.name,
                external_source: None,
                parameters: header.parameters,
                by_value: header.by_value,
                procedure_parameters: header.procedure_parameters,
                locals,
                string_variables: strings,
                boolean_variables: booleans,
                graphic_variables: graphics,
                array_variables: arrays,
                lines,
                labels,
            },
        );
    }
    Ok((procedures, definition_lines))
}

pub fn parse(source: &str) -> Result<Program, Vec<Diagnostic>> {
    let raw_lines = numbered_source_lines(source)?;
    let (procedures, definition_lines) = parse_procedures(&raw_lines)?;
    let mut lines = Vec::new();
    let mut strings = HashSet::new();
    let mut booleans = HashSet::new();
    let mut graphics = HashMap::new();
    let mut arrays = HashMap::new();
    for raw in raw_lines {
        if definition_lines.contains(&raw.source_line) {
            continue;
        }
        let mut statements = Vec::new();
        for part in split_statements(&raw.body) {
            if part.trim().is_empty() {
                continue;
            }
            let statement = parse_located_statement(
                part.trim(),
                raw.source_line,
                raw.column_of(part.trim()),
                &mut strings,
                &mut booleans,
                &mut graphics,
                &mut arrays,
            )?;
            statements.push(statement);
        }
        lines.push(ProgramLine {
            label: raw.label,
            source_line: raw.source_line,
            statements,
        });
    }
    lines.sort_by_key(|line| line.label);
    let labels = label_map(&lines)?;
    if lines.is_empty() {
        return Err(vec![Diagnostic {
            span: Span::default(),
            message: "programme LSE vide".into(),
        }]);
    }
    Ok(Program {
        lines,
        string_variables: strings,
        boolean_variables: booleans,
        graphic_variables: graphics,
        array_variables: arrays,
        procedures: procedures
            .into_iter()
            .map(|(name, procedure)| (name, Arc::new(procedure)))
            .collect(),
        labels,
    })
}

pub(super) fn parse_procedure_definitions(
    source: &str,
) -> Result<HashMap<String, Procedure>, Vec<Diagnostic>> {
    let raw_lines = numbered_source_lines(source)?;
    parse_procedures(&raw_lines).map(|(procedures, _)| procedures)
}

pub(in crate::implementation) fn split_statements(source: &str) -> Vec<&str> {
    let (mut parts, mut start, mut depth, mut blocks, mut quote) =
        (Vec::new(), 0_usize, 0_i32, 0_i32, false);
    let b = source.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as char;
        if c == '\'' {
            if quote && b.get(i + 1) == Some(&(b'\'')) {
                i += 2;
                continue;
            }
            quote = !quote;
        } else if !quote {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                ';' if depth == 0 => {
                    if blocks == 0 {
                        parts.push(&source[start..i]);
                        start = i + 1;
                    }
                }
                _ if depth == 0 && c.is_ascii_alphabetic() => {
                    let token_start = i;
                    while i < b.len() && (b[i] as char).is_ascii_alphanumeric() {
                        i += 1;
                    }
                    let token = &source[token_start..i];
                    if token.eq_ignore_ascii_case(kw::DEBUT) {
                        blocks += 1;
                    } else if token.eq_ignore_ascii_case(kw::FIN) {
                        blocks -= 1;
                    }
                    continue;
                }
                _ => {}
            }
        }
        i += 1;
    }
    parts.push(&source[start..]);
    parts
}

pub(super) fn matching_block_end(source: &str, after_open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 1_usize;
    let mut quote = false;
    let mut i = after_open;
    while i < bytes.len() {
        if bytes[i] == b'\'' {
            if quote && bytes.get(i + 1) == Some(&b'\'') {
                i += 2;
                continue;
            }
            quote = !quote;
            i += 1;
            continue;
        }
        if quote {
            i += 1;
            continue;
        }
        if (bytes[i] as char).is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len() && (bytes[i] as char).is_ascii_alphanumeric() {
                i += 1;
            }
            let token = &source[start..i];
            if token.eq_ignore_ascii_case(kw::DEBUT) {
                depth += 1;
            } else if token.eq_ignore_ascii_case(kw::FIN) {
                depth -= 1;
                if depth == 0 {
                    return Some(start);
                }
            }
            continue;
        }
        i += 1;
    }
    None
}
