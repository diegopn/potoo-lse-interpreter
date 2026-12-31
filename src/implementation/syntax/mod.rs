use super::*;

mod arrays;
mod display;
mod expressions;
mod graphics;
mod lexer;
mod loops;
mod parser;
mod statements;

use arrays::parse_array_declaration;
pub(super) use display::find_format_end;
use display::{parse_display, parse_display_formats, split_commas};
pub(super) fn argument_sources(source: &str) -> Vec<&str> {
    split_commas(source)
}
use expressions::ExprParser;
use graphics::parse_graphic_command;
pub(super) use lexer::lex;
pub(super) use lexer::{lex_for_editor, lex_regions_for_editor};
use loops::{parse_for_statement, valid_identifier};
use parser::matching_block_end;
pub(super) use parser::{is_procedure_header, numbered_source_lines, split_statements};
pub(super) use statements::{assignment_position, strip_outer_parentheses};
pub(super) use statements::{parse_located_statement, parse_statement};

pub(super) use parser::comment_start;
pub(in crate::implementation) use parser::inspect_line;
pub use parser::{SourceConstruct, SourceLineInfo, SourceSymbol, inspect_source, parse};

pub(super) fn parse_procedure_definitions(
    source: &str,
) -> Result<HashMap<String, Procedure>, Vec<Diagnostic>> {
    parser::parse_procedure_definitions(source)
}
