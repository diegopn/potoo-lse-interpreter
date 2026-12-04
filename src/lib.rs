//! Evidence-backed interpreter for the documented historical LSE subset.

mod implementation {
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};
    use std::fmt;
    use std::rc::Rc;

    include!("implementation/model.rs");
    include!("implementation/syntax/lexer.rs");
    include!("implementation/syntax/parser.rs");
    include!("implementation/runtime.rs");
}

pub use implementation::*;
