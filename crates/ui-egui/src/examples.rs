//! File > Open an example: the stacks that come with HyperSpace, in the `examples` folder beside the program (or
//! above it, for a program run from where it was built). One opens as a copy that has no file of its own yet, so
//! whatever is done to it, the example stays as it was.

use std::path::{Path, PathBuf};

use crate::EditorApp;

/// How far above the program the folder is looked for.
const UP: usize = 5;

/// The stacks in `folder` and in the folders in it: what each is called, and where it is.
fn stacks_in(folder: &Path) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut open = vec![(folder.to_path_buf(), true)];
    while let Some((dir, deeper)) = open.pop() {
        for path in std::fs::read_dir(&dir).into_iter().flatten().filter_map(|e| Some(e.ok()?.path())) {
            if path.is_dir() && deeper {
                open.push((path, false));
            } else if path.extension().is_some_and(|e| e == "stack") {
                let words = path.file_stem().map(|s| s.to_string_lossy().replace('-', " ")).unwrap_or_default();
                let mut letters = words.chars();
                let title: String = letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default();
                found.push((title, path));
            }
        }
    }
    found.sort_by_key(|(title, _)| title.to_lowercase());
    found
}

/// The examples there are, by name.
pub(crate) fn all() -> Vec<(String, PathBuf)> {
    let program = std::env::current_exe().unwrap_or_default();
    program.ancestors().skip(1).take(UP).map(|dir| stacks_in(&dir.join("examples"))).find(|all| !all.is_empty()).unwrap_or_default()
}

impl EditorApp {
    /// Opens a copy of the example at `path`.
    pub(crate) fn open_example(&mut self, path: &Path) {
        match hs_format::load(path) {
            Ok(file) => {
                let name = file.stack.name.clone();
                self.session.replace_file(file, None);
                self.after_replace();
                self.status = format!("A copy of the example \u{201c}{name}\u{201d}: Ctrl+E uses it. Save asks where to put it.");
            }
            Err(e) => self.status = format!("{}: {e}", path.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use hs_engine::Session;

    use crate::hand::Hand;

    #[test]
    fn an_example_opens_as_a_copy() {
        let all = super::all();
        let (_, path) = all.iter().find(|(title, _)| title == "Arcade").unwrap_or_else(|| panic!("{all:?}"));
        let before = std::fs::metadata(path).unwrap().modified().unwrap();
        let mut h = Hand::new(Session::untitled());
        h.app.open_example(path);
        h.rest(2);
        assert!(h.app.session.path.is_none() && !h.app.session.dirty && !h.app.session.stack().cards[0].widgets.is_empty());
        h.press_any("File");
        assert!(h.sees("Open an example"), "{:?}", h.texts().into_iter().map(|(t, _)| t).collect::<Vec<_>>());
        assert_eq!(std::fs::metadata(path).unwrap().modified().unwrap(), before);
    }
}
