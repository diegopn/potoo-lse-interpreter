const MAX_ARRAY_ELEMENTS: usize = 1_000_000;
const MAX_FORMAT_REPETITIONS: usize = 1_000_000;

pub type ArrayReference = Rc<RefCell<ArrayValue>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphicType {
    Form,
    Page,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicValue {
    pub handle: Option<u64>,
    pub kind: GraphicType,
}

impl GraphicValue {
    pub fn new(handle: u64, kind: GraphicType) -> Self {
        Self {
            handle: Some(handle),
            kind,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum GraphicsArgument {
    Number(f64),
    Text(String),
    Boolean(bool),
    Object(GraphicValue),
}

#[derive(Clone, Debug, PartialEq)]
pub enum GraphicsResult {
    Number(f64),
    Object(GraphicValue),
}

#[derive(Clone, Debug, PartialEq)]
pub enum SystemArgument {
    Identifier(String),
    Number(f64),
    Text(String),
    Boolean(bool),
}

#[derive(Clone, Debug)]
pub struct ArrayValue {
    dimensions: Vec<usize>,
    kind: VariableKind,
    elements: Vec<Value>,
}

impl ArrayValue {
    pub fn dimensions(&self) -> &[usize] {
        &self.dimensions
    }

    pub fn elements(&self) -> Vec<Value> {
        self.elements.clone()
    }

    pub fn element_type(&self) -> &'static str {
        match self.kind {
            VariableKind::Real => "numeric",
            VariableKind::Text => "string",
            VariableKind::Boolean => "Boolean",
            VariableKind::Graphic => "FORME",
        }
    }

    fn offset(&self, indices: &[usize]) -> Result<usize, RuntimeError> {
        if indices.len() != self.dimensions.len() {
            return Err(fail(format!(
                "the table has {} dimensions but {} indices were supplied",
                self.dimensions.len(),
                indices.len()
            )));
        }
        let mut offset = 0_usize;
        for (index, dimension) in indices.iter().zip(&self.dimensions) {
            if *index == 0 || *index > *dimension {
                return Err(fail(format!(
                    "table index {index} is outside 1..={dimension}"
                )));
            }
            offset = offset
                .checked_mul(*dimension)
                .and_then(|value| value.checked_add(*index - 1))
                .ok_or_else(|| fail("dépassement lors du calcul de l'indice du tableau"))?;
        }
        Ok(offset)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub column: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
}
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.span.line, self.span.column, self.message
        )
    }
}

#[derive(Clone, Debug)]
pub enum Value {
    Real(f64),
    Text(String),
    Boolean(bool),
    Array(ArrayReference),
    Procedure(String),
    Graphic(Option<GraphicValue>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoredElementKind {
    Numeric,
    Text,
    Boolean,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StoredScalar {
    Real(f64),
    Text(String),
    Boolean(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum StoredValue {
    Real(f64),
    Text(String),
    Boolean(bool),
    Array {
        dimensions: Vec<usize>,
        element_kind: StoredElementKind,
        elements: Vec<StoredScalar>,
    },
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Real(a), Self::Real(b)) => a == b,
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::Boolean(a), Self::Boolean(b)) => a == b,
            (Self::Array(a), Self::Array(b)) => Rc::ptr_eq(a, b),
            (Self::Procedure(a), Self::Procedure(b)) => a.eq_ignore_ascii_case(b),
            (Self::Graphic(a), Self::Graphic(b)) => a == b,
            _ => false,
        }
    }
}
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Real(n) if n.fract() == 0.0 && n.abs() < i64::MAX as f64 => {
                write!(f, "{}", *n as i64)
            }
            Self::Real(n) => write!(f, "{n}"),
            Self::Text(s) => f.write_str(s),
            Self::Boolean(b) => write!(f, "{}", if *b { "VRAI" } else { "FAUX" }),
            Self::Array(array) => {
                let array = array.borrow();
                write!(f, "<table {:?}>", array.dimensions)
            }
            Self::Procedure(name) => write!(f, "<procedure &{name}>"),
            Self::Graphic(Some(value)) => write!(
                f,
                "<graphic {:?} {}>",
                value.kind,
                value.handle.unwrap_or_default()
            ),
            Self::Graphic(None) => f.write_str("<uninitialized graphic>"),
        }
    }
}

#[derive(Clone, Debug)]
enum Expr {
    Real(f64),
    Text(String),
    Boolean(bool),
    Variable(String),
    Index(String, Vec<Expr>),
    ProcedureReference(String),
    ProcedureCall(String, Vec<Expr>),
    Conditional(Box<Expr>, Box<Expr>, Box<Expr>),
    Unary(Unary, Box<Expr>),
    Binary(Box<Expr>, Op, Box<Expr>),
    Call(String, Vec<Expr>),
}
#[derive(Clone, Copy, Debug)]
enum Unary {
    Negate,
    Not,
}
#[derive(Clone, Copy, Debug)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Power,
    Concat,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Juxtapose,
    Superpose,
}
#[derive(Clone, Debug, PartialEq)]
enum Tk {
    Name(String),
    Real(f64),
    Text(String),
    Boolean(bool),
    LParen,
    RParen,
    Comma,
    LBracket,
    RBracket,
    Ampersand,
    Plus,
    Minus,
    Star,
    Slash,
    Power,
    Bang,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Colon,
    Percent,
    Eof,
}
#[derive(Clone, Debug)]
struct Token {
    kind: Tk,
    column: usize,
}
