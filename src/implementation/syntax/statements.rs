use super::*;

pub(super) fn parse_statement(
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
    if let Some(statement) = parse_declaration_or_array_statement(
        source, &upper, line, strings, booleans, graphics, arrays,
    )? {
        return Ok(statement);
    }
    if let Some(statement) =
        parse_control_flow_statement(source, &upper, line, strings, booleans, graphics, arrays)?
    {
        return Ok(statement);
    }
    if let Some(statement) = parse_graphics_statement(source, &upper, line)? {
        return Ok(statement);
    }
    if let Some(statement) = parse_storage_statement(source, &upper, line)? {
        return Ok(statement);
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

fn parse_declaration_or_array_statement(
    source: &str,
    upper: &str,
    line: usize,
    strings: &mut HashSet<String>,
    booleans: &mut HashSet<String>,
    graphics: &mut HashMap<String, GraphicType>,
    arrays: &mut HashMap<String, VariableKind>,
) -> Result<Option<Stmt>, Vec<Diagnostic>> {
    if upper.starts_with("TABLEAU ") {
        return parse_array_declaration(source, line, strings, booleans, graphics, arrays)
            .map(Some);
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
        return Ok(Some(Stmt::Declaration(VariableKind::Text, declared)));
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
        return Ok(Some(Stmt::Declaration(VariableKind::Boolean, declared)));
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
        return Ok(Some(Stmt::GraphicDeclaration(kind, declared)));
    }
    Ok(None)
}

fn parse_control_flow_statement(
    source: &str,
    upper: &str,
    line: usize,
    strings: &mut HashSet<String>,
    booleans: &mut HashSet<String>,
    graphics: &mut HashMap<String, GraphicType>,
    arrays: &mut HashMap<String, VariableKind>,
) -> Result<Option<Stmt>, Vec<Diagnostic>> {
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
        return Ok(Some(Stmt::Block(statements)));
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
        return Ok(Some(Stmt::If(cond, vec![yes_stmt], no_stmt)));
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
        return Ok(Some(Stmt::Jump(label)));
    }
    if upper.starts_with("FAIRE ") {
        return parse_for_statement(source, line).map(Some);
    }
    if upper == "PAUSE" {
        return Ok(Some(Stmt::Pause));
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
        return Ok(Some(Stmt::Free(
            names.into_iter().map(str::to_owned).collect(),
        )));
    }
    Ok(None)
}

fn parse_graphics_statement(
    source: &str,
    upper: &str,
    line: usize,
) -> Result<Option<Stmt>, Vec<Diagnostic>> {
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
        return Ok(Some(Stmt::Motif(code, form)));
    }
    if let Some((name, arguments)) = parse_graphic_command(source, line)? {
        return Ok(Some(Stmt::GraphicCommand(name, arguments)));
    }
    Ok(None)
}

fn parse_storage_statement(
    source: &str,
    upper: &str,
    line: usize,
) -> Result<Option<Stmt>, Vec<Diagnostic>> {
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
        return Ok(Some(if is_store {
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
        }));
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
        return Ok(Some(Stmt::DeleteRecords { file, key }));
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
        return Ok(Some(Stmt::ExecuteProgram {
            program,
            argument,
            status,
        }));
    }
    Ok(None)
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
pub(super) fn assignment_position(source: &str) -> Option<(usize, usize)> {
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
