//! Reading command parameters out of a JSON object, with errors that name the command.

use serde_json::Value;

use crate::{EngineError, Result};

fn bad(cmd: &'static str, msg: String) -> EngineError {
    EngineError::BadParams { cmd, msg }
}

/// An optional string parameter.
pub fn opt_str<'a>(cmd: &'static str, p: &'a Value, name: &str) -> Result<Option<&'a str>> {
    match p.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(bad(cmd, format!("`{name}` must be a string"))),
    }
}

/// A required string parameter.
pub fn req_str<'a>(cmd: &'static str, p: &'a Value, name: &str) -> Result<&'a str> {
    opt_str(cmd, p, name)?.ok_or_else(|| bad(cmd, format!("`{name}` is required")))
}

/// An optional finite number.
pub fn opt_f64(cmd: &'static str, p: &Value, name: &str) -> Result<Option<f64>> {
    match p.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => match v.as_f64() {
            Some(n) if n.is_finite() => Ok(Some(n)),
            _ => Err(bad(cmd, format!("`{name}` must be a finite number, not {v}"))),
        },
    }
}

/// An optional whole number (ids).
pub fn opt_u64(cmd: &'static str, p: &Value, name: &str) -> Result<Option<u64>> {
    match p.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().map(Some).ok_or_else(|| bad(cmd, format!("`{name}` must be a whole number, not {v}"))),
    }
}

/// A required whole number.
pub fn req_u64(cmd: &'static str, p: &Value, name: &str) -> Result<u64> {
    opt_u64(cmd, p, name)?.ok_or_else(|| bad(cmd, format!("`{name}` is required")))
}

/// An optional boolean.
pub fn opt_bool(cmd: &'static str, p: &Value, name: &str) -> Result<Option<bool>> {
    match p.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(bad(cmd, format!("`{name}` must be true or false"))),
    }
}

/// Parses `v` into `T`, naming the parameter on failure.
pub fn parse<T: serde::de::DeserializeOwned>(cmd: &'static str, name: &str, v: &Value) -> Result<T> {
    serde_json::from_value(v.clone()).map_err(|e| bad(cmd, format!("`{name}`: {e}")))
}
