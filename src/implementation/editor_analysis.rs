/// A construct identified by the native parser for source presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorConstruct {
    Program,
    Function,
    Procedure,
    VariableDeclaration,
    Assignment,
    Call,
    MethodCall,
    Import,
    Input,
    Output,
    Decision,
    Loop,
    Return,
    Unrecognized,
    Other,
}

/// An inclusive array dimension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorDimension {
    pub lower_bound: Option<i64>,
    pub upper_bound: Option<i64>,
}

/// A declaration or parameter in the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorSymbol {
    pub name: String,
    pub type_name: String,
    pub is_constant: bool,
    pub by_reference: bool,
    pub dimensions: Vec<EditorDimension>,
    pub initializer: Option<String>,
}

/// A call and its arguments in their original spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorCall {
    pub receiver: Option<String>,
    pub member: String,
    pub arguments: Vec<String>,
    pub library: Option<String>,
}

impl EditorCall {
    fn from_parts((member, arguments): (String, Vec<String>)) -> Self {
        Self {
            receiver: None,
            member,
            arguments,
            library: None,
        }
    }
}

/// Native syntax facts for a physical source line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorLine {
    pub line: usize,
    pub column: usize,
    pub construct: EditorConstruct,
    pub name: Option<String>,
    pub return_type: Option<String>,
    pub parameters: Vec<EditorSymbol>,
    pub variables: Vec<EditorSymbol>,
    pub call: Option<EditorCall>,
}

/// Inspect a numbered line with the native parser. Malformed lines are
/// skipped independently. Cancellation or an unrecognized line returns `None`.
pub fn editor_analysis(
    source: &str,
    line: usize,
    cancelled: &dyn Fn() -> bool,
) -> Option<EditorLine> {
    if cancelled() || line == 0 {
        return None;
    }
    let (_, raw) = source
        .lines()
        .enumerate()
        .take_while(|(index, _)| index % 256 != 0 || !cancelled())
        .nth(line - 1)?;
    let info = super::syntax::inspect_line(raw, line)?;
    let column = super::syntax::numbered_source_lines(raw)
        .ok()?
        .pop()
        .map_or(1, |raw| raw.body_column);
    let construct = match info.construct {
        crate::SourceConstruct::Procedure => EditorConstruct::Procedure,
        crate::SourceConstruct::VariableDeclaration => EditorConstruct::VariableDeclaration,
        crate::SourceConstruct::Assignment => EditorConstruct::Assignment,
        crate::SourceConstruct::Call => EditorConstruct::Call,
        crate::SourceConstruct::Input => EditorConstruct::Input,
        crate::SourceConstruct::Output => EditorConstruct::Output,
        crate::SourceConstruct::Decision => EditorConstruct::Decision,
        crate::SourceConstruct::Loop => EditorConstruct::Loop,
        crate::SourceConstruct::Return => EditorConstruct::Return,
        crate::SourceConstruct::Other => EditorConstruct::Other,
    };
    let symbol = |item: crate::SourceSymbol| {
        let dimensions = item
            .dimension_bounds()
            .map(|(lower_bound, upper_bound)| EditorDimension {
                lower_bound,
                upper_bound,
            })
            .collect();
        EditorSymbol {
            name: item.name,
            type_name: item.type_name,
            is_constant: false,
            by_reference: item.by_reference,
            dimensions,
            initializer: None,
        }
    };
    let call = (construct == EditorConstruct::Call)
        .then(|| crate::call_at(raw, 1, column))
        .flatten()
        .map(EditorCall::from_parts);
    let result = EditorLine {
        line,
        column,
        construct,
        name: info.name,
        return_type: None,
        parameters: info.parameters.into_iter().map(symbol).collect(),
        variables: info.variables.into_iter().map(symbol).collect(),
        call,
    };
    (!cancelled()).then_some(result)
}
