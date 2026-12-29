use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn call(&mut self, name: &str, args: &[Expr]) -> Result<Value, RuntimeError> {
        let key = name.to_ascii_uppercase();
        if matches!(key.as_str(), "TEM" | "TZL" | "NIV" | "TYP" | "IND") {
            let expected = match key.as_str() {
                "TEM" | "TZL" | "NIV" => &[0_usize][..],
                "TYP" => &[1][..],
                "IND" => &[1, 2][..],
                _ => unreachable!(),
            };
            if !expected.contains(&args.len()) {
                return Err(fail(format!(
                    "{key} n'accepte pas {} paramètre(s)",
                    args.len()
                )));
            }
            if key == "TYP" && !matches!(args.first(), Some(Expr::Variable(_))) {
                return Err(fail("TYP attend un identificateur"));
            }
            if key == "IND" && !matches!(args.first(), Some(Expr::Variable(_))) {
                return Err(fail("IND attend un identificateur en premier paramètre"));
            }
            let mut arguments = Vec::with_capacity(args.len());
            for (index, expression) in args.iter().enumerate() {
                if index == 0 && matches!(key.as_str(), "TYP" | "IND") {
                    if let Expr::Variable(identifier) = expression {
                        arguments.push(SystemArgument::Identifier(identifier.clone()));
                        continue;
                    }
                }
                arguments.push(match self.eval(expression)? {
                    Value::Real(number) => SystemArgument::Number(number),
                    Value::Text(text) => SystemArgument::Text(text),
                    Value::Boolean(value) => SystemArgument::Boolean(value),
                    Value::Array(_) | Value::Procedure(_) | Value::Graphic(_) => {
                        return Err(fail(format!("argument invalide pour {key}")));
                    }
                });
            }
            let value = self.host.system_function(&key, &arguments).map_err(fail)?;
            if !value.is_finite() {
                return Err(fail(format!("{key} a renvoyé une valeur non finie")));
            }
            return Ok(Value::Real(value));
        }
        match key.as_str() {
            "ALE" => {
                if args.len() != 1 || as_real(self.eval(&args[0])?)? != 1.0 {
                    return Err(fail("ALE(1) est la seule forme documentée"));
                }
                let n = self.host.random_unit().map_err(fail)?;
                if !(0.0 < n && n < 1.0) {
                    return Err(fail(
                        "le service aléatoire doit renvoyer une valeur strictement entre 0 et 1",
                    ));
                }
                Ok(Value::Real(n))
            }
            "VEC" | "VEQ" | "VEX" | "VEY" | "MTF" | "REF" | "ROT" | "TRN" | "SMX" | "SMY"
            | "SMO" | "AFX" | "AFY" | "MAT" | "HOM" => self.graphics_function(&key, args),
            "DAT" => {
                if !args.is_empty() {
                    return Err(fail("DAT n'accepte aucun argument"));
                }
                Ok(Value::Text(self.host.date_time().map_err(fail)?))
            }
            "ICH" => {
                self.arity(name, args, 1)?;
                let text = as_text(self.eval(&args[0])?)?;
                Ok(Value::Text(text.chars().rev().collect()))
            }
            "TMA" | "TMI" => {
                self.arity(name, args, 1)?;
                let text = as_text(self.eval(&args[0])?)?;
                let converted = if key == "TMA" {
                    text.to_uppercase()
                } else {
                    text.to_lowercase()
                };
                Ok(Value::Text(converted))
            }
            "REP" => {
                self.arity(name, args, 2)?;
                let text = as_text(self.eval(&args[0])?)?;
                let count = as_integer(self.eval(&args[1])?)?;
                let count = usize::try_from(count)
                    .map_err(|_| fail("REP attend une répétition entière non négative"))?;
                if text.is_empty() || count == 0 {
                    return Ok(Value::Text(String::new()));
                }
                let capacity = text
                    .len()
                    .checked_mul(count)
                    .filter(|size| *size <= 16 * 1024 * 1024)
                    .ok_or_else(|| fail("le résultat de REP dépasse la limite de chaîne"))?;
                let mut result = String::new();
                result
                    .try_reserve_exact(capacity)
                    .map_err(|_| fail("mémoire insuffisante pour le résultat de REP"))?;
                for _ in 0..count {
                    result.push_str(&text);
                }
                Ok(Value::Text(result))
            }
            "RAC" | "ABS" | "ENT" | "SIN" | "COS" | "TAN" | "EXP" | "LGN" | "ATG" => {
                self.arity(name, args, 1)?;
                let input = as_real(self.eval(&args[0])?)?;
                if !input.is_finite() {
                    return Err(fail("l'argument numérique doit être fini"));
                }
                let value = match key.as_str() {
                    "RAC" if input >= 0.0 => input.sqrt(),
                    "RAC" => return Err(fail("RAC attend un argument positif ou nul")),
                    "ABS" => input.abs(),
                    "ENT" => input.floor(),
                    "SIN" => input.sin(),
                    "COS" => input.cos(),
                    "TAN" => input.tan(),
                    "EXP" => input.exp(),
                    "LGN" if input > 0.0 => input.ln(),
                    "LGN" => return Err(fail("LGN attend un argument strictement positif")),
                    "ATG" => input.atan(),
                    _ => unreachable!(),
                };
                if !value.is_finite() {
                    return Err(fail("le résultat de la fonction numérique n'est pas fini"));
                }
                Ok(Value::Real(value))
            }
            "CCA" => {
                self.arity(name, args, 1)?;
                Ok(Value::Text(as_real(self.eval(&args[0])?)?.to_string()))
            }
            "EQC" => {
                self.arity(name, args, 1)?;
                let n = as_integer(self.eval(&args[0])?)?;
                if !(0..128).contains(&n) {
                    return Err(fail("EQC attend un code ASCII entre 0 et 127"));
                }
                Ok(Value::Text(char::from_u32(n as u32).unwrap().to_string()))
            }
            "LGR" => {
                self.arity(name, args, 1)?;
                Ok(Value::Real(
                    as_text(self.eval(&args[0])?)?.chars().count() as f64
                ))
            }
            "POS" => {
                self.arity(name, args, 3)?;
                let text = as_text(self.eval(&args[0])?)?;
                let start = as_index(self.eval(&args[1])?)?;
                let needle = as_text(self.eval(&args[2])?)?;
                Ok(Value::Real(find_text_position(&text, &needle, start) as f64))
            }
            "RCC" => self.compare_text(args),
            "SCH" => self.substring_function(args),
            "MCH" => self.modify_text(args),
            "PTR" => self.pointer_function(args),
            "GRL" => self.letters_function(args),
            "CNB" => self.numeric_conversion(args),
            "EQN" => {
                if !(1..=2).contains(&args.len()) {
                    return Err(fail("EQN attend une chaîne et une position optionnelle"));
                }
                let text = as_text(self.eval(&args[0])?)?;
                let pos = if let Some(position) = args.get(1) {
                    as_index(self.eval(position)?)?
                } else {
                    1
                };
                let c = text
                    .chars()
                    .nth(pos - 1)
                    .ok_or_else(|| fail("position EQN hors limites"))?;
                Ok(Value::Real(c as u32 as f64))
            }
            "SKP" => self.skip_function(args),
            _ => Err(fail(&format!(
                "fonction LSE `{name}` sans règle documentée"
            ))),
        }
    }
    pub(super) fn substring_function(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
        if !(3..=4).contains(&args.len()) {
            return Err(fail("SCH/PTR attendent trois paramètres, avec δ optionnel"));
        }
        let source = as_text(self.eval(&args[0])?)?;
        let start = as_index(self.eval(&args[1])?)?;
        let criterion = self.eval(&args[2])?;
        let bounds = substring_bounds(&source, start, criterion)?;
        if args.len() == 4 {
            let Expr::Variable(name) = &args[3] else {
                return Err(fail("δ doit être un identificateur numérique"));
            };
            self.assign_numeric_output(name, (bounds.end + 1) as f64)?;
        }
        Ok(Value::Text(
            source[bounds.byte_begin..bounds.byte_end].to_owned(),
        ))
    }
    pub(super) fn compare_text(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
        if !(2..=3).contains(&args.len()) {
            return Err(fail(
                "RCC attend deux chaînes et un ordre optionnel de 256 caractères",
            ));
        }
        let left = as_text(self.eval(&args[0])?)?;
        let right = as_text(self.eval(&args[1])?)?;
        let order = if let Some(expression) = args.get(2) {
            let order = as_text(self.eval(expression)?)?;
            let characters = order.chars().collect::<Vec<_>>();
            if characters.len() != 256 {
                return Err(fail(
                    "l'ordre fourni à RCC doit contenir exactement 256 caractères",
                ));
            }
            let mut positions = HashMap::with_capacity(characters.len());
            for (position, character) in characters.into_iter().enumerate() {
                if positions.insert(character, position).is_some() {
                    return Err(fail(
                        "l'ordre fourni à RCC doit contenir des caractères uniques",
                    ));
                }
            }
            Some(positions)
        } else {
            None
        };
        let comparison = if let Some(positions) = order {
            let rank = |text: &str| -> Result<Vec<usize>, RuntimeError> {
                text.chars()
                    .map(|character| {
                        positions.get(&character).copied().ok_or_else(|| {
                            fail(&format!(
                                "le caractère `{character}` n'existe pas dans l'ordre fourni à RCC"
                            ))
                        })
                    })
                    .collect()
            };
            rank(&left)?.cmp(&rank(&right)?)
        } else {
            left.chars().cmp(right.chars())
        };
        let result = match comparison {
            std::cmp::Ordering::Less => -1.0,
            std::cmp::Ordering::Equal => 0.0,
            std::cmp::Ordering::Greater => 1.0,
        };
        Ok(Value::Real(result))
    }
    pub(super) fn pointer_function(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
        if !(2..=3).contains(&args.len()) {
            return Err(fail("PTR attend deux paramètres et un critère optionnel"));
        }
        let source = as_text(self.eval(&args[0])?)?;
        let start = as_index(self.eval(&args[1])?)?;
        let end = if let Some(criterion) = args.get(2) {
            let criterion = self.eval(criterion)?;
            substring_bounds(&source, start, criterion)?.end
        } else {
            let character_count = source.chars().count();
            let begin = start.saturating_sub(1).min(character_count);
            source
                .chars()
                .enumerate()
                .skip(begin)
                .find(|(_, character)| !character.is_alphabetic())
                .map(|(index, _)| index)
                .unwrap_or(character_count)
        };
        Ok(Value::Real((end + 1) as f64))
    }
    pub(super) fn modify_text(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
        self.arity("MCH", args, 4)?;
        let source = as_text(self.eval(&args[0])?)?;
        let start = as_index(self.eval(&args[1])?)?;
        let criterion = self.eval(&args[2])?;
        let replacement = as_text(self.eval(&args[3])?)?;
        let bounds = substring_bounds(&source, start, criterion)?;
        let retained_length = source
            .len()
            .saturating_sub(bounds.byte_end - bounds.byte_begin);
        let mut modified = String::with_capacity(retained_length.saturating_add(replacement.len()));
        modified.push_str(&source[..bounds.byte_begin]);
        modified.push_str(&replacement);
        modified.push_str(&source[bounds.byte_end..]);
        Ok(Value::Text(modified))
    }
    pub(super) fn skip_function(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
        if !(2..=3).contains(&args.len()) {
            return Err(fail("SKP attend deux paramètres et une chaîne optionnelle"));
        }
        let text = as_text(self.eval(&args[0])?)?;
        let start = as_index(self.eval(&args[1])?)?;
        let skipped = match args.get(2) {
            Some(expression) => Some(as_text(self.eval(expression)?)?),
            None => None,
        };
        let position = skip_text_position(&text, start, skipped.as_deref());
        Ok(Value::Real(position as f64))
    }
    pub(super) fn letters_function(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
        if !(2..=3).contains(&args.len()) {
            return Err(fail("GRL attend deux paramètres et δ optionnel"));
        }
        let source = as_text(self.eval(&args[0])?)?;
        let start = as_index(self.eval(&args[1])?)?;
        let bounds = letter_sequence_bounds(&source, start);
        if args.len() == 3 {
            let Expr::Variable(name) = &args[2] else {
                return Err(fail("δ doit être un identificateur numérique"));
            };
            self.assign_numeric_output(name, (bounds.end + 1) as f64)?;
        }
        Ok(Value::Text(
            source[bounds.byte_begin..bounds.byte_end].to_owned(),
        ))
    }
    pub(super) fn numeric_conversion(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
        if !(2..=3).contains(&args.len()) {
            return Err(fail("CNB attend deux paramètres et un résultat optionnel"));
        }
        let source = as_text(self.eval(&args[0])?)?;
        let start = as_index(self.eval(&args[1])?)?;
        let (value, next_position) = parse_numeric_prefix(&source, start)?;
        if let Some(cursor) = args.get(2) {
            let Expr::Variable(name) = cursor else {
                return Err(fail("δ doit être un identificateur numérique"));
            };
            self.assign_numeric_output(name, next_position as f64)?;
        }
        Ok(Value::Real(value))
    }
    pub(super) fn assign_numeric_output(
        &mut self,
        name: &str,
        value: f64,
    ) -> Result<(), RuntimeError> {
        if self.variable_kind(name) != VariableKind::Real {
            return Err(fail(&format!("`{name}` doit être une variable numérique")));
        }
        self.set_variable(name, Value::Real(value))
    }
}
