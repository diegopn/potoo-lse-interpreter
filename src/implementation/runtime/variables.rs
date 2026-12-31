use super::*;

fn with_variable_key<T>(name: &str, use_key: impl FnOnce(&str) -> T) -> T {
    let mut buffer = [0u8; 64];
    if name.len() <= buffer.len() {
        let bytes = &mut buffer[..name.len()];
        bytes.copy_from_slice(name.as_bytes());
        bytes.make_ascii_lowercase();
        use_key(std::str::from_utf8(bytes).expect("ASCII case conversion preserves UTF-8"))
    } else {
        use_key(&name.to_ascii_lowercase())
    }
}

impl<H: Host> Interpreter<H> {
    pub(super) fn local_frame_index(&self, key: &str) -> Option<usize> {
        self.frames
            .last()
            .filter(|frame| frame.procedure.locals.contains(key))
            .map(|_| self.frames.len() - 1)
    }
    pub(super) fn location_for_name(&self, name: &str) -> VariableLocation {
        let key = name.to_ascii_lowercase();
        if let Some(index) = self.local_frame_index(&key) {
            if let Some(location) = self.frames[index].aliases.get(&key) {
                location.clone()
            } else {
                VariableLocation::Frame(index, key)
            }
        } else {
            VariableLocation::Global(key)
        }
    }
    pub(super) fn read_location(&self, location: &VariableLocation) -> Option<Value> {
        match location {
            VariableLocation::Global(name) => self.variables.get(name).cloned(),
            VariableLocation::Frame(index, name) => {
                self.frames.get(*index)?.values.get(name).cloned()
            }
            VariableLocation::ArrayElement(array, offset) => {
                array.borrow().elements.get(*offset).cloned()
            }
        }
    }
    pub(super) fn get_variable(&self, name: &str) -> Option<Value> {
        with_variable_key(name, |key| {
            if let Some(index) = self.local_frame_index(key) {
                let frame = &self.frames[index];
                if let Some(alias) = frame.aliases.get(key) {
                    self.read_location(alias)
                } else {
                    frame.values.get(key).cloned()
                }
            } else {
                self.variables.get(key).cloned()
            }
        })
    }
    pub(super) fn graphic_type_for_location(
        &self,
        location: &VariableLocation,
    ) -> Option<GraphicType> {
        match location {
            VariableLocation::Global(name) => self.graphic_variables.get(name).copied(),
            VariableLocation::Frame(index, name) => {
                let frame = self.frames.get(*index)?;
                if let Some(alias) = frame.aliases.get(name) {
                    self.graphic_type_for_location(alias)
                } else {
                    frame
                        .graphic_variables
                        .get(name)
                        .copied()
                        .or_else(|| frame.procedure.graphic_variables.get(name).copied())
                }
            }
            VariableLocation::ArrayElement(array, _) => {
                (array.borrow().kind == VariableKind::Graphic).then_some(GraphicType::Form)
            }
        }
    }
    pub(super) fn write_location(
        &mut self,
        location: &VariableLocation,
        value: Value,
    ) -> Result<(), RuntimeError> {
        if let Value::Graphic(Some(object)) = &value {
            if self.graphic_type_for_location(location) != Some(object.kind) {
                return Err(fail("le type graphique ne correspond pas à la déclaration"));
            }
        }
        match location {
            VariableLocation::Global(name) => {
                self.variables.insert(name.clone(), value);
            }
            VariableLocation::Frame(index, name) => {
                self.frames
                    .get_mut(*index)
                    .ok_or_else(|| fail("contexte local de procédure invalide"))?
                    .values
                    .insert(name.clone(), value);
            }
            VariableLocation::ArrayElement(array, offset) => {
                let mut array = array.borrow_mut();
                if !value_matches_kind(&value, array.kind) {
                    return Err(fail(format!(
                        "les éléments du tableau doivent être de type {}",
                        array.kind.name()
                    )));
                }
                let cell = array
                    .elements
                    .get_mut(*offset)
                    .ok_or_else(|| fail("indice de tableau hors limites"))?;
                *cell = value;
            }
        }
        Ok(())
    }
    pub(super) fn set_variable(&mut self, name: &str, value: Value) -> Result<(), RuntimeError> {
        with_variable_key(name, |key| {
            if !matches!(value, Value::Graphic(Some(_))) {
                if let Some(index) = self.local_frame_index(key) {
                    if let Some(alias) = self.frames[index].aliases.get(key).cloned() {
                        return self.write_location(&alias, value);
                    }
                    if let Some(slot) = self.frames[index].values.get_mut(key) {
                        *slot = value;
                        return Ok(());
                    }
                } else if let Some(slot) = self.variables.get_mut(key) {
                    *slot = value;
                    return Ok(());
                }
            }
            let location = self.location_for_name(key);
            self.write_location(&location, value)
        })
    }
    pub(super) fn remove_variable(&mut self, name: &str) {
        let location = self.location_for_name(name);
        match location {
            VariableLocation::Global(name) => {
                self.variables.remove(&name);
            }
            VariableLocation::Frame(index, name) => {
                if let Some(frame) = self.frames.get_mut(index) {
                    frame.values.remove(&name);
                }
            }
            VariableLocation::ArrayElement(_, _) => {}
        }
    }
    pub(super) fn kind_of_location(&self, location: &VariableLocation) -> Option<VariableKind> {
        match location {
            VariableLocation::Global(name) => {
                if self.graphic_variables.contains_key(name)
                    || matches!(self.variables.get(name), Some(Value::Graphic(_)))
                {
                    Some(VariableKind::Graphic)
                } else if self.string_variables.contains(name) {
                    Some(VariableKind::Text)
                } else if self.boolean_variables.contains(name) {
                    Some(VariableKind::Boolean)
                } else {
                    Some(VariableKind::Real)
                }
            }
            VariableLocation::Frame(index, name) => {
                let frame = self.frames.get(*index)?;
                if let Some(alias) = frame.aliases.get(name) {
                    self.kind_of_location(alias)
                } else if frame.graphic_variables.contains_key(name)
                    || frame.procedure.graphic_variables.contains_key(name)
                    || matches!(frame.values.get(name), Some(Value::Graphic(_)))
                {
                    Some(VariableKind::Graphic)
                } else if frame.procedure.string_variables.contains(name)
                    || matches!(frame.values.get(name), Some(Value::Text(_)))
                {
                    Some(VariableKind::Text)
                } else if frame.procedure.boolean_variables.contains(name)
                    || matches!(frame.values.get(name), Some(Value::Boolean(_)))
                {
                    Some(VariableKind::Boolean)
                } else if matches!(frame.values.get(name), Some(Value::Procedure(_))) {
                    None
                } else {
                    Some(VariableKind::Real)
                }
            }
            VariableLocation::ArrayElement(array, _) => Some(array.borrow().kind),
        }
    }
    pub(super) fn variable_kind(&self, name: &str) -> VariableKind {
        self.kind_of_location(&self.location_for_name(name))
            .unwrap_or(VariableKind::Real)
    }
    pub(super) fn location_is_declared_as(
        &self,
        location: &VariableLocation,
        kind: VariableKind,
    ) -> bool {
        match location {
            VariableLocation::Global(name) => match kind {
                VariableKind::Text => self.declared_strings.contains(name),
                VariableKind::Boolean => self.declared_booleans.contains(name),
                VariableKind::Graphic => self.graphic_variables.contains_key(name),
                VariableKind::Real => true,
            },
            VariableLocation::Frame(index, name) => {
                let Some(frame) = self.frames.get(*index) else {
                    return false;
                };
                match kind {
                    VariableKind::Text if frame.declared_strings.contains(name) => true,
                    VariableKind::Boolean if frame.declared_booleans.contains(name) => true,
                    VariableKind::Graphic
                        if frame.graphic_variables.contains_key(name)
                            || frame.procedure.graphic_variables.contains_key(name) =>
                    {
                        true
                    }
                    VariableKind::Text | VariableKind::Boolean => {
                        if let Some(alias) = frame.aliases.get(name) {
                            self.location_is_declared_as(alias, kind)
                        } else {
                            matches!(
                                (frame.values.get(name), kind),
                                (Some(Value::Text(_)), VariableKind::Text)
                                    | (Some(Value::Boolean(_)), VariableKind::Boolean)
                            )
                        }
                    }
                    VariableKind::Graphic => {
                        if let Some(alias) = frame.aliases.get(name) {
                            self.location_is_declared_as(alias, kind)
                        } else {
                            matches!(frame.values.get(name), Some(Value::Graphic(_)))
                        }
                    }
                    VariableKind::Real => true,
                }
            }
            VariableLocation::ArrayElement(array, _) => array.borrow().kind == kind,
        }
    }
    pub(super) fn variable_is_declared_as(&self, name: &str, kind: VariableKind) -> bool {
        self.location_is_declared_as(&self.location_for_name(name), kind)
    }
    pub(super) fn array_is_declared(&self, name: &str) -> bool {
        let key = name.to_ascii_lowercase();
        if let Some(index) = self.local_frame_index(&key) {
            self.frames[index]
                .procedure
                .array_variables
                .contains_key(&key)
                || matches!(self.get_variable(&key), Some(Value::Array(_)))
        } else {
            self.array_variables.contains_key(&key)
                || matches!(self.variables.get(&key), Some(Value::Array(_)))
        }
    }
    pub(super) fn array_kind(&self, name: &str) -> Option<VariableKind> {
        let key = name.to_ascii_lowercase();
        if let Some(index) = self.local_frame_index(&key) {
            self.frames[index]
                .procedure
                .array_variables
                .get(&key)
                .copied()
                .or_else(|| match self.get_variable(&key) {
                    Some(Value::Array(array)) => Some(array.borrow().kind),
                    _ => None,
                })
        } else {
            self.array_variables
                .get(&key)
                .copied()
                .or_else(|| match self.variables.get(&key) {
                    Some(Value::Array(array)) => Some(array.borrow().kind),
                    _ => None,
                })
        }
    }
    pub(super) fn validate_loaded_value(
        &self,
        name: &str,
        value: &Value,
    ) -> Result<(), RuntimeError> {
        let compatible = match value {
            Value::Real(_) => self.variable_kind(name) == VariableKind::Real,
            Value::Text(_) => {
                self.variable_kind(name) == VariableKind::Text
                    && self.variable_is_declared_as(name, VariableKind::Text)
            }
            Value::Boolean(_) => {
                self.variable_kind(name) == VariableKind::Boolean
                    && self.variable_is_declared_as(name, VariableKind::Boolean)
            }
            Value::Graphic(value) => {
                self.variable_kind(name) == VariableKind::Graphic
                    && value.as_ref().is_none_or(|object| {
                        self.graphic_type_for_location(&self.location_for_name(name))
                            == Some(object.kind)
                    })
            }
            Value::Array(array) => self.array_kind(name) == Some(array.borrow().kind),
            Value::Procedure(_) => false,
        };
        if compatible {
            Ok(())
        } else {
            Err(fail(format!(
                "le type enregistré ne correspond pas à `{name}`"
            )))
        }
    }
    pub(super) fn reference_for_argument(
        &mut self,
        expression: &Expr,
    ) -> Result<VariableLocation, RuntimeError> {
        match expression {
            Expr::Variable(name) => Ok(self.location_for_name(name)),
            Expr::Index(name, index_expressions) => {
                let indices = self.eval_array_indices(index_expressions)?;
                let array = self.array_reference(name)?;
                let offset = array.borrow().offset(&indices)?;
                Ok(VariableLocation::ArrayElement(array, offset))
            }
            _ => Err(fail("un paramètre par référence doit être une variable")),
        }
    }
}
