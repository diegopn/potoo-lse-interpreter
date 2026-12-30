use super::*;

/// The kind of an instruction recognized by the LSE parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceConstruct {
    Procedure,
    VariableDeclaration,
    Assignment,
    Call,
    Input,
    Output,
    Decision,
    Loop,
    Return,
    Other,
}

/// A declared variable or procedure parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceSymbol {
    pub name: String,
    pub type_name: String,
    pub by_reference: bool,
    pub dimensions: Vec<Option<i64>>,
}

/// Syntax facts from one numbered source line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceLineInfo {
    pub line: usize,
    pub construct: SourceConstruct,
    pub name: Option<String>,
    pub parameters: Vec<SourceSymbol>,
    pub variables: Vec<SourceSymbol>,
    pub identifiers: Vec<String>,
}

fn symbol(name: &str, kind: &str) -> SourceSymbol {
    SourceSymbol {
        name: name.to_owned(),
        type_name: kind.to_owned(),
        by_reference: false,
        dimensions: Vec::new(),
    }
}

fn construct(statement: &Stmt) -> SourceConstruct {
    use SourceConstruct as C;
    match statement {
        Stmt::Located(_, inner) => construct(inner),
        Stmt::Declaration(..) | Stmt::GraphicDeclaration(..) | Stmt::ArrayDeclaration(..) => {
            C::VariableDeclaration
        }
        Stmt::Assign(..) | Stmt::ArrayAssign(..) => C::Assignment,
        Stmt::If(..) => C::Decision,
        Stmt::For { .. } => C::Loop,
        Stmt::Read { .. } => C::Input,
        Stmt::Display { .. } => C::Output,
        Stmt::Return(..) => C::Return,
        Stmt::ProcedureCall(..)
        | Stmt::GraphicCommand(..)
        | Stmt::Motif(..)
        | Stmt::StoreRecord { .. }
        | Stmt::LoadRecord { .. }
        | Stmt::ExecuteProgram { .. }
        | Stmt::DeleteRecords { .. }
        | Stmt::Free(..) => C::Call,
        Stmt::Terminate | Stmt::Jump(..) | Stmt::Block(..) | Stmt::Pause => C::Other,
    }
}

fn type_name(kind: VariableKind) -> &'static str {
    match kind {
        VariableKind::Real => "numeric",
        VariableKind::Text => "CHAINE",
        VariableKind::Boolean => "BOOLEEN",
        VariableKind::Graphic => "FORME",
    }
}

fn collect(statement: &Stmt, variables: &mut Vec<SourceSymbol>, identifiers: &mut Vec<String>) {
    match statement {
        Stmt::Declaration(kind, names) => {
            for name in names {
                variables.push(symbol(name, type_name(*kind)));
                identifiers.push(name.clone());
            }
        }
        Stmt::GraphicDeclaration(kind, names) => {
            let kind = match kind {
                GraphicType::Form => "FORME",
                GraphicType::Page => "PAGE",
            };
            for name in names {
                variables.push(symbol(name, kind));
                identifiers.push(name.clone());
            }
        }
        Stmt::ArrayDeclaration(arrays) => {
            for array in arrays {
                let mut value = symbol(&array.name, type_name(array.kind));
                value.dimensions = array
                    .dimensions
                    .iter()
                    .map(|dimension| match dimension {
                        Expr::Real(n)
                            if n.is_finite()
                                && n.fract() == 0.0
                                && *n >= 0.0
                                && *n < i64::MAX as f64 =>
                        {
                            Some(*n as i64)
                        }
                        _ => None,
                    })
                    .collect();
                variables.push(value);
                identifiers.push(array.name.clone());
            }
        }
        Stmt::Assign(name, _) | Stmt::ArrayAssign(name, ..) => identifiers.push(name.clone()),
        Stmt::Read { names, .. } => identifiers.extend(names.iter().cloned()),
        Stmt::For { variable, .. } => identifiers.push(variable.clone()),
        Stmt::Block(statements) | Stmt::If(_, statements, _) => {
            for statement in statements {
                collect(statement, variables, identifiers);
            }
            if let Stmt::If(_, _, otherwise) = statement {
                for statement in otherwise {
                    collect(statement, variables, identifiers);
                }
            }
        }
        Stmt::StoreRecord { status, .. }
        | Stmt::LoadRecord { status, .. }
        | Stmt::ExecuteProgram { status, .. } => identifiers.extend(status.iter().cloned()),
        _ => {}
    }
}

/// Inspect numbered lines without executing them. A malformed line is skipped
/// independently, so valid lines remain useful while editing.
pub fn inspect_source(source: &str, cancelled: &dyn Fn() -> bool) -> Option<Vec<SourceLineInfo>> {
    let mut result = Vec::new();
    for (index, line) in source.lines().enumerate() {
        if cancelled() {
            return None;
        }
        let Ok(mut raw_lines) = numbered_source_lines(line) else {
            continue;
        };
        let Some(raw) = raw_lines.pop() else { continue };
        let line = index + 1;
        if is_procedure_header(&raw.body) {
            let Ok(header) = parse_procedure_header(&raw.body, line) else {
                continue;
            };
            let parameters = header
                .parameters
                .iter()
                .map(|name| {
                    let mut parameter = symbol(
                        name,
                        if header.procedure_parameters.contains(name) {
                            "PROCEDURE"
                        } else {
                            "?"
                        },
                    );
                    parameter.by_reference = !header.by_value.contains(name)
                        && !header.procedure_parameters.contains(name);
                    parameter
                })
                .collect();
            let mut identifiers = vec![header.name.clone()];
            identifiers.extend(header.parameters.iter().cloned());
            let mut locals = header.locals.iter().cloned().collect::<Vec<_>>();
            locals.sort();
            identifiers.extend(
                locals
                    .into_iter()
                    .filter(|name| !header.parameters.contains(name)),
            );
            result.push(SourceLineInfo {
                line,
                construct: SourceConstruct::Procedure,
                name: Some(header.name),
                parameters,
                variables: Vec::new(),
                identifiers,
            });
            continue;
        }
        // The strict program parser owns cross-line checks. Parse each line
        // separately here to recover syntax facts around incomplete edits.
        let mut strings = HashSet::new();
        let mut booleans = HashSet::new();
        let mut graphics = HashMap::new();
        let mut arrays = HashMap::new();
        let statements = split_statements(&raw.body)
            .into_iter()
            .filter(|part| !part.trim().is_empty())
            .map(|part| {
                parse_statement(
                    part.trim(),
                    line,
                    &mut strings,
                    &mut booleans,
                    &mut graphics,
                    &mut arrays,
                )
            })
            .collect::<Result<Vec<_>, _>>();
        let Ok(statements) = statements else { continue };
        let Some(first) = statements.first() else {
            continue;
        };
        let mut variables = Vec::new();
        let mut identifiers = Vec::new();
        for statement in &statements {
            collect(statement, &mut variables, &mut identifiers);
        }
        let name = raw
            .body
            .split_whitespace()
            .next()
            .map(str::to_ascii_uppercase);
        result.push(SourceLineInfo {
            line,
            construct: construct(first),
            name,
            parameters: Vec::new(),
            variables,
            identifiers,
        });
    }
    (!cancelled()).then_some(result)
}

impl SourceSymbol {
    /// Inclusive bounds of each array dimension in LSE.
    pub fn dimension_bounds(&self) -> impl Iterator<Item = (Option<i64>, Option<i64>)> + '_ {
        self.dimensions
            .iter()
            .map(|&upper| (Some(crate::ARRAY_LOWER_BOUND), upper))
    }
}
