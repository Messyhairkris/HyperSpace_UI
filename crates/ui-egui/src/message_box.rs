//! The Message Box: a one-line prompt into the engine (LiveCode's message box).
//!
//! Accepted forms, in order:
//! 1. a JSON control request, `{"cmd": "card.new", "params": {...}}`;
//! 2. `undo`, `redo`, `help`;
//! 3. a command id (it has a dot), optionally followed by a JSON object of params:
//!    `widget.add {"kind": "button"}`;
//! 4. script statements, as in a handler: `put 2 * 21`, `go to the next card`,
//!    `set the label of button "OK" to "Done"`, `send mouseUp to button "OK"`;
//! 5. anything else is evaluated as an expression and shown: `count * price`.

use hs_engine::{Output, Session, control};
use serde_json::{Value, json};

/// Runs one Message Box line and returns the text to show. What the statements `put` with no
/// destination is taken from the session's output and shown here; `answer` stays there for the
/// window's dialog.
pub fn run_message(session: &mut Session, line: &str) -> String {
    let line = line.trim();
    if line.is_empty() {
        return String::new();
    }
    if line.starts_with('{') {
        return control::handle_line(session, line);
    }
    let (head, rest) = line.split_once(char::is_whitespace).map_or((line, ""), |(h, r)| (h, r.trim()));
    let outcome = match head.to_ascii_lowercase().as_str() {
        "undo" => session.execute("edit.undo", &Value::Null),
        "redo" => session.execute("edit.redo", &Value::Null),
        "help" => {
            return "Try: put 6 * 7 | go to the next card | set the label of button \"OK\" to \"Done\" | widget.add {\"kind\": \"button\"} | session.commands".into();
        }
        id if id.contains('.') => {
            let params =
                if rest.is_empty() { Ok(Value::Null) } else { serde_json::from_str::<Value>(rest).map_err(|e| format!("params are not JSON: {e}")) };
            match params {
                Ok(p) => session.execute_written(id, &p),
                Err(e) => return e,
            }
        }
        _ => {
            let run = session.execute("script.run", &json!({"code": line}));
            // Not a statement: show it as a value instead (`2 + 3`, `the text of field "a"`).
            match run {
                Err(e) if e.to_string().contains("expected a command") || e.to_string().contains("no handler for") => {
                    session.execute("script.run", &json!({"code": format!("put {line}")})).map_err(|_| e)
                }
                other => other,
            }
        }
    };
    let mut said: Vec<String> = Vec::new();
    session.output.retain(|o| match o {
        Output::Message(t) => {
            said.push(t.clone());
            false
        }
        Output::Answer(_) | Output::Failed(_) | Output::Front => true,
    });
    match outcome {
        Ok(_) if !said.is_empty() => said.join("\n"),
        Ok(Value::Null) => "ok".into(),
        Ok(v) if v.get("output").is_some() => "ok".into(),
        Ok(v) => v.to_string(),
        Err(e) => format!("error: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use hs_engine::{Output, Session};

    use super::run_message;

    #[test]
    fn message_forms() {
        let mut s = Session::untitled();
        assert!(run_message(&mut s, "card.new").contains("\"id\""));
        assert_eq!(s.stack().cards.len(), 2);
        assert_eq!(run_message(&mut s, "go to the first card"), "ok");
        assert_eq!(s.current, s.stack().cards[0].id);
        assert_eq!(run_message(&mut s, "undo"), "{\"done\":true}");
        assert!(run_message(&mut s, "widget.add {\"kind\": \"slider\"}").contains("\"id\""));
        assert!(run_message(&mut s, "widget.add {nope").starts_with("params are not JSON"));
        assert!(run_message(&mut s, "fly.away").starts_with("error: unknown command"));
        assert!(run_message(&mut s, r#"{"cmd": "stack.info"}"#).contains("\"ok\":true"));
    }

    #[test]
    fn statements_and_expressions() {
        let mut s = Session::untitled();
        assert_eq!(run_message(&mut s, "put 6 * 7"), "42");
        assert_eq!(run_message(&mut s, "2 + 3"), "5");
        run_message(&mut s, "widget.add {\"kind\": \"field\", \"name\": \"Total\"}");
        assert_eq!(run_message(&mut s, "put \"a\" & \"b\" into field \"Total\""), "ok");
        assert_eq!(run_message(&mut s, "the text of field \"Total\""), "ab");
        assert_eq!(run_message(&mut s, "answer \"hi\""), "ok");
        assert_eq!(s.output, vec![Output::Answer("hi".into())]);
        assert!(run_message(&mut s, "put 1 +").starts_with("error: refused: script line 1"));
    }
}
