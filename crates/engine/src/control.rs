//! The JSON control channel: one request per line in, one response per line out.
//!
//! Request: `{"id"?: any, "cmd": "card.new", "params"?: {...}}`.
//! Response: `{"id": <echoed>, "ok": true, "result": ...}` or `{"id": ..., "ok": false, "error": "..."}`.
//!
//! The same dispatcher serves `stack-cli control` over stdio, and later the desktop app's local
//! socket, so an agent can drive a stack the user is editing.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

use crate::Session;

/// Longest request line accepted, in bytes.
pub const MAX_LINE: usize = 8 << 20;

/// Handles one request line and returns the response line (without a newline).
pub fn handle_line(session: &mut Session, line: &str) -> String {
    let reply = match serde_json::from_str::<Value>(line) {
        Ok(req) => handle(session, &req),
        Err(e) => json!({"id": null, "ok": false, "error": format!("not JSON: {e}")}),
    };
    reply.to_string()
}

/// Handles one parsed request.
pub fn handle(session: &mut Session, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let Some(cmd) = req.get("cmd").and_then(Value::as_str) else {
        return json!({"id": id, "ok": false, "error": "`cmd` (a command id) is required"});
    };
    let params = req.get("params").cloned().unwrap_or(Value::Null);
    match session.execute_written(cmd, &params) {
        Ok(result) => json!({"id": id, "ok": true, "result": result}),
        Err(e) => json!({"id": id, "ok": false, "error": e.to_string()}),
    }
}

/// Serves requests from `input` until it ends; blank lines are skipped.
pub fn serve(session: &mut Session, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = if line.len() > MAX_LINE {
            json!({"id": null, "ok": false, "error": "request too long"}).to_string()
        } else {
            handle_line(session, &line)
        };
        writeln!(output, "{reply}")?;
        output.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::serve;
    use crate::Session;

    #[test]
    fn serves_a_script_of_requests() {
        let input = concat!(
            r#"{"id": 1, "cmd": "card.new"}"#,
            "\n\n",
            r#"{"id": 2, "cmd": "stack.info"}"#,
            "\n",
            r#"{"id": 3, "cmd": "nope"}"#,
            "\nnot json\n",
            r#"{"id": 4}"#,
            "\n",
            r#"{"id": 5, "cmd": "card.new", "params": {"called": "Two"}}"#,
            "\n",
            r#"{"id": 6, "cmd": "card.new", "params": {"name": "Three"}}"#,
            "\n"
        );
        let mut out = Vec::new();
        let mut s = Session::untitled();
        serve(&mut s, input.as_bytes(), &mut out).unwrap();
        let replies: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(replies.len(), 7);
        assert_eq!(replies[0]["ok"], json!(true));
        assert_eq!(replies[1]["result"]["cards"], json!(2));
        assert_eq!((replies[2]["id"].clone(), replies[2]["ok"].clone()), (json!(3), json!(false)));
        assert_eq!(replies[3]["ok"], json!(false));
        assert_eq!(replies[4]["error"], json!("`cmd` (a command id) is required"));
        // A name it does not know is said, and nothing is done.
        assert!(replies[5]["error"].as_str().unwrap().contains("it takes no `called`"), "{}", replies[5]);
        assert_eq!(s.stack().cards.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Card 1", "Card 2", "Three"]);
    }
}
