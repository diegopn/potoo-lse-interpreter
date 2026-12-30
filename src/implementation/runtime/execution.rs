use super::*;
use crate::catalog::keyword as kw;

impl<H: Host> Interpreter<H> {
    pub(super) fn execute_lines(
        &mut self,
        lines: &[ProgramLine],
        labels: &HashMap<i64, usize>,
    ) -> Result<Flow, RuntimeError> {
        let mut pc = 0;
        while pc < lines.len() {
            let line = &lines[pc];
            if self.host.debug_enabled() && self.host.should_stop() {
                self.stopped = true;
                let location = self.location(line);
                self.last_error_location.get_or_insert(location);
                return Err(fail("exécution interrompue"));
            }
            self.steps_executed += 1;
            if self.steps_executed > self.step_limit {
                let location = self.location(line);
                self.last_error_location.get_or_insert(location);
                return Err(fail("limite d'exécution dépassée"));
            }
            if self.host.debug_enabled() && !self.host.debug_each_statement() {
                let location = self.location(line);
                let snapshot = self.debug_snapshot();
                if self.host.debug_event(&location, &snapshot) == DebugAction::Stop {
                    self.stopped = true;
                    self.last_error_location.get_or_insert(location);
                    return Err(fail("exécution interrompue"));
                }
            }
            let mut jumped = false;
            for (index, stmt) in line.statements.iter().enumerate() {
                let flow = self.execute(stmt, line, &[index]).map_err(|error| {
                    let location = self.location(line);
                    self.last_error_location.get_or_insert(location);
                    error
                })?;
                match flow {
                    Flow::Next => {}
                    flow @ (Flow::Jump(_) | Flow::JumpAfter(_)) => {
                        let (label, after) = match flow {
                            Flow::Jump(label) => (label, false),
                            Flow::JumpAfter(label) => (label, true),
                            _ => unreachable!(),
                        };
                        let Some(target) = labels.get(&label) else {
                            let location = self.location(line);
                            self.last_error_location.get_or_insert(location);
                            return Err(fail(format!("étiquette {label} inconnue")));
                        };
                        pc = *target + usize::from(after);
                        jumped = true;
                        break;
                    }
                    return_flow @ Flow::Return(_) => {
                        if self.frames.is_empty() {
                            let location = self.location(line);
                            self.last_error_location.get_or_insert(location);
                        }
                        return Ok(return_flow);
                    }
                    Flow::Terminate => return Ok(Flow::Terminate),
                }
            }
            if !jumped {
                let loop_header = self.loop_states.iter().find_map(|(header, state)| {
                    (header.0 == self.frames.len() && state.end_label == line.label)
                        .then_some(header.1)
                });
                if let Some(header) = loop_header {
                    let Some(target) = labels.get(&header) else {
                        let location = self.location(line);
                        self.last_error_location.get_or_insert(location);
                        return Err(fail(format!("étiquette de boucle {header} inconnue")));
                    };
                    pc = *target;
                } else {
                    pc += 1;
                }
            }
        }
        Ok(Flow::Next)
    }
    pub(super) fn execute(
        &mut self,
        stmt: &Stmt,
        source_line: &ProgramLine,
        path: &[usize],
    ) -> Result<Flow, RuntimeError> {
        let (column, stmt) = match stmt {
            Stmt::Located(column, inner) => (*column, inner.as_ref()),
            _ => (1, stmt),
        };
        if self.host.should_stop() {
            self.stopped = true;
            if self.last_error_location.is_none() {
                let mut location = self.location(source_line);
                location.source_column = column;
                self.last_error_location = Some(location);
            }
            return Err(fail("exécution interrompue"));
        }
        if self.host.debug_enabled() && self.host.debug_each_statement() {
            let mut location = self.location(source_line);
            location.source_column = column;
            let snapshot = self.debug_snapshot();
            if self.host.debug_statement(&location, path, &snapshot) == DebugAction::Stop
                || self.host.should_stop()
            {
                self.stopped = true;
                if self.last_error_location.is_none() {
                    self.last_error_location = Some(location);
                }
                return Err(fail("exécution interrompue"));
            }
        }
        let line = source_line.label;
        let result = match stmt {
            Stmt::Located(..) => unreachable!("statement location was unwrapped"),
            Stmt::Declaration(..) | Stmt::GraphicDeclaration(..) | Stmt::ArrayDeclaration(..) => {
                self.execute_declaration(stmt, line)
            }
            Stmt::Motif(..) | Stmt::GraphicCommand(..) => self.execute_graphic(stmt, line),
            Stmt::Assign(..) | Stmt::ArrayAssign(..) | Stmt::Free(..) => {
                self.execute_assignment(stmt, line)
            }
            Stmt::Jump(..)
            | Stmt::For { .. }
            | Stmt::If(..)
            | Stmt::Block(..)
            | Stmt::ProcedureCall(..)
            | Stmt::Return(..)
            | Stmt::Terminate => self.execute_control(stmt, line, source_line, path),
            Stmt::StoreRecord { .. }
            | Stmt::LoadRecord { .. }
            | Stmt::ExecuteProgram { .. }
            | Stmt::DeleteRecords { .. } => self.execute_external(stmt, line),
            Stmt::Read { .. } | Stmt::Display { .. } | Stmt::Pause => self.execute_io(stmt, line),
        };
        if result.is_err() && self.last_error_location.is_none() {
            let mut location = self.location(source_line);
            location.source_column = column;
            self.last_error_location = Some(location);
        }
        result
    }

    fn execute_declaration(&mut self, stmt: &Stmt, _line: i64) -> Result<Flow, RuntimeError> {
        match stmt {
            Stmt::Declaration(kind, names) => {
                for name in names {
                    let key = name.to_ascii_lowercase();
                    let local = self.local_frame_index(&key);
                    if let Some(index) = local {
                        let frame = &mut self.frames[index];
                        match kind {
                            VariableKind::Text => {
                                frame.declared_strings.insert(key.clone());
                            }
                            VariableKind::Boolean => {
                                frame.declared_booleans.insert(key.clone());
                            }
                            VariableKind::Graphic => {
                                frame
                                    .graphic_variables
                                    .entry(key.clone())
                                    .or_insert(GraphicType::Form);
                            }
                            VariableKind::Real => {}
                        }
                        if !frame.aliases.contains_key(&key)
                            && !frame.procedure.parameters.contains(&key)
                        {
                            frame.values.insert(key, default_value(*kind));
                        }
                    } else {
                        match kind {
                            VariableKind::Text => {
                                self.declared_strings.insert(key.clone());
                            }
                            VariableKind::Boolean => {
                                self.declared_booleans.insert(key.clone());
                            }
                            VariableKind::Graphic => {
                                self.graphic_variables
                                    .entry(key.clone())
                                    .or_insert(GraphicType::Form);
                            }
                            VariableKind::Real => {}
                        }
                        self.variables.insert(key, default_value(*kind));
                    }
                }
                Ok(Flow::Next)
            }
            Stmt::GraphicDeclaration(kind, names) => {
                for name in names {
                    let object = self.host.declare_graphic(name, *kind).map_err(fail)?;
                    if object.handle.is_none() || object.kind != *kind {
                        return Err(fail(format!(
                            "le service graphique a renvoyé une déclaration invalide pour `{name}`"
                        )));
                    }
                    self.set_variable(name, Value::Graphic(Some(object)))?;
                }
                Ok(Flow::Next)
            }
            Stmt::ArrayDeclaration(declarations) => {
                for declaration in declarations {
                    let mut dimensions = Vec::with_capacity(declaration.dimensions.len());
                    for expression in &declaration.dimensions {
                        let dimension = as_integer(self.eval(expression)?)?;
                        if dimension <= 0 {
                            return Err(fail(
                                "les dimensions du tableau doivent être des entiers positifs",
                            ));
                        }
                        dimensions.push(
                            usize::try_from(dimension)
                                .map_err(|_| fail("dimension de tableau trop grande"))?,
                        );
                    }
                    let element_count =
                        dimensions.iter().try_fold(1_usize, |product, dimension| {
                            product.checked_mul(*dimension)
                        });
                    let element_count = element_count
                        .filter(|count| *count <= MAX_ARRAY_ELEMENTS)
                        .ok_or_else(|| {
                            fail(format!(
                                "l'allocation du tableau dépasse la limite de {MAX_ARRAY_ELEMENTS} éléments"
                            ))
                        })?;
                    let default = default_value(declaration.kind);
                    let mut elements = Vec::new();
                    elements
                        .try_reserve_exact(element_count)
                        .map_err(|_| fail("mémoire insuffisante pour allouer le tableau"))?;
                    elements.resize_with(element_count, || default.clone());
                    self.set_variable(
                        &declaration.name,
                        Value::Array(Rc::new(RefCell::new(ArrayValue {
                            dimensions,
                            kind: declaration.kind,
                            elements,
                        }))),
                    )?;
                }
                Ok(Flow::Next)
            }
            _ => unreachable!("execute_declaration received an unrelated statement"),
        }
    }

    fn execute_graphic(&mut self, stmt: &Stmt, _line: i64) -> Result<Flow, RuntimeError> {
        match stmt {
            Stmt::Motif(code, expression) => {
                let code = as_text(self.eval(code)?)?;
                let Value::Graphic(Some(form)) = self.eval(expression)? else {
                    return Err(fail("MOTIF attend une forme graphique initialisée"));
                };
                if form.kind != GraphicType::Form {
                    return Err(fail("MOTIF attend une forme graphique de type FORME"));
                }
                self.host.define_motif(&code, &form).map_err(fail)?;
                Ok(Flow::Next)
            }
            Stmt::GraphicCommand(name, expressions) => {
                let arguments = self.graphics_arguments(expressions)?;
                match name.as_str() {
                    kw::TRACE => {
                        require_graphic_text(&arguments, 0, name)?;
                    }
                    kw::INSERER => {
                        require_graphic_object(&arguments, 0, GraphicType::Page, name)?;
                        require_graphic_object(&arguments, 1, GraphicType::Form, name)?;
                    }
                    kw::CADRER => {
                        require_graphic_object(&arguments, 0, GraphicType::Page, name)?;
                        for index in 1..5 {
                            require_graphic_number(&arguments, index, name)?;
                        }
                    }
                    kw::TRANSFERER => {
                        require_graphic_object(&arguments, 0, GraphicType::Page, name)?;
                        require_graphic_number(&arguments, 1, name)?;
                    }
                    kw::MARGER => {
                        for index in 0..5 {
                            require_graphic_number(&arguments, index, name)?;
                        }
                    }
                    kw::ALLUMER | kw::ETEINDRE | kw::NETTOYER => {
                        require_graphic_number(&arguments, 0, name)?;
                    }
                    kw::CIBLE => {}
                    _ => return Err(fail(format!("commande graphique `{name}` inconnue"))),
                }
                self.host.graphics_command(name, &arguments).map_err(fail)?;
                Ok(Flow::Next)
            }
            _ => unreachable!("execute_graphic received an unrelated statement"),
        }
    }

    fn execute_assignment(&mut self, stmt: &Stmt, _line: i64) -> Result<Flow, RuntimeError> {
        match stmt {
            Stmt::Assign(name, expr) => {
                let value = self.eval(expr)?;
                if (matches!(value, Value::Text(_))
                    && !self.variable_is_declared_as(name, VariableKind::Text))
                    || (matches!(value, Value::Boolean(_))
                        && !self.variable_is_declared_as(name, VariableKind::Boolean))
                    || (matches!(value, Value::Graphic(_))
                        && !self.variable_is_declared_as(name, VariableKind::Graphic))
                {
                    return Err(fail(format!(
                        "la variable `{name}` doit être déclarée avant son utilisation"
                    )));
                }
                if !value_matches_kind(&value, self.variable_kind(name))
                    || matches!(value, Value::Array(_) | Value::Procedure(_))
                {
                    return Err(fail(&format!(
                        "le type de `{name}` doit correspondre à sa déclaration"
                    )));
                }
                self.set_variable(name, value)?;
                Ok(Flow::Next)
            }
            Stmt::ArrayAssign(name, index_expressions, expression) => {
                let indices = self.eval_array_indices(index_expressions)?;
                let array = self.array_reference(name)?;
                let offset = array.borrow().offset(&indices)?;
                let value = self.eval(expression)?;
                let mut array = array.borrow_mut();
                if !value_matches_kind(&value, array.kind) {
                    return Err(fail(format!(
                        "les éléments du tableau `{name}` doivent être de type {}",
                        array.kind.name()
                    )));
                }
                array.elements[offset] = value;
                Ok(Flow::Next)
            }
            Stmt::Free(names) => {
                for name in names {
                    let key = name.to_ascii_lowercase();
                    self.remove_variable(&key);
                }
                Ok(Flow::Next)
            }
            _ => unreachable!("execute_assignment received an unrelated statement"),
        }
    }

    fn execute_control(
        &mut self,
        stmt: &Stmt,
        line: i64,
        source_line: &ProgramLine,
        path: &[usize],
    ) -> Result<Flow, RuntimeError> {
        match stmt {
            Stmt::Jump(label) => Ok(Flow::Jump(*label)),
            Stmt::For {
                end_label,
                variable,
                start,
                step,
                limit,
                condition,
            } => {
                let loop_key = (self.frames.len(), line);
                let (mut state, advance) = if let Some(state) = self.loop_states.remove(&loop_key) {
                    (state, true)
                } else {
                    let current = as_real(self.eval(start)?)?;
                    let increment = as_real(self.eval(step)?)?;
                    let current_limit = limit
                        .as_ref()
                        .map(|expression| self.eval(expression).and_then(as_real))
                        .transpose()?;
                    if !increment.is_finite() {
                        return Err(fail("le pas de boucle doit être fini"));
                    }
                    (
                        ForLoopState {
                            end_label: *end_label,
                            variable: variable.to_ascii_lowercase(),
                            current,
                            step: increment,
                            step_expression: step.clone(),
                            limit: current_limit,
                            limit_expression: limit.clone(),
                            condition: condition.clone(),
                        },
                        false,
                    )
                };
                if advance {
                    let increment = as_real(self.eval(&state.step_expression)?)?;
                    if !increment.is_finite() {
                        return Err(fail("le pas de boucle doit être fini"));
                    }
                    state.step = increment;
                    if let Some(value) = self.get_variable(&state.variable) {
                        state.current = as_real(value)?;
                    }
                    state.current += increment;
                    state.limit = state
                        .limit_expression
                        .as_ref()
                        .map(|expression| self.eval(expression).and_then(as_real))
                        .transpose()?;
                }
                if !state.current.is_finite() {
                    return Err(fail("la variable de boucle n'est pas finie"));
                }
                self.set_variable(&state.variable, Value::Real(state.current))?;
                let continues = if let Some(condition) = &state.condition {
                    as_bool(self.eval(condition)?)?
                } else {
                    let limit = state.limit.ok_or_else(|| fail("limite JUSQUA manquante"))?;
                    if state.step > 0.0 {
                        state.current <= limit
                    } else {
                        state.current >= limit
                    }
                };
                if continues {
                    self.loop_states.insert(loop_key, state);
                    Ok(Flow::Next)
                } else {
                    Ok(Flow::JumpAfter(state.end_label))
                }
            }
            Stmt::If(condition, yes, no) => {
                if as_bool(self.eval(condition)?)? {
                    self.execute_list(yes, source_line, path)
                } else {
                    self.execute_list(no, source_line, path)
                }
            }
            Stmt::Block(statements) => self.execute_list(statements, source_line, path),
            Stmt::ProcedureCall(name, arguments) => match self.call_procedure(name, arguments)? {
                Flow::Terminate => Ok(Flow::Terminate),
                Flow::Jump(label) => Ok(Flow::Jump(label)),
                Flow::JumpAfter(label) => Ok(Flow::JumpAfter(label)),
                Flow::Return(_) | Flow::Next => Ok(Flow::Next),
            },
            Stmt::Return(expression) => {
                let value = expression
                    .as_ref()
                    .map(|expression| self.eval(expression))
                    .transpose()?;
                Ok(Flow::Return(value))
            }
            Stmt::Terminate => Ok(Flow::Terminate),
            _ => unreachable!("execute_control received an unrelated statement"),
        }
    }

    fn execute_external(&mut self, stmt: &Stmt, _line: i64) -> Result<Flow, RuntimeError> {
        match stmt {
            Stmt::StoreRecord {
                name,
                key,
                file,
                status,
            } => {
                let key = as_real(self.eval(key)?)?;
                let file = as_text(self.eval(file)?)?;
                let value = self
                    .get_variable(name)
                    .ok_or_else(|| fail(format!("variable `{name}` non définie")))?;
                let stored = value_to_stored(value)?;
                let result = self.host.store_record(&file, key, stored).map_err(fail)?;
                if let Some(status) = status {
                    self.assign_numeric_output(status, result as f64)?;
                }
                Ok(Flow::Next)
            }
            Stmt::LoadRecord {
                name,
                key,
                file,
                status,
            } => {
                let key = as_real(self.eval(key)?)?;
                let file = as_text(self.eval(file)?)?;
                let (result, loaded) = self.host.load_record(&file, key).map_err(fail)?;
                if let Some(stored) = loaded {
                    let value = value_from_stored(stored)?;
                    self.validate_loaded_value(name, &value)?;
                    self.set_variable(name, value)?;
                }
                if let Some(status) = status {
                    self.assign_numeric_output(status, result as f64)?;
                }
                Ok(Flow::Next)
            }
            Stmt::ExecuteProgram {
                program,
                argument,
                status,
            } => {
                let program = as_text(self.eval(program)?)?;
                let argument = as_real(self.eval(argument)?)?;
                let result = self
                    .host
                    .execute_program(&program, argument)
                    .map_err(fail)?;
                if let Some(status) = status {
                    self.assign_numeric_output(status, result as f64)?;
                }
                Ok(Flow::Next)
            }
            Stmt::DeleteRecords { file, key } => {
                let file = as_text(self.eval(file)?)?;
                let key = key
                    .as_ref()
                    .map(|expression| self.eval(expression).and_then(as_real))
                    .transpose()?;
                self.host.delete_records(&file, key).map_err(fail)?;
                Ok(Flow::Next)
            }
            _ => unreachable!("execute_external received an unrelated statement"),
        }
    }

    fn read_typed_value(&mut self, kind: VariableKind) -> Result<Value, RuntimeError> {
        if kind == VariableKind::Graphic {
            return Err(fail("LIRE ne prend pas en charge les formes graphiques"));
        }
        loop {
            if self.host.should_stop() {
                self.stopped = true;
                return Err(fail("exécution interrompue"));
            }
            let raw = self.host.input().map_err(fail)?;
            if let Ok(value) = parse_input_value(kind, raw) {
                return Ok(value);
            }
        }
    }

    fn execute_io(&mut self, stmt: &Stmt, line: i64) -> Result<Flow, RuntimeError> {
        match stmt {
            Stmt::Read { names, prompt } => {
                if !prompt.is_empty() {
                    self.display(prompt, &[], false)?;
                }
                for name in names {
                    let key = name.to_ascii_lowercase();
                    if let Some(Value::Array(array)) = self.get_variable(&key) {
                        let (kind, element_count) = {
                            let array = array.borrow();
                            (array.kind, array.elements.len())
                        };
                        for index in 0..element_count {
                            let value = self.read_typed_value(kind)?;
                            array.borrow_mut().elements[index] = value;
                        }
                        continue;
                    }
                    if self.array_is_declared(&key) {
                        return Err(fail(format!("le tableau `{name}` n'a pas été alloué")));
                    }
                    let kind = self.variable_kind(&key);
                    if kind != VariableKind::Real && !self.variable_is_declared_as(&key, kind) {
                        return Err(fail(format!(
                            "la variable `{name}` doit être déclarée avant son utilisation"
                        )));
                    }
                    let value = self.read_typed_value(kind)?;
                    self.set_variable(&key, value)?;
                }
                Ok(Flow::Next)
            }
            Stmt::Display {
                formats,
                expressions,
                implicit_newline,
            } => {
                self.display(formats, expressions, *implicit_newline)?;
                Ok(Flow::Next)
            }
            Stmt::Pause => {
                self.host.pause(line).map_err(fail)?;
                Ok(Flow::Next)
            }
            _ => unreachable!("execute_io received an unrelated statement"),
        }
    }
}
