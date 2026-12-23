use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn call_procedure(
        &mut self,
        name: &str,
        arguments: &[Expr],
    ) -> Result<Flow, RuntimeError> {
        let procedure_name = match self.get_variable(name) {
            Some(Value::Procedure(procedure)) => procedure,
            _ => name.to_ascii_lowercase(),
        };
        if !self.procedures.contains_key(&procedure_name) {
            if let Some(source) = self
                .host
                .load_procedure_source(&procedure_name)
                .map_err(fail)?
            {
                let loaded =
                    super::syntax::parse_procedure_definitions(&source).map_err(|diagnostics| {
                        fail(
                            diagnostics
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                                .join("\n"),
                        )
                    })?;
                self.procedures
                    .extend(loaded.into_iter().map(|(name, mut procedure)| {
                        procedure.external_source = Some(procedure_name.clone());
                        (name, Arc::new(procedure))
                    }));
            }
        }
        let procedure = self
            .procedures
            .get(&procedure_name)
            .cloned()
            .ok_or_else(|| fail(format!("procédure `&{procedure_name}` non définie")))?;
        if arguments.len() != procedure.parameters.len() {
            return Err(fail(format!(
                "`&{}` attend {} paramètre(s), reçu {}",
                procedure.name,
                procedure.parameters.len(),
                arguments.len()
            )));
        }
        if self.frames.len() >= MAX_CALL_DEPTH {
            return Err(fail(format!(
                "limite de récursion dépassée ({MAX_CALL_DEPTH} appels imbriqués)"
            )));
        }

        let mut frame = CallFrame {
            procedure: Arc::clone(&procedure),
            values: HashMap::new(),
            aliases: HashMap::new(),
            graphic_variables: HashMap::new(),
            declared_strings: HashSet::new(),
            declared_booleans: HashSet::new(),
        };
        for (parameter, argument) in procedure.parameters.iter().zip(arguments) {
            if procedure.procedure_parameters.contains(parameter) {
                let value = self.eval(argument)?;
                let Value::Procedure(procedure_name) = value else {
                    return Err(fail(format!(
                        "le paramètre `&{parameter}` doit recevoir une procédure"
                    )));
                };
                frame
                    .values
                    .insert(parameter.clone(), Value::Procedure(procedure_name));
            } else if procedure.by_value.contains(parameter) {
                let value = self.eval(argument)?;
                if matches!(value, Value::Array(_)) {
                    return Err(fail(format!(
                        "le paramètre `{parameter}` est passé par valeur et ne peut recevoir un tableau"
                    )));
                }
                frame.values.insert(parameter.clone(), value);
            } else {
                let location = self.reference_for_argument(argument)?;
                frame.aliases.insert(parameter.clone(), location);
            }
        }

        self.frames.push(frame);
        let depth = self.frames.len();
        let result = self.execute_lines(&procedure.lines, &procedure.labels);
        self.frames.pop();
        self.loop_states
            .retain(|(frame_depth, _), _| *frame_depth < depth);
        result
    }
}
