use super::*;

pub trait Host {
    /// Poll at each numbered instruction, including jumps and procedure calls.
    fn should_stop(&mut self) -> bool {
        false
    }
    /// Enable read-only instruction callbacks. Disabled by default.
    fn debug_enabled(&self) -> bool {
        false
    }
    fn debug_event(&mut self, _location: &DebugLocation, _snapshot: &DebugSnapshot) -> DebugAction {
        DebugAction::Continue
    }
    /// Opt in to callbacks before each statement, including nested statements.
    /// When enabled, these callbacks replace the numbered-line callback.
    fn debug_each_statement(&self) -> bool {
        false
    }
    /// The zero-based path identifies a statement within its numbered line.
    /// Each subsequent index selects a statement in a nested block or branch.
    fn debug_statement(
        &mut self,
        location: &DebugLocation,
        _path: &[usize],
        snapshot: &DebugSnapshot,
    ) -> DebugAction {
        self.debug_event(location, snapshot)
    }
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
#[derive(Clone, Debug)]
struct ForLoopState {
    end_label: i64,
    variable: String,
    current: f64,
    step: f64,
    step_expression: Expr,
    limit: Option<f64>,
    limit_expression: Option<Expr>,
    condition: Option<Expr>,
}

#[derive(Clone, Debug)]
enum Flow {
    Next,
    Jump(i64),
    JumpAfter(i64),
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
    procedure: Arc<Procedure>,
    values: HashMap<String, Value>,
    aliases: HashMap<String, VariableLocation>,
    graphic_variables: HashMap<String, GraphicType>,
    declared_strings: HashSet<String>,
    declared_booleans: HashSet<String>,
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
    procedures: HashMap<String, Arc<Procedure>>,
    frames: Vec<CallFrame>,
    loop_states: HashMap<(usize, i64), ForLoopState>,
    steps_executed: usize,
    step_limit: usize,
    last_error_location: Option<DebugLocation>,
    stopped: bool,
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
            last_error_location: None,
            stopped: false,
        }
    }
    pub fn with_step_limit(mut self, limit: usize) -> Self {
        self.step_limit = limit.max(1);
        self
    }
    /// Location of the innermost instruction that failed in the last run.
    pub fn last_error_location(&self) -> Option<&DebugLocation> {
        self.last_error_location.as_ref()
    }
    /// Whether the last run ended through cooperative cancellation.
    pub fn was_stopped(&self) -> bool {
        self.stopped
    }
    pub fn host(&self) -> &H {
        &self.host
    }
    pub fn host_mut(&mut self) -> &mut H {
        &mut self.host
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
        self.last_error_location = None;
        self.stopped = false;
        match self.execute_lines(&program.lines, &program.labels)? {
            Flow::Next | Flow::Terminate => {}
            Flow::Return(_) => return Err(fail("RETOUR ou RESULTAT hors d'une procédure")),
            Flow::Jump(label) | Flow::JumpAfter(label) => {
                return Err(fail(format!("étiquette {label} inconnue")));
            }
        }
        Ok(Execution {
            variables: self.variables.clone(),
            executed_lines: self.steps_executed,
        })
    }
}

mod builtins;
mod debug;
pub use debug::{DebugAction, DebugLocation, DebugSnapshot, DebugSource, DebugValue};
mod calls;
mod evaluation;
mod execution;
mod graphics;
mod output;
mod text;
mod values;
mod variables;

use graphics::{require_graphic_number, require_graphic_object, require_graphic_text};
use text::*;
use values::*;
