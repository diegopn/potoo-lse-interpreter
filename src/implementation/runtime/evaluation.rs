use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn eval(&mut self, expr: &Expr) -> Result<Value, RuntimeError> {
        match expr {
            Expr::Real(n) => Ok(Value::Real(*n)),
            Expr::Text(s) => Ok(Value::Text(s.clone())),
            Expr::Boolean(value) => Ok(Value::Boolean(*value)),
            Expr::Variable(name) => match self.get_variable(name) {
                Some(Value::Array(_)) => Err(fail(format!(
                    "le tableau `{name}` doit être utilisé avec des indices"
                ))),
                Some(value) => Ok(value),
                None => Err(fail(&format!("variable `{name}` non définie"))),
            },
            Expr::ProcedureReference(name) => {
                if let Some(Value::Procedure(procedure)) = self.get_variable(name) {
                    Ok(Value::Procedure(procedure))
                } else if self.procedures.contains_key(&name.to_ascii_lowercase()) {
                    Ok(Value::Procedure(name.to_ascii_lowercase()))
                } else {
                    Err(fail(format!("procédure `&{name}` non définie")))
                }
            }
            Expr::ProcedureCall(name, arguments) => match self.call_procedure(name, arguments)? {
                Flow::Return(Some(value)) => Ok(value),
                Flow::Terminate => Err(fail("le programme s'est terminé dans une procédure")),
                Flow::Jump(label) | Flow::JumpAfter(label) => {
                    Err(fail(format!("étiquette {label} inconnue")))
                }
                Flow::Return(None) | Flow::Next => {
                    Err(fail(format!("`&{name}` ne retourne aucune valeur")))
                }
            },
            Expr::Conditional(condition, yes, no) => {
                if as_bool(self.eval(condition)?)? {
                    self.eval(yes)
                } else {
                    self.eval(no)
                }
            }
            Expr::Index(name, index_expressions) => {
                let indices = self.eval_array_indices(index_expressions)?;
                let array = self.array_reference(name)?;
                let array = array.borrow();
                let offset = array.offset(&indices)?;
                array
                    .elements
                    .get(offset)
                    .cloned()
                    .ok_or_else(|| fail("indice de tableau hors limites"))
            }
            Expr::Unary(op, e) => {
                let v = self.eval(e)?;
                match op {
                    Unary::Negate => Ok(Value::Real(-as_real(v)?)),
                    Unary::Not => Ok(Value::Boolean(!as_bool(v)?)),
                }
            }
            Expr::Binary(a, op, b) => {
                let left = self.eval(a)?;
                if matches!(op, Op::And) && !as_bool(left.clone())? {
                    return Ok(Value::Boolean(false));
                }
                if matches!(op, Op::Or) && as_bool(left.clone())? {
                    return Ok(Value::Boolean(true));
                }
                let right = self.eval(b)?;
                self.binary(left, *op, right)
            }
            Expr::Call(name, args) => self.call(name, args),
        }
    }
    pub(super) fn array_reference(&self, name: &str) -> Result<ArrayReference, RuntimeError> {
        match self.get_variable(name) {
            Some(Value::Array(array)) => Ok(array.clone()),
            Some(_) => Err(fail(format!("`{name}` n'est pas un tableau"))),
            None if self.array_is_declared(name) => {
                Err(fail(format!("le tableau `{name}` n'a pas été alloué")))
            }
            None => Err(fail(format!("tableau `{name}` non déclaré"))),
        }
    }
    pub(super) fn eval_array_indices(
        &mut self,
        expressions: &[Expr],
    ) -> Result<Vec<usize>, RuntimeError> {
        expressions
            .iter()
            .map(|expression| {
                let index = as_integer(self.eval(expression)?)?;
                usize::try_from(index)
                    .ok()
                    .filter(|index| *index >= crate::ARRAY_LOWER_BOUND as usize)
                    .ok_or_else(|| fail("les indices de tableau commencent à 1"))
            })
            .collect()
    }
    pub(super) fn binary(
        &mut self,
        left: Value,
        op: Op,
        right: Value,
    ) -> Result<Value, RuntimeError> {
        use Op::*;
        match op {
            Add => Ok(Value::Real(as_real(left)? + as_real(right)?)),
            Sub => Ok(Value::Real(as_real(left)? - as_real(right)?)),
            Mul => Ok(Value::Real(as_real(left)? * as_real(right)?)),
            Power => {
                let base = as_real(left)?;
                let exponent = as_real(right)?;
                let value = base.powf(exponent);
                if value.is_finite() {
                    Ok(Value::Real(value))
                } else {
                    Err(fail("résultat d'exponentiation hors du domaine numérique"))
                }
            }
            Div => {
                let d = as_real(right)?;
                if d == 0.0 {
                    Err(fail("division par zéro"))
                } else {
                    Ok(Value::Real(as_real(left)? / d))
                }
            }
            Concat => {
                let (Value::Text(mut a), Value::Text(b)) = (left, right) else {
                    return Err(fail("! concatène deux chaînes"));
                };
                a.push_str(&b);
                Ok(Value::Text(a))
            }
            Eq | Ne => {
                let equal = match (&left, &right) {
                    (Value::Real(a), Value::Real(b)) => a == b,
                    (Value::Text(a), Value::Text(b)) => a == b,
                    (Value::Boolean(a), Value::Boolean(b)) => a == b,
                    _ => return Err(fail("comparaison de types incompatibles")),
                };
                Ok(Value::Boolean(if matches!(op, Eq) {
                    equal
                } else {
                    !equal
                }))
            }
            Lt | Le | Gt | Ge => {
                let ordering = match (&left, &right) {
                    (Value::Real(a), Value::Real(b)) => a.partial_cmp(b),
                    (Value::Text(a), Value::Text(b)) => Some(a.cmp(b)),
                    _ => None,
                }
                .ok_or_else(|| fail("comparaison de types incompatibles"))?;
                Ok(Value::Boolean(match op {
                    Lt => ordering.is_lt(),
                    Le => !ordering.is_gt(),
                    Gt => ordering.is_gt(),
                    _ => !ordering.is_lt(),
                }))
            }
            And => Ok(Value::Boolean(as_bool(left)? && as_bool(right)?)),
            Or => Ok(Value::Boolean(as_bool(left)? || as_bool(right)?)),
            Juxtapose | Superpose => {
                let (Value::Graphic(Some(left)), Value::Graphic(Some(right))) = (left, right)
                else {
                    return Err(fail(
                        "les opérateurs graphiques attendent deux formes initialisées",
                    ));
                };
                if left.kind != GraphicType::Form || right.kind != GraphicType::Form {
                    return Err(fail(
                        "les opérateurs graphiques attendent deux valeurs FORME",
                    ));
                }
                let operator = if matches!(op, Juxtapose) { ':' } else { '%' };
                let result = self
                    .host
                    .graphics_operator(operator, &left, &right)
                    .map_err(fail)?;
                if result.handle.is_none() || result.kind != GraphicType::Form {
                    return Err(fail(
                        "l'opération graphique doit renvoyer une valeur FORME initialisée",
                    ));
                }
                Ok(Value::Graphic(Some(result)))
            }
        }
    }
    pub(super) fn arity(
        &self,
        name: &str,
        args: &[Expr],
        expected: usize,
    ) -> Result<(), RuntimeError> {
        if args.len() == expected {
            Ok(())
        } else {
            Err(fail(&format!(
                "{name} attend {expected} argument(s), reçu {}",
                args.len()
            )))
        }
    }
}
