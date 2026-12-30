use super::*;
use crate::catalog::keyword as kw;

pub(super) struct ExprParser {
    tokens: Vec<Token>,
    at: usize,
    line: usize,
    depth: usize,
    binary_nodes: usize,
}
impl ExprParser {
    pub(super) fn parse(source: &str, line: usize) -> Result<Expr, Diagnostic> {
        let tokens = lex(source, line)?;
        let mut p = Self {
            tokens,
            at: 0,
            line,
            depth: 0,
            binary_nodes: 0,
        };
        let e = p.expr(0)?;
        if p.current().kind != Tk::Eof {
            return Err(p.error("texte après l'expression"));
        }
        Ok(e)
    }
    fn expr(&mut self, min: u8) -> Result<Expr, Diagnostic> {
        const MAX_DEPTH: usize = 64;
        if self.depth >= MAX_DEPTH {
            return Err(self.error("limite d’imbrication de l’expression dépassée"));
        }
        self.depth += 1;
        let result = self.expr_inner(min);
        self.depth -= 1;
        result
    }
    fn expr_inner(&mut self, min: u8) -> Result<Expr, Diagnostic> {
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
            // Left-associative chains also create deeply nested expression trees.
            if self.binary_nodes >= 64 {
                return Err(self.error("limite de complexité de l’expression dépassée"));
            }
            self.binary_nodes += 1;
            self.at += 1;
            if matches!(self.current().kind, Tk::Plus | Tk::Minus) {
                return Err(self.error(
                    "parenthétez l’opérande signé après un opérateur binaire, par exemple 3 + (-2)",
                ));
            }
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
            Tk::Name(n) if n.eq_ignore_ascii_case(kw::SI) => {
                self.at += 1;
                let condition = self.expr(0)?;
                self.expect_name(kw::ALORS, "ALORS attendu dans l'expression conditionnelle")?;
                let yes = self.expr(0)?;
                self.expect_name(kw::SINON, "SINON attendu dans l'expression conditionnelle")?;
                let no = self.expr(0)?;
                Ok(Expr::Conditional(
                    Box::new(condition),
                    Box::new(yes),
                    Box::new(no),
                ))
            }
            Tk::Name(n) if n.eq_ignore_ascii_case(kw::NON) => {
                self.at += 1;
                Ok(Expr::Unary(Unary::Not, Box::new(self.expr(6)?)))
            }
            Tk::Name(n) => {
                self.at += 1;
                if n.eq_ignore_ascii_case(kw::DAT) && self.current().kind != Tk::LParen {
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
            Tk::Name(s) if s.eq_ignore_ascii_case(kw::OU) => (Op::Or, 1),
            Tk::Name(s) if s.eq_ignore_ascii_case(kw::ET) => (Op::And, 2),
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
