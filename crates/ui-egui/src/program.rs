//! File > Make a program: the stack as a Windows program of its own, which runs on a computer without
//! HyperSpace. What it asks of the people who use it, and what will not work in it, is said before it
//! is given away.

use std::path::{Path, PathBuf};

use egui::RichText;

use crate::app::EditorApp;

/// The player's file name.
const PLAYER: &str = if cfg!(windows) { "hyperspace-player.exe" } else { "hyperspace-player" };

/// What came of making a program, until its window is closed.
pub(crate) struct Made {
    /// The program, or why there is none.
    outcome: Result<PathBuf, String>,
    /// What people are asked when they start it, and what to look at first.
    notes: Vec<String>,
}

/// The player to put a stack in: beside this program, or where building HyperSpace leaves it.
fn player(program: &Path) -> Option<PathBuf> {
    let dir = program.parent()?;
    [Some(dir), dir.parent()].into_iter().flatten().flat_map(|d| [d.join(PLAYER), d.join("player").join(PLAYER)]).find(|p| p.is_file())
}

/// What is worth saying about a program made from the stack with this `stack.check` report.
fn notes(report: &serde_json::Value) -> Vec<String> {
    let words = |key: &str| report[key].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect::<Vec<_>>();
    let mut out = Vec::new();
    let asks = words("asks");
    let tool = report["programs"].as_array().is_some_and(|p| !p.is_empty());
    out.push(if asks.is_empty() && !tool {
        "It starts without asking anything: it uses nothing outside itself.".to_string()
    } else if asks.is_empty() {
        "It asks for nothing beyond the programs it starts.".to_string()
    } else {
        format!("When it starts it asks each person to allow: {}.", asks.join(", "))
    });
    let programs = report["programs"].as_array().into_iter().flatten();
    out.extend(programs.filter_map(|p| {
        let (name, command) = (p["name"].as_str()?, p["command"].as_str()?);
        Some(format!("It starts \u{201c}{name}\u{201d} (`{command}`), and asks each person about that. The program itself is not in it: it has to be on their computer, or beside this one where the command says a path."))
    }));
    let secrets = report["secrets"].as_array().into_iter().flatten();
    out.extend(
        secrets.filter_map(|s| Some(format!("Each person gives their own \u{201c}{}\u{201d} for {}.", s["name"].as_str()?, s["server"].as_str()?))),
    );
    out.extend(
        report["warnings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|w| Some(format!("To look at: {}: {}", w["object"].as_str()?, w["message"].as_str()?))),
    );
    out
}

/// What is said about the fonts a finished program has in it.
fn font_notes(made: &hs_format::StackFile) -> Vec<String> {
    let along: Vec<_> = hs_engine::fonts::families(made).into_iter().filter(|f| f.carried > 0).collect();
    if along.is_empty() {
        return Vec::new();
    }
    let names = along.iter().map(|f| format!("{} ({})", f.name, crate::fonts::size(f.carried))).collect::<Vec<_>>().join(", ");
    let mut out = vec![format!(
        "These fonts are in it: {names}. Whether they may be given away is in their licences, which are for you to keep track of; File > Fonts shows what each says."
    )];
    out.extend(along.iter().filter(|f| f.restricted).map(|f| format!("The maker of {} marks it as not to be put into other files.", f.name)));
    out
}

/// Whether `a` was last changed before `b`.
fn older(a: &Path, b: &Path) -> bool {
    let at = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    matches!((at(a), at(b)), (Some(a), Some(b)) if a < b)
}

impl EditorApp {
    /// Asks where the PDF goes, and makes one with a page for every card.
    pub(crate) fn cards_as_pdf(&mut self) {
        if self.nothing_to_save() {
            return;
        }
        self.commit_words();
        let name = format!("{}.pdf", self.session.stack().name);
        let Some(mut to) = crate::dialogs::save("Cards as a PDF", "PDF", &["pdf"], &name) else { return };
        if to.extension().is_none_or(|e| !e.eq_ignore_ascii_case("pdf")) {
            to.set_extension("pdf");
        }
        self.pdf_to(&to);
    }

    /// Writes all cards into the PDF `to`, in place of one that is there: the dialog has asked about that.
    pub(crate) fn pdf_to(&mut self, to: &Path) {
        let Some(made) = self.run("card.pdf", serde_json::json!({"path": to, "replace": true})) else { return };
        let pages = made["pages"].as_u64().unwrap_or(0);
        let mut said = format!("{pages} {} in {}", if pages == 1 { "page" } else { "pages" }, to.display());
        // The letters that are used go into it.
        for note in font_notes(&self.session.file).into_iter().filter(|n| n.starts_with("The maker of")) {
            said = format!("{said}. {note}");
        }
        self.status = said;
    }

    /// Asks where the program goes, and makes it.
    pub(crate) fn make_program(&mut self) {
        if self.nothing_to_save() {
            return;
        }
        self.commit_words();
        let program = std::env::current_exe().unwrap_or_default();
        let Some(player) = player(&program) else {
            let why = "The player that goes into a program is not beside HyperSpace yet. In a terminal in HyperSpace's folder run\n\ncargo build --profile player -p hyperspace-player\n\nonce, which takes about a quarter of an hour, and then try again.";
            self.made = Some(Made { outcome: Err(why.into()), notes: Vec::new() });
            return;
        };
        let name = format!("{}.exe", self.session.stack().name);
        let Some(mut to) = crate::dialogs::save("Make a program", "Windows program", &["exe"], &name) else { return };
        if to.extension().is_none_or(|e| !e.eq_ignore_ascii_case("exe")) {
            to.set_extension("exe");
        }
        self.program_to(&player, &to, older(&player, &program));
    }

    /// Makes the program `to` with `player`; `old`: the player is from before this HyperSpace.
    pub(crate) fn program_to(&mut self, player: &Path, to: &Path, old: bool) {
        let report = hs_engine::cmd::check::check_stack(&self.session);
        let mut notes = notes(&report);
        if old {
            notes.push("The player in it was built before this HyperSpace: what is newer may not work in it.".into());
        }
        let first = report["problems"]
            .as_array()
            .and_then(|p| p.first())
            .map(|p| format!("{}: {}", p["object"].as_str().unwrap_or_default(), p["message"].as_str().unwrap_or_default()));
        notes.extend(font_notes(&hs_engine::cmd::release::for_release(&self.session.file)));
        let outcome = match first {
            Some(problem) => Err(format!("Something has to be put right first. {problem}")),
            None => std::fs::read(player)
                .map_err(|e| format!("The player could not be read ({e})."))
                .and_then(|exe| hs_engine::cmd::release::program(&exe, &self.session.file).map_err(|e| e.reason()))
                .and_then(|bytes| {
                    std::fs::write(to, bytes).map_err(|e| format!("{} could not be written ({e}). Is the program still running?", to.display()))
                })
                .map(|()| to.to_path_buf()),
        };
        self.made = Some(Made { outcome, notes });
    }

    /// The window that says what came of it.
    pub(crate) fn program_window(&mut self, ctx: &egui::Context) {
        let Some(made) = &self.made else { return };
        let mut close = false;
        egui::Modal::new(egui::Id::unique("made-program")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            match &made.outcome {
                Ok(path) => {
                    ui.heading("Your program is ready");
                    ui.label(path.display().to_string());
                    ui.add_space(6.0);
                    ui.label("Everything is in this one file. It runs on any computer with Windows; HyperSpace is not needed there.");
                }
                Err(why) => {
                    ui.heading("No program yet");
                    ui.add(egui::Label::new(why).selectable(true));
                }
            }
            egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                for n in &made.notes {
                    ui.label(RichText::new(n).color(self.palette.text_muted));
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if let Ok(path) = &made.outcome {
                    if ui.button("Run it").clicked() {
                        close = std::process::Command::new(path).spawn().is_ok();
                    }
                    if ui.button("Show it in its folder").clicked() {
                        let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
                    }
                }
                close |= ui.button("Close").clicked();
            });
        });
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.made = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::player;
    use crate::hand::Hand;

    #[test]
    fn the_player_is_found_where_it_is_built_or_installed() {
        let dir = std::env::temp_dir().join(format!("hyperspace-program-{}", std::process::id()));
        let exe = dir.join("debug").join("hyperspace.exe");
        std::fs::create_dir_all(dir.join("debug")).unwrap();
        std::fs::create_dir_all(dir.join("player")).unwrap();
        assert_eq!(player(&exe), None);
        std::fs::write(dir.join("player").join(super::PLAYER), b"MZ built").unwrap();
        assert_eq!(player(&exe), Some(dir.join("player").join(super::PLAYER)));
        std::fs::write(dir.join("debug").join(super::PLAYER), b"MZ beside").unwrap();
        assert_eq!(player(&exe), Some(dir.join("debug").join(super::PLAYER)));

        // Made, it holds the stack, and says what it asks and what to look at.
        let mut h = Hand::new(hs_engine::Session::untitled());
        let b = h.run("widget.add", json!({"kind": "button", "name": "Horn"}))["id"].clone();
        h.run("logic.set", json!({"target": b, "rules": [{"event": "mouseUp", "actions": [{"do": "playSound", "media": "gong"}]}]}));
        let to = dir.join("Horn.exe");
        h.app.program_to(&dir.join("debug").join(super::PLAYER), &to, false);
        h.rest(3);
        assert!(h.sees("Your program is ready") && h.sees("It starts without asking anything: it uses nothing outside itself."));
        assert!(h.texts().iter().any(|(t, _)| t.contains("gong")), "{:?}", h.texts());
        let inside = hs_format::read(hs_format::bundle::embedded(&std::fs::read(&to).unwrap()).unwrap()).unwrap();
        assert_eq!(inside.stack.cards[0].widgets[0].name, "Horn");
        h.press_any("Close");
        assert!(!h.sees("Your program is ready"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
