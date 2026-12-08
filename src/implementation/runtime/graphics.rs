use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn graphics_arguments(
        &mut self,
        expressions: &[Expr],
    ) -> Result<Vec<GraphicsArgument>, RuntimeError> {
        expressions
            .iter()
            .map(|expression| match self.eval(expression)? {
                Value::Real(number) => Ok(GraphicsArgument::Number(number)),
                Value::Text(text) => Ok(GraphicsArgument::Text(text)),
                Value::Boolean(value) => Ok(GraphicsArgument::Boolean(value)),
                Value::Graphic(Some(object)) => Ok(GraphicsArgument::Object(object)),
                Value::Graphic(None) => {
                    Err(fail("une forme graphique non initialisée est utilisée"))
                }
                Value::Array(_) | Value::Procedure(_) => Err(fail(
                    "cet argument n'est pas pris en charge par le service graphique",
                )),
            })
            .collect()
    }
    pub(super) fn graphics_function(
        &mut self,
        name: &str,
        args: &[Expr],
    ) -> Result<Value, RuntimeError> {
        let (arity, returns_number) = match name {
            "VEC" => (3, false),
            "VEQ" | "VEX" | "VEY" => (1, true),
            "MTF" | "REF" => (1, false),
            "ROT" | "HOM" => (2, false),
            "TRN" | "MAT" => (if name == "TRN" { 3 } else { 5 }, false),
            "SMX" | "SMY" | "SMO" => (1, false),
            "AFX" | "AFY" => (2, false),
            _ => return Err(fail(format!("fonction graphique `{name}` non reconnue"))),
        };
        self.arity(name, args, arity)?;
        let arguments = self.graphics_arguments(args)?;
        match name {
            "VEC" => {
                let Some(GraphicsArgument::Text(code)) = arguments.first() else {
                    return Err(fail("VEC attend un code de forme A, C, E ou G"));
                };
                if code.len() != 1 || !"ACEG".contains(code.as_str()) {
                    return Err(fail("VEC attend un code de forme A, C, E ou G"));
                }
                require_graphic_number(&arguments, 1, name)?;
                require_graphic_number(&arguments, 2, name)?;
            }
            "MTF" => {
                require_graphic_text(&arguments, 0, name)?;
            }
            "VEQ" | "VEX" | "VEY" | "ROT" | "TRN" | "SMX" | "SMY" | "SMO" | "AFX" | "AFY"
            | "MAT" | "HOM" => {
                require_graphic_object(&arguments, 0, GraphicType::Form, name)?;
                match name {
                    "ROT" | "HOM" => {
                        require_graphic_number(&arguments, 1, name)?;
                    }
                    "TRN" => {
                        require_graphic_number(&arguments, 1, name)?;
                        require_graphic_number(&arguments, 2, name)?;
                    }
                    "AFX" | "AFY" => {
                        require_graphic_number(&arguments, 1, name)?;
                    }
                    "MAT" => {
                        for index in 1..5 {
                            require_graphic_number(&arguments, index, name)?;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        let result = self
            .host
            .graphics_function(name, &arguments)
            .map_err(fail)?;
        match (returns_number, result) {
            (true, GraphicsResult::Number(number)) if number.is_finite() => Ok(Value::Real(number)),
            (true, GraphicsResult::Number(_)) => {
                Err(fail("la fonction graphique a renvoyé un nombre non fini"))
            }
            (true, GraphicsResult::Object(_)) => {
                Err(fail("la fonction graphique doit renvoyer un nombre"))
            }
            (false, GraphicsResult::Object(object))
                if object.handle.is_some() && object.kind == GraphicType::Form =>
            {
                Ok(Value::Graphic(Some(object)))
            }
            (false, GraphicsResult::Object(_)) => Err(fail(
                "la fonction graphique a renvoyé une forme non initialisée",
            )),
            (false, GraphicsResult::Number(_)) => {
                Err(fail("la fonction graphique doit renvoyer une forme"))
            }
        }
    }
}

pub(super) fn require_graphic_number(
    arguments: &[GraphicsArgument],
    index: usize,
    operation: &str,
) -> Result<f64, RuntimeError> {
    match arguments.get(index) {
        Some(GraphicsArgument::Number(number)) => Ok(*number),
        _ => Err(fail(format!(
            "{operation} attend une valeur numérique au paramètre {}",
            index + 1
        ))),
    }
}

pub(super) fn require_graphic_text<'a>(
    arguments: &'a [GraphicsArgument],
    index: usize,
    operation: &str,
) -> Result<&'a str, RuntimeError> {
    match arguments.get(index) {
        Some(GraphicsArgument::Text(text)) => Ok(text),
        _ => Err(fail(format!(
            "{operation} attend une chaîne au paramètre {}",
            index + 1
        ))),
    }
}

pub(super) fn require_graphic_object<'a>(
    arguments: &'a [GraphicsArgument],
    index: usize,
    kind: GraphicType,
    operation: &str,
) -> Result<&'a GraphicValue, RuntimeError> {
    match arguments.get(index) {
        Some(GraphicsArgument::Object(object)) if object.kind == kind => Ok(object),
        _ => Err(fail(format!(
            "{operation} attend une valeur graphique de type {kind:?} au paramètre {}",
            index + 1
        ))),
    }
}
