use super::*;

const MAX_DEBUG_VARIABLES: usize = 128;
const MAX_DEBUG_TEXT_CHARS: usize = 4096;
const MAX_DEBUG_ARRAY_QUERY: usize = 64;

/// Identifies the source containing a numbered instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugSource {
    Main,
    /// The name passed to the host when loading the procedure source.
    External(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugLocation {
    pub source: DebugSource,
    /// One-based physical line in the corresponding source text.
    pub source_line: usize,
    /// One-based Unicode character column of the executing statement.
    pub source_column: usize,
    pub label: i64,
    pub procedure: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugAction {
    Continue,
    Stop,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DebugValue {
    Uninitialized,
    Real(f64),
    Text {
        value: String,
        truncated: bool,
    },
    Boolean(bool),
    Procedure(String),
    Graphic(Option<GraphicValue>),
    Array {
        dimensions: Vec<usize>,
        element_type: &'static str,
    },
}

fn debug_value(value: Option<&Value>) -> DebugValue {
    match value {
        None => DebugValue::Uninitialized,
        Some(Value::Real(n)) => DebugValue::Real(*n),
        Some(Value::Text(text)) => {
            let mut chars = text.chars();
            let value = chars.by_ref().take(MAX_DEBUG_TEXT_CHARS).collect();
            DebugValue::Text {
                value,
                truncated: chars.next().is_some(),
            }
        }
        Some(Value::Boolean(b)) => DebugValue::Boolean(*b),
        Some(Value::Procedure(name)) => DebugValue::Procedure(name.clone()),
        Some(Value::Graphic(value)) => DebugValue::Graphic(value.clone()),
        Some(Value::Array(array)) => {
            let array = array.borrow();
            DebugValue::Array {
                dimensions: array.dimensions().to_vec(),
                element_type: array.element_type(),
            }
        }
    }
}

/// Read-only view valid during the callback. Values are bounded and arrays are
/// inspected on demand using LSE's one-based indices.
pub struct DebugSnapshot {
    values: Vec<(String, DebugValue)>,
    arrays: HashMap<String, ArrayReference>,
    pub omitted_variables: bool,
}

impl DebugSnapshot {
    pub fn values(&self) -> &[(String, DebugValue)] {
        &self.values
    }

    /// Read at most 64 indexed elements from a visible table. Invalid indices
    /// or names return an error. The indices are evaluated against the live
    /// table, including tables reached through reference parameters.
    pub fn array_elements(
        &self,
        name: &str,
        indices: &[Vec<usize>],
    ) -> Result<Vec<DebugValue>, String> {
        if indices.len() > MAX_DEBUG_ARRAY_QUERY {
            return Err("debug table query exceeds 64 elements".into());
        }
        let array = self
            .arrays
            .get(&name.to_ascii_lowercase())
            .ok_or_else(|| "visible table not found".to_owned())?
            .borrow();
        indices
            .iter()
            .map(|index| {
                let offset = array.offset(index).map_err(|e| e.message)?;
                Ok(debug_value(array.elements.get(offset)))
            })
            .collect()
    }
}

impl<H: Host> Interpreter<H> {
    pub(super) fn location(&self, line: &ProgramLine) -> DebugLocation {
        let procedure = self.frames.last().map(|frame| frame.procedure.as_ref());
        DebugLocation {
            source: procedure
                .and_then(|p| p.external_source.clone())
                .map_or(DebugSource::Main, DebugSource::External),
            source_line: line.source_line,
            source_column: match line.statements.first() {
                Some(Stmt::Located(column, _)) => *column,
                _ => 1,
            },
            label: line.label,
            procedure: procedure.map(|p| p.name.clone()),
        }
    }

    fn debug_at_location(
        &self,
        location: &VariableLocation,
    ) -> (DebugValue, Option<ArrayReference>) {
        let value = match location {
            VariableLocation::Global(name) => self.variables.get(name),
            VariableLocation::Frame(index, name) => {
                self.frames.get(*index).and_then(|f| f.values.get(name))
            }
            VariableLocation::ArrayElement(array, offset) => {
                return (debug_value(array.borrow().elements.get(*offset)), None);
            }
        };
        let array = match value {
            Some(Value::Array(array)) => Some(Rc::clone(array)),
            _ => None,
        };
        (debug_value(value), array)
    }

    pub(super) fn debug_snapshot(&self) -> DebugSnapshot {
        // Keep only the lexicographically first bounded set of names.
        let mut names = std::collections::BTreeSet::new();
        let mut omitted_variables = false;
        for name in self.variables.keys().chain(
            self.frames
                .last()
                .into_iter()
                .flat_map(|f| f.values.keys().chain(f.aliases.keys())),
        ) {
            names.insert(name.as_str());
            if names.len() > MAX_DEBUG_VARIABLES {
                names.pop_last();
                omitted_variables = true;
            }
        }
        let mut values = Vec::with_capacity(names.len());
        let mut arrays = HashMap::new();
        for name in names {
            let (value, array) = self.debug_at_location(&self.location_for_name(name));
            if let Some(array) = array {
                arrays.insert(name.to_owned(), array);
            }
            values.push((name.to_owned(), value));
        }
        DebugSnapshot {
            values,
            arrays,
            omitted_variables,
        }
    }
}
