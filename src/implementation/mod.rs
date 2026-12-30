use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

/// First valid index in an LSE array.
pub const ARRAY_LOWER_BOUND: i64 = 1;

/// Canonical assignment operator.
pub const ASSIGNMENT_OPERATOR: &str = "←";

mod call;
mod constant_conditions;
mod editor;
mod editor_analysis;
mod editor_expression;
mod editor_tokens;
mod index_inspection;
mod model;
mod runtime;
mod syntax;
mod values;

use model::*;
use values::*;

pub use call::call_at;
pub use constant_conditions::{ConstantCondition, constant_conditions};
pub use editor::{SourceRegion, SourceRegionKind, editor_line, editor_regions};
pub use editor_analysis::{
    EditorCall, EditorConstruct, EditorDimension, EditorLine, EditorSymbol, editor_analysis,
};
pub use editor_expression::{EditorExpression, editor_expression, editor_output_line_break};
pub use editor_tokens::{EditorToken, EditorTokenKind, editor_tokens};
pub use index_inspection::{SourceIndexViolation, constant_index_violations};
pub use model::{
    ArrayReference, ArrayValue, Diagnostic, GraphicType, GraphicValue, GraphicsArgument,
    GraphicsResult, Program, Span, StoredElementKind, StoredScalar, StoredValue, SystemArgument,
    Value,
};
pub use runtime::{
    DebugAction, DebugLocation, DebugSnapshot, DebugSource, DebugValue, Execution, Host,
    Interpreter,
};
pub use syntax::{SourceConstruct, SourceLineInfo, SourceSymbol, inspect_source, parse};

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

fn fail(message: impl ToString) -> RuntimeError {
    RuntimeError {
        message: message.to_string(),
    }
}
