use super::*;

pub(super) fn as_real(value: Value) -> Result<f64, RuntimeError> {
    if let Value::Real(n) = value {
        Ok(n)
    } else {
        Err(fail("une valeur numérique est attendue"))
    }
}
pub(super) fn as_integer(value: Value) -> Result<i64, RuntimeError> {
    let n = as_real(value)?;
    if !n.is_finite() || n.fract() != 0.0 || n < i64::MIN as f64 || n >= 9_223_372_036_854_775_808.0
    {
        Err(fail("un entier est attendu"))
    } else {
        Ok(n as i64)
    }
}
pub(super) fn as_index(value: Value) -> Result<usize, RuntimeError> {
    let n = as_integer(value)?;
    if n < 1 {
        Err(fail("les positions de chaîne commencent à 1"))
    } else {
        Ok(n as usize)
    }
}
pub(super) fn as_text(value: Value) -> Result<String, RuntimeError> {
    if let Value::Text(s) = value {
        Ok(s)
    } else {
        Err(fail("une chaîne est attendue"))
    }
}

pub(super) fn as_bool(value: Value) -> Result<bool, RuntimeError> {
    if let Value::Boolean(b) = value {
        Ok(b)
    } else {
        Err(fail("une condition booléenne est attendue"))
    }
}
