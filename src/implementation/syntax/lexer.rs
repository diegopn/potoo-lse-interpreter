use super::*;

pub(in crate::implementation) fn lex(source: &str, line: usize) -> Result<Vec<Token>, Diagnostic> {
    lex_with_regions(source, line, |_, _| {})
}

pub(in crate::implementation) fn lex_with_regions(
    source: &str,
    line: usize,
    literal: impl FnMut(std::ops::Range<usize>, bool),
) -> Result<Vec<Token>, Diagnostic> {
    lex_inner(source, line, literal, |_, _| {}, None)
}

pub(in crate::implementation) fn lex_for_editor(
    source: &str,
    lexeme: impl FnMut(std::ops::Range<usize>, bool),
    cancelled: &dyn Fn() -> bool,
) -> Option<()> {
    lex_inner(source, 1, |_, _| {}, lexeme, Some(cancelled)).ok()?;
    (!cancelled()).then_some(())
}

fn lex_inner(
    source: &str,
    line: usize,
    mut literal: impl FnMut(std::ops::Range<usize>, bool),
    mut lexeme: impl FnMut(std::ops::Range<usize>, bool),
    cancelled: Option<&dyn Fn() -> bool>,
) -> Result<Vec<Token>, Diagnostic> {
    let mut at = 0;
    let mut column = 1;
    let mut next_check = 0;
    let mut tokens = Vec::new();
    while at < source.len() {
        let c = source[at..]
            .chars()
            .next()
            .expect("byte offset must point to a character boundary");
        check_cancelled(cancelled, column, &mut next_check, line)?;
        let token_column = column;
        if c.is_whitespace() {
            at += c.len_utf8();
            column += 1;
            continue;
        }
        if c == '.'
            && source.as_bytes().get(at..at + 6).is_some_and(|literal| {
                literal[0] == b'.'
                    && literal[5] == b'.'
                    && (literal[1..5].eq_ignore_ascii_case(b"VRAI")
                        || literal[1..5].eq_ignore_ascii_case(b"FAUX"))
            })
        {
            lexeme(token_column - 1..token_column + 5, true);
            let literal = &source.as_bytes()[at + 1..at + 5];
            tokens.push(Token {
                kind: Tk::Boolean(literal.eq_ignore_ascii_case(b"VRAI")),
                column: token_column,
            });
            at += 6;
            column += 6;
            continue;
        }
        let one = match c {
            '(' => Some(Tk::LParen),
            ')' => Some(Tk::RParen),
            ',' => Some(Tk::Comma),
            '[' => Some(Tk::LBracket),
            ']' => Some(Tk::RBracket),
            '&' => Some(Tk::Ampersand),
            '+' => Some(Tk::Plus),
            '-' => Some(Tk::Minus),
            '*' => Some(Tk::Star),
            '/' => Some(Tk::Slash),
            '↑' => Some(Tk::Power),
            '!' => Some(Tk::Bang),
            '=' => Some(Tk::Eq),
            '#' => Some(Tk::Ne),
            '<' => Some(Tk::Lt),
            '>' => Some(Tk::Gt),
            ':' => Some(Tk::Colon),
            '%' => Some(Tk::Percent),
            _ => None,
        };
        if let Some(mut kind) = one {
            at += c.len_utf8();
            column += 1;
            if (c == '<' || c == '>') && source.as_bytes().get(at) == Some(&b'=') {
                at += 1;
                column += 1;
                kind = if c == '<' { Tk::Le } else { Tk::Ge };
            }
            tokens.push(Token {
                kind,
                column: token_column,
            });
            continue;
        }
        if c == '\'' {
            at += 1;
            column += 1;
            let mut text = String::new();
            let mut closed = false;
            while at < source.len() {
                check_cancelled(cancelled, column, &mut next_check, line)?;
                let current = source[at..]
                    .chars()
                    .next()
                    .expect("byte offset must point to a character boundary");
                if current == '\'' {
                    let next_at = at + current.len_utf8();
                    if source.get(next_at..).and_then(|tail| tail.chars().next()) == Some('\'') {
                        text.push('\'');
                        at = next_at + 1;
                        column += 2;
                        continue;
                    }
                    at = next_at;
                    column += 1;
                    closed = true;
                    break;
                }
                text.push(current);
                at += current.len_utf8();
                column += 1;
            }
            literal(token_column - 1..column - 1, closed);
            if !closed && cancelled.is_some() {
                break;
            }
            if !closed {
                return Err(Diagnostic {
                    span: Span {
                        line,
                        column: token_column,
                    },
                    message: "chaîne non terminée".into(),
                });
            }
            tokens.push(Token {
                kind: Tk::Text(text),
                column: token_column,
            });
            continue;
        }
        if c.is_ascii_digit() {
            let start = at;
            while at < source.len() {
                check_cancelled(cancelled, column, &mut next_check, line)?;
                let byte = source.as_bytes()[at];
                if byte.is_ascii_digit() || byte == b'.' {
                    at += 1;
                    column += 1;
                } else {
                    break;
                }
            }
            lexeme(token_column - 1..column - 1, false);
            let raw = &source[start..at];
            let number = if cancelled.is_some() {
                raw.parse().unwrap_or(0.0)
            } else {
                raw.parse().map_err(|_| Diagnostic {
                    span: Span {
                        line,
                        column: token_column,
                    },
                    message: "constante numérique incorrecte".into(),
                })?
            };
            tokens.push(Token {
                kind: Tk::Real(number),
                column: token_column,
            });
            continue;
        }
        if c.is_ascii_alphabetic() {
            let start = at;
            while at < source.len() {
                check_cancelled(cancelled, column, &mut next_check, line)?;
                let byte = source.as_bytes()[at];
                if byte.is_ascii_alphanumeric() {
                    at += 1;
                    column += 1;
                } else {
                    break;
                }
            }
            lexeme(token_column - 1..column - 1, true);
            let name = &source[start..at];
            if cancelled.is_none() && !valid_identifier(name) {
                return Err(Diagnostic {
                    span: Span {
                        line,
                        column: token_column,
                    },
                    message: "un identificateur LSE doit contenir une lettre suivie d'au plus quatre lettres ou chiffres".into(),
                });
            }
            tokens.push(Token {
                kind: Tk::Name(name.to_owned()),
                column: token_column,
            });
            continue;
        }
        if cancelled.is_some() {
            at += c.len_utf8();
            column += 1;
            continue;
        }
        return Err(Diagnostic {
            span: Span {
                line,
                column: token_column,
            },
            message: format!("caractère non documenté `{c}`"),
        });
    }
    tokens.push(Token {
        kind: Tk::Eof,
        column,
    });
    Ok(tokens)
}

fn check_cancelled(
    cancelled: Option<&dyn Fn() -> bool>,
    column: usize,
    next_check: &mut usize,
    line: usize,
) -> Result<(), Diagnostic> {
    if column >= *next_check {
        if cancelled.is_some_and(|check| check()) {
            return Err(Diagnostic {
                span: Span { line, column },
                message: "inspection cancelled".into(),
            });
        }
        *next_check = column.saturating_add(4096);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Tk, lex};

    #[test]
    fn lexer_preserves_unicode_columns_and_escaped_quotes() {
        let tokens = lex("'أ🙂''x' >= 2", 3).expect("expression should tokenize");

        assert_eq!(tokens[0].column, 1);
        assert_eq!(tokens[0].kind, Tk::Text("أ🙂'x".to_owned()));
        assert_eq!(tokens[1].column, 9);
        assert_eq!(tokens[1].kind, Tk::Ge);
        assert_eq!(tokens[2].column, 12);
        assert_eq!(tokens[2].kind, Tk::Real(2.0));
    }
}
