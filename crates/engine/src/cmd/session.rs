//! Session commands: mode, undo/redo, the command list, files.

use std::path::PathBuf;

use serde_json::{Value, json};

use super::params::{opt_str, req_str};
use super::{CommandSpec, all_commands};
use crate::{EngineError, Mode, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "mode.set",
            "Edit / Browse",
            "{mode: \"edit\"|\"browse\"} (going from Edit to Browse sends startUp to the stack, the first time and when its logic has changed, then openCard to the card shown; what its handlers change is one undo step; returns {mode, failed?: [what an openCard that failed said]})",
            true,
            mode_set
        ),
        spec!("edit.undo", "Undo", "{} (returns {done: bool})", false, undo),
        spec!("edit.redo", "Redo", "{} (returns {done: bool})", false, redo),
        spec!("session.commands", "List commands", "{} (every command: id, label, params, history)", false, commands),
        spec!(
            "file.save",
            "Save",
            "{path?, force?: bool} (writes the stack's file; without path, where it was opened or last saved. It ends in .stack, or in .toolstack when the stack works with this computer, whichever is given; returns {path}. Refused when that file changed on disk since this session read or wrote it - another editor, program or agent saved there - unless force is true)",
            false,
            save
        ),
        spec!(
            "file.open",
            "Open",
            "{path} (replaces the open stack; unsaved changes are lost; a kept version opens as a copy with no file of its own yet, and returns copyOf: its name)",
            false,
            open
        ),
    ]
}

fn mode_set(s: &mut Session, p: &Value) -> Result<Value> {
    let was = s.mode;
    let mode = match req_str("mode.set", p, "mode")? {
        "edit" => Mode::Edit,
        "browse" => Mode::Browse,
        other => return Err(EngineError::BadParams { cmd: "mode.set", msg: format!("mode must be edit or browse, not `{other}`") }),
    };
    if mode != was {
        super::clock::finish(s);
        super::clock::stop(s);
        s.programs.end_all();
    }
    s.mode = mode;
    let said = s.output.len();
    if s.mode == Mode::Browse {
        s.selection.clear();
        if was == Mode::Edit {
            // The app begins without the windows that were being worked on.
            s.stack_mut().close_windows(|_| true);
        }
        if was == Mode::Edit && s.started.as_ref() != Some(&s.stack().logic) {
            // The program starts, as far as its logic can tell; the person stays at the card they are trying.
            let here = s.current;
            s.started = Some(s.stack().logic.clone());
            if let Err(e) = super::failures::alone(s, hs_runtime::Target::Stack, "startUp", &[], 0) {
                s.output.push(crate::Output::Failed(format!("startUp: {}", e.reason())));
            }
            s.current = here;
        }
        // Starting to browse opens the card shown, as arriving at it would. A failing handler
        // is reported, not fatal: the person still gets Browse mode to see what is wrong.
        if was == Mode::Edit
            && let Err(e) = super::failures::alone(s, hs_runtime::Target::Card(s.current), "openCard", &[], 0)
        {
            s.output.push(crate::Output::Failed(format!("openCard: {}", e.reason())));
        }
    }
    let failed = super::failures::said_since(s, said);
    Ok(if failed.is_empty() { json!({"mode": s.mode}) } else { json!({"mode": s.mode, "failed": failed}) })
}

fn undo(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(json!({"done": s.undo()}))
}

fn redo(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(json!({"done": s.redo()}))
}

fn commands(_: &mut Session, _: &Value) -> Result<Value> {
    Ok(Value::Array(all_commands().iter().map(|c| json!({"id": c.id, "label": c.label, "params": c.params, "history": c.history})).collect()))
}

fn save(s: &mut Session, p: &Value) -> Result<Value> {
    let path = match opt_str("file.save", p, "path")? {
        Some(p) => PathBuf::from(p),
        None => s.path.clone().ok_or_else(|| EngineError::BadParams { cmd: "file.save", msg: "the stack has no path yet: give `path`".into() })?,
    };
    let force = p.get("force").and_then(Value::as_bool).unwrap_or(false);
    // The name of the file says which of the two kinds it is. Under its new name it takes no other file's place.
    let named = hs_format::rightly_named(&path, s.stack());
    if named != path && !force && named.exists() && s.path.as_ref() != Some(&named) {
        return Err(EngineError::Refused(format!(
            "this stack belongs into a file that ends in .{}, and there already is {}: save under another name, or with force: true to replace that one",
            hs_format::extension_of(s.stack()),
            named.display()
        )));
    }
    let path = named;
    if !force && s.changed_on_disk(&path) {
        return Err(EngineError::Refused(format!(
            "{} changed on disk since this session opened or saved it (another editor, program or agent saved there); save under another name, open it again, or save with force: true to replace it",
            path.display()
        )));
    }
    s.sync_database();
    let libraries = s.stack().libraries.clone();
    super::library::write_down(s, &path);
    if let Err(e) = hs_format::save(&path, &s.file) {
        s.stack_mut().libraries = libraries;
        return Err(e.into());
    }
    let shown = path.display().to_string();
    s.mark_saved(path);
    Ok(json!({"path": shown}))
}

fn open(s: &mut Session, p: &Value) -> Result<Value> {
    let path = PathBuf::from(req_str("file.open", p, "path")?);
    let file = hs_format::load(&path)?;
    let problems: Vec<String> = file.stack.problems().iter().map(ToString::to_string).collect();
    // A kept version does not change: what is made of it needs a file of its own.
    let version = hs_format::version::version_info(&path);
    s.replace_file(file, if version.is_some() { None } else { Some(path) });
    let mut r = json!({"name": s.stack().name, "cards": s.stack().cards.len(), "problems": problems});
    if let Some(v) = version {
        r["copyOf"] = v.name.into();
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn save_and_open_round_trip() {
        let dir = std::env::temp_dir().join(format!("hs-engine-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.stack");
        let mut s = Session::untitled();
        s.execute("widget.add", &json!({"kind": "button"})).unwrap();
        assert!(s.execute("file.save", &json!({})).is_err());
        s.execute("file.save", &json!({"path": path.to_str().unwrap()})).unwrap();
        assert!(!s.dirty);
        let saved = s.stack().clone();

        let mut t = Session::untitled();
        let r = t.execute("file.open", &json!({"path": path.to_str().unwrap()})).unwrap();
        assert_eq!(r["problems"], json!([]));
        assert_eq!(t.stack(), &saved);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_save_never_silently_overwrites_someone_elses() {
        let dir = std::env::temp_dir().join(format!("hs-engine-race-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shared.stack");
        let p = path.to_str().unwrap();
        let mut first = Session::untitled();
        first.execute("file.save", &json!({"path": p})).unwrap();
        // Someone else (an agent's server, another editor) opens it, changes it and saves.
        let mut other = Session::untitled();
        other.execute("file.open", &json!({"path": p})).unwrap();
        other.execute("widget.add", &json!({"kind": "button"})).unwrap();
        other.execute("file.save", &json!({})).unwrap();
        // The first session's next save would lose that: refused, unless forced.
        first.execute("card.new", &json!({})).unwrap();
        let err = first.execute("file.save", &json!({})).unwrap_err();
        assert!(err.to_string().contains("changed on disk"), "{err}");
        first.execute("file.save", &json!({"force": true})).unwrap();
        // Saving again after that is fine: the session wrote what is there.
        first.execute("file.save", &json!({})).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn commands_lists_itself() {
        let mut s = Session::untitled();
        let list = s.execute("session.commands", &json!({})).unwrap();
        assert!(list.as_array().unwrap().iter().any(|c| c["id"] == "session.commands"));
    }
}
