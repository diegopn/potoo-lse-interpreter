use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

mod model;
mod runtime;
mod syntax;
mod values;

use model::*;
use values::*;

pub use model::{
    ArrayReference, ArrayValue, Diagnostic, GraphicType, GraphicValue, GraphicsArgument,
    GraphicsResult, Program, Span, StoredElementKind, StoredScalar, StoredValue, SystemArgument,
    Value,
};
pub use runtime::{
    DebugAction, DebugLocation, DebugSnapshot, DebugSource, DebugValue, Execution, Host,
    Interpreter,
};
pub use syntax::parse;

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
