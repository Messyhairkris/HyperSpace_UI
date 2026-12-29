//! Property values. As in HyperTalk, every value can be read as text; numbers and booleans are
//! kept typed so formulas and JSON stay exact.

use serde::{Deserialize, Serialize};

/// A widget property's value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    #[default]
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Value>),
}

impl Value {
    /// The value as HyperTalk text: `true`/`false`, numbers without a needless `.0`, lists one
    /// item per line, null as empty.
    pub fn as_text(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => format_number(*n),
            Value::Text(s) => s.clone(),
            Value::List(items) => items.iter().map(Value::as_text).collect::<Vec<_>>().join("\n"),
        }
    }

    /// The value as a number: numbers as they are, booleans as 1/0, text when it parses after
    /// trimming, otherwise `None`.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Value::Text(s) => s.trim().parse().ok(),
            Value::Null | Value::List(_) => None,
        }
    }

    /// HyperTalk truth: `true` (any case) or a non-zero number.
    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Number(n) => *n != 0.0,
            Value::Text(s) => s.trim().eq_ignore_ascii_case("true") || s.trim().parse::<f64>().is_ok_and(|n| n != 0.0),
            Value::Null => false,
            Value::List(items) => !items.is_empty(),
        }
    }
}

/// `3` for 3.0, `2.5` for 2.5; non-finite numbers as Rust writes them.
pub(crate) fn format_number(n: f64) -> String {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { format!("{n}") }
}

impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::Text(s.to_string())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Value {
        Value::Text(s)
    }
}

impl From<f64> for Value {
    fn from(n: f64) -> Value {
        Value::Number(n)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}

#[cfg(test)]
mod tests {
    use super::Value;

    #[test]
    fn text_and_number_views() {
        assert_eq!(Value::Number(3.0).as_text(), "3");
        assert_eq!(Value::Number(2.5).as_text(), "2.5");
        assert_eq!(Value::from(" 42 ").as_number(), Some(42.0));
        assert_eq!(Value::from("abc").as_number(), None);
        assert_eq!(Value::List(vec![1.0.into(), "b".into()]).as_text(), "1\nb");
        assert!(Value::from("TRUE").is_truthy());
        assert!(!Value::from("0").is_truthy());
    }

    #[test]
    fn json_shapes_are_plain() {
        let v = Value::List(vec![Value::Null, true.into(), 1.5.into(), "x".into()]);
        let json = serde_json::to_string(&v).unwrap();
        assert_eq!(json, r#"[null,true,1.5,"x"]"#);
        assert_eq!(serde_json::from_str::<Value>(&json).unwrap(), v);
    }
}
