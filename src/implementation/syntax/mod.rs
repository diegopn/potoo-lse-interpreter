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
use display::{find_format_end, parse_display, parse_display_formats, split_commas};
use expressions::ExprParser;
use graphics::parse_graphic_command;
use lexer::lex;
use loops::{parse_for_statement, valid_identifier};
use parser::{matching_block_end, split_statements};
use statements::{assignment_position, parse_statement};

pub use parser::parse;

pub(super) fn parse_procedure_definitions(
    source: &str,
) -> Result<HashMap<String, Procedure>, Vec<Diagnostic>> {
    parser::parse_procedure_definitions(source)
}
