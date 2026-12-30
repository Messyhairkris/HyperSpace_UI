//! The HyperSpace player: runs one stack as an app, with no editor.
//!
//! `hyperspace-player app.stack` runs that file and saves changes back to it on close.
//! With no argument it runs the stack bundled into its own executable by
//! `stack-cli build --target windows`: on first start the stack is copied to the app's data file
//! (`%LOCALAPPDATA%\HyperSpace\apps\<program name>.stack`, or under `HYPERSPACE_DATA` when that is
//! set), and from then on that copy runs and keeps the app's data between runs.
//!
//! When the program is rebuilt with a changed stack, the next start runs the new stack and carries
//! the user's database (`data.sqlite`) over from the old copy, which is kept beside it as
//! `<name>.previous.stack`. Values a stack keeps in its fields rather than its database start
//! afresh with the new build, so an app's lasting data belongs in its database.
#![cfg_attr(any(not(debug_assertions), feature = "windowed"), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hs_engine::Session;
use serde_json::json;

/// The data file for the bundled stack `stack` of program `name` in `dir`: created on first start,
/// reused while the build is the same, and on a new build replaced by the new stack with the old
/// copy's database carried over.
fn prepare_data(stack: &[u8], dir: &Path, name: &str) -> Result<PathBuf, String> {
    // Which of the two kinds it is stands in the name of its copy too; the build before may have been the other.
    let ext = hs_format::extension_of(&hs_format::read(stack).map_err(|e| format!("the bundled stack: {e}"))?.stack);
    let path = dir.join(format!("{name}.{ext}"));
    let other = dir.join(format!("{name}.{}", if ext == hs_format::EXTENSION { hs_format::TOOL_EXTENSION } else { hs_format::EXTENSION }));
    if !path.exists() && other.exists() {
        std::fs::rename(&other, &path).map_err(|e| format!("cannot rename {}: {e}", other.display()))?;
    }
    let marker = dir.join(format!("{name}.build"));
    let id = hs_format::bundle::build_id(stack);
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let write = |p: &Path, bytes: &[u8]| std::fs::write(p, bytes).map_err(|e| format!("cannot write {}: {e}", p.display()));
    if !path.exists() {
        write(&path, stack)?;
    } else if std::fs::read_to_string(&marker).ok().as_deref().map(str::trim) != Some(id.as_str()) {
        // A new build: its stack, with the user's database.
        let mut fresh = hs_format::read(stack).map_err(|e| format!("the bundled stack: {e}"))?;
        match hs_format::load(&path) {
            Ok(old) if old.database.is_some() => fresh.database = old.database,
            Ok(_) => {}
            Err(e) => eprintln!("hyperspace-player: the old data file could not be read ({e}); starting from the new build"),
        }
        let previous = dir.join(format!("{name}.previous.{ext}"));
        std::fs::copy(&path, &previous).map_err(|e| format!("cannot keep {}: {e}", previous.display()))?;
        hs_format::save(&path, &fresh).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    write(&marker, id.as_bytes())?;
    Ok(path)
}

fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("HYPERSPACE_DATA") {
        return PathBuf::from(d);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")));
    base.unwrap_or_else(std::env::temp_dir).join("HyperSpace").join("apps")
}

/// The bundled stack's data file, created from the bundle on first start.
fn bundled_copy(exe: &Path) -> Result<PathBuf, String> {
    let bytes = std::fs::read(exe).map_err(|e| format!("cannot read {}: {e}", exe.display()))?;
    let stack = hs_format::bundle::embedded(&bytes).ok_or("no stack is bundled into this program; give a .stack file to run")?;
    let name = exe.file_stem().and_then(|s| s.to_str()).unwrap_or("app");
    prepare_data(stack, &data_dir(), name)
}

fn open() -> Result<Session, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (path, home) = match std::env::args_os().nth(1) {
        Some(p) => (PathBuf::from(p), None),
        // What a finished program starts by a path lies beside the program, not beside the copy of its stack.
        None => (bundled_copy(&exe)?, exe.parent().map(Path::to_path_buf)),
    };
    let file = hs_format::load(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut session = Session::untitled();
    session.replace_file(file, Some(path));
    session.set_host_factory(hs_host_desktop::factory);
    session.set_secret_store(hs_host_desktop::secret_store());
    session.set_grants(hs_host_desktop::grant_store());
    session.home = home;
    // Its window comes in a moment: what wants to start a program on the way there waits for the person to be asked.
    session.programs.somebody = true;
    // As HyperCard does on launch: startUp, then the first card opens (mode.set sends openCard).
    if let Err(e) = session.execute("message.send", &json!({"message": "startUp"}))
        && !e.was_told()
    {
        eprintln!("hyperspace-player: startUp: {e}");
        session.output.push(hs_engine::Output::Failed(format!("startUp: {}", e.reason())));
    }
    session.execute("mode.set", &json!({"mode": "browse"})).map_err(|e| e.to_string())?;
    Ok(session)
}

fn main() -> ExitCode {
    let session = match open() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("hyperspace-player: {e}");
            return ExitCode::FAILURE;
        }
    };
    match hs_ui_egui::run_player(session) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hyperspace-player: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::Stack;
    use hs_format::StackFile;

    use super::prepare_data;

    fn stack(name: &str, db: Option<&[u8]>) -> Vec<u8> {
        let mut f = StackFile::new(Stack::new(name));
        f.database = db.map(<[u8]>::to_vec);
        hs_format::write(&f).unwrap()
    }

    #[test]
    fn the_copy_of_a_stack_that_works_with_the_computer_says_so() {
        let dir = std::env::temp_dir().join(format!("hs-player-kind-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let plays = prepare_data(&stack("App", Some(b"theirs")), &dir, "app").unwrap();
        assert!(plays.ends_with("app.stack"));
        let mut f = StackFile::new(Stack::new("App"));
        f.stack.works_with_computer = true;
        let path = prepare_data(&hs_format::write(&f).unwrap(), &dir, "app").unwrap();
        assert!(path.ends_with("app.toolstack") && !plays.exists());
        assert_eq!(hs_format::load(&path).unwrap().database.as_deref(), Some(&b"theirs"[..]), "what they kept is still there");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_build_runs_its_new_stack_with_the_users_database() {
        let dir = std::env::temp_dir().join(format!("hs-player-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let v1 = stack("App v1", Some(b"seed"));
        // First start: the bundled stack becomes the data file.
        let path = prepare_data(&v1, &dir, "app").unwrap();
        assert_eq!(hs_format::load(&path).unwrap().stack.name, "App v1");
        // The user's data changes; the same build keeps it.
        let mut used = hs_format::load(&path).unwrap();
        used.database = Some(b"the user's rows".to_vec());
        hs_format::save(&path, &used).unwrap();
        prepare_data(&v1, &dir, "app").unwrap();
        assert_eq!(hs_format::load(&path).unwrap().database.as_deref(), Some(&b"the user's rows"[..]));
        // A rebuilt program: its new stack, the user's database, the old copy kept.
        let v2 = stack("App v2", Some(b"seed"));
        prepare_data(&v2, &dir, "app").unwrap();
        let now = hs_format::load(&path).unwrap();
        assert_eq!(now.stack.name, "App v2");
        assert_eq!(now.database.as_deref(), Some(&b"the user's rows"[..]));
        assert_eq!(hs_format::load(&dir.join("app.previous.stack")).unwrap().stack.name, "App v1");
        // And it stays on v2 from then on.
        prepare_data(&v2, &dir, "app").unwrap();
        assert_eq!(hs_format::load(&path).unwrap().stack.name, "App v2");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
