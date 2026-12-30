//! Evidence-backed interpreter for the documented historical LSE subset.

mod implementation;

pub use implementation::*;

mod catalog;
pub use catalog::{BUILTIN_FUNCTIONS, LANGUAGE_KEYWORDS, RESERVED_WORDS};
