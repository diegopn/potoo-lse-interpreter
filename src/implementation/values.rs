use super::*;

pub(super) fn default_value(kind: VariableKind) -> Value {
    match kind {
        VariableKind::Real => Value::Real(0.0),
        VariableKind::Text => Value::Text(String::new()),
        VariableKind::Boolean => Value::Boolean(false),
        VariableKind::Graphic => Value::Graphic(None),
    }
}

pub(super) fn value_matches_kind(value: &Value, kind: VariableKind) -> bool {
    matches!(
        (value, kind),
        (Value::Real(_), VariableKind::Real)
            | (Value::Text(_), VariableKind::Text)
            | (Value::Boolean(_), VariableKind::Boolean)
            | (Value::Graphic(_), VariableKind::Graphic)
    )
}

pub(super) fn parse_input_value(kind: VariableKind, raw: String) -> Result<Value, RuntimeError> {
    match kind {
        VariableKind::Real => Ok(Value::Real(
            raw.trim()
                .parse()
                .map_err(|_| fail("une valeur numérique est attendue"))?,
        )),
        VariableKind::Text => Ok(Value::Text(raw)),
        VariableKind::Boolean => match raw.trim().to_ascii_uppercase().as_str() {
            ".VRAI." => Ok(Value::Boolean(true)),
            ".FAUX." => Ok(Value::Boolean(false)),
            _ => Err(fail("une valeur .VRAI. ou .FAUX. est attendue")),
        },
        VariableKind::Graphic => Err(fail("LIRE ne prend pas en charge les formes graphiques")),
    }
}

pub(super) fn format_output_value(
    value: Value,
    format: ValueFormat,
) -> Result<String, RuntimeError> {
    match format {
        ValueFormat::Universal => match value {
            Value::Real(number) => {
                let rendered =
                    if number.abs() >= 1_000_000.0 || (number != 0.0 && number.abs() < 0.001) {
                        format!("{number:e}")
                    } else {
                        Value::Real(number).to_string()
                    };
                Ok(format!("{rendered} "))
            }
            Value::Text(text) => Ok(text),
            Value::Boolean(value) => Ok(format!("{} ", if value { ".VRAI." } else { ".FAUX." })),
            Value::Array(_) | Value::Procedure(_) | Value::Graphic(_) => Err(fail(
                "cette valeur ne peut pas être affichée avec le format U",
            )),
        },
        ValueFormat::Fixed {
            digits_before,
            digits_after,
        }
        | ValueFormat::Scientific {
            digits_before,
            digits_after,
        } => {
            let Value::Real(number) = value else {
                return Err(fail("un format numérique attend une valeur numérique"));
            };
            let width = digits_before
                .checked_add(digits_after)
                .and_then(|width| width.checked_add(1))
                .filter(|width| *width <= 2_049)
                .ok_or_else(|| fail("largeur excessive dans le format numérique"))?;
            if matches!(format, ValueFormat::Fixed { .. }) {
                Ok(format!(
                    "{number:>width$.precision$}",
                    width = width,
                    precision = digits_after
                ))
            } else {
                Ok(format!(
                    "{number:>width$.precision$e}",
                    width = width,
                    precision = digits_after
                ))
            }
        }
    }
}

pub(super) fn stored_kind(kind: VariableKind) -> Result<StoredElementKind, RuntimeError> {
    match kind {
        VariableKind::Real => Ok(StoredElementKind::Numeric),
        VariableKind::Text => Ok(StoredElementKind::Text),
        VariableKind::Boolean => Ok(StoredElementKind::Boolean),
        VariableKind::Graphic => Err(fail(
            "les tableaux de formes ne peuvent pas être enregistrés",
        )),
    }
}

pub(super) fn variable_kind_from_stored(kind: StoredElementKind) -> VariableKind {
    match kind {
        StoredElementKind::Numeric => VariableKind::Real,
        StoredElementKind::Text => VariableKind::Text,
        StoredElementKind::Boolean => VariableKind::Boolean,
    }
}

pub(super) fn value_to_stored(value: Value) -> Result<StoredValue, RuntimeError> {
    match value {
        Value::Real(number) => Ok(StoredValue::Real(number)),
        Value::Text(text) => Ok(StoredValue::Text(text)),
        Value::Boolean(value) => Ok(StoredValue::Boolean(value)),
        Value::Array(array) => {
            let array = array.borrow();
            let elements = array
                .elements
                .iter()
                .map(|value| match value {
                    Value::Real(number) => Ok(StoredScalar::Real(*number)),
                    Value::Text(text) => Ok(StoredScalar::Text(text.clone())),
                    Value::Boolean(value) => Ok(StoredScalar::Boolean(*value)),
                    Value::Array(_) | Value::Procedure(_) | Value::Graphic(_) => {
                        Err(fail("un tableau contient une valeur non sérialisable"))
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(StoredValue::Array {
                dimensions: array.dimensions.clone(),
                element_kind: stored_kind(array.kind)?,
                elements,
            })
        }
        Value::Procedure(_) => Err(fail("une procédure ne peut pas être enregistrée")),
        Value::Graphic(_) => Err(fail(
            "les formes graphiques ne peuvent pas être enregistrées",
        )),
    }
}

pub(super) fn value_from_stored(value: StoredValue) -> Result<Value, RuntimeError> {
    match value {
        StoredValue::Real(number) => Ok(Value::Real(number)),
        StoredValue::Text(text) => Ok(Value::Text(text)),
        StoredValue::Boolean(value) => Ok(Value::Boolean(value)),
        StoredValue::Array {
            dimensions,
            element_kind,
            elements,
        } => {
            if dimensions.is_empty() || dimensions.len() > 7 {
                return Err(fail("le tableau du fichier a un rang invalide"));
            }
            let element_count = dimensions.iter().try_fold(1_usize, |product, dimension| {
                if *dimension == 0 {
                    None
                } else {
                    product.checked_mul(*dimension)
                }
            });
            let element_count = element_count
                .filter(|count| *count <= MAX_ARRAY_ELEMENTS)
                .ok_or_else(|| fail("le tableau du fichier dépasse la limite d'allocation"))?;
            if elements.len() != element_count {
                return Err(fail(
                    "le nombre d'éléments du tableau enregistré est incorrect",
                ));
            }
            let kind = variable_kind_from_stored(element_kind);
            let values = elements
                .into_iter()
                .map(|element| match (element, kind) {
                    (StoredScalar::Real(number), VariableKind::Real) => Ok(Value::Real(number)),
                    (StoredScalar::Text(text), VariableKind::Text) => Ok(Value::Text(text)),
                    (StoredScalar::Boolean(value), VariableKind::Boolean) => {
                        Ok(Value::Boolean(value))
                    }
                    _ => Err(fail(
                        "le type d'un élément du tableau enregistré est incorrect",
                    )),
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::Array(Rc::new(RefCell::new(ArrayValue {
                dimensions,
                kind,
                elements: values,
            }))))
        }
    }
}
