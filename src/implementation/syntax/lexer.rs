fn lex(source: &str, line: usize) -> Result<Vec<Token>, Diagnostic> {
    let mut at = 0;
    let mut column = 1;
    let mut tokens = Vec::new();
    while at < source.len() {
        let c = source[at..]
            .chars()
            .next()
            .expect("byte offset must point to a character boundary");
        let token_column = column;
        if c.is_whitespace() {
            at += c.len_utf8();
            column += 1;
            continue;
        }
        if c == '.'
            && source
                .as_bytes()
                .get(at..at + 6)
                .is_some_and(|literal| {
                    literal[0] == b'.'
                        && literal[5] == b'.'
                        && (literal[1..5].eq_ignore_ascii_case(b"VRAI")
                            || literal[1..5].eq_ignore_ascii_case(b"FAUX"))
                })
        {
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
            if !closed && source[..at].chars().next_back() != Some('\'') {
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
                let byte = source.as_bytes()[at];
                if byte.is_ascii_digit() || byte == b'.' {
                    at += 1;
                    column += 1;
                } else {
                    break;
                }
            }
            let raw = &source[start..at];
            let number = raw.parse().map_err(|_| Diagnostic {
                span: Span {
                    line,
                    column: token_column,
                },
                message: "constante numérique incorrecte".into(),
            })?;
            tokens.push(Token {
                kind: Tk::Real(number),
                column: token_column,
            });
            continue;
        }
        if c.is_ascii_alphabetic() {
            let start = at;
            while at < source.len() {
                let byte = source.as_bytes()[at];
                if byte.is_ascii_alphanumeric() {
                    at += 1;
                    column += 1;
                } else {
                    break;
                }
            }
            let name = &source[start..at];
            if !valid_identifier(name) {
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

struct ExprParser {
    tokens: Vec<Token>,
    at: usize,
    line: usize,
}
impl ExprParser {
    fn parse(source: &str, line: usize) -> Result<Expr, Diagnostic> {
        let tokens = lex(source, line)?;
        let mut p = Self {
            tokens,
            at: 0,
            line,
        };
        let e = p.expr(0)?;
        if p.current().kind != Tk::Eof {
            return Err(p.error("texte après l'expression"));
        }
        Ok(e)
    }
    fn expr(&mut self, min: u8) -> Result<Expr, Diagnostic> {
        let mut left = self.prefix()?;
        loop {
            if self.current().kind == Tk::LBracket {
                let Expr::Variable(name) = left else {
                    break;
                };
                self.at += 1;
                let mut indices = Vec::new();
                if self.current().kind != Tk::RBracket {
                    loop {
                        indices.push(self.expr(0)?);
                        if self.take(&Tk::Comma) {
                            continue;
                        }
                        break;
                    }
                }
                self.expect(Tk::RBracket, "] attendu")?;
                if indices.is_empty() {
                    return Err(self.error("un indice de tableau est attendu"));
                }
                left = Expr::Index(name, indices);
                continue;
            }
            if self.current().kind == Tk::LParen {
                if let Expr::Variable(name) = left {
                    self.at += 1;
                    let mut args = Vec::new();
                    if self.current().kind != Tk::RParen {
                        loop {
                            args.push(self.expr(0)?);
                            if self.take(&Tk::Comma) {
                                continue;
                            }
                            break;
                        }
                    }
                    self.expect(Tk::RParen, ") attendu")?;
                    left = Expr::Call(name, args);
                    continue;
                }
            }
            let Some((op, prec)) = self.operator() else {
                break;
            };
            if prec < min {
                break;
            }
            self.at += 1;
            let right = self.expr(if matches!(op, Op::Power) {
                prec
            } else {
                prec + 1
            })?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }
    fn prefix(&mut self) -> Result<Expr, Diagnostic> {
        let t = self.current().clone();
        match t.kind {
            Tk::Real(n) => {
                self.at += 1;
                Ok(Expr::Real(n))
            }
            Tk::Text(s) => {
                self.at += 1;
                Ok(Expr::Text(s))
            }
            Tk::Boolean(value) => {
                self.at += 1;
                Ok(Expr::Boolean(value))
            }
            Tk::Name(n) if n.eq_ignore_ascii_case("SI") => {
                self.at += 1;
                let condition = self.expr(0)?;
                self.expect_name("ALORS", "ALORS attendu dans l'expression conditionnelle")?;
                let yes = self.expr(0)?;
                self.expect_name("SINON", "SINON attendu dans l'expression conditionnelle")?;
                let no = self.expr(0)?;
                Ok(Expr::Conditional(
                    Box::new(condition),
                    Box::new(yes),
                    Box::new(no),
                ))
            }
            Tk::Name(n) if n.eq_ignore_ascii_case("NON") => {
                self.at += 1;
                Ok(Expr::Unary(Unary::Not, Box::new(self.expr(6)?)))
            }
            Tk::Name(n) => {
                self.at += 1;
                if n.eq_ignore_ascii_case("DAT") && self.current().kind != Tk::LParen {
                    Ok(Expr::Call(n, Vec::new()))
                } else {
                    Ok(Expr::Variable(n))
                }
            }
            Tk::Ampersand => {
                self.at += 1;
                let Tk::Name(name) = self.current().kind.clone() else {
                    return Err(self.error("identificateur attendu après &"));
                };
                self.at += 1;
                if self.current().kind == Tk::LParen {
                    self.at += 1;
                    let mut args = Vec::new();
                    if self.current().kind != Tk::RParen {
                        loop {
                            args.push(self.expr(0)?);
                            if self.take(&Tk::Comma) {
                                continue;
                            }
                            break;
                        }
                    }
                    self.expect(Tk::RParen, ") attendu")?;
                    Ok(Expr::ProcedureCall(name, args))
                } else {
                    Ok(Expr::ProcedureReference(name))
                }
            }
            Tk::Minus => {
                self.at += 1;
                Ok(Expr::Unary(Unary::Negate, Box::new(self.expr(6)?)))
            }
            Tk::LParen => {
                self.at += 1;
                let e = self.expr(0)?;
                self.expect(Tk::RParen, ") attendu")?;
                Ok(e)
            }
            _ => Err(Diagnostic {
                span: Span {
                    line: self.line,
                    column: t.column,
                },
                message: "expression attendue".into(),
            }),
        }
    }
    fn operator(&self) -> Option<(Op, u8)> {
        let x = match &self.current().kind {
            Tk::Name(s) if s.eq_ignore_ascii_case("OU") => (Op::Or, 1),
            Tk::Name(s) if s.eq_ignore_ascii_case("ET") => (Op::And, 2),
            Tk::Eq => (Op::Eq, 3),
            Tk::Ne => (Op::Ne, 3),
            Tk::Lt => (Op::Lt, 3),
            Tk::Le => (Op::Le, 3),
            Tk::Gt => (Op::Gt, 3),
            Tk::Ge => (Op::Ge, 3),
            Tk::Colon => (Op::Juxtapose, 3),
            Tk::Percent => (Op::Superpose, 3),
            Tk::Plus => (Op::Add, 4),
            Tk::Minus => (Op::Sub, 4),
            Tk::Bang => (Op::Concat, 4),
            Tk::Star => (Op::Mul, 5),
            Tk::Slash => (Op::Div, 5),
            Tk::Power => (Op::Power, 6),
            _ => return None,
        };
        Some(x)
    }
    fn current(&self) -> &Token {
        &self.tokens[self.at.min(self.tokens.len() - 1)]
    }
    fn take(&mut self, k: &Tk) -> bool {
        if std::mem::discriminant(&self.current().kind) == std::mem::discriminant(k) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, k: Tk, msg: &str) -> Result<(), Diagnostic> {
        if self.take(&k) {
            Ok(())
        } else {
            Err(self.error(msg))
        }
    }
    fn expect_name(&mut self, expected: &str, msg: &str) -> Result<(), Diagnostic> {
        if matches!(&self.current().kind, Tk::Name(name) if name.eq_ignore_ascii_case(expected)) {
            self.at += 1;
            Ok(())
        } else {
            Err(self.error(msg))
        }
    }
    fn error(&self, msg: &str) -> Diagnostic {
        Diagnostic {
            span: Span {
                line: self.line,
                column: self.current().column,
            },
            message: msg.into(),
        }
    }
}
