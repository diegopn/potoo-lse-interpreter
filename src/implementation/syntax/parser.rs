#[derive(Clone, Debug)]
pub struct Program {
    lines: Vec<ProgramLine>,
    string_variables: HashSet<String>,
    boolean_variables: HashSet<String>,
    graphic_variables: HashMap<String, GraphicType>,
    array_variables: HashMap<String, VariableKind>,
    procedures: HashMap<String, Procedure>,
    labels: HashMap<i64, usize>,
}
#[derive(Clone, Debug)]
struct ProgramLine {
    label: i64,
    source_line: usize,
    statements: Vec<Stmt>,
}

#[derive(Clone, Debug)]
struct DisplayFormat {
    repeat: FormatRepeat,
    operation: FormatOperation,
}

#[derive(Clone, Copy, Debug)]
enum FormatRepeat {
    Once,
    Fixed(usize),
    Argument,
}

#[derive(Clone, Debug)]
enum FormatOperation {
    Newline,
    CarriageReturn,
    LineFeed,
    Spaces,
    Literal(String),
    Value(ValueFormat),
}

#[derive(Clone, Copy, Debug)]
enum ValueFormat {
    Universal,
    Fixed {
        digits_before: usize,
        digits_after: usize,
    },
    Scientific {
        digits_before: usize,
        digits_after: usize,
    },
}

#[derive(Clone, Debug)]
enum Stmt {
    Declaration(VariableKind, Vec<String>),
    GraphicDeclaration(GraphicType, Vec<String>),
    Motif(Expr, Expr),
    GraphicCommand(String, Vec<Expr>),
    ArrayDeclaration(Vec<ArrayDeclaration>),
    Assign(String, Expr),
    ArrayAssign(String, Vec<Expr>, Expr),
    ProcedureCall(String, Vec<Expr>),
    Return(Option<Expr>),
    Terminate,
    Jump(i64),
    For {
        end_label: i64,
        variable: String,
        start: Expr,
        step: Expr,
        limit: Option<Expr>,
        condition: Option<Expr>,
    },
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    Block(Vec<Stmt>),
    Read {
        names: Vec<String>,
        prompt: Vec<DisplayFormat>,
    },
    StoreRecord {
        name: String,
        key: Expr,
        file: Expr,
        status: Option<String>,
    },
    LoadRecord {
        name: String,
        key: Expr,
        file: Expr,
        status: Option<String>,
    },
    ExecuteProgram {
        program: Expr,
        argument: Expr,
        status: Option<String>,
    },
    DeleteRecords {
        file: Expr,
        key: Option<Expr>,
    },
    Display {
        formats: Vec<DisplayFormat>,
        expressions: Vec<Expr>,
        implicit_newline: bool,
    },
    Free(Vec<String>),
    Pause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VariableKind {
    Real,
    Text,
    Boolean,
    Graphic,
}

impl VariableKind {
    fn name(self) -> &'static str {
        match self {
            Self::Real => "numeric",
            Self::Text => "string",
            Self::Boolean => "Boolean",
            Self::Graphic => "FORME",
        }
    }
}

fn default_value(kind: VariableKind) -> Value {
    match kind {
        VariableKind::Real => Value::Real(0.0),
        VariableKind::Text => Value::Text(String::new()),
        VariableKind::Boolean => Value::Boolean(false),
        VariableKind::Graphic => Value::Graphic(None),
    }
}

fn value_matches_kind(value: &Value, kind: VariableKind) -> bool {
    matches!(
        (value, kind),
        (Value::Real(_), VariableKind::Real)
            | (Value::Text(_), VariableKind::Text)
            | (Value::Boolean(_), VariableKind::Boolean)
            | (Value::Graphic(_), VariableKind::Graphic)
    )
}

fn parse_input_value(kind: VariableKind, raw: String) -> Result<Value, RuntimeError> {
    match kind {
        VariableKind::Real => Ok(Value::Real(
            raw.trim()
                .parse()
                .map_err(|_| fail("une valeur numérique est attendue"))?,
        )),
        VariableKind::Text => Ok(Value::Text(raw)),
        VariableKind::Boolean => match raw.trim().to_ascii_uppercase().as_str() {
            ".VRAI." => Ok(Value::Boolean(true)),
            ".FAUX." => Ok(Value::Boolean(false)),
            _ => Err(fail("une valeur .VRAI. ou .FAUX. est attendue")),
        },
        VariableKind::Graphic => Err(fail("LIRE ne prend pas en charge les formes graphiques")),
    }
}

fn format_output_value(value: Value, format: ValueFormat) -> Result<String, RuntimeError> {
    match format {
        ValueFormat::Universal => match value {
            Value::Real(number) => {
                let rendered =
                    if number.abs() >= 1_000_000.0 || (number != 0.0 && number.abs() < 0.001) {
                        format!("{number:e}")
                    } else {
                        Value::Real(number).to_string()
                    };
                Ok(format!("{rendered} "))
            }
            Value::Text(text) => Ok(text),
            Value::Boolean(value) => Ok(format!("{} ", if value { ".VRAI." } else { ".FAUX." })),
            Value::Array(_) | Value::Procedure(_) | Value::Graphic(_) => Err(fail(
                "cette valeur ne peut pas être affichée avec le format U",
            )),
        },
        ValueFormat::Fixed {
            digits_before,
            digits_after,
        }
        | ValueFormat::Scientific {
            digits_before,
            digits_after,
        } => {
            let Value::Real(number) = value else {
                return Err(fail("un format numérique attend une valeur numérique"));
            };
            let width = digits_before
                .checked_add(digits_after)
                .and_then(|width| width.checked_add(1))
                .filter(|width| *width <= 2_049)
                .ok_or_else(|| fail("largeur excessive dans le format numérique"))?;
            if matches!(format, ValueFormat::Fixed { .. }) {
                Ok(format!(
                    "{number:>width$.precision$}",
                    width = width,
                    precision = digits_after
                ))
            } else {
                Ok(format!(
                    "{number:>width$.precision$e}",
                    width = width,
                    precision = digits_after
                ))
            }
        }
    }
}

fn stored_kind(kind: VariableKind) -> Result<StoredElementKind, RuntimeError> {
    match kind {
        VariableKind::Real => Ok(StoredElementKind::Numeric),
        VariableKind::Text => Ok(StoredElementKind::Text),
        VariableKind::Boolean => Ok(StoredElementKind::Boolean),
        VariableKind::Graphic => Err(fail(
            "les tableaux de formes ne peuvent pas être enregistrés",
        )),
    }
}

fn variable_kind_from_stored(kind: StoredElementKind) -> VariableKind {
    match kind {
        StoredElementKind::Numeric => VariableKind::Real,
        StoredElementKind::Text => VariableKind::Text,
        StoredElementKind::Boolean => VariableKind::Boolean,
    }
}

fn value_to_stored(value: Value) -> Result<StoredValue, RuntimeError> {
    match value {
        Value::Real(number) => Ok(StoredValue::Real(number)),
        Value::Text(text) => Ok(StoredValue::Text(text)),
        Value::Boolean(value) => Ok(StoredValue::Boolean(value)),
        Value::Array(array) => {
            let array = array.borrow();
            let elements = array
                .elements
                .iter()
                .map(|value| match value {
                    Value::Real(number) => Ok(StoredScalar::Real(*number)),
                    Value::Text(text) => Ok(StoredScalar::Text(text.clone())),
                    Value::Boolean(value) => Ok(StoredScalar::Boolean(*value)),
                    Value::Array(_) | Value::Procedure(_) | Value::Graphic(_) => {
                        Err(fail("un tableau contient une valeur non sérialisable"))
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(StoredValue::Array {
                dimensions: array.dimensions.clone(),
                element_kind: stored_kind(array.kind)?,
                elements,
            })
        }
        Value::Procedure(_) => Err(fail("une procédure ne peut pas être enregistrée")),
        Value::Graphic(_) => Err(fail(
            "les formes graphiques ne peuvent pas être enregistrées",
        )),
    }
}

fn value_from_stored(value: StoredValue) -> Result<Value, RuntimeError> {
    match value {
        StoredValue::Real(number) => Ok(Value::Real(number)),
        StoredValue::Text(text) => Ok(Value::Text(text)),
        StoredValue::Boolean(value) => Ok(Value::Boolean(value)),
        StoredValue::Array {
            dimensions,
            element_kind,
            elements,
        } => {
            if dimensions.is_empty() || dimensions.len() > 7 {
                return Err(fail("le tableau du fichier a un rang invalide"));
            }
            let element_count = dimensions.iter().try_fold(1_usize, |product, dimension| {
                if *dimension == 0 {
                    None
                } else {
                    product.checked_mul(*dimension)
                }
            });
            let element_count = element_count
                .filter(|count| *count <= MAX_ARRAY_ELEMENTS)
                .ok_or_else(|| fail("le tableau du fichier dépasse la limite d'allocation"))?;
            if elements.len() != element_count {
                return Err(fail(
                    "le nombre d'éléments du tableau enregistré est incorrect",
                ));
            }
            let kind = variable_kind_from_stored(element_kind);
            let values = elements
                .into_iter()
                .map(|element| match (element, kind) {
                    (StoredScalar::Real(number), VariableKind::Real) => Ok(Value::Real(number)),
                    (StoredScalar::Text(text), VariableKind::Text) => Ok(Value::Text(text)),
                    (StoredScalar::Boolean(value), VariableKind::Boolean) => {
                        Ok(Value::Boolean(value))
                    }
                    _ => Err(fail(
                        "le type d'un élément du tableau enregistré est incorrect",
                    )),
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::Array(Rc::new(RefCell::new(ArrayValue {
                dimensions,
                kind,
                elements: values,
            }))))
        }
    }
}

#[derive(Clone, Debug)]
struct ArrayDeclaration {
    name: String,
    kind: VariableKind,
    dimensions: Vec<Expr>,
}

#[derive(Clone, Debug)]
struct Procedure {
    name: String,
    parameters: Vec<String>,
    by_value: HashSet<String>,
    procedure_parameters: HashSet<String>,
    locals: HashSet<String>,
    string_variables: HashSet<String>,
    boolean_variables: HashSet<String>,
    graphic_variables: HashMap<String, GraphicType>,
    array_variables: HashMap<String, VariableKind>,
    lines: Vec<ProgramLine>,
    labels: HashMap<i64, usize>,
}

#[derive(Clone, Debug)]
struct RawProgramLine {
    label: i64,
    source_line: usize,
    body: String,
}

#[derive(Clone, Debug)]
struct ProcedureHeader {
    name: String,
    parameters: Vec<String>,
    by_value: HashSet<String>,
    procedure_parameters: HashSet<String>,
    locals: HashSet<String>,
}

fn numbered_source_lines(source: &str) -> Result<Vec<RawProgramLine>, Vec<Diagnostic>> {
    let mut lines = Vec::new();
    for (index, raw) in source.lines().enumerate() {
        let source_line = index + 1;
        let mut text = trim_source_line(raw);
        if text.is_empty() || text.starts_with('*') {
            continue;
        }
        if let Some(star) = text.find('*') {
            if text[..star].trim().parse::<i64>().is_ok() {
                continue;
            }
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
            body: body.to_owned(),
        });
    }
    Ok(lines)
}

fn trim_source_line(source: &str) -> &str {
    let bytes = source.as_bytes();
    let has_ascii_whitespace_at_edge = bytes
        .first()
        .is_some_and(|byte| byte.is_ascii_whitespace())
        || bytes
            .last()
            .is_some_and(|byte| byte.is_ascii_whitespace());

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

fn is_procedure_header(source: &str) -> bool {
    let source = source.trim_start();
    source
        .get(..9)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("PROCEDURE"))
        && source
            .get(9..)
            .and_then(|suffix| suffix.chars().next())
            .is_some_and(char::is_whitespace)
}

fn parse_procedure_header(source: &str, line: usize) -> Result<ProcedureHeader, Vec<Diagnostic>> {
    let mut rest = source.trim()["PROCEDURE".len()..].trim_start();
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
            .filter(|prefix| prefix.eq_ignore_ascii_case("LOCAL"))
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
            let ends_procedure = line.body.trim().eq_ignore_ascii_case("RETOUR");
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
                statements.push(parse_statement(
                    part.trim(),
                    raw.source_line,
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

#[derive(Clone, Debug)]
struct ForLoopState {
    end_label: i64,
    variable: String,
    current: f64,
    step: f64,
    step_expression: Expr,
    limit: Option<f64>,
    limit_expression: Option<Expr>,
    condition: Option<Expr>,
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
            let statement = parse_statement(
                part.trim(),
                raw.source_line,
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
        procedures,
        labels,
    })
}

fn parse_procedure_definitions(
    source: &str,
) -> Result<HashMap<String, Procedure>, Vec<Diagnostic>> {
    let raw_lines = numbered_source_lines(source)?;
    parse_procedures(&raw_lines).map(|(procedures, _)| procedures)
}

fn split_statements(source: &str) -> Vec<&str> {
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
                    if token.eq_ignore_ascii_case("DEBUT") {
                        blocks += 1;
                    } else if token.eq_ignore_ascii_case("FIN") {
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

fn matching_block_end(source: &str, after_open: usize) -> Option<usize> {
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
            if token.eq_ignore_ascii_case("DEBUT") {
                depth += 1;
            } else if token.eq_ignore_ascii_case("FIN") {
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

fn parse_statement(
    source: &str,
    line: usize,
    strings: &mut HashSet<String>,
    booleans: &mut HashSet<String>,
    graphics: &mut HashMap<String, GraphicType>,
    arrays: &mut HashMap<String, VariableKind>,
) -> Result<Stmt, Vec<Diagnostic>> {
    let upper = source.to_ascii_uppercase();
    if upper == "TERMINER" {
        return Ok(Stmt::Terminate);
    }
    if upper == "RETOUR" {
        return Ok(Stmt::Return(None));
    }
    if upper.starts_with("RESULTAT ") {
        let expression = ExprParser::parse(source["RESULTAT".len()..].trim(), line)
            .map_err(|error| vec![error])?;
        return Ok(Stmt::Return(Some(expression)));
    }
    if upper.starts_with("TABLEAU ") {
        return parse_array_declaration(source, line, strings, booleans, graphics, arrays);
    }
    let starts_block = upper.get(..5).is_some_and(|word| word == "DEBUT")
        && upper
            .as_bytes()
            .get(5)
            .is_none_or(|byte| byte.is_ascii_whitespace() || *byte == b';');
    if starts_block {
        let inner_start = "DEBUT".len();
        let Some(end) = matching_block_end(source, inner_start) else {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: "FIN attendu pour fermer DEBUT".into(),
            }]);
        };
        if !source[end + "FIN".len()..].trim().is_empty() {
            return Err(vec![Diagnostic {
                span: Span {
                    line,
                    column: end + "FIN".len() + 1,
                },
                message: "texte inattendu après FIN".into(),
            }]);
        }
        let mut statements = Vec::new();
        for part in split_statements(&source[inner_start..end]) {
            if part.trim().is_empty() {
                continue;
            }
            statements.push(parse_statement(
                part.trim(),
                line,
                strings,
                booleans,
                graphics,
                arrays,
            )?);
        }
        return Ok(Stmt::Block(statements));
    }
    if upper.starts_with("CHAINE ") {
        let mut declared = Vec::new();
        for name in split_commas(&source[7..]) {
            let name = name.trim();
            if !valid_identifier(name) {
                return Err(vec![Diagnostic {
                    span: Span { line, column: 8 },
                    message: "identificateur chaîne invalide".into(),
                }]);
            }
            let key = name.to_ascii_lowercase();
            if arrays.contains_key(&key)
                || booleans.contains(&key)
                || graphics.contains_key(&key)
                || !strings.insert(key)
            {
                return Err(vec![Diagnostic {
                    span: Span { line, column: 8 },
                    message: format!("`{name}` est déjà déclaré"),
                }]);
            }
            declared.push(name.to_ascii_lowercase());
        }
        return Ok(Stmt::Declaration(VariableKind::Text, declared));
    }
    if upper.starts_with("BOOLEEN ") {
        let mut declared = Vec::new();
        for name in split_commas(&source[8..]) {
            let name = name.trim();
            if !valid_identifier(name) {
                return Err(vec![Diagnostic {
                    span: Span { line, column: 9 },
                    message: "identificateur booléen invalide".into(),
                }]);
            }
            let key = name.to_ascii_lowercase();
            if arrays.contains_key(&key)
                || strings.contains(&key)
                || graphics.contains_key(&key)
                || !booleans.insert(key)
            {
                return Err(vec![Diagnostic {
                    span: Span { line, column: 9 },
                    message: format!("`{name}` est déjà déclaré"),
                }]);
            }
            declared.push(name.to_ascii_lowercase());
        }
        return Ok(Stmt::Declaration(VariableKind::Boolean, declared));
    }
    if upper.starts_with("FORME ") || upper.starts_with("PAGE ") {
        let kind = if upper.starts_with("FORME ") {
            GraphicType::Form
        } else {
            GraphicType::Page
        };
        let length = if kind == GraphicType::Form {
            "FORME".len()
        } else {
            "PAGE".len()
        };
        let mut declared = Vec::new();
        for name in split_commas(source[length..].trim()) {
            let name = name.trim();
            let key = name.to_ascii_lowercase();
            if !valid_identifier(name)
                || strings.contains(&key)
                || booleans.contains(&key)
                || arrays.contains_key(&key)
                || graphics.contains_key(&key)
            {
                return Err(vec![Diagnostic {
                    span: Span {
                        line,
                        column: length + 2,
                    },
                    message: format!("identificateur graphique invalide ou déjà déclaré `{name}`"),
                }]);
            }
            graphics.insert(key.clone(), kind);
            declared.push(key);
        }
        return Ok(Stmt::GraphicDeclaration(kind, declared));
    }
    if upper.starts_with("MOTIF ") {
        let rest = source["MOTIF".len()..].trim();
        let Some((code, form)) = rest.split_once('=') else {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: "MOTIF attend `code = forme`".into(),
            }]);
        };
        let code = ExprParser::parse(code.trim(), line).map_err(|error| vec![error])?;
        let form = ExprParser::parse(form.trim(), line).map_err(|error| vec![error])?;
        return Ok(Stmt::Motif(code, form));
    }
    if let Some((name, arguments)) = parse_graphic_command(source, line)? {
        return Ok(Stmt::GraphicCommand(name, arguments));
    }
    if upper.starts_with("SI ") {
        let Some(pos) = upper.find(" ALORS ") else {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: "ALORS attendu dans SI".into(),
            }]);
        };
        let condition = strip_outer_parentheses(source[3..pos].trim());
        let tail = &source[pos + 7..];
        let (yes, no) = if let Some(split) = find_outer_sinon(tail) {
            (&tail[..split], &tail[split + 5..])
        } else {
            (tail, "")
        };
        let cond = ExprParser::parse(condition, line).map_err(|e| vec![e])?;
        let yes_stmt = parse_statement(yes.trim(), line, strings, booleans, graphics, arrays)?;
        let no_stmt = if no.trim().is_empty() {
            Vec::new()
        } else {
            vec![parse_statement(
                no.trim(),
                line,
                strings,
                booleans,
                graphics,
                arrays,
            )?]
        };
        return Ok(Stmt::If(cond, vec![yes_stmt], no_stmt));
    }
    if upper.starts_with("ALLER EN ") {
        let label = source[9..].trim().parse().map_err(|_| {
            vec![Diagnostic {
                span: Span { line, column: 10 },
                message: "étiquette numérique attendue après ALLER EN".into(),
            }]
        })?;
        if !(1..=32_767).contains(&label) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 10 },
                message: "le numéro de ligne doit être compris entre 1 et 32767".into(),
            }]);
        }
        return Ok(Stmt::Jump(label));
    }
    if upper.starts_with("FAIRE ") {
        return parse_for_statement(source, line);
    }
    if upper == "PAUSE" {
        return Ok(Stmt::Pause);
    }
    if upper.starts_with("LIBERER ") {
        let names = split_commas(&source[8..])
            .into_iter()
            .map(str::trim)
            .collect::<Vec<_>>();
        if names.is_empty() || names.iter().any(|name| !valid_identifier(name)) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 9 },
                message: "LIBERER attend un ou plusieurs identificateurs LSE".into(),
            }]);
        }
        return Ok(Stmt::Free(names.into_iter().map(str::to_owned).collect()));
    }
    if upper.starts_with("GARER ") || upper.starts_with("CHARGER ") {
        let is_store = upper.starts_with("GARER ");
        let keyword_length = if is_store {
            "GARER".len()
        } else {
            "CHARGER".len()
        };
        let arguments = split_commas(source[keyword_length..].trim());
        if !(3..=4).contains(&arguments.len()) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: format!(
                    "{} attend un objet, une clé, un fichier et un statut numérique optionnel",
                    if is_store { "GARER" } else { "CHARGER" }
                ),
            }]);
        }
        let name = arguments[0].trim();
        if !valid_identifier(name) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: format!("identificateur d'objet invalide `{name}`"),
            }]);
        }
        let key = ExprParser::parse(arguments[1].trim(), line).map_err(|error| vec![error])?;
        let file = ExprParser::parse(arguments[2].trim(), line).map_err(|error| vec![error])?;
        let status = if let Some(argument) = arguments.get(3) {
            let name = argument.trim();
            if !valid_identifier(name) {
                return Err(vec![Diagnostic {
                    span: Span { line, column: 1 },
                    message: "identificateur de statut invalide".into(),
                }]);
            }
            Some(name.to_owned())
        } else {
            None
        };
        return Ok(if is_store {
            Stmt::StoreRecord {
                name: name.to_owned(),
                key,
                file,
                status,
            }
        } else {
            Stmt::LoadRecord {
                name: name.to_owned(),
                key,
                file,
                status,
            }
        });
    }
    if upper.starts_with("SUPPRIMER ") {
        let arguments = split_commas(source["SUPPRIMER".len()..].trim());
        if !(1..=2).contains(&arguments.len()) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: "SUPPRIMER attend un fichier et une clé d'enregistrement optionnelle"
                    .into(),
            }]);
        }
        let file = ExprParser::parse(arguments[0].trim(), line).map_err(|error| vec![error])?;
        let key = arguments
            .get(1)
            .map(|argument| ExprParser::parse(argument.trim(), line))
            .transpose()
            .map_err(|error| vec![error])?;
        return Ok(Stmt::DeleteRecords { file, key });
    }
    if upper.starts_with("EXECUTER ") {
        let arguments = split_commas(source["EXECUTER".len()..].trim());
        if !(2..=3).contains(&arguments.len()) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: "EXECUTER attend un nom de programme, un argument numérique et un statut numérique optionnel".into(),
            }]);
        }
        let program = ExprParser::parse(arguments[0].trim(), line).map_err(|error| vec![error])?;
        let argument = ExprParser::parse(arguments[1].trim(), line).map_err(|error| vec![error])?;
        let status = if let Some(argument) = arguments.get(2) {
            let name = argument.trim();
            if !valid_identifier(name) {
                return Err(vec![Diagnostic {
                    span: Span { line, column: 1 },
                    message: "identificateur de statut invalide".into(),
                }]);
            }
            Some(name.to_owned())
        } else {
            None
        };
        return Ok(Stmt::ExecuteProgram {
            program,
            argument,
            status,
        });
    }
    if upper.starts_with("LIRE ") {
        let mut rest = source[5..].trim();
        let prompt = if rest.starts_with('[') {
            let Some(end) = find_format_end(rest) else {
                return Err(vec![Diagnostic {
                    span: Span { line, column: 1 },
                    message: "] attendu pour fermer le format LIRE".into(),
                }]);
            };
            let formats = parse_display_formats(&rest[1..end], line)?;
            if formats.iter().any(|format| {
                matches!(format.repeat, FormatRepeat::Argument)
                    || matches!(format.operation, FormatOperation::Value(_))
            }) {
                return Err(vec![Diagnostic {
                    span: Span { line, column: 1 },
                    message: "le format LIRE attend des commandes de sortie fixes".into(),
                }]);
            }
            rest = rest[end + 1..].trim();
            formats
        } else {
            Vec::new()
        };
        let names = split_commas(rest)
            .into_iter()
            .map(str::trim)
            .collect::<Vec<_>>();
        if names.is_empty() || names.iter().any(|name| !valid_identifier(name)) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 6 },
                message: "LIRE attend un ou plusieurs identificateurs LSE".into(),
            }]);
        }
        return Ok(Stmt::Read {
            names: names.into_iter().map(str::to_owned).collect(),
            prompt,
        });
    }
    if upper.starts_with("AFFICHER") {
        return parse_display(source, line);
    }
    if let Some((pos, operator_len)) = assignment_position(source) {
        let name = source[..pos].trim();
        if name.contains('[') {
            let target = ExprParser::parse(name, line).map_err(|error| vec![error])?;
            let Expr::Index(array, indices) = target else {
                return Err(vec![Diagnostic {
                    span: Span { line, column: 1 },
                    message: "left side of assignment must be a variable or table element".into(),
                }]);
            };
            let expr = ExprParser::parse(source[pos + operator_len..].trim(), line)
                .map_err(|error| vec![error])?;
            return Ok(Stmt::ArrayAssign(array, indices, expr));
        }
        if !valid_identifier(name) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: "identificateur invalide à gauche de l'affectation".into(),
            }]);
        }
        if arrays.contains_key(&name.to_ascii_lowercase()) {
            return Err(vec![Diagnostic {
                span: Span { line, column: 1 },
                message: format!("`{name}` est un tableau; un indice est requis"),
            }]);
        }
        let expr =
            ExprParser::parse(source[pos + operator_len..].trim(), line).map_err(|e| vec![e])?;
        return Ok(Stmt::Assign(name.to_owned(), expr));
    }
    if source.trim_start().starts_with('&') {
        let expression = ExprParser::parse(source, line).map_err(|error| vec![error])?;
        if let Expr::ProcedureCall(name, arguments) = expression {
            return Ok(Stmt::ProcedureCall(name, arguments));
        }
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: "un appel de procédure est attendu".into(),
        }]);
    }
    Err(vec![Diagnostic {
        span: Span { line, column: 1 },
        message: "instruction LSE non reconnue ou non couverte par les sources".into(),
    }])
}

fn parse_array_declaration(
    source: &str,
    line: usize,
    strings: &HashSet<String>,
    booleans: &HashSet<String>,
    graphics: &HashMap<String, GraphicType>,
    arrays: &mut HashMap<String, VariableKind>,
) -> Result<Stmt, Vec<Diagnostic>> {
    let mut rest = source["TABLEAU".len()..].trim_start();
    let upper = rest.to_ascii_uppercase();
    let (kind, length) = if upper.starts_with("CHAINE")
        && upper["CHAINE".len()..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
    {
        (VariableKind::Text, "CHAINE".len())
    } else if upper.starts_with("BOOLEEN")
        && upper["BOOLEEN".len()..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
    {
        (VariableKind::Boolean, "BOOLEEN".len())
    } else if upper.starts_with("FORME")
        && upper["FORME".len()..]
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
    {
        (VariableKind::Graphic, "FORME".len())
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

fn parse_graphic_command(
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

fn parse_for_statement(source: &str, line: usize) -> Result<Stmt, Vec<Diagnostic>> {
    let rest = source["FAIRE ".len()..].trim();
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
    if !header.to_ascii_uppercase().starts_with("POUR ") {
        return Err(vec![Diagnostic {
            span: Span { line, column: 1 },
            message: "POUR attendu dans l'instruction FAIRE".into(),
        }]);
    }
    let header = header["POUR ".len()..].trim();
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
    let pas_at = upper_after.find(" PAS ");
    let (start_text, step_expression, clause_source, clause_is_until) =
        if let Some(step_at) = pas_at {
            let clause = &after_assignment[step_at + " PAS ".len()..];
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
        .find(" JUSQUA ")
        .map(|index| (index, " JUSQUA ".len(), true));
    let while_clause = upper
        .find(" TANT QUE ")
        .map(|index| (index, " TANT QUE ".len(), false));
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

fn valid_identifier(name: &str) -> bool {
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
fn find_outer_sinon(source: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut i = 0;
    let mut depth = 0_i32;
    let mut nested_if = 0_usize;
    let mut quote = false;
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
        match bytes[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        if depth == 0 && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            let rest = &source[i..];
            if rest.len() >= 2
                && rest[..2].eq_ignore_ascii_case("SI")
                && rest.as_bytes().get(2).is_some_and(u8::is_ascii_whitespace)
            {
                nested_if += 1;
                i += 2;
                continue;
            }
            if rest.len() >= 5
                && rest[..5].eq_ignore_ascii_case("SINON")
                && rest.as_bytes().get(5).is_none_or(u8::is_ascii_whitespace)
            {
                if nested_if == 0 {
                    return Some(i);
                }
                nested_if -= 1;
                i += 5;
                continue;
            }
        }
        i += 1;
    }
    None
}
fn strip_outer_parentheses(source: &str) -> &str {
    let trimmed = source.trim();
    if !trimmed.starts_with('(') || !trimmed.ends_with(')') {
        return trimmed;
    }
    let mut depth = 0_i32;
    let mut quote = false;
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\'' {
            if quote && bytes.get(i + 1) == Some(&b'\'') {
                i += 2;
                continue;
            }
            quote = !quote;
        } else if !quote {
            match bytes[i] {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 && i + 1 != bytes.len() {
                        return trimmed;
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    if depth == 0 {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}
fn assignment_position(source: &str) -> Option<(usize, usize)> {
    let (mut depth, mut quote) = (0_i32, false);
    for (i, c) in source.char_indices() {
        if c == '\'' {
            quote = !quote;
        } else if !quote {
            if depth == 0 && c == '←' {
                return Some((i, c.len_utf8()));
            }
            if depth == 0 && c == '<' && source[i..].starts_with("<-") {
                return Some((i, 2));
            }
            if depth == 0 && c == '_' {
                return Some((i, 1));
            }
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                '=' if depth == 0 => {
                    if i > 0 && matches!(source.as_bytes()[i - 1], b'<' | b'>') {
                        continue;
                    }
                    return Some((i, 1));
                }
                _ => {}
            }
        }
    }
    None
}
fn parse_display(source: &str, line: usize) -> Result<Stmt, Vec<Diagnostic>> {
    let body = source.trim()[8..].trim();
    let (formats, implicit_newline, expression_source) = if body.starts_with('[') {
        let end = find_format_end(body).ok_or_else(|| {
            vec![Diagnostic {
                span: Span { line, column: 1 },
                message: "] attendu pour fermer le format AFFICHER".into(),
            }]
        })?;
        (
            parse_display_formats(&body[1..end], line)?,
            false,
            body[end + 1..].trim(),
        )
    } else {
        (Vec::new(), true, body)
    };
    let mut expressions = Vec::new();
    for expression in split_commas(expression_source) {
        if expression.trim().is_empty() {
            continue;
        }
        expressions.push(ExprParser::parse(expression.trim(), line).map_err(|error| vec![error])?);
    }
    Ok(Stmt::Display {
        formats,
        expressions,
        implicit_newline,
    })
}

fn find_format_end(source: &str) -> Option<usize> {
    let mut quoted = false;
    let bytes = source.as_bytes();
    let mut index = 1;
    while index < bytes.len() {
        if bytes[index] == b'\'' {
            if quoted && bytes.get(index + 1) == Some(&b'\'') {
                index += 2;
                continue;
            }
            quoted = !quoted;
        } else if !quoted && bytes[index] == b']' {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn parse_display_formats(source: &str, line: usize) -> Result<Vec<DisplayFormat>, Vec<Diagnostic>> {
    let mut formats = Vec::new();
    for raw in split_commas(source) {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        let (repeat, operation_source) = if let Some(rest) = token.strip_prefix('*') {
            (FormatRepeat::Argument, rest.trim())
        } else {
            let digit_count = token.bytes().take_while(u8::is_ascii_digit).count();
            if digit_count > 0 {
                let count = token[..digit_count].parse::<usize>().map_err(|_| {
                    vec![Diagnostic {
                        span: Span { line, column: 1 },
                        message: "facteur de répétition invalide dans AFFICHER".into(),
                    }]
                })?;
                let rest = token[digit_count..].trim();
                if rest.is_empty() {
                    formats.push(DisplayFormat {
                        repeat: FormatRepeat::Fixed(count),
                        operation: FormatOperation::Newline,
                    });
                    continue;
                }
                (FormatRepeat::Fixed(count), rest)
            } else {
                (FormatRepeat::Once, token)
            }
        };
        let upper = operation_source.to_ascii_uppercase();
        let operation = if operation_source == "/" {
            FormatOperation::Newline
        } else if upper == "X" {
            FormatOperation::Spaces
        } else if upper == "C" {
            FormatOperation::CarriageReturn
        } else if upper == "L" {
            FormatOperation::LineFeed
        } else if upper == "U" {
            FormatOperation::Value(ValueFormat::Universal)
        } else if upper.starts_with('F') || upper.starts_with('E') {
            let scientific = upper.starts_with('E');
            let Some((before, after)) = upper[1..].split_once('.') else {
                return Err(vec![Diagnostic {
                    span: Span { line, column: 1 },
                    message: "le format numérique doit être Fm.n ou Em.n".into(),
                }]);
            };
            let digits_before = before.parse::<usize>().map_err(|_| {
                vec![Diagnostic {
                    span: Span { line, column: 1 },
                    message: "largeur numérique invalide dans AFFICHER".into(),
                }]
            })?;
            let digits_after = after.parse::<usize>().map_err(|_| {
                vec![Diagnostic {
                    span: Span { line, column: 1 },
                    message: "précision numérique invalide dans AFFICHER".into(),
                }]
            })?;
            FormatOperation::Value(if scientific {
                ValueFormat::Scientific {
                    digits_before,
                    digits_after,
                }
            } else {
                ValueFormat::Fixed {
                    digits_before,
                    digits_after,
                }
            })
        } else {
            match ExprParser::parse(operation_source, line) {
                Ok(Expr::Text(text)) => FormatOperation::Literal(text),
                _ => {
                    return Err(vec![Diagnostic {
                        span: Span { line, column: 1 },
                        message: format!("format AFFICHER non reconnu `{operation_source}`"),
                    }]);
                }
            }
        };
        formats.push(DisplayFormat { repeat, operation });
    }
    Ok(formats)
}
fn split_commas(source: &str) -> Vec<&str> {
    let (mut out, mut start, mut depth, mut quote) = (Vec::new(), 0_usize, 0_i32, false);
    for (i, c) in source.char_indices() {
        if c == '\'' {
            quote = !quote;
        } else if !quote {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                ',' if depth == 0 => {
                    out.push(&source[start..i]);
                    start = i + 1
                }
                _ => {}
            }
        }
    }
    out.push(&source[start..]);
    out
}
