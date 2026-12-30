#[derive(Debug)]
enum Kind {
    Name(String),
    Symbol(char),
    Other,
}

type Token = (usize, Kind);

// Token columns and source slices use character and byte offsets respectively.
fn offsets(source: &str) -> Vec<usize> {
    source
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(source.len()))
        .collect()
}

fn group(
    source: &str,
    tokens: &[Token],
    open: usize,
    bytes: &[usize],
) -> Option<(Vec<String>, usize)> {
    let mut start = *bytes.get(tokens.get(open)?.0)?; // just after the opening parenthesis
    let mut stack = Vec::new();
    let mut args = Vec::new();
    for (index, (column, kind)) in tokens.iter().enumerate().skip(open + 1) {
        let at = *bytes.get(column.checked_sub(1)?)?;
        match kind {
            Kind::Symbol('(' | '[') => {
                if let Kind::Symbol(c) = kind {
                    stack.push(*c);
                }
            }
            Kind::Symbol(')') if stack.is_empty() => {
                let last = source.get(start..at)?.trim();
                if !last.is_empty() {
                    args.push(last.to_owned());
                }
                return Some((args, index + 1));
            }
            Kind::Symbol(')' | ']') => {
                let expected = if matches!(kind, Kind::Symbol(')')) {
                    '('
                } else {
                    '['
                };
                if stack.pop() != Some(expected) {
                    return None;
                }
            }
            Kind::Symbol(',') if stack.is_empty() => {
                args.push(source.get(start..at)?.trim().to_owned());
                start = *bytes.get(*column)?;
            }
            _ => {}
        }
    }
    None
}

fn parenthesized(
    source: &str,
    tokens: &[Token],
    name_at: usize,
) -> Option<(String, Vec<String>, usize)> {
    let (Kind::Name(name), _) = (&tokens.get(name_at)?.1, tokens.get(name_at)?.0) else {
        return None;
    };
    if !matches!(tokens.get(name_at + 1)?.1, Kind::Symbol('(')) {
        return None;
    }
    let bytes = offsets(source);
    let (arguments, next) = group(source, tokens, name_at + 1, &bytes)?;
    Some((name.clone(), arguments, next))
}

use super::model::Tk as T;
use super::syntax::{lex, numbered_source_lines, split_statements};

// Number labels and statement boundaries are handled by the LSE parser.
// A procedure call starts with &, while system commands take comma-separated
// arguments after the command name.
pub fn call_at(source: &str, line: usize, _column: usize) -> Option<(String, Vec<String>)> {
    let raw = source.lines().nth(line.checked_sub(1)?)?;
    let body = numbered_source_lines(raw).ok()?.pop()?.body;
    let statement = split_statements(&body).first()?.trim();
    if statement.starts_with('&') {
        let tokens: Vec<Token> = lex(statement, line)
            .ok()?
            .into_iter()
            .map(|token| {
                let kind = match token.kind {
                    T::Name(name) => Kind::Name(name),
                    T::Ampersand => Kind::Symbol('&'),
                    T::LParen => Kind::Symbol('('),
                    T::RParen => Kind::Symbol(')'),
                    T::LBracket => Kind::Symbol('['),
                    T::RBracket => Kind::Symbol(']'),
                    T::Comma => Kind::Symbol(','),
                    _ => Kind::Other,
                };
                (token.column, kind)
            })
            .collect();
        let (name, arguments, _) = parenthesized(statement, &tokens, 1)?;
        return Some((name, arguments));
    }
    let (name, rest) = statement
        .split_once(char::is_whitespace)
        .unwrap_or((statement, ""));
    let rest = rest.trim();
    let arguments = if rest.is_empty() {
        Vec::new()
    } else {
        super::syntax::argument_sources(rest)
            .into_iter()
            .map(|argument| argument.trim().to_owned())
            .collect()
    };
    Some((name.to_owned(), arguments))
}

#[cfg(test)]
mod tests {
    use super::call_at;

    #[test]
    fn preserves_procedure_and_command_arguments() {
        assert_eq!(
            call_at("? 100 &FOO('a,''b', BAR(1, 2), T[1, 2])", 1, 1),
            Some((
                "FOO".into(),
                vec!["'a,''b'".into(), "BAR(1, 2)".into(), "T[1, 2]".into()]
            ))
        );
        assert_eq!(
            call_at("100 EXECUTER 'a,b', FOO(1, 2)", 1, 1),
            Some(("EXECUTER".into(), vec!["'a,b'".into(), "FOO(1, 2)".into()]))
        );
        assert_eq!(call_at("100 &FOO(1", 1, 1), None);
        assert_eq!(call_at("* &FOO(1)", 1, 1), None);
    }
}
