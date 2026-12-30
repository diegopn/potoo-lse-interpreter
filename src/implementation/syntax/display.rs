use super::*;

pub(super) fn parse_display(source: &str, line: usize) -> Result<Stmt, Vec<Diagnostic>> {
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

pub(in crate::implementation) fn find_format_end(source: &str) -> Option<usize> {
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

pub(super) fn parse_display_formats(
    source: &str,
    line: usize,
) -> Result<Vec<DisplayFormat>, Vec<Diagnostic>> {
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
pub(super) fn split_commas(source: &str) -> Vec<&str> {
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
