//! What the person has allowed stacks to start, as `HyperSpace\allowed.json` under the local app data folder: for
//! each stack's file, what its contents were then (their SHA-256) and what was allowed. The editor and a
//! finished program read the same.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use hs_runtime::grants::{Forgetful, Grants};
use serde::{Deserialize, Serialize};

/// The place a desktop front end keeps them; none when this computer has no such folder.
pub fn grant_store() -> Box<dyn Grants + Send> {
    let data = std::env::var_os("HYPERSPACE_DATA").map(PathBuf::from);
    let local = || std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("HyperSpace"));
    match data.or_else(local) {
        Some(dir) => Box::new(Kept { at: dir.join("allowed.json") }),
        None => Box::new(Forgetful),
    }
}

#[derive(Serialize, Deserialize)]
struct Allowed {
    /// The SHA-256 of the file's contents.
    contents: String,
    programs: BTreeSet<String>,
}

struct Kept {
    at: PathBuf,
}

/// The name a file is kept under, however its path is written, and what is in it now.
fn as_it_is(path: &Path) -> Option<(String, String)> {
    let bytes = std::fs::read(path).ok()?;
    let sum = ring::digest::digest(&ring::digest::SHA256, &bytes);
    let contents = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    Some((std::fs::canonicalize(path).ok()?.display().to_string(), contents))
}

impl Kept {
    fn all(&self) -> BTreeMap<String, Allowed> {
        std::fs::read_to_string(&self.at).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
}

impl Grants for Kept {
    fn read(&mut self, path: &Path) -> BTreeSet<String> {
        let Some((name, contents)) = as_it_is(path) else { return BTreeSet::new() };
        self.all().remove(&name).filter(|a| a.contents == contents).map(|a| a.programs).unwrap_or_default()
    }

    fn keep(&mut self, path: &Path, allowed: &BTreeSet<String>) -> Result<(), String> {
        let mut all = self.all();
        let before = all.len();
        // A file that is gone needs nothing kept. One on a drive that is not there just now is asked about again.
        all.retain(|name, _| Path::new(name).exists());
        let Some((name, contents)) = as_it_is(path) else { return Err(format!("{} cannot be read", path.display())) };
        if allowed.is_empty() {
            if all.remove(&name).is_none() && all.len() == before {
                return Ok(());
            }
        } else {
            all.insert(name, Allowed { contents, programs: allowed.clone() });
        }
        let words = |e: std::io::Error| format!("{}: {e}", self.at.display());
        if let Some(dir) = self.at.parent() {
            std::fs::create_dir_all(dir).map_err(words)?;
        }
        let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
        // Whole or not at all: half a file would forget everything.
        let part = self.at.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, &self.at)).map_err(words)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hs_runtime::grants::Grants;

    use super::Kept;

    #[test]
    fn what_was_allowed_holds_until_somebody_else_changes_the_file() {
        let dir = std::env::temp_dir().join(format!("hs-grants-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (one, other) = (dir.join("one.toolstack"), dir.join("other.toolstack"));
        std::fs::write(&one, "as it was").unwrap();
        std::fs::write(&other, "as it was").unwrap();
        let store = || Kept { at: dir.join("kept").join("allowed.json") };
        let git: BTreeSet<String> = ["git".to_string()].into();
        assert!(store().read(&one).is_empty());
        store().keep(&one, &BTreeSet::new()).unwrap();
        assert!(!dir.join("kept").exists(), "nothing to keep");
        store().keep(&one, &git).unwrap();
        assert_eq!(store().read(&one), git);
        assert_eq!(store().read(&dir.join(".").join("one.toolstack")), git, "the same file");
        assert!(store().read(&other).is_empty(), "each stack is asked about, though it holds the same");
        // Somebody else writes to it.
        std::fs::write(&one, "as it is now").unwrap();
        assert!(store().read(&one).is_empty());
        // Saved by the person who allowed it, it goes on.
        store().keep(&one, &git).unwrap();
        assert_eq!(store().read(&one), git);
        store().keep(&one, &BTreeSet::new()).unwrap();
        assert!(store().read(&one).is_empty());
        // A file spoilt by something else allows nothing.
        std::fs::write(dir.join("kept").join("allowed.json"), "{\"half").unwrap();
        assert!(store().read(&one).is_empty());
        assert!(store().keep(&dir.join("not there"), &git).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
