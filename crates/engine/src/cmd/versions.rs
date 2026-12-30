//! Versions with names: the stack as it is at a moment, kept under a name and a note, to look at
//! and to go back to.
//!
//! The versions of `weather.stack` are files in the folder `weather.versions` beside it, each a
//! whole `.stack` file ([`hs_format::version`]), so they open without this program knowing anything
//! of the stack they came from, and copying the folder copies them. A kept version does not
//! change: its file is read-only, and opening one opens a copy that has no file yet.
//!
//! Going back to a version first keeps the stack as it is, as a version of its own, so nothing is
//! lost either way; the stack's file changes only when the person saves. Going back, and throwing
//! a version away, is for the person: an agent can keep versions and compare them.

use std::path::{Path, PathBuf};

use hs_format::StackFile;
use hs_format::version::{VersionInfo, version_info, write_version};
use serde_json::{Value, json};

use super::CommandSpec;
use super::changes::changes;
use super::params::{opt_bool, opt_str};
use crate::{EngineError, Result, Session, spec};

/// The longest name and note, in characters.
const NAME_MAX: usize = 80;
const NOTE_MAX: usize = 2000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "version.keep",
            "Keep this version",
            "{name?: default \"Version N\", note?} (keeps the stack as it is now, saved or not, as a file of its own in a folder beside the stack's: weather.versions beside weather.stack; the stack must have been saved once; returns {version: its id, number, path})",
            false,
            keep_cmd
        ),
        spec!(
            "version.list",
            "List versions",
            "{} (newest first; returns {folder, versions: [{version: its id, number, name, note, at: seconds since 1970, cards, bytes}]})",
            false,
            list_cmd
        ),
        spec!(
            "version.compare",
            "Compare versions",
            "{version: id, number or name, with?: another version (default: the stack as it is now)} (what is different in the second from the first; returns {changes: [{what, details?: [..]}]}, empty when nothing is)",
            false,
            compare_cmd
        ),
        spec!(
            "version.restore",
            "Go back to a version",
            "{version: id, number or name, keepData?: bool (keep the stack's database as it is now)} (the stack as it is now is kept first, as a version of its own; the stack's file changes only when it is saved; for the person, not an agent; returns {name, kept: the id of the version kept, or null when it was one already})",
            false,
            restore_cmd
        ),
    ]
}

/// One kept version.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    /// Its file's name.
    pub id: String,
    pub path: PathBuf,
    pub info: VersionInfo,
    /// The size of its file.
    pub bytes: u64,
}

/// Where the versions of the stack at `path` are.
pub fn folder(path: &Path) -> PathBuf {
    path.with_extension("versions")
}

/// The versions of the stack at `path`, the newest first.
pub fn list(path: &Path) -> Vec<Version> {
    let Ok(entries) = std::fs::read_dir(folder(path)) else { return Vec::new() };
    let mut found: Vec<Version> = entries
        .filter_map(std::result::Result::ok)
        .filter_map(|e| {
            let path = e.path();
            let info = hs_format::is_stack_file(&path).then(|| version_info(&path))??;
            Some(Version { id: e.file_name().to_string_lossy().into_owned(), bytes: e.metadata().map_or(0, |m| m.len()), path, info })
        })
        .collect();
    found.sort_by(|a, b| b.info.number.cmp(&a.info.number).then(b.info.at.total_cmp(&a.info.at)));
    found
}

/// `name` as part of a file's name; `ending` says what kind of stack is in it.
fn file_name(number: u32, name: &str, ending: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).take(60).collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let plain = plain.trim_end_matches('.').trim_end();
    if plain.is_empty() { format!("{number:03}.{ending}") } else { format!("{number:03} {plain}.{ending}") }
}

fn io(what: &Path, e: &std::io::Error) -> EngineError {
    EngineError::Refused(format!("{}: {e}", what.display()))
}

fn saved_path(s: &Session) -> Result<PathBuf> {
    s.path.clone().ok_or_else(|| EngineError::Refused("save the stack first: its versions are kept in a folder beside it".into()))
}

/// Keeps the stack as it is now.
pub fn keep(s: &mut Session, name: Option<&str>, note: &str) -> Result<Version> {
    let stack = saved_path(s)?;
    s.sync_database();
    // A rule that waits is finished in what is kept, as it is in what is saved.
    let settled = super::clock::settled(s);
    let file = settled.as_ref().unwrap_or(&s.file);
    let dir = folder(&stack);
    std::fs::create_dir_all(&dir).map_err(|e| io(&dir, &e))?;
    let mut number = list(&stack).first().map_or(0, |v| v.info.number).saturating_add(1);
    loop {
        let name = name.map(str::trim).filter(|n| !n.is_empty()).map_or_else(|| format!("Version {number}"), |n| n.chars().take(NAME_MAX).collect());
        let path = dir.join(file_name(number, &name, hs_format::extension_of(&file.stack)));
        if path.exists() {
            number = number.saturating_add(1);
            continue;
        }
        let note = note.trim().chars().take(NOTE_MAX).collect();
        let info = VersionInfo { number, name, note, at: super::data::now(), cards: file.stack.cards.len() };
        let bytes = write_version(file, &info)?;
        // Whole or not at all, like a save.
        let part = dir.join(format!("{number:03}.{}.tmp", std::process::id()));
        std::fs::write(&part, &bytes).and_then(|()| std::fs::rename(&part, &path)).map_err(|e| {
            let _ = std::fs::remove_file(&part);
            io(&path, &e)
        })?;
        if let Ok(meta) = std::fs::metadata(&path) {
            let mut p = meta.permissions();
            p.set_readonly(true);
            // Not being able to protect it is no reason to lose it.
            let _ = std::fs::set_permissions(&path, p);
        }
        let id = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        return Ok(Version { id, path, info, bytes: bytes.len() as u64 });
    }
}

/// The version `wanted` names: by its id, its number, or its name (the newest of that name).
fn find(s: &Session, cmd: &'static str, wanted: Option<&Value>) -> Result<Version> {
    let all = list(&saved_path(s)?);
    let found = match wanted {
        Some(Value::Number(n)) => all.into_iter().find(|v| n.as_u64() == Some(u64::from(v.info.number))),
        Some(Value::String(t)) => {
            let at = all.iter().position(|v| v.id == *t).or_else(|| all.iter().position(|v| v.info.name.eq_ignore_ascii_case(t.trim())));
            at.and_then(|i| all.into_iter().nth(i))
        }
        _ => return Err(EngineError::BadParams { cmd, msg: "`version` must be a version's id, number or name".into() }),
    };
    found.ok_or_else(|| EngineError::NotFound(format!("version {}", wanted.unwrap_or(&Value::Null))))
}

/// Whether two states of a stack are the same to a person: what id comes next is not.
fn same(a: &StackFile, b: &StackFile) -> bool {
    let next = |f: &StackFile| {
        let mut stack = f.stack.clone();
        stack.next_id = 0;
        stack
    };
    a.database == b.database && a.media == b.media && next(a) == next(b)
}

/// Goes back to the version with the id `id`; see the module documentation. Gives the id of the
/// version the stack was kept as, unless the newest one is just the same.
pub fn restore(s: &mut Session, version: &Version, keep_data: bool) -> Result<Option<String>> {
    let mut file = hs_format::load(&version.path)?;
    s.sync_database();
    let newest = list(&saved_path(s)?).into_iter().next();
    let known = newest.is_some_and(|v| hs_format::load(&v.path).is_ok_and(|f| same(&f, &s.file)));
    let kept = if known { None } else { Some(keep(s, Some(&format!("Before going back to version {}", version.info.number)), "")?.id) };
    if keep_data {
        file.database = s.file.database.clone();
    }
    // Ids given out since are not given out again, so that an object is never taken for another
    // when versions are compared.
    file.stack.next_id = file.stack.next_id.max(s.stack().next_id);
    s.go_back_to(file);
    Ok(kept)
}

fn keep_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "version.keep";
    let name = opt_str(ID, p, "name")?.map(str::to_string);
    let note = opt_str(ID, p, "note")?.unwrap_or_default().to_string();
    let v = keep(s, name.as_deref(), &note)?;
    Ok(json!({"version": v.id, "number": v.info.number, "path": v.path.display().to_string()}))
}

fn list_cmd(s: &mut Session, _: &Value) -> Result<Value> {
    let path = saved_path(s)?;
    let versions: Vec<Value> = list(&path)
        .into_iter()
        .map(|v| {
            let i = v.info;
            json!({"version": v.id, "number": i.number, "name": i.name, "note": i.note, "at": i.at, "cards": i.cards, "bytes": v.bytes})
        })
        .collect();
    Ok(json!({"folder": folder(&path).display().to_string(), "versions": versions}))
}

fn compare_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "version.compare";
    let first = hs_format::load(&find(s, ID, p.get("version"))?.path)?;
    let list = match p.get("with").filter(|w| !w.is_null()) {
        Some(other) => changes(&first, &hs_format::load(&find(s, ID, Some(other))?.path)?),
        None => {
            s.sync_database();
            changes(&first, &s.file)
        }
    };
    Ok(json!({"changes": list}))
}

fn restore_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "version.restore";
    if s.is_agent() {
        return Err(EngineError::Refused(
            "going back to a version is for the person, in File > Versions; version.compare shows what is different".into(),
        ));
    }
    let version = find(s, ID, p.get("version"))?;
    let kept = restore(s, &version, opt_bool(ID, p, "keepData")?.unwrap_or(false))?;
    Ok(json!({"name": version.info.name, "kept": kept}))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{file_name, folder, list};
    use crate::{Mode, Session};

    /// A folder of its own, emptied when the test is over, kept versions and all.
    struct Place(std::path::PathBuf);

    impl Place {
        fn new(name: &str) -> Place {
            let dir = std::env::temp_dir().join(format!("hs-versions-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Place(dir)
        }

        fn session(&self) -> Session {
            let mut s = Session::untitled();
            s.execute("widget.add", &json!({"kind": "text", "name": "Said", "props": {"text": "one"}})).unwrap();
            s.execute("file.save", &json!({"path": self.0.join("weather.stack")})).unwrap();
            s
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            // Windows deletes no read-only file.
            for v in list(&self.0.join("weather.stack")) {
                let mut p = std::fs::metadata(&v.path).unwrap().permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                p.set_readonly(false);
                let _ = std::fs::set_permissions(&v.path, p);
            }
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn said(s: &Session) -> String {
        s.stack().cards[0].widgets[0].prop("text").as_text()
    }

    fn say(s: &mut Session, text: &str) {
        let id = s.stack().cards[0].widgets[0].id.0;
        s.execute("widget.set", &json!({"id": id, "props": {"text": text}})).unwrap();
    }

    #[test]
    fn a_version_is_kept_listed_and_gone_back_to() {
        let place = Place::new("back");
        let mut s = place.session();
        let path = s.path.clone().unwrap();
        s.execute("version.keep", &json!({"name": "First: words?", "note": " as it was "})).unwrap();
        say(&mut s, "two");
        let r = s.execute("version.keep", &json!({})).unwrap();
        assert_eq!((r["version"].as_str(), r["number"].as_u64()), (Some("002 Version 2.stack"), Some(2)));
        assert!(s.dirty, "keeping a version is not saving");
        let r = s.execute("version.list", &json!({})).unwrap();
        assert_eq!(r["versions"][1]["version"], "001 First words.stack");
        assert_eq!((r["versions"][1]["name"].as_str(), r["versions"][1]["note"].as_str()), (Some("First: words?"), Some("as it was")));

        // Back to the first: the third state is kept, the file on disk is as it was saved.
        say(&mut s, "three");
        let disk = std::fs::read(&path).unwrap();
        let r = s.execute("version.restore", &json!({"version": 1})).unwrap();
        assert_eq!(r, json!({"name": "First: words?", "kept": "003 Before going back to version 1.stack"}));
        assert_eq!((said(&s).as_str(), s.dirty, s.path.as_ref()), ("one", true, Some(&path)));
        assert_eq!(std::fs::read(&path).unwrap(), disk);
        // And forward again: what is there now is the first version, which it has, but not as the
        // newest, so it is kept too; going on from a kept state keeps nothing twice.
        let r = s.execute("version.restore", &json!({"version": "before going back to VERSION 1"})).unwrap();
        assert_eq!(said(&s), "three");
        assert_eq!(r["kept"], "004 Before going back to version 3.stack");
        s.execute("version.keep", &json!({"name": "Same"})).unwrap();
        assert_eq!(s.execute("version.restore", &json!({"version": 2})).unwrap()["kept"], json!(null));
        s.execute("file.save", &json!({})).unwrap();
        assert_eq!(hs_format::load(&path).unwrap().stack, *s.stack());
    }

    #[test]
    fn a_version_does_not_change_and_opens_as_a_copy() {
        let place = Place::new("copy");
        let mut s = place.session();
        let kept = s.execute("version.keep", &json!({"name": "Kept"})).unwrap()["path"].as_str().unwrap().to_string();
        let bytes = std::fs::read(&kept).unwrap();
        let r = s.execute("file.open", &json!({"path": kept})).unwrap();
        assert_eq!((r["copyOf"].as_str(), s.path.clone()), (Some("Kept"), None));
        assert!(s.execute("file.save", &json!({})).is_err(), "it has no file yet");
        // Nor can it be saved over.
        assert!(s.execute("file.save", &json!({"path": kept})).is_err());
        assert_eq!(std::fs::read(&kept).unwrap(), bytes);
        // A stack without a file has no versions; nor has one that nobody kept any of.
        assert!(s.execute("version.keep", &json!({})).unwrap_err().to_string().contains("save the stack first"));
        s.execute("file.save", &json!({"path": place.0.join("other.stack")})).unwrap();
        assert_eq!(s.execute("version.list", &json!({})).unwrap()["versions"], json!([]));
        assert!(!folder(&place.0.join("other.stack")).exists());
        assert!(s.execute("version.restore", &json!({"version": 1})).is_err());
    }

    #[test]
    fn going_back_can_keep_the_data_and_never_gives_an_id_twice() {
        let place = Place::new("data");
        let mut s = place.session();
        s.file.database = Some(b"old data".to_vec());
        s.execute("version.keep", &json!({})).unwrap();
        s.file.database = Some(b"new data".to_vec());
        let added = s.execute("widget.add", &json!({"kind": "button"})).unwrap()["id"].as_u64().unwrap();
        s.execute("version.restore", &json!({"version": 1, "keepData": true})).unwrap();
        assert_eq!(s.file.database.as_deref(), Some(&b"new data"[..]));
        let next = s.execute("widget.add", &json!({"kind": "button"})).unwrap()["id"].as_u64().unwrap();
        assert!(next > added, "{next} after {added}");
        s.execute("version.restore", &json!({"version": 1})).unwrap();
        assert_eq!(s.file.database.as_deref(), Some(&b"old data"[..]));
    }

    #[test]
    fn an_agent_keeps_and_compares_but_does_not_go_back() {
        let place = Place::new("agent");
        let mut s = place.session();
        s.set_agent(true);
        s.execute("version.keep", &json!({"name": "Before the agent"})).unwrap();
        say(&mut s, "changed");
        let r = s.execute("version.compare", &json!({"version": "Before the agent"})).unwrap();
        assert_eq!(r["changes"], json!([{"what": "Card \"Card 1\"", "details": ["Said: text"]}]));
        assert!(s.execute("version.restore", &json!({"version": 1})).unwrap_err().to_string().contains("for the person"));
        assert_eq!(said(&s), "changed");
    }

    #[test]
    fn a_running_stack_is_kept_as_it_will_be_and_gone_back_to_in_edit_mode() {
        let place = Place::new("running");
        let mut s = place.session();
        let id = s.stack().cards[0].widgets[0].id.0;
        let show = |visible: bool| json!({"do": "setVisible", "target": {"object": "me"}, "visible": visible});
        s.execute(
            "logic.set",
            &json!({"target": id, "rules": [{"event": "mouseUp", "actions": [show(false), {"do": "wait", "seconds": "5"}, show(true)]}]}),
        )
        .unwrap();
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        s.execute("message.send", &json!({"target": id, "message": "mouseUp"})).unwrap();
        let before = s.revision();
        s.execute("version.keep", &json!({})).unwrap();
        assert!(!s.stack().cards[0].widgets[0].visible, "the running stack goes on");
        s.execute("version.restore", &json!({"version": 1})).unwrap();
        assert!(s.stack().cards[0].widgets[0].visible);
        assert_eq!(s.mode, Mode::Edit);
        assert!(s.revision() > before, "what is shown is drawn anew");
    }

    #[test]
    fn names_make_safe_file_names() {
        assert_eq!(file_name(7, "a/b: \"c\"?", "stack"), "007 a b c.stack");
        assert_eq!(file_name(7, "..\\..\\x.", "stack"), "007 .. .. x.stack");
        assert_eq!(file_name(1234, " ... ", "stack"), "1234.stack");
        assert_eq!(file_name(1, &"ab ".repeat(60), "stack").chars().count(), 4 + 59 + 6);
    }
}
