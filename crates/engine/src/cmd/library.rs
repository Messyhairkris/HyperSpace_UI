//! Library commands: a stack says which version it is as a library; another takes its components
//! and tokens, hears what has changed since, and takes that ([`crate::library`]).

use std::path::{Path, PathBuf};

use hs_doc::library::Release;
use hs_format::StackFile;
use serde_json::{Value, json};

use super::CommandSpec;
use super::params::{opt_str, parse, req_str};
use crate::library::{Part, compare, found, home, mark, take, written};
use crate::{EngineError, Result, Session, spec};

/// The longest note, in characters.
const NOTE_MAX: usize = 2000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "library.publish",
            "Make a library version",
            "{note?: what is new in it} (this stack is a library: its components and tokens as they are now become its next version, for stacks that use it; they hear of it once the stack is saved; returns {version})",
            true,
            publish
        ),
        spec!(
            "library.list",
            "List libraries",
            "{} (the libraries this stack uses, and its own versions as one; returns {libraries: [{library, file, path: where it was found or null, had: the version taken from, now: its version, news: whether anything in it has changed since, updates: how many parts an update would bring}], releases: [{version, note, at}]})",
            false,
            list
        ),
        spec!(
            "library.compare",
            "Compare with a library",
            "{library: one this stack uses, by name} | {path: another stack's file} (returns {library, had, now, news, releases: [{version, note, at}] since had, parts: [{part: \"component:Button\" or \"token:color/brand\", state: new|changed|same|yours (changed here only)|deleted (here)|gone (from the library), own?: changed|before|unknown (why an update leaves it alone), details?: [..]}]})",
            false,
            compare_cmd
        ),
        spec!(
            "library.find",
            "Say where a library is",
            "{library: one this stack uses, by name, path: its file now} (nothing is taken from it)",
            true,
            find
        ),
        spec!(
            "library.import",
            "Take from a library",
            "{library: one this stack uses, by name} | {path: another stack's file}, with parts?: [\"component:Button\", \"token:color/brand\"] (takes a library's components, onto the card \"Library: name\", and its tokens, or brings them up to date: instances follow and keep their own changes. Without parts: everything new or changed there, except what was changed here too, which is named in `left`; with parts: just those, and what they are made of, whatever was changed here. Pictures and sounds come along. Returns {library, added, updated, tokens, card, left, media, ownMedia: pictures and sounds this stack has its own of and keeps})",
            true,
            import
        ),
    ]
}

/// The folder of the open stack.
fn folder(s: &Session) -> Option<&Path> {
    s.path.as_deref().and_then(Path::parent)
}

/// Where the library `name`, which this stack uses, should be.
pub fn place(s: &Session, name: &str) -> Option<PathBuf> {
    let l = s.stack().libraries.iter().find(|l| l.name == name)?;
    found(&l.file, folder(s), home().as_deref())
}

fn same_file(a: &Path, b: &Path) -> bool {
    std::fs::canonicalize(a).ok().zip(std::fs::canonicalize(b).ok()).is_some_and(|(a, b)| a == b)
}

/// Whether the file at `path` is the open stack's own.
pub fn is_open(s: &Session, path: &Path) -> bool {
    s.path.as_deref().is_some_and(|open| same_file(open, path))
}

/// What the library in the file at `path` is called here: the name this stack uses it by, or its
/// file's. A library of that name whose file is gone is this one, moved; one whose file is still
/// there is another, so this one gets a number.
pub fn name_for(s: &Session, path: &Path) -> String {
    let used = &s.stack().libraries;
    if let Some(l) = used.iter().find(|l| place(s, &l.name).is_some_and(|p| same_file(&p, path))) {
        return l.name.clone();
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let other = |name: &str| used.iter().any(|l| l.name == name && place(s, name).is_some_and(|p| p.is_file()));
    let mut name = stem.clone();
    let mut n = 2;
    while other(&name) {
        name = format!("{stem} {n}");
        n += 1;
    }
    name
}

/// Writes down where the libraries are from the folder the stack is about to be saved in.
pub(super) fn write_down(s: &mut Session, saving: &Path) {
    let (home, from, to) = (home(), folder(s).map(Path::to_path_buf), saving.parent().map(Path::to_path_buf));
    if from == to {
        return;
    }
    for l in &mut s.stack_mut().libraries {
        if let Some(path) = found(&l.file, from.as_deref(), home.as_deref()) {
            l.file = written(&path, to.as_deref(), home.as_deref());
        }
    }
}

/// The library a command is about: its name here, its file, and what is in it.
fn which(cmd: &'static str, s: &Session, p: &Value) -> Result<(String, PathBuf, StackFile)> {
    let (name, path) = match (opt_str(cmd, p, "library")?, opt_str(cmd, p, "path")?) {
        // A library that has moved: the name it has here, and where it is now.
        (Some(name), Some(path)) => (name.to_string(), PathBuf::from(path)),
        (None, Some(path)) => (name_for(s, Path::new(path)), PathBuf::from(path)),
        (Some(name), None) => {
            let l = s.stack().libraries.iter().find(|l| l.name.eq_ignore_ascii_case(name.trim()));
            let l = l.ok_or_else(|| EngineError::NotFound(format!("a library called `{name}` in this stack (library.list names them)")))?;
            let path = place(s, &l.name).ok_or_else(|| EngineError::Refused(format!("where {} is is not known: give its `path`", l.name)))?;
            (l.name.clone(), path)
        }
        (None, None) => {
            return Err(EngineError::BadParams { cmd, msg: "give `library`, the name of one this stack uses, or `path`, a stack's file".into() });
        }
    };
    if is_open(s, &path) {
        return Err(EngineError::Refused("that is this stack itself".into()));
    }
    let file = hs_format::load(&path).map_err(|e| EngineError::Refused(format!("{}: {e}", path.display())))?;
    Ok((name, path, file))
}

fn said(releases: &[Release]) -> Vec<Value> {
    releases.iter().map(|r| json!({"version": r.version, "note": r.note, "at": r.at})).collect()
}

fn publish(s: &mut Session, p: &Value) -> Result<Value> {
    let note = opt_str("library.publish", p, "note")?.unwrap_or_default().trim().chars().take(NOTE_MAX).collect();
    if s.stack().components.is_empty() && s.stack().tokens.tokens.is_empty() {
        return Err(EngineError::Refused("this stack has no components and no tokens for others to use yet".into()));
    }
    let version = s.stack().releases.last().map_or(0, |r| r.version).saturating_add(1);
    let release = Release { version, note, at: super::data::now(), mark: mark(&s.file) };
    s.stack_mut().releases.push(release);
    Ok(json!({"version": version}))
}

fn list(s: &mut Session, _: &Value) -> Result<Value> {
    let names: Vec<(String, String, Option<u32>)> = s.stack().libraries.iter().map(|l| (l.name.clone(), l.file.clone(), l.version)).collect();
    let libraries: Vec<Value> = names
        .into_iter()
        .map(|(name, file, had)| {
            let path = place(s, &name).filter(|p| p.is_file());
            let mut v = json!({"library": name, "file": file, "path": path.as_ref().map(|p| p.display().to_string()), "had": had});
            match path.map(|p| hs_format::load(&p)) {
                Some(Ok(lib)) => {
                    let c = compare(&s.file, &lib, &name);
                    v["now"] = json!(c.now);
                    v["news"] = c.news.into();
                    v["updates"] = c.parts.iter().filter(|p| p.is_update()).count().into();
                }
                Some(Err(e)) => v["error"] = e.to_string().into(),
                None => {}
            }
            v
        })
        .collect();
    Ok(json!({"libraries": libraries, "releases": said(&s.stack().releases)}))
}

fn compare_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let (name, _, lib) = which("library.compare", s, p)?;
    let c = compare(&s.file, &lib, &name);
    Ok(json!({"library": name, "had": c.had, "now": c.now, "news": c.news, "releases": said(&c.releases), "parts": c.parts}))
}

fn find(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "library.find";
    req_str(ID, p, "path")?;
    let name = req_str(ID, p, "library")?.to_string();
    let (_, path, _) = which(ID, s, p)?;
    let file = written(&path, folder(s), home().as_deref());
    let l = s.stack_mut().libraries.iter_mut().find(|l| l.name == name);
    l.ok_or_else(|| EngineError::NotFound(format!("a library called `{name}` in this stack")))?.file = file;
    Ok(Value::Null)
}

fn import(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "library.import";
    let (name, path, lib) = which(ID, s, p)?;
    let only: Option<Vec<String>> = p.get("parts").filter(|v| !v.is_null()).map(|v| parse(ID, "parts", v)).transpose()?;
    if let Some(only) = &only {
        let there = crate::library::parts(&s.file, &lib, &name);
        if let Some(missing) = only.iter().find(|w| !there.iter().any(|p| p.part == **w && p.there.is_some())) {
            return Err(EngineError::NotFound(format!("`{missing}` in {name} (library.compare names its parts)")));
        }
    } else if lib.stack.components.is_empty() && lib.stack.tokens.tokens.is_empty() {
        return Err(EngineError::Refused(format!("{name} has no components and no tokens to take")));
    }
    let wanted = |p: &Part| only.as_ref().map_or_else(|| p.is_update(), |only| only.contains(&p.part));
    let done = take(&mut s.file, &lib, &name, wanted);
    let file = written(&path, folder(s), home().as_deref());
    if let Some(l) = s.stack_mut().libraries.iter_mut().find(|l| l.name == name) {
        l.file = file;
    }
    s.components_followed();
    if !done.media.is_empty() {
        s.dirty = true;
    }
    Ok(json!({
        "library": name, "added": done.added, "updated": done.updated, "tokens": done.tokens, "card": done.card.map(|c| c.0),
        "left": done.left, "media": done.media, "ownMedia": done.own_media,
    }))
}

#[cfg(test)]
mod tests {
    use hs_doc::Value as V;
    use hs_doc::components::property_value;
    use hs_doc::{ComponentId, ObjectRef, WidgetId};
    use serde_json::{Value, json};

    use crate::Session;

    /// A folder of its own, emptied when the test is over.
    struct Place(std::path::PathBuf);

    impl Place {
        fn new(name: &str) -> Place {
            let dir = std::env::temp_dir().join(format!("hs-library-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Place(dir)
        }

        fn path(&self, name: &str) -> String {
            self.0.join(name).display().to_string()
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
    }

    fn add(s: &mut Session, p: Value) -> u64 {
        run(s, "widget.add", p)["id"].as_u64().unwrap()
    }

    /// The library `kit.stack`: the token `color/brand`; a Chip (a rectangle filled with it, and a
    /// Label) with the property Words and a rule that hides its own Label; and a Notice, which holds
    /// a Chip that says "Note" and a picture.
    fn kit(place: &Place) -> Session {
        let mut s = Session::untitled();
        // So that no id there is the id of the same thing here.
        for _ in 0..7 {
            add(&mut s, json!({"kind": "rectangle"}));
        }
        let brand = run(&mut s, "token.set", json!({"name": "color/brand", "value": "#3366ff"}))["id"].as_u64().unwrap();
        let back = add(&mut s, json!({"kind": "rectangle", "name": "Back", "x": 10, "y": 10, "width": 120, "height": 40}));
        let label = add(&mut s, json!({"kind": "text", "name": "Label", "x": 20, "y": 20, "width": 80, "height": 20, "props": {"text": "OK"}}));
        run(&mut s, "widget.bind", json!({"ids": [back], "property": "fill", "token": brand}));
        let chip = run(&mut s, "widget.group", json!({"ids": [back, label]}))["id"].as_u64().unwrap();
        run(&mut s, "widget.set", json!({"id": chip, "name": "Chip"}));
        let hide = json!({"do": "setVisible", "target": {"object": "widget", "id": label}, "visible": false});
        run(&mut s, "logic.set", json!({"target": chip, "rules": [{"event": "mouseUp", "actions": [hide]}]}));
        run(&mut s, "component.create", json!({"id": chip, "name": "Chip"}));
        run(&mut s, "component.property", json!({"component": "Chip", "name": "Words", "part": label}));
        s.file.media.insert("bell.png".into(), vec![1, 2, 3]);
        s.file.media.insert("unused.png".into(), vec![4]);
        let frame = add(&mut s, json!({"kind": "frame", "name": "Notice", "x": 200, "y": 200, "width": 300, "height": 100}));
        add(&mut s, json!({"kind": "image", "name": "Bell", "parent": frame, "props": {"media": "bell.png"}}));
        let inside = run(&mut s, "component.instance", json!({"component": "Chip", "parent": frame}))["id"].as_u64().unwrap();
        run(&mut s, "instance.set", json!({"ids": [inside], "values": {"Words": "Note"}}));
        run(&mut s, "component.create", json!({"id": frame, "name": "Notice"}));
        run(&mut s, "library.publish", json!({"note": "The first"}));
        run(&mut s, "file.save", json!({"path": place.path("kit.stack")}));
        s
    }

    /// A stack that uses the kit: it has taken all of it, and has a Chip of its own that says "Mine".
    fn app(place: &Place) -> (Session, u64) {
        let mut s = Session::untitled();
        run(&mut s, "file.save", json!({"path": place.path("app.stack")}));
        run(&mut s, "library.import", json!({"path": place.path("kit.stack")}));
        run(&mut s, "card.go", json!({"to": "first"}));
        let mine = run(&mut s, "component.instance", json!({"component": "Chip", "x": 300, "y": 300}))["id"].as_u64().unwrap();
        run(&mut s, "instance.set", json!({"ids": [mine], "values": {"Words": "Mine"}}));
        (s, mine)
    }

    fn named(s: &Session, name: &str) -> (ComponentId, hs_doc::components::Component) {
        s.stack().components.iter().find(|(_, c)| c.name == name).map(|(id, c)| (*id, c.clone())).unwrap()
    }

    fn part_of(s: &Session, root: WidgetId, name: &str) -> hs_doc::Widget {
        let mut found = None;
        s.stack().find_widget(root).unwrap().1.walk(&mut |w| {
            if w.name == name && found.is_none() {
                found = Some(w.clone());
            }
        });
        found.unwrap()
    }

    fn states(s: &mut Session) -> Vec<String> {
        let r = run(s, "library.compare", json!({"library": "kit"}));
        let parts = r["parts"].as_array().unwrap().iter();
        parts
            .map(|p| {
                format!(
                    "{} {}{}",
                    p["part"].as_str().unwrap(),
                    p["state"].as_str().unwrap(),
                    p["own"].as_str().map_or(String::new(), |o| format!(" ({o})"))
                )
            })
            .collect()
    }

    fn set_brand(s: &mut Session, value: &str) {
        let id = s.stack().tokens.by_name("color/brand").unwrap().0;
        run(s, "token.set", json!({"id": id.0, "value": value}));
    }

    fn words(s: &Session, inst: u64) -> V {
        property_value(s.stack(), WidgetId(inst), "Words").unwrap()
    }

    #[test]
    fn everything_taken_points_at_what_is_here() {
        let place = Place::new("whole");
        kit(&place);
        let mut s = Session::untitled();
        let r = run(&mut s, "library.import", json!({"path": place.path("kit.stack")}));
        assert_eq!(
            (r["library"].as_str(), r["added"].as_u64(), r["updated"].as_u64(), r["tokens"].as_u64()),
            (Some("kit"), Some(2), Some(0), Some(1))
        );
        assert_eq!((&r["left"], &r["media"], &r["ownMedia"]), (&json!([]), &json!(["bell.png"]), &json!([])));
        assert_eq!(s.stack().card(hs_doc::CardId(r["card"].as_u64().unwrap())).unwrap().name, "Library: kit");
        assert_eq!(s.stack().problems(), []);
        assert!(s.file.media.contains_key("bell.png") && !s.file.media.contains_key("unused.png"));

        // The property and the rule are about the Label here, not about an id of the library's.
        let (chip, c) = named(&s, "Chip");
        let label = part_of(&s, c.main, "Label");
        assert_eq!(c.properties[0].part, label.id);
        let main = s.stack().find_widget(c.main).unwrap().1.clone();
        match &main.logic.rules[0].actions[0] {
            hs_doc::Action::SetVisible { target: ObjectRef::Widget { id }, .. } => assert_eq!(*id, label.id),
            other => panic!("{other:?}"),
        }
        // The Chip in the Notice is an instance of the Chip here, and still says its own word.
        let (_, notice) = named(&s, "Notice");
        let mut inside = None;
        s.stack().find_widget(notice.main).unwrap().1.walk(&mut |w| inside = inside.or((w.instance_of == Some(chip)).then_some(w.id)));
        assert_eq!(words(&s, inside.unwrap().0), V::from("Note"));
        // A stack that has just taken everything has nothing to hear.
        assert_eq!(states(&mut s), ["component:Chip same", "component:Notice same", "token:color/brand same"]);
        assert_eq!(run(&mut s, "library.list", json!({}))["libraries"][0]["news"], false);
        // One undo, and none of it is there.
        assert!(s.undo());
        assert!(s.stack().components.is_empty() && s.stack().tokens.tokens.is_empty() && s.stack().libraries.is_empty());
    }

    #[test]
    fn a_new_version_says_what_changed_and_instances_keep_their_own() {
        let place = Place::new("update");
        let mut kit = kit(&place);
        let (mut s, mine) = app(&place);
        let plain = run(&mut s, "component.instance", json!({"component": "Chip", "x": 300, "y": 400}))["id"].as_u64().unwrap();

        // The library puts an icon in front of everything in the Chip, has other words and another
        // colour, and gets a new component.
        let (_, chip) = named(&kit, "Chip");
        let label = part_of(&kit, chip.main, "Label").id.0;
        run(&mut kit, "widget.set", json!({"id": label, "props": {"text": "Go"}}));
        let icon = add(&mut kit, json!({"kind": "text", "name": "Icon", "parent": chip.main.0, "width": 10, "height": 10}));
        run(&mut kit, "widget.arrange", json!({"id": icon, "to": "back"}));
        set_brand(&mut kit, "#ff3366");
        let dot = add(&mut kit, json!({"kind": "ellipse", "name": "Dot"}));
        run(&mut kit, "component.create", json!({"id": dot, "name": "Dot"}));
        run(&mut kit, "library.publish", json!({"note": "Icons"}));
        assert_eq!(states(&mut s), ["component:Chip same", "component:Notice same", "token:color/brand same"], "not before it is saved");
        run(&mut kit, "file.save", json!({}));

        let r = run(&mut s, "library.compare", json!({"library": "kit"}));
        assert_eq!((r["had"].as_u64(), r["now"].as_u64(), r["news"].as_bool()), (Some(1), Some(2), Some(true)));
        assert_eq!((r["releases"].as_array().unwrap().len(), r["releases"][0]["note"].as_str()), (1, Some("Icons")));
        assert_eq!(r["parts"][0], json!({"part": "component:Chip", "state": "changed", "details": ["new: Icon", "Label: text"]}));
        assert_eq!(r["parts"][1]["state"], "same", "what holds a Chip has not changed itself: {}", r["parts"][1]);
        assert_eq!(r["parts"][2], json!({"part": "component:Dot", "state": "new"}));
        assert_eq!(r["parts"][3]["details"], json!(["light: #3366ff becomes #ff3366"]));
        assert_eq!(run(&mut s, "library.list", json!({}))["libraries"][0]["updates"], 3);

        let steps = s.undo_steps();
        let r = run(&mut s, "library.import", json!({"library": "kit"}));
        assert_eq!((r["added"].as_u64(), r["updated"].as_u64(), r["tokens"].as_u64()), (Some(1), Some(1), Some(1)));
        assert_eq!((words(&s, mine), words(&s, plain)), (V::from("Mine"), V::from("Go")), "its own words stay with the Label, though that moved");
        let back = part_of(&s, WidgetId(mine), "Back");
        assert_eq!(back.style.fill.map(|c| c.to_hex()), Some("#ff3366".to_string()));
        assert_eq!(part_of(&s, WidgetId(mine), "Icon").name, "Icon");
        assert_eq!(s.stack().problems(), []);
        assert!(states(&mut s).iter().all(|p| p.ends_with(" same")), "{:?}", states(&mut s));
        assert_eq!(s.undo_steps(), steps + 1);
        assert!(s.undo());
        assert_eq!(words(&s, plain), V::from("OK"));
        assert!(states(&mut s)[0].ends_with("changed"), "undone, it is news again");
    }

    #[test]
    fn what_was_changed_here_is_named_and_left_alone() {
        let place = Place::new("mine");
        let mut kit = kit(&place);
        let (mut s, mine) = app(&place);
        // Here the Chip gets other words and the brand another colour; there, others again.
        let (_, chip) = named(&s, "Chip");
        let label = part_of(&s, chip.main, "Label").id.0;
        run(&mut s, "widget.set", json!({"id": label, "props": {"text": "Ours"}}));
        set_brand(&mut s, "#00aa00");
        assert_eq!(states(&mut s), ["component:Chip yours (changed)", "component:Notice same", "token:color/brand yours (changed)"]);
        let (_, there) = named(&kit, "Chip");
        let label_there = part_of(&kit, there.main, "Label").id.0;
        run(&mut kit, "widget.set", json!({"id": label_there, "props": {"text": "Theirs"}}));
        run(&mut kit, "file.save", json!({}));
        assert_eq!(states(&mut s)[0], "component:Chip changed (changed)");

        let r = run(&mut s, "library.import", json!({"library": "kit"}));
        assert_eq!((&r["left"], r["updated"].as_u64()), (&json!(["component:Chip"]), Some(0)));
        assert_eq!(part_of(&s, chip.main, "Label").prop("text").as_text(), "Ours");
        assert_eq!(states(&mut s)[0], "component:Chip changed (changed)", "it is not forgotten");
        assert_eq!(run(&mut s, "library.list", json!({}))["libraries"][0]["news"], false, "but it is no news any more");

        // Asked for by name, the library's takes its place; the instance still says its own word.
        let r = run(&mut s, "library.import", json!({"library": "kit", "parts": ["component:Chip"]}));
        assert_eq!((&r["left"], r["updated"].as_u64(), r["tokens"].as_u64()), (&json!([]), Some(1), Some(0)));
        assert_eq!(part_of(&s, chip.main, "Label").prop("text").as_text(), "Theirs");
        assert_eq!(words(&s, mine), V::from("Mine"));
        assert_eq!(states(&mut s), ["component:Chip same", "component:Notice same", "token:color/brand yours (changed)"]);
        assert!(s.execute("library.import", &json!({"library": "kit", "parts": ["component:Nope"]})).is_err());
    }

    #[test]
    fn renamed_deleted_and_gone() {
        let place = Place::new("names");
        let mut kit = kit(&place);
        let (mut s, mine) = app(&place);
        // Another name here is no change; another name there is the same part.
        run(&mut s, "component.rename", json!({"component": "Chip", "name": "Pill"}));
        assert_eq!(states(&mut s)[0], "component:Chip same");
        run(&mut kit, "component.rename", json!({"component": "Chip", "name": "Badge"}));
        run(&mut kit, "component.delete", json!({"component": "Notice"}));
        run(&mut kit, "file.save", json!({}));
        assert_eq!(states(&mut s), ["component:Badge changed", "token:color/brand same", "component:Notice gone"]);
        run(&mut s, "library.import", json!({"library": "kit"}));
        assert_eq!(named(&s, "Pill").1.library.as_deref(), Some("kit"), "it keeps the name it was given here");
        assert_eq!(named(&s, "Notice").1.library, None, "what the library let go is this stack's own");
        assert_eq!(words(&s, mine), V::from("Mine"));
        assert_eq!(states(&mut s), ["component:Badge same", "token:color/brand same"]);
        // Deleted here, it does not come back by itself.
        run(&mut s, "component.delete", json!({"component": "Pill"}));
        assert_eq!(states(&mut s)[0], "component:Badge deleted");
        let r = run(&mut s, "library.import", json!({"library": "kit"}));
        assert_eq!((r["added"].as_u64(), states(&mut s)[0].as_str()), (Some(0), "component:Badge deleted"));
        run(&mut s, "library.import", json!({"library": "kit", "parts": ["component:Badge"]}));
        assert_eq!(states(&mut s)[0], "component:Badge same");
        assert_eq!(s.stack().libraries[0].components.len(), 1);
    }

    #[test]
    fn a_part_brings_what_it_is_made_of_and_own_things_stay() {
        let place = Place::new("needs");
        kit(&place);
        let mut s = Session::untitled();
        s.file.media.insert("bell.png".into(), vec![9, 9]);
        let r = run(&mut s, "library.import", json!({"path": place.path("kit.stack"), "parts": ["component:Notice"]}));
        assert_eq!((r["added"].as_u64(), r["tokens"].as_u64()), (Some(2), Some(1)), "the Chip in it, and the Chip's colour");
        assert_eq!((&r["ownMedia"], s.file.media["bell.png"].as_slice()), (&json!(["bell.png"]), &[9u8, 9][..]));
        assert!(states(&mut s).iter().all(|p| p.ends_with(" same")), "its own picture is not a change it made: {:?}", states(&mut s));

        // A token that was here before is not the library's to change.
        let mut s = Session::untitled();
        run(&mut s, "token.set", json!({"name": "color/brand", "value": "#111111"}));
        let r = run(&mut s, "library.import", json!({"path": place.path("kit.stack")}));
        assert_eq!((&r["left"], r["tokens"].as_u64()), (&json!(["token:color/brand"]), Some(0)));
        assert_eq!(states(&mut s)[2], "token:color/brand changed (before)");
        let (_, chip) = named(&s, "Chip");
        assert_eq!(part_of(&s, chip.main, "Back").style.fill.map(|c| c.to_hex()), Some("#111111".to_string()), "the Chip wears this stack's colour");
        run(&mut s, "library.import", json!({"library": "kit", "parts": ["token:color/brand"]}));
        assert_eq!(part_of(&s, chip.main, "Back").style.fill.map(|c| c.to_hex()), Some("#3366ff".to_string()));
    }

    #[test]
    fn a_new_picture_under_the_same_name_is_a_change() {
        let place = Place::new("media");
        let mut kit = kit(&place);
        let (mut s, _) = app(&place);
        kit.file.media.insert("bell.png".into(), vec![7; 10]);
        run(&mut kit, "file.save", json!({}));
        let r = run(&mut s, "library.compare", json!({"library": "kit"}));
        assert_eq!(r["parts"][1], json!({"part": "component:Notice", "state": "changed", "details": ["its pictures or sounds"]}));
        assert_eq!(run(&mut s, "library.import", json!({"library": "kit"}))["media"], json!(["bell.png"]));
        assert_eq!(s.file.media["bell.png"], vec![7; 10]);
    }

    #[test]
    fn a_stack_taken_from_before_stacks_remembered() {
        let place = Place::new("before");
        let mut kit = kit(&place);
        let (mut s, mine) = app(&place);
        s.file.stack.libraries.clear();
        let path = json!({"path": place.path("kit.stack")});
        let compare = |s: &mut Session| run(s, "library.compare", path.clone())["parts"][0].clone();
        assert_eq!(compare(&mut s)["state"], "same");
        let (_, chip) = named(&kit, "Chip");
        run(&mut kit, "widget.set", json!({"id": chip.main.0, "style": {"opacity": 0.5}}));
        run(&mut kit, "file.save", json!({}));
        assert_eq!((compare(&mut s)["state"].clone(), compare(&mut s)["own"].clone()), (json!("changed"), json!("unknown")));
        assert_eq!(run(&mut s, "library.import", path.clone())["left"], json!(["component:Chip"]));
        run(&mut s, "library.import", json!({"library": "kit", "parts": ["component:Chip"]}));
        assert_eq!(words(&s, mine), V::from("Mine"));
        assert_eq!(compare(&mut s)["state"], "same");
    }

    #[test]
    fn a_library_is_found_from_wherever_the_stack_is_saved() {
        let place = Place::new("moved");
        kit(&place);
        let mut s = Session::untitled();
        run(&mut s, "library.import", json!({"path": place.path("kit.stack")}));
        std::fs::create_dir_all(place.0.join("apps").join("one")).unwrap();
        run(&mut s, "file.save", json!({"path": place.0.join("apps").join("one").join("a.stack")}));
        assert_eq!(s.stack().libraries[0].file, "../../kit.stack");
        run(&mut s, "file.save", json!({"path": place.path("b.stack")}));
        assert_eq!(s.stack().libraries[0].file, "kit.stack");
        assert_eq!(hs_format::load(&place.0.join("b.stack")).unwrap().stack.libraries[0].file, "kit.stack");
        assert!(run(&mut s, "library.list", json!({}))["libraries"][0]["path"].is_string());
        // Moved away, it is not found until somebody says where it is.
        std::fs::rename(place.0.join("kit.stack"), place.0.join("apps").join("parts.stack")).unwrap();
        assert_eq!(run(&mut s, "library.list", json!({}))["libraries"][0]["path"], Value::Null);
        assert!(s.execute("library.compare", &json!({"library": "kit"})).is_err());
        run(&mut s, "library.find", json!({"library": "kit", "path": place.0.join("apps").join("parts.stack")}));
        assert!(run(&mut s, "library.list", json!({}))["libraries"][0]["path"].is_string());
        assert!(s.execute("library.find", &json!({"library": "other", "path": place.0.join("apps").join("parts.stack")})).is_err());
        let r = run(&mut s, "library.import", json!({"library": "kit"}));
        assert_eq!((r["library"].as_str(), s.stack().libraries[0].file.as_str(), s.stack().libraries.len()), (Some("kit"), "apps/parts.stack", 1));
    }

    #[test]
    fn two_libraries_of_one_name_are_two() {
        let place = Place::new("twins");
        kit(&place);
        let (mut s, _) = app(&place);
        std::fs::create_dir_all(place.0.join("other")).unwrap();
        let mut other = Session::untitled();
        let id = add(&mut other, json!({"kind": "ellipse", "name": "Chip"}));
        run(&mut other, "component.create", json!({"id": id}));
        run(&mut other, "file.save", json!({"path": place.0.join("other").join("kit.stack")}));
        let path = json!({"path": place.0.join("other").join("kit.stack")});
        let r = run(&mut s, "library.compare", path.clone());
        assert_eq!((r["library"].as_str(), r["parts"][0]["state"].as_str()), (Some("kit 2"), Some("new")));
        assert!(r["parts"][0]["details"][0].as_str().unwrap().contains("another component of that name"), "{r}");
        run(&mut s, "library.import", path.clone());
        assert_eq!(run(&mut s, "library.import", path)["library"], "kit 2", "known again by its file");
        assert_eq!(s.stack().components.len(), 3);
        assert!(states(&mut s).iter().all(|p| p.ends_with(" same")), "the first has lost nothing");
    }

    #[test]
    fn what_cannot_be_a_library_is_refused() {
        let place = Place::new("refused");
        let mut s = Session::untitled();
        assert!(s.execute("library.publish", &json!({})).unwrap_err().to_string().contains("no components"));
        std::fs::write(place.0.join("bad.stack"), b"nonsense").unwrap();
        assert!(s.execute("library.import", &json!({"path": place.path("bad.stack")})).is_err());
        assert!(s.execute("library.import", &json!({})).is_err());
        run(&mut s, "file.save", json!({"path": place.path("app.stack")}));
        let own = s.execute("library.compare", &json!({"path": place.path("app.stack")})).unwrap_err();
        assert!(own.to_string().contains("this stack itself"), "{own}");
        // What people get has no trace of where its parts came from.
        kit(&place);
        run(&mut s, "library.import", json!({"path": place.path("kit.stack")}));
        let file = crate::cmd::release::for_release(&s.file);
        assert!(file.stack.libraries.is_empty() && file.stack.components.values().all(|c| c.library.is_none()));
    }
}
