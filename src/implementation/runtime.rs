pub trait Host {
    fn input(&mut self) -> Result<String, String>;
    fn output(&mut self, text: &str) -> Result<(), String>;
    fn newline(&mut self, count: usize) -> Result<(), String>;
    fn pause(&mut self, line: i64) -> Result<(), String>;
    fn date_time(&mut self) -> Result<String, String>;
    fn random_unit(&mut self) -> Result<f64, String>;
    fn store_record(&mut self, _file: &str, _key: f64, _value: StoredValue) -> Result<i64, String> {
        Err("record storage is unavailable in this host".into())
    }
    fn load_record(
        &mut self,
        _file: &str,
        _key: f64,
    ) -> Result<(i64, Option<StoredValue>), String> {
        Err("record loading is unavailable in this host".into())
    }
    fn delete_records(&mut self, _file: &str, _key: Option<f64>) -> Result<i64, String> {
        Err("record deletion is unavailable in this host".into())
    }
    fn execute_program(&mut self, _program: &str, _argument: f64) -> Result<i64, String> {
        Err("external program execution is unavailable in this host".into())
    }
    fn declare_graphic(&mut self, _name: &str, _kind: GraphicType) -> Result<GraphicValue, String> {
        Err("graphics are unavailable in this host".into())
    }
    fn define_motif(&mut self, _code: &str, _form: &GraphicValue) -> Result<(), String> {
        Err("graphics are unavailable in this host".into())
    }
    fn graphics_function(
        &mut self,
        _name: &str,
        _arguments: &[GraphicsArgument],
    ) -> Result<GraphicsResult, String> {
        Err("graphics are unavailable in this host".into())
    }
    fn graphics_operator(
        &mut self,
        _operator: char,
        _left: &GraphicValue,
        _right: &GraphicValue,
    ) -> Result<GraphicValue, String> {
        Err("graphics are unavailable in this host".into())
    }
    fn graphics_command(
        &mut self,
        _name: &str,
        _arguments: &[GraphicsArgument],
    ) -> Result<(), String> {
        Err("graphics are unavailable in this host".into())
    }
    fn system_function(
        &mut self,
        _name: &str,
        _arguments: &[SystemArgument],
    ) -> Result<f64, String> {
        Err("LSE system functions are unavailable in this host".into())
    }
    fn load_procedure_source(&mut self, _name: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Execution {
    pub variables: HashMap<String, Value>,
    pub executed_lines: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeError {
    pub message: String,
}
impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for RuntimeError {}

#[derive(Clone, Debug)]
enum Flow {
    Next,
    Jump(i64),
    Return(Option<Value>),
    Terminate,
}

#[derive(Clone, Debug)]
enum VariableLocation {
    Global(String),
    Frame(usize, String),
    ArrayElement(ArrayReference, usize),
}

#[derive(Clone, Debug)]
struct CallFrame {
    locals: HashSet<String>,
    parameters: HashSet<String>,
    values: HashMap<String, Value>,
    aliases: HashMap<String, VariableLocation>,
    string_variables: HashSet<String>,
    boolean_variables: HashSet<String>,
    graphic_variables: HashMap<String, GraphicType>,
    declared_strings: HashSet<String>,
    declared_booleans: HashSet<String>,
    array_variables: HashMap<String, VariableKind>,
}

const MAX_CALL_DEPTH: usize = 128;

pub struct Interpreter<H: Host> {
    host: H,
    variables: HashMap<String, Value>,
    string_variables: HashSet<String>,
    boolean_variables: HashSet<String>,
    graphic_variables: HashMap<String, GraphicType>,
    declared_strings: HashSet<String>,
    declared_booleans: HashSet<String>,
    array_variables: HashMap<String, VariableKind>,
    procedures: HashMap<String, Procedure>,
    frames: Vec<CallFrame>,
    loop_states: HashMap<(usize, i64), ForLoopState>,
    steps_executed: usize,
    step_limit: usize,
}
impl<H: Host> Interpreter<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            variables: HashMap::new(),
            string_variables: HashSet::new(),
            boolean_variables: HashSet::new(),
            graphic_variables: HashMap::new(),
            declared_strings: HashSet::new(),
            declared_booleans: HashSet::new(),
            array_variables: HashMap::new(),
            procedures: HashMap::new(),
            frames: Vec::new(),
            loop_states: HashMap::new(),
            steps_executed: 0,
            step_limit: 5_000_000,
        }
    }
    pub fn with_step_limit(mut self, limit: usize) -> Self {
        self.step_limit = limit.max(1);
        self
    }
    pub fn host(&self) -> &H {
        &self.host
    }
    pub fn host_mut(&mut self) -> &mut H {
        &mut self.host
    }
    fn local_frame_index(&self, name: &str) -> Option<usize> {
        let key = name.to_ascii_lowercase();
        self.frames
            .iter()
            .rposition(|frame| frame.locals.contains(&key))
    }
    fn location_for_name(&self, name: &str) -> VariableLocation {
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
    fn read_location(&self, location: &VariableLocation) -> Option<Value> {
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
    fn get_variable(&self, name: &str) -> Option<Value> {
        self.read_location(&self.location_for_name(name))
    }
    fn graphic_type_for_location(&self, location: &VariableLocation) -> Option<GraphicType> {
        match location {
            VariableLocation::Global(name) => self.graphic_variables.get(name).copied(),
            VariableLocation::Frame(index, name) => {
                let frame = self.frames.get(*index)?;
                if let Some(alias) = frame.aliases.get(name) {
                    self.graphic_type_for_location(alias)
                } else {
                    frame.graphic_variables.get(name).copied()
                }
            }
            VariableLocation::ArrayElement(array, _) => {
                (array.borrow().kind == VariableKind::Graphic).then_some(GraphicType::Form)
            }
        }
    }
    fn write_location(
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
    fn set_variable(&mut self, name: &str, value: Value) -> Result<(), RuntimeError> {
        let key = name.to_ascii_lowercase();
        let location = self.location_for_name(&key);
        self.write_location(&location, value)
    }
    fn remove_variable(&mut self, name: &str) {
        let key = name.to_ascii_lowercase();
        let location = self.location_for_name(&key);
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
    fn kind_of_location(&self, location: &VariableLocation) -> Option<VariableKind> {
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
                    || matches!(frame.values.get(name), Some(Value::Graphic(_)))
                {
                    Some(VariableKind::Graphic)
                } else if frame.string_variables.contains(name)
                    || matches!(frame.values.get(name), Some(Value::Text(_)))
                {
                    Some(VariableKind::Text)
                } else if frame.boolean_variables.contains(name)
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
    fn variable_kind(&self, name: &str) -> VariableKind {
        let key = name.to_ascii_lowercase();
        self.kind_of_location(&self.location_for_name(&key))
            .unwrap_or(VariableKind::Real)
    }
    fn location_is_declared_as(&self, location: &VariableLocation, kind: VariableKind) -> bool {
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
                    VariableKind::Graphic if frame.graphic_variables.contains_key(name) => true,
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
    fn variable_is_declared_as(&self, name: &str, kind: VariableKind) -> bool {
        self.location_is_declared_as(&self.location_for_name(name), kind)
    }
    fn array_is_declared(&self, name: &str) -> bool {
        let key = name.to_ascii_lowercase();
        if let Some(index) = self.local_frame_index(&key) {
            self.frames[index].array_variables.contains_key(&key)
                || matches!(self.get_variable(&key), Some(Value::Array(_)))
        } else {
            self.array_variables.contains_key(&key)
                || matches!(self.variables.get(&key), Some(Value::Array(_)))
        }
    }
    fn array_kind(&self, name: &str) -> Option<VariableKind> {
        let key = name.to_ascii_lowercase();
        if let Some(index) = self.local_frame_index(&key) {
            self.frames[index]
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
    fn validate_loaded_value(&self, name: &str, value: &Value) -> Result<(), RuntimeError> {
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
    fn reference_for_argument(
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
    pub fn run(&mut self, program: &Program) -> Result<Execution, RuntimeError> {
        self.variables.clear();
        self.string_variables = program.string_variables.clone();
        self.boolean_variables = program.boolean_variables.clone();
        self.graphic_variables = program.graphic_variables.clone();
        self.declared_strings.clear();
        self.declared_booleans.clear();
        self.array_variables = program.array_variables.clone();
        self.procedures = program.procedures.clone();
        self.frames.clear();
        self.loop_states.clear();
        self.steps_executed = 0;
        match self.execute_lines(&program.lines, &program.labels)? {
            Flow::Next | Flow::Terminate => {}
            Flow::Return(_) => return Err(fail("RETOUR ou RESULTAT hors d'une procédure")),
            Flow::Jump(label) => return Err(fail(format!("étiquette {label} inconnue"))),
        }
        Ok(Execution {
            variables: self.variables.clone(),
            executed_lines: self.steps_executed,
        })
    }
    fn execute_lines(
        &mut self,
        lines: &[ProgramLine],
        labels: &HashMap<i64, usize>,
    ) -> Result<Flow, RuntimeError> {
        let mut pc = 0;
        while pc < lines.len() {
            self.steps_executed += 1;
            if self.steps_executed > self.step_limit {
                return Err(fail("limite d'exécution dépassée"));
            }
            let line = &lines[pc];
            let mut jumped = false;
            for stmt in &line.statements {
                match self.execute(stmt, line.label)? {
                    Flow::Next => {}
                    Flow::Jump(label) => {
                        pc = *labels
                            .get(&label)
                            .ok_or_else(|| fail(&format!("étiquette {label} inconnue")))?;
                        jumped = true;
                        break;
                    }
                    return_flow @ (Flow::Return(_) | Flow::Terminate) => return Ok(return_flow),
                }
            }
            if !jumped {
                let loop_header = self.loop_states.iter().find_map(|(header, state)| {
                    (header.0 == self.frames.len() && state.end_label == line.label)
                        .then_some(header.1)
                });
                if let Some(header) = loop_header {
                    pc = *labels
                        .get(&header)
                        .ok_or_else(|| fail(&format!("étiquette de boucle {header} inconnue")))?;
                } else {
                    pc += 1;
                }
            }
        }
        Ok(Flow::Next)
    }
    fn execute(&mut self, stmt: &Stmt, line: i64) -> Result<Flow, RuntimeError> {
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
                        if !frame.aliases.contains_key(&key) && !frame.parameters.contains(&key) {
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
                    "TRACE" => {
                        require_graphic_text(&arguments, 0, name)?;
                    }
                    "INSERER" => {
                        require_graphic_object(&arguments, 0, GraphicType::Page, name)?;
                        require_graphic_object(&arguments, 1, GraphicType::Form, name)?;
                    }
                    "CADRER" => {
                        require_graphic_object(&arguments, 0, GraphicType::Page, name)?;
                        for index in 1..5 {
                            require_graphic_number(&arguments, index, name)?;
                        }
                    }
                    "TRANSFERER" => {
                        require_graphic_object(&arguments, 0, GraphicType::Page, name)?;
                        require_graphic_number(&arguments, 1, name)?;
                    }
                    "MARGER" => {
                        for index in 0..5 {
                            require_graphic_number(&arguments, index, name)?;
                        }
                    }
                    "ALLUMER" | "ETEINDRE" | "NETTOYER" => {
                        require_graphic_number(&arguments, 0, name)?;
                    }
                    "CIBLE" => {}
                    _ => return Err(fail(format!("commande graphique `{name}` inconnue"))),
                }
                self.host.graphics_command(name, &arguments).map_err(fail)?;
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
                    Ok(Flow::Jump(state.end_label))
                }
            }
            Stmt::If(condition, yes, no) => {
                if as_bool(self.eval(condition)?)? {
                    self.execute_list(yes, line)
                } else {
                    self.execute_list(no, line)
                }
            }
            Stmt::Block(statements) => self.execute_list(statements, line),
            Stmt::ProcedureCall(name, arguments) => match self.call_procedure(name, arguments)? {
                Flow::Terminate => Ok(Flow::Terminate),
                Flow::Jump(label) => Ok(Flow::Jump(label)),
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
                            let raw = self.host.input().map_err(fail)?;
                            let value = parse_input_value(kind, raw)?;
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
                    let raw = self.host.input().map_err(fail)?;
                    let value = parse_input_value(kind, raw)?;
                    self.set_variable(&key, value)?;
                }
                Ok(Flow::Next)
            }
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
            Stmt::Display {
                formats,
                expressions,
                implicit_newline,
            } => {
                self.display(formats, expressions, *implicit_newline)?;
                Ok(Flow::Next)
            }
            Stmt::Free(names) => {
                for name in names {
                    let key = name.to_ascii_lowercase();
                    self.remove_variable(&key);
                }
                Ok(Flow::Next)
            }
            Stmt::Pause => {
                self.host.pause(line).map_err(fail)?;
                Ok(Flow::Next)
            }
        }
    }
    fn display(
        &mut self,
        formats: &[DisplayFormat],
        expressions: &[Expr],
        implicit_newline: bool,
    ) -> Result<(), RuntimeError> {
        let mut expression_index = 0;
        if formats.is_empty() {
            for expression in expressions {
                let value = self.eval(expression)?;
                self.output_value(value, ValueFormat::Universal)?;
            }
        } else {
            for format in formats {
                let repetitions = match format.repeat {
                    FormatRepeat::Once => 1,
                    FormatRepeat::Fixed(count) => count,
                    FormatRepeat::Argument => {
                        let expression = expressions.get(expression_index).ok_or_else(|| {
                            fail("une expression de répétition manque dans AFFICHER")
                        })?;
                        expression_index += 1;
                        let count = as_integer(self.eval(expression)?)?;
                        usize::try_from(count)
                            .ok()
                            .filter(|count| *count <= MAX_FORMAT_REPETITIONS)
                            .ok_or_else(|| {
                                fail(format!(
                                    "le facteur de répétition doit être compris entre 0 et {MAX_FORMAT_REPETITIONS}"
                                ))
                            })?
                    }
                };
                if repetitions > MAX_FORMAT_REPETITIONS {
                    return Err(fail(format!(
                        "le facteur de répétition dépasse la limite de {MAX_FORMAT_REPETITIONS}"
                    )));
                }
                match &format.operation {
                    FormatOperation::Newline => self.host.newline(repetitions).map_err(fail)?,
                    FormatOperation::CarriageReturn => {
                        self.host.output(&"\r".repeat(repetitions)).map_err(fail)?
                    }
                    FormatOperation::LineFeed => {
                        self.host.output(&"\n".repeat(repetitions)).map_err(fail)?
                    }
                    FormatOperation::Spaces => {
                        self.host.output(&" ".repeat(repetitions)).map_err(fail)?
                    }
                    FormatOperation::Literal(text) => {
                        for _ in 0..repetitions {
                            self.host.output(text).map_err(fail)?;
                        }
                    }
                    FormatOperation::Value(value_format) => {
                        for _ in 0..repetitions {
                            let expression =
                                expressions.get(expression_index).ok_or_else(|| {
                                    fail("une expression manque dans la liste AFFICHER")
                                })?;
                            expression_index += 1;
                            let value = self.eval(expression)?;
                            self.output_value(value, *value_format)?;
                        }
                    }
                }
            }
            for expression in &expressions[expression_index..] {
                let value = self.eval(expression)?;
                self.output_value(value, ValueFormat::Universal)?;
            }
        }
        if implicit_newline {
            self.host.newline(1).map_err(fail)?;
        }
        Ok(())
    }
    fn output_value(&mut self, value: Value, format: ValueFormat) -> Result<(), RuntimeError> {
        self.host
            .output(&format_output_value(value, format)?)
            .map_err(fail)
    }
    fn execute_list(&mut self, statements: &[Stmt], line: i64) -> Result<Flow, RuntimeError> {
        for stmt in statements {
            match self.execute(stmt, line)? {
                Flow::Next => {}
                flow @ (Flow::Jump(_) | Flow::Return(_) | Flow::Terminate) => return Ok(flow),
            }
        }
        Ok(Flow::Next)
    }
    fn eval(&mut self, expr: &Expr) -> Result<Value, RuntimeError> {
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
                Flow::Jump(label) => Err(fail(format!("étiquette {label} inconnue"))),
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
    fn array_reference(&self, name: &str) -> Result<ArrayReference, RuntimeError> {
        match self.get_variable(name) {
            Some(Value::Array(array)) => Ok(array.clone()),
            Some(_) => Err(fail(format!("`{name}` n'est pas un tableau"))),
            None if self.array_is_declared(name) => {
                Err(fail(format!("le tableau `{name}` n'a pas été alloué")))
            }
            None => Err(fail(format!("tableau `{name}` non déclaré"))),
        }
    }
    fn eval_array_indices(&mut self, expressions: &[Expr]) -> Result<Vec<usize>, RuntimeError> {
        expressions
            .iter()
            .map(|expression| {
                let index = as_integer(self.eval(expression)?)?;
                usize::try_from(index)
                    .ok()
                    .filter(|index| *index > 0)
                    .ok_or_else(|| fail("les indices de tableau commencent à 1"))
            })
            .collect()
    }
    fn call_procedure(&mut self, name: &str, arguments: &[Expr]) -> Result<Flow, RuntimeError> {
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
                let loaded = parse_procedure_definitions(&source).map_err(|diagnostics| {
                    fail(
                        diagnostics
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join("\n"),
                    )
                })?;
                self.procedures.extend(loaded);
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

        let parameter_names: HashSet<String> = procedure.parameters.iter().cloned().collect();
        let mut frame = CallFrame {
            locals: procedure.locals.clone(),
            parameters: parameter_names,
            values: HashMap::new(),
            aliases: HashMap::new(),
            string_variables: procedure.string_variables.clone(),
            boolean_variables: procedure.boolean_variables.clone(),
            graphic_variables: procedure.graphic_variables.clone(),
            declared_strings: HashSet::new(),
            declared_booleans: HashSet::new(),
            array_variables: procedure.array_variables.clone(),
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
    fn graphics_arguments(
        &mut self,
        expressions: &[Expr],
    ) -> Result<Vec<GraphicsArgument>, RuntimeError> {
        expressions
            .iter()
            .map(|expression| match self.eval(expression)? {
                Value::Real(number) => Ok(GraphicsArgument::Number(number)),
                Value::Text(text) => Ok(GraphicsArgument::Text(text)),
                Value::Boolean(value) => Ok(GraphicsArgument::Boolean(value)),
                Value::Graphic(Some(object)) => Ok(GraphicsArgument::Object(object)),
                Value::Graphic(None) => {
                    Err(fail("une forme graphique non initialisée est utilisée"))
                }
                Value::Array(_) | Value::Procedure(_) => Err(fail(
                    "cet argument n'est pas pris en charge par le service graphique",
                )),
            })
            .collect()
    }
    fn graphics_function(&mut self, name: &str, args: &[Expr]) -> Result<Value, RuntimeError> {
        let (arity, returns_number) = match name {
            "VEC" => (3, false),
            "VEQ" | "VEX" | "VEY" => (1, true),
            "MTF" | "REF" => (1, false),
            "ROT" | "HOM" => (2, false),
            "TRN" | "MAT" => (if name == "TRN" { 3 } else { 5 }, false),
            "SMX" | "SMY" | "SMO" => (1, false),
            "AFX" | "AFY" => (2, false),
            _ => return Err(fail(format!("fonction graphique `{name}` non reconnue"))),
        };
        self.arity(name, args, arity)?;
        let arguments = self.graphics_arguments(args)?;
        match name {
            "VEC" => {
                let Some(GraphicsArgument::Text(code)) = arguments.first() else {
                    return Err(fail("VEC attend un code de forme A, C, E ou G"));
                };
                if code.len() != 1 || !"ACEG".contains(code.as_str()) {
                    return Err(fail("VEC attend un code de forme A, C, E ou G"));
                }
                require_graphic_number(&arguments, 1, name)?;
                require_graphic_number(&arguments, 2, name)?;
            }
            "MTF" => {
                require_graphic_text(&arguments, 0, name)?;
            }
            "VEQ" | "VEX" | "VEY" | "ROT" | "TRN" | "SMX" | "SMY" | "SMO" | "AFX" | "AFY"
            | "MAT" | "HOM" => {
                require_graphic_object(&arguments, 0, GraphicType::Form, name)?;
                match name {
                    "ROT" | "HOM" => {
                        require_graphic_number(&arguments, 1, name)?;
                    }
                    "TRN" => {
                        require_graphic_number(&arguments, 1, name)?;
                        require_graphic_number(&arguments, 2, name)?;
                    }
                    "AFX" | "AFY" => {
                        require_graphic_number(&arguments, 1, name)?;
                    }
                    "MAT" => {
                        for index in 1..5 {
                            require_graphic_number(&arguments, index, name)?;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        let result = self
            .host
            .graphics_function(name, &arguments)
            .map_err(fail)?;
        match (returns_number, result) {
            (true, GraphicsResult::Number(number)) if number.is_finite() => Ok(Value::Real(number)),
            (true, GraphicsResult::Number(_)) => {
                Err(fail("la fonction graphique a renvoyé un nombre non fini"))
            }
            (true, GraphicsResult::Object(_)) => {
                Err(fail("la fonction graphique doit renvoyer un nombre"))
            }
            (false, GraphicsResult::Object(object))
                if object.handle.is_some() && object.kind == GraphicType::Form =>
            {
                Ok(Value::Graphic(Some(object)))
            }
            (false, GraphicsResult::Object(_)) => Err(fail(
                "la fonction graphique a renvoyé une forme non initialisée",
            )),
            (false, GraphicsResult::Number(_)) => {
                Err(fail("la fonction graphique doit renvoyer une forme"))
            }
        }
    }
    fn call(&mut self, name: &str, args: &[Expr]) -> Result<Value, RuntimeError> {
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
    fn substring_function(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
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
    fn compare_text(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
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
    fn pointer_function(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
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
    fn modify_text(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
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
    fn skip_function(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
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
    fn letters_function(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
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
    fn numeric_conversion(&mut self, args: &[Expr]) -> Result<Value, RuntimeError> {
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
    fn assign_numeric_output(&mut self, name: &str, value: f64) -> Result<(), RuntimeError> {
        if self.variable_kind(name) != VariableKind::Real {
            return Err(fail(&format!("`{name}` doit être une variable numérique")));
        }
        self.set_variable(name, Value::Real(value))
    }
    fn binary(&mut self, left: Value, op: Op, right: Value) -> Result<Value, RuntimeError> {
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
    fn arity(&self, name: &str, args: &[Expr], expected: usize) -> Result<(), RuntimeError> {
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

fn require_graphic_number(
    arguments: &[GraphicsArgument],
    index: usize,
    operation: &str,
) -> Result<f64, RuntimeError> {
    match arguments.get(index) {
        Some(GraphicsArgument::Number(number)) => Ok(*number),
        _ => Err(fail(format!(
            "{operation} attend une valeur numérique au paramètre {}",
            index + 1
        ))),
    }
}

fn require_graphic_text<'a>(
    arguments: &'a [GraphicsArgument],
    index: usize,
    operation: &str,
) -> Result<&'a str, RuntimeError> {
    match arguments.get(index) {
        Some(GraphicsArgument::Text(text)) => Ok(text),
        _ => Err(fail(format!(
            "{operation} attend une chaîne au paramètre {}",
            index + 1
        ))),
    }
}

fn require_graphic_object<'a>(
    arguments: &'a [GraphicsArgument],
    index: usize,
    kind: GraphicType,
    operation: &str,
) -> Result<&'a GraphicValue, RuntimeError> {
    match arguments.get(index) {
        Some(GraphicsArgument::Object(object)) if object.kind == kind => Ok(object),
        _ => Err(fail(format!(
            "{operation} attend une valeur graphique de type {kind:?} au paramètre {}",
            index + 1
        ))),
    }
}

struct TextBounds {
    end: usize,
    byte_begin: usize,
    byte_end: usize,
}

fn substring_bounds(
    source: &str,
    start: usize,
    criterion: Value,
) -> Result<TextBounds, RuntimeError> {
    let (begin, byte_begin) = source
        .char_indices()
        .enumerate()
        .nth(start.saturating_sub(1))
        .map(|(index, (byte_index, _))| (index, byte_index))
        .unwrap_or_else(|| (source.chars().count(), source.len()));
    let suffix = &source[byte_begin..];
    let (end, byte_end) = match criterion {
        Value::Real(length) => {
            let length = as_integer(Value::Real(length))?;
            if length < 0 {
                return Err(fail("longueur de sous-chaîne négative"));
            }
            let mut end = begin;
            let mut byte_end = byte_begin;
            for (offset, (relative_byte, character)) in suffix.char_indices().enumerate() {
                if offset == length as usize {
                    byte_end = byte_begin + relative_byte;
                    break;
                }
                end = end.saturating_add(1);
                byte_end = byte_begin + relative_byte + character.len_utf8();
            }
            (end, byte_end)
        }
        Value::Text(delimiters) => {
            let set: HashSet<char> = delimiters.chars().collect();
            let mut end = begin;
            let mut byte_end = byte_begin;
            for (relative_byte, character) in suffix.char_indices() {
                if set.contains(&character) {
                    break;
                }
                end = end.saturating_add(1);
                byte_end = byte_begin + relative_byte + character.len_utf8();
            }
            (end, byte_end)
        }
        _ => {
            return Err(fail(
                "le critère de sous-chaîne doit être un nombre ou une chaîne",
            ));
        }
    };
    Ok(TextBounds {
        end,
        byte_begin,
        byte_end,
    })
}

fn letter_sequence_bounds(source: &str, start: usize) -> TextBounds {
    let search_start = start.saturating_sub(1);
    let mut bounds = TextBounds {
        end: 0,
        byte_begin: source.len(),
        byte_end: source.len(),
    };
    let mut found = false;
    let mut character_count = 0;

    for (index, (byte_index, character)) in source.char_indices().enumerate() {
        character_count = index + 1;
        if index < search_start {
            continue;
        }
        if !found {
            if character.is_alphabetic() {
                found = true;
                bounds.byte_begin = byte_index;
                bounds.end = index + 1;
                bounds.byte_end = byte_index + character.len_utf8();
            }
        } else if character.is_alphabetic() {
            bounds.end = index + 1;
            bounds.byte_end = byte_index + character.len_utf8();
        } else {
            break;
        }
    }

    if !found {
        bounds.end = character_count;
    }
    bounds
}

fn as_real(value: Value) -> Result<f64, RuntimeError> {
    if let Value::Real(n) = value {
        Ok(n)
    } else {
        Err(fail("une valeur numérique est attendue"))
    }
}
fn as_integer(value: Value) -> Result<i64, RuntimeError> {
    let n = as_real(value)?;
    if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n >= 9_223_372_036_854_775_808.0
    {
        Err(fail("un entier est attendu"))
    } else {
        Ok(n as i64)
    }
}
fn as_index(value: Value) -> Result<usize, RuntimeError> {
    let n = as_integer(value)?;
    if n < 1 {
        Err(fail("les positions de chaîne commencent à 1"))
    } else {
        Ok(n as usize)
    }
}
fn as_text(value: Value) -> Result<String, RuntimeError> {
    if let Value::Text(s) = value {
        Ok(s)
    } else {
        Err(fail("une chaîne est attendue"))
    }
}

fn find_text_position(text: &str, needle: &str, start: usize) -> usize {
    if start == 0 {
        return 0;
    }

    let byte_start = match text.char_indices().nth(start - 1) {
        Some((byte_index, _)) => byte_index,
        None => {
            return if needle.is_empty() && start == text.chars().count().saturating_add(1) {
                start
            } else {
                0
            };
        }
    };
    let suffix = &text[byte_start..];
    suffix
        .find(needle)
        .map(|byte_index| start + suffix[..byte_index].chars().count())
        .unwrap_or(0)
}

fn parse_numeric_prefix(text: &str, start: usize) -> Result<(f64, usize), RuntimeError> {
    let byte_start = text
        .char_indices()
        .nth(start - 1)
        .map(|(byte_index, _)| byte_index)
        .unwrap_or(text.len());
    let suffix = &text[byte_start..];
    let bytes = suffix.as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end += 1;
    }

    let mut digits = 0;
    while bytes.get(end).is_some_and(|byte| byte.is_ascii_digit()) {
        end += 1;
        digits += 1;
    }
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        while bytes.get(end).is_some_and(|byte| byte.is_ascii_digit()) {
            end += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return Err(fail("CNB n'a trouvé aucun nombre"));
    }

    let value = suffix[..end]
        .parse()
        .map_err(|_| fail("nombre incorrect dans CNB"))?;
    Ok((value, start + end))
}

fn skip_text_position(text: &str, start: usize, skipped: Option<&str>) -> usize {
    let skipped: Option<HashSet<char>> = skipped.map(|characters| characters.chars().collect());
    let start_index = start.saturating_sub(1);
    let mut character_count = 0;
    for (index, character) in text.chars().enumerate() {
        character_count = index + 1;
        if index >= start_index
            && match &skipped {
                Some(set) => !set.contains(&character),
                None => !character.is_alphabetic(),
            }
        {
            return index + 1;
        }
    }
    character_count.saturating_add(1)
}

#[cfg(test)]
mod memory_optimization_tests {
    use super::{
        Value, find_text_position, letter_sequence_bounds, parse_numeric_prefix,
        skip_text_position, substring_bounds,
    };

    #[test]
    fn position_search_keeps_unicode_and_empty_search_positions() {
        let text = "café café";

        assert_eq!(find_text_position(text, "é", 1), 4);
        assert_eq!(find_text_position(text, "é", 6), 9);
        assert_eq!(find_text_position(text, "", 10), 10);
        assert_eq!(find_text_position(text, "", 11), 0);
        assert_eq!(find_text_position(text, "z", 1), 0);
    }

    #[test]
    fn skip_search_keeps_character_positions_and_fallback() {
        assert_eq!(skip_text_position("aç!", 1, None), 3);
        assert_eq!(skip_text_position("  a", 1, Some(" ")), 3);
        assert_eq!(skip_text_position("aç!", 5, None), 4);
    }

    #[test]
    fn numeric_conversion_scans_ascii_digits_after_unicode_prefixes() {
        assert_eq!(parse_numeric_prefix("a1.25z", 2).unwrap(), (1.25, 6));
        assert_eq!(parse_numeric_prefix("é-12x", 2).unwrap(), (-12.0, 5));
        assert!(parse_numeric_prefix("abc", 5).is_err());
    }

    #[test]
    fn substring_bounds_preserve_unicode_ranges_and_limits() {
        let text = "aç🙂z";
        let numeric = substring_bounds(text, 2, Value::Real(2.0)).unwrap();
        assert_eq!(numeric.end, 3);
        assert_eq!(&text[numeric.byte_begin..numeric.byte_end], "ç🙂");

        let delimiter = substring_bounds(text, 2, Value::Text("🙂".to_owned())).unwrap();
        assert_eq!(delimiter.end, 2);
        assert_eq!(&text[delimiter.byte_begin..delimiter.byte_end], "ç");

        let empty = substring_bounds(text, 9, Value::Real(2.0)).unwrap();
        assert_eq!(empty.end, 4);
        assert_eq!(&text[empty.byte_begin..empty.byte_end], "");
        assert!(substring_bounds(text, 1, Value::Real(-1.0)).is_err());
    }

    #[test]
    fn letter_sequence_bounds_keep_unicode_positions_and_fallback() {
        let text = "  été!";
        let letters = letter_sequence_bounds(text, 1);
        assert_eq!(letters.end + 1, 6);
        assert_eq!(&text[letters.byte_begin..letters.byte_end], "été");

        let none = letter_sequence_bounds(text, 6);
        assert_eq!(none.end + 1, 7);
        assert_eq!(&text[none.byte_begin..none.byte_end], "");
    }
}
fn as_bool(value: Value) -> Result<bool, RuntimeError> {
    if let Value::Boolean(b) = value {
        Ok(b)
    } else {
        Err(fail("une condition booléenne est attendue"))
    }
}
fn fail(message: impl ToString) -> RuntimeError {
    RuntimeError {
        message: message.to_string(),
    }
}
