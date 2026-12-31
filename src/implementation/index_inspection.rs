use std::collections::{HashMap, HashSet};

use super::model::{Expr, Stmt, Unary};
use super::syntax::{
    is_procedure_header, numbered_source_lines, parse_statement, split_statements,
};
use super::{SourceSymbol, editor_regions, inspect_source};

/// A literal table index outside a statically known dimension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceIndexViolation {
    pub name: String,
    pub index: i64,
    pub lower_bound: i64,
    pub upper_bound: i64,
    pub line: usize,
    pub column: usize,
}

#[derive(Default)]
struct Scope {
    incomplete: bool,
    locals: HashSet<String>,
    symbols: HashMap<String, Option<Vec<Option<i64>>>>,
}

impl Scope {
    fn declare(&mut self, symbol: &SourceSymbol) {
        let bounds = (!symbol.dimensions.is_empty()).then(|| symbol.dimensions.clone());
        self.symbols
            .entry(symbol.name.to_ascii_lowercase())
            .and_modify(|existing| *existing = None)
            .or_insert(bounds);
    }
}

struct Access<'a> {
    name: &'a str,
    indices: &'a [Expr],
}

fn expression_accesses<'a>(expression: &'a Expr, accesses: &mut Vec<Access<'a>>) {
    match expression {
        Expr::Index(name, indices) => {
            accesses.push(Access { name, indices });
            for index in indices {
                expression_accesses(index, accesses);
            }
        }
        Expr::Call(_, args) | Expr::ProcedureCall(_, args) => {
            for arg in args {
                expression_accesses(arg, accesses);
            }
        }
        Expr::Conditional(condition, yes, no) => {
            expression_accesses(condition, accesses);
            expression_accesses(yes, accesses);
            expression_accesses(no, accesses);
        }
        Expr::Unary(_, value) => expression_accesses(value, accesses),
        Expr::Binary(left, _, right) => {
            expression_accesses(left, accesses);
            expression_accesses(right, accesses);
        }
        Expr::Real(_)
        | Expr::Text(_)
        | Expr::Boolean(_)
        | Expr::Variable(_)
        | Expr::ProcedureReference(_) => {}
    }
}

fn statement_accesses<'a>(statement: &'a Stmt, accesses: &mut Vec<Access<'a>>) {
    match statement {
        Stmt::Located(_, inner) => statement_accesses(inner, accesses),
        Stmt::ArrayAssign(name, indices, value) => {
            accesses.push(Access { name, indices });
            for index in indices {
                expression_accesses(index, accesses);
            }
            expression_accesses(value, accesses);
        }
        Stmt::Assign(_, value) => expression_accesses(value, accesses),
        Stmt::ArrayDeclaration(declarations) => {
            for declaration in declarations {
                for dimension in &declaration.dimensions {
                    expression_accesses(dimension, accesses);
                }
            }
        }
        Stmt::Motif(code, form) => {
            expression_accesses(code, accesses);
            expression_accesses(form, accesses);
        }
        Stmt::GraphicCommand(_, args)
        | Stmt::ProcedureCall(_, args)
        | Stmt::Display {
            expressions: args, ..
        } => {
            for arg in args {
                expression_accesses(arg, accesses);
            }
        }
        Stmt::Return(value) => {
            if let Some(value) = value {
                expression_accesses(value, accesses);
            }
        }
        Stmt::For {
            start,
            step,
            limit,
            condition,
            ..
        } => {
            expression_accesses(start, accesses);
            expression_accesses(step, accesses);
            if let Some(limit) = limit {
                expression_accesses(limit, accesses);
            }
            if let Some(condition) = condition {
                expression_accesses(condition, accesses);
            }
        }
        Stmt::If(condition, yes, no) => {
            expression_accesses(condition, accesses);
            for statement in yes.iter().chain(no) {
                statement_accesses(statement, accesses);
            }
        }
        Stmt::Block(statements) => {
            for statement in statements {
                statement_accesses(statement, accesses);
            }
        }
        Stmt::StoreRecord { key, file, .. } | Stmt::LoadRecord { key, file, .. } => {
            expression_accesses(key, accesses);
            expression_accesses(file, accesses);
        }
        Stmt::ExecuteProgram {
            program, argument, ..
        } => {
            expression_accesses(program, accesses);
            expression_accesses(argument, accesses);
        }
        Stmt::DeleteRecords { file, key } => {
            expression_accesses(file, accesses);
            if let Some(key) = key {
                expression_accesses(key, accesses);
            }
        }
        Stmt::Declaration(..)
        | Stmt::GraphicDeclaration(..)
        | Stmt::Terminate
        | Stmt::Jump(..)
        | Stmt::Read { .. }
        | Stmt::Free(..)
        | Stmt::Pause => {}
    }
}

// Loaded tables may have different dimensions. A released table no longer
// has its declared bounds. Suppress those names conservatively in all scopes.
fn replaced_tables(statement: &Stmt, names: &mut HashSet<String>) {
    match statement {
        Stmt::Located(_, inner) => replaced_tables(inner, names),
        Stmt::LoadRecord { name, .. } => {
            names.insert(name.to_ascii_lowercase());
        }
        Stmt::Free(released) => {
            names.extend(released.iter().map(|name| name.to_ascii_lowercase()));
        }
        Stmt::If(_, yes, no) => {
            for statement in yes.iter().chain(no) {
                replaced_tables(statement, names);
            }
        }
        Stmt::Block(statements) => {
            for statement in statements {
                replaced_tables(statement, names);
            }
        }
        _ => {}
    }
}

fn literal_integer(expression: &Expr) -> Option<i64> {
    let number = match expression {
        Expr::Real(number) => *number,
        Expr::Unary(Unary::Negate, value) => match value.as_ref() {
            Expr::Real(number) => -*number,
            _ => return None,
        },
        _ => return None,
    };
    (number.is_finite()
        && number.fract() == 0.0
        && number >= i64::MIN as f64
        && number < 9_223_372_036_854_775_808.0)
        .then_some(number as i64)
}

// Locations are matched only against names already recognized as index nodes
// by the expression parser. Literal and comment regions are excluded.
fn locate(chars: &[char], start: usize, name: &str) -> Option<usize> {
    let length = name.chars().count();
    for at in start..chars.len() {
        let end = at.checked_add(length)?;
        let Some(candidate) = chars.get(at..end) else {
            break;
        };
        if at > 0 && chars[at - 1].is_ascii_alphanumeric() {
            continue;
        }
        if !candidate
            .iter()
            .zip(name.chars())
            .all(|(a, b)| a.eq_ignore_ascii_case(&b))
        {
            continue;
        }
        if chars.get(end).is_some_and(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let mut next = end;
        while chars.get(next).is_some_and(|c| c.is_whitespace()) {
            next += 1;
        }
        if chars.get(next) == Some(&'[') {
            return Some(at);
        }
    }
    None
}

/// Inspect literal indices against declared table dimensions without execution.
/// Dynamic dimensions, dynamic indices, ambiguous declarations, and procedure
/// parameters are left to runtime validation. Bounds are scoped to procedures.
pub fn constant_index_violations(source: &str) -> Vec<SourceIndexViolation> {
    if !source.contains('[') {
        return Vec::new();
    }
    let Some(infos) = inspect_source(source, &|| false) else {
        return Vec::new();
    };
    let infos: HashMap<_, _> = infos.into_iter().map(|info| (info.line, info)).collect();
    let mut global = Scope::default();
    let mut scopes: HashMap<usize, Scope> = HashMap::new();
    let mut line_scopes = HashMap::new();
    let mut current = None;
    let mut replaced = HashSet::new();
    for (index, raw) in source.lines().enumerate() {
        let line = index + 1;
        let Ok(mut numbered) = numbered_source_lines(raw) else {
            continue;
        };
        let Some(numbered) = numbered.pop() else {
            continue;
        };
        if is_procedure_header(&numbered.body) {
            current = Some(line);
            let mut scope = Scope::default();
            if let Some(info) = infos.get(&line) {
                scope
                    .locals
                    .extend(info.identifiers.iter().map(|s| s.to_ascii_lowercase()));
            } else {
                // An incomplete header cannot establish which globals are visible.
                scope.incomplete = true;
            }
            scopes.insert(line, scope);
            continue;
        }
        let upper = numbered.body.to_ascii_uppercase();
        if upper.contains("CHARGER") || upper.contains("LIBERER") {
            for part in split_statements(&numbered.body) {
                let mut strings = HashSet::new();
                let mut booleans = HashSet::new();
                let mut graphics = HashMap::new();
                let mut arrays = HashMap::new();
                if let Ok(statement) = parse_statement(
                    part.trim(),
                    line,
                    &mut strings,
                    &mut booleans,
                    &mut graphics,
                    &mut arrays,
                ) {
                    replaced_tables(&statement, &mut replaced);
                }
            }
        }
        line_scopes.insert(line, current);
        if let Some(info) = infos.get(&line) {
            let scope = match current {
                Some(id) => scopes.entry(id).or_default(),
                None => &mut global,
            };
            for variable in &info.variables {
                scope.declare(variable);
            }
        }
        if numbered.body.trim().eq_ignore_ascii_case("RETOUR") {
            current = None;
        }
    }

    let mut violations = Vec::new();
    for (index, raw) in source.lines().enumerate() {
        let line = index + 1;
        if !raw.contains('[') {
            continue;
        }
        let Some(scope_id) = line_scopes.get(&line) else {
            continue;
        };
        let local = scope_id.and_then(|id| scopes.get(&id));
        if scope_id.is_some() && local.is_none_or(|scope| scope.incomplete) {
            continue;
        }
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
        let mut counted_bytes = 0;
        let mut counted_chars = 0;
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
            let start_byte = body_at + part_at + trim_at;
            counted_chars += raw[counted_bytes..start_byte].chars().count();
            counted_bytes = start_byte;
            let start = counted_chars;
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
            let mut accesses = Vec::new();
            statement_accesses(&statement, &mut accesses);
            let mut cursor = start;
            for access in accesses {
                let Some(column) = locate(&masked[..end], cursor, access.name) else {
                    break;
                };
                cursor = column + access.name.chars().count();
                let key = access.name.to_ascii_lowercase();
                if replaced.contains(&key) {
                    continue;
                }
                let bounds = if let Some(local) = local {
                    if let Some(bounds) = local.symbols.get(&key) {
                        bounds.as_ref()
                    } else if local.locals.contains(&key) {
                        None
                    } else {
                        global.symbols.get(&key).and_then(Option::as_ref)
                    }
                } else {
                    global.symbols.get(&key).and_then(Option::as_ref)
                };
                let Some(bounds) = bounds else { continue };
                if bounds.len() != access.indices.len() {
                    continue;
                }
                for (index, bound) in access.indices.iter().zip(bounds) {
                    let (Some(index), Some(upper)) = (literal_integer(index), *bound) else {
                        continue;
                    };
                    if upper > 0 && !(1..=upper).contains(&index) {
                        violations.push(SourceIndexViolation {
                            name: access.name.to_owned(),
                            index,
                            lower_bound: 1,
                            upper_bound: upper,
                            line,
                            column: column + 1,
                        });
                    }
                }
            }
        }
    }
    violations
}

#[cfg(test)]
mod tests {
    use super::constant_index_violations;

    #[test]
    fn literal_indices_use_declared_dimensions_and_native_expressions() {
        let source = "10 TABLEAU T[3,2], U[1]\n20 AFFICHER 'T[99]', T[0,3], U[2]\n30 T[-1,1] <- 4\n40 AFFICHER T[I,9]\n50 AFFICHER T[0]\n60 AFFICHER T[1+1,1]";
        let actual: Vec<_> = constant_index_violations(source)
            .into_iter()
            .map(|v| (v.name, v.index, v.upper_bound, v.line, v.column))
            .collect();
        assert_eq!(
            actual,
            vec![
                ("T".into(), 0, 3, 2, 22),
                ("T".into(), 3, 2, 2, 22),
                ("U".into(), 2, 1, 2, 30),
                ("T".into(), -1, 3, 3, 4),
                ("T".into(), 9, 2, 4, 13),
            ]
        );
    }

    #[test]
    fn procedure_scopes_shadow_globals_and_unknown_bounds_are_skipped() {
        let source = "10 TABLEAU T[2], U[3], V[D]\n20 AFFICHER T[3]\n100 PROCEDURE &FOO(T) LOCAL T\n110 AFFICHER T[9], U[4], V[99]\n120 RETOUR\n200 PROCEDURE &BAR()\n210 TABLEAU T[5]\n220 AFFICHER T[6], U[2]\n230 RETOUR\n240 AFFICHER T[3]";
        let actual: Vec<_> = constant_index_violations(source)
            .into_iter()
            .map(|v| (v.name, v.index, v.upper_bound, v.line))
            .collect();
        assert_eq!(
            actual,
            vec![
                ("T".into(), 3, 2, 2),
                ("U".into(), 4, 3, 4),
                ("T".into(), 6, 5, 8),
                ("T".into(), 3, 2, 10),
            ]
        );
    }

    #[test]
    fn loaded_or_released_tables_do_not_use_stale_dimensions() {
        let source = "10 TABLEAU T[2], U[2], V[2]\n20 SI .VRAI. ALORS CHARGER T, 1, 'data'\n30 LIBERER V\n40 AFFICHER 'CHARGER U', T[3], U[3], V[3]";
        let violations = constant_index_violations(source);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].name, "U");
    }

    #[test]
    fn incomplete_lines_do_not_hide_valid_indices() {
        let source = "10 TABLEAU T[2]\n20 AFFICHER (\n30 AFFICHER T[0]\n40 AFFICHER T[1]";
        let violations = constant_index_violations(source);
        assert_eq!(violations.len(), 1);
        assert_eq!((violations[0].line, violations[0].column), (3, 13));
    }
}
