use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn display(
        &mut self,
        formats: &[DisplayFormat],
        expressions: &[Expr],
        implicit_newline: bool,
    ) -> Result<(), RuntimeError> {
        let mut expression_index = 0;
        if formats.is_empty() {
            for expression in expressions {
                let value = self.eval(expression)?;
                self.output_value(value, ValueFormat::Universal)?;
            }
        } else {
            for format in formats {
                let repetitions = match format.repeat {
                    FormatRepeat::Once => 1,
                    FormatRepeat::Fixed(count) => count,
                    FormatRepeat::Argument => {
                        let expression = expressions.get(expression_index).ok_or_else(|| {
                            fail("une expression de répétition manque dans AFFICHER")
                        })?;
                        expression_index += 1;
                        let count = as_integer(self.eval(expression)?)?;
                        usize::try_from(count)
                            .ok()
                            .filter(|count| *count <= MAX_FORMAT_REPETITIONS)
                            .ok_or_else(|| {
                                fail(format!(
                                    "le facteur de répétition doit être compris entre 0 et {MAX_FORMAT_REPETITIONS}"
                                ))
                            })?
                    }
                };
                if repetitions > MAX_FORMAT_REPETITIONS {
                    return Err(fail(format!(
                        "le facteur de répétition dépasse la limite de {MAX_FORMAT_REPETITIONS}"
                    )));
                }
                match &format.operation {
                    FormatOperation::Newline => self.host.newline(repetitions).map_err(fail)?,
                    FormatOperation::CarriageReturn => {
                        self.host.output(&"\r".repeat(repetitions)).map_err(fail)?
                    }
                    FormatOperation::LineFeed => {
                        self.host.output(&"\n".repeat(repetitions)).map_err(fail)?
                    }
                    FormatOperation::Spaces => {
                        self.host.output(&" ".repeat(repetitions)).map_err(fail)?
                    }
                    FormatOperation::Literal(text) => {
                        for _ in 0..repetitions {
                            self.host.output(text).map_err(fail)?;
                        }
                    }
                    FormatOperation::Value(value_format) => {
                        for _ in 0..repetitions {
                            let expression =
                                expressions.get(expression_index).ok_or_else(|| {
                                    fail("une expression manque dans la liste AFFICHER")
                                })?;
                            expression_index += 1;
                            let value = self.eval(expression)?;
                            self.output_value(value, *value_format)?;
                        }
                    }
                }
            }
            for expression in &expressions[expression_index..] {
                let value = self.eval(expression)?;
                self.output_value(value, ValueFormat::Universal)?;
            }
        }
        if implicit_newline {
            self.host.newline(1).map_err(fail)?;
        }
        Ok(())
    }
    pub(super) fn output_value(
        &mut self,
        value: Value,
        format: ValueFormat,
    ) -> Result<(), RuntimeError> {
        self.host
            .output(&format_output_value(value, format)?)
            .map_err(fail)
    }
    pub(super) fn execute_list(
        &mut self,
        statements: &[Stmt],
        source_line: &ProgramLine,
        path: &[usize],
    ) -> Result<Flow, RuntimeError> {
        let mut child_path = Vec::new();
        if self.host.debug_enabled() && self.host.debug_each_statement() {
            child_path.extend_from_slice(path);
            child_path.push(0);
        }
        for (index, stmt) in statements.iter().enumerate() {
            if let Some(last) = child_path.last_mut() {
                *last = index;
            }
            match self.execute(stmt, source_line, &child_path)? {
                Flow::Next => {}
                flow @ (Flow::Jump(_) | Flow::JumpAfter(_) | Flow::Return(_) | Flow::Terminate) => {
                    return Ok(flow);
                }
            }
        }
        Ok(Flow::Next)
    }
}
