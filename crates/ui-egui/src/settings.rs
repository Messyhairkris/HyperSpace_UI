//! What the editor remembers on this computer, whatever stack is open: which sections of the panel
//! are open, screens of one's own, whether a screen's edges show. Kept as `HyperSpace\editor.json` under the local app data folder, and only
//! by the editor itself: a photo session, a test and the web page remember nothing.

use std::collections::BTreeMap;
use std::path::PathBuf;

use hs_doc::screen::Input;
use serde::{Deserialize, Serialize};

/// A screen of one's own, kept for the next stacks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MyScreen {
    pub(crate) name: String,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) input: Input,
}

/// The file's contents. What is not in it, or cannot be read, is as it was at first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Kept {
    /// Sections the person has opened (true) or folded, by name.
    sections: BTreeMap<String, bool>,
    /// Screens of one's own, the newest last.
    screens: Vec<MyScreen>,
    /// The edges a screen keeps for itself are not drawn on the card.
    hide_edges: bool,
    /// Making an object bigger takes its letters and effects along.
    in_proportion: bool,
    /// Fonts picked lately, the last one first.
    fonts: Vec<String>,
    /// The command that starts the person's agent (crate::errands).
    agent: String,
}

#[derive(Default)]
pub(crate) struct Settings {
    kept: Kept,
    /// Where it is kept; nowhere when there is none.
    path: Option<PathBuf>,
    /// A section to open or fold once nothing is being typed (crate::sections).
    pub(crate) folding: Option<(&'static str, bool)>,
}

impl Settings {
    /// The settings kept at `path`, and kept there from now on.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn at(path: PathBuf) -> Settings {
        let kept = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Settings { kept, path: Some(path), folding: None }
    }

    /// Whether the section `name` is open: as it was left, or `at_first`.
    pub(crate) fn is_open(&self, name: &str, at_first: bool) -> bool {
        self.kept.sections.get(name).copied().unwrap_or(at_first)
    }

    /// Opens or folds the section `name`, for every object that has it and the next time too.
    pub(crate) fn set_open(&mut self, name: &str, open: bool) {
        self.kept.sections.insert(name.to_string(), open);
        self.save();
    }

    pub(crate) fn screens(&self) -> &[MyScreen] {
        &self.kept.screens
    }

    /// Keeps `screen` for the next stacks, in place of one of the same name.
    pub(crate) fn keep_screen(&mut self, screen: MyScreen) {
        self.kept.screens.retain(|s| !s.name.trim().eq_ignore_ascii_case(screen.name.trim()));
        self.kept.screens.push(screen);
        self.save();
    }

    pub(crate) fn forget_screen(&mut self, name: &str) {
        self.kept.screens.retain(|s| s.name != name);
        self.save();
    }

    pub(crate) fn shows_edges(&self) -> bool {
        !self.kept.hide_edges
    }

    pub(crate) fn show_edges(&mut self, on: bool) {
        self.kept.hide_edges = !on;
        self.save();
    }

    pub(crate) fn in_proportion(&self) -> bool {
        self.kept.in_proportion
    }

    pub(crate) fn keep_proportion(&mut self, on: bool) {
        self.kept.in_proportion = on;
        self.save();
    }

    pub(crate) fn agent(&self) -> &str {
        &self.kept.agent
    }

    pub(crate) fn keep_agent(&mut self, command: &str) {
        self.kept.agent = command.trim().to_string();
        self.save();
    }

    pub(crate) fn fonts(&self) -> &[String] {
        &self.kept.fonts
    }

    pub(crate) fn used_font(&mut self, name: &str) {
        self.kept.fonts.retain(|f| f != name);
        self.kept.fonts.insert(0, name.to_string());
        self.kept.fonts.truncate(6);
        self.save();
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = serde_json::to_string_pretty(&self.kept).unwrap_or_default();
        if let Err(e) = std::fs::write(path, text) {
            log::warn!("the editor's settings to {}: {e}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MyScreen, Settings};

    #[test]
    fn sections_stay_as_they_were_left_the_next_time() {
        let dir = std::env::temp_dir().join(format!("hyperspace-settings-{}", std::process::id()));
        let path = dir.join("HyperSpace").join("editor.json");
        let mut s = Settings::at(path.clone());
        assert!(s.is_open("look", true) && !s.is_open("place", false));
        s.set_open("look", false);
        s.set_open("place", true);
        let next = Settings::at(path.clone());
        assert!(!next.is_open("look", true) && next.is_open("place", false) && next.is_open("words", true));
        // Screens of one's own: a name is one screen.
        let hall = |width| MyScreen { name: "Hall".into(), width, height: 1920.0, input: hs_doc::screen::Input::Touch };
        s.keep_screen(hall(1000.0));
        s.keep_screen(hall(1080.0));
        s.show_edges(false);
        let next = Settings::at(path.clone());
        assert!(next.screens() == [hall(1080.0)] && !next.shows_edges() && !next.is_open("look", true));
        s.forget_screen("Hall");
        assert_eq!(Settings::at(path.clone()).screens(), []);
        // A file spoilt by something else is no reason not to start.
        std::fs::write(&path, "not json").unwrap();
        assert!(Settings::at(path).is_open("look", true));
        let _ = std::fs::remove_dir_all(dir);
    }
}
