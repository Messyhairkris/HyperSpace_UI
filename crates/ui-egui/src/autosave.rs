//! Autosave and recovery. While a stack has unsaved changes the editor writes a copy of it every
//! minute: beside the stack as `name.stack.autosave`, or `HyperSpace\autosave\untitled.stack`
//! under the local app data folder for a stack never saved. Saving, or choosing not to save,
//! removes the copy. Opening a stack whose copy is newer than the stack offers to recover it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use web_time::Instant;

use crate::app::EditorApp;

/// How often unsaved changes are copied.
pub(crate) const EVERY: Duration = Duration::from_secs(60);

/// HyperSpace's own folder on this computer.
pub(crate) fn data_folder() -> PathBuf {
    // What a test leaves unsaved is not offered to the person at this computer.
    if cfg!(test) {
        return std::env::temp_dir().join(format!("hs-test-data-{}", std::process::id()));
    }
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("HyperSpace")
}

/// Where the recovery copy of the stack at `path` (or of an unsaved stack) goes.
pub(crate) fn recovery_path(path: Option<&Path>) -> PathBuf {
    match path {
        Some(p) => {
            let mut s = p.as_os_str().to_owned();
            s.push(".autosave");
            PathBuf::from(s)
        }
        None => data_folder().join("autosave").join(format!("untitled.{}", hs_format::EXTENSION)),
    }
}

/// The recovery copy worth offering for a stack at `path` (or an unsaved one): it exists and is
/// newer than the stack file.
pub(crate) fn pending_recovery(path: Option<&Path>) -> Option<PathBuf> {
    let copy = recovery_path(path);
    let copied = std::fs::metadata(&copy).ok()?.modified().ok()?;
    let saved = path.and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok());
    saved.is_none_or(|s| copied > s).then_some(copy)
}

impl EditorApp {
    /// Copies unsaved changes once a minute (the editor only; the player saves on close).
    pub(crate) fn autosave(&mut self, ctx: &egui::Context) {
        if self.player || self.photos.is_some() || !self.session.dirty || self.unbegun() {
            return;
        }
        let waited = self.autosaved.elapsed();
        if waited < EVERY {
            // egui draws only when something happens: ask for a frame when the copy is due, so a
            // stack left alone is still copied.
            ctx.request_repaint_after(EVERY - waited);
            return;
        }
        self.autosaved = Instant::now();
        self.session.sync_database();
        let copy = recovery_path(self.session.path.as_deref());
        if let Some(dir) = copy.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = hs_format::save(&copy, &self.session.file) {
            log::warn!("autosave to {}: {e}", copy.display());
        }
    }

    /// Removes the recovery copy of the stack at `path` (after a save, or "Don't save").
    pub(crate) fn drop_autosave(path: Option<&Path>) {
        let _ = std::fs::remove_file(recovery_path(path));
    }

    /// Once per opened stack: offers a newer recovery copy, if there is one.
    pub(crate) fn recovery_prompt(&mut self, ctx: &egui::Context) {
        if self.player {
            return;
        }
        if self.check_recovery {
            self.check_recovery = false;
            self.recovery = pending_recovery(self.session.path.as_deref());
        }
        let Some(copy) = self.recovery.clone() else { return };
        let age = std::fs::metadata(&copy).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(String::new(), |d| {
            let m = d.as_secs() / 60;
            if m < 1 {
                " less than a minute ago".into()
            } else if m < 120 {
                format!(" {m} minutes ago")
            } else {
                format!(" {} hours ago", m / 60)
            }
        });
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("autosave-recovery")).show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.heading("Recover unsaved work?");
            ui.label(format!(
                "HyperSpace kept a copy of \u{201c}{}\u{201d} with changes that were never saved (copied{age}).",
                self.session.stack().name
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Recover the copy").clicked() {
                    choice = Some(true);
                }
                if ui.button("Discard it").clicked() {
                    choice = Some(false);
                }
            });
        });
        match choice {
            Some(true) => {
                match hs_format::load(&copy) {
                    Ok(file) => {
                        // The copy opens in place of the stack, unsaved, so Save writes the stack.
                        let path = self.session.path.clone();
                        self.session.replace_file(file, path);
                        self.session.dirty = true;
                        self.after_replace();
                        self.check_recovery = false;
                        self.status = "Recovered the autosaved copy; save to keep it".into();
                    }
                    Err(e) => self.status = format!("The autosaved copy could not be read: {e}"),
                }
                self.recovery = None;
            }
            Some(false) => {
                let _ = std::fs::remove_file(&copy);
                self.recovery = None;
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::{pending_recovery, recovery_path};

    #[test]
    fn a_newer_copy_is_offered_and_an_older_one_is_not() {
        let dir = std::env::temp_dir().join(format!("hs-autosave-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let stack = dir.join("app.stack");
        std::fs::write(&stack, b"stack").unwrap();
        assert_eq!(recovery_path(Some(&stack)), dir.join("app.stack.autosave"));
        assert_eq!(pending_recovery(Some(&stack)), None);
        let copy = recovery_path(Some(&stack));
        std::fs::write(&copy, b"copy").unwrap();
        let now = SystemTime::now();
        let set = |p: &std::path::Path, t: SystemTime| std::fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
        set(&stack, now - Duration::from_secs(600));
        set(&copy, now);
        assert_eq!(pending_recovery(Some(&stack)), Some(copy.clone()));
        // Saved after the copy was made: nothing to recover.
        set(&stack, now + Duration::from_secs(5));
        assert_eq!(pending_recovery(Some(&stack)), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
