fn lex(source: &str, line: usize) -> Result<Vec<Token>, Diagnostic> {
    let chars: Vec<char> = source.chars().collect();
    let mut at = 0;
    let mut tokens = Vec::new();
    while at < chars.len() {
        let c = chars[at];
        let column = at + 1;
        if c.is_whitespace() {
            at += 1;
            continue;
        }
        if c == '.' && at + 5 < chars.len() && chars[at + 5] == '.' {
            let word: String = chars[at + 1..at + 5].iter().collect();
            if word.eq_ignore_ascii_case("VRAI") || word.eq_ignore_ascii_case("FAUX") {
                tokens.push(Token {
                    kind: Tk::Boolean(word.eq_ignore_ascii_case("VRAI")),
                    column,
                });
                at += 6;
                continue;
            }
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
            at += 1;
            if (c == '<' || c == '>') && chars.get(at) == Some(&'=') {
                at += 1;
                kind = if c == '<' { Tk::Le } else { Tk::Ge };
            }
            tokens.push(Token { kind, column });
            continue;
        }
        if c == '\'' {
            at += 1;
            let mut text = String::new();
            while at < chars.len() {
                if chars[at] == '\'' {
                    if chars.get(at + 1) == Some(&'\'') {
                        text.push('\'');
                        at += 2;
                        continue;
                    }
                    at += 1;
                    break;
                }
                text.push(chars[at]);
                at += 1;
            }
            if at > chars.len() || chars.get(at.saturating_sub(1)) != Some(&'\'') {
                return Err(Diagnostic {
                    span: Span { line, column },
                    message: "chaîne non terminée".into(),
                });
            }
            tokens.push(Token {
                kind: Tk::Text(text),
                column,
            });
            continue;
        }
        if c.is_ascii_digit() || c == '.' && chars.get(at + 1).is_some_and(|x| x.is_ascii_digit()) {
            let start = at;
            at += 1;
            while at < chars.len() && (chars[at].is_ascii_digit() || chars[at] == '.') {
                at += 1;
            }
            let value: String = chars[start..at].iter().collect();
            let n = value.parse().map_err(|_| Diagnostic {
                span: Span { line, column },
                message: "constante numérique incorrecte".into(),
            })?;
            tokens.push(Token {
                kind: Tk::Real(n),
                column,
            });
            continue;
        }
        if c.is_ascii_alphabetic() {
            let start = at;
            at += 1;
            while at < chars.len() && chars[at].is_ascii_alphanumeric() {
                at += 1;
            }
            let name: String = chars[start..at].iter().collect();
            if !valid_identifier(&name) {
                return Err(Diagnostic {
                    span: Span { line, column },
                    message: "un identificateur LSE doit contenir une lettre suivie d'au plus quatre lettres ou chiffres".into(),
                });
            }
            tokens.push(Token {
                kind: Tk::Name(name),
                column,
            });
            continue;
        }
        return Err(Diagnostic {
            span: Span { line, column },
            message: format!("caractère non documenté `{c}`"),
        });
    }
    tokens.push(Token {
        kind: Tk::Eof,
        column: source.chars().count() + 1,
    });
    Ok(tokens)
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
