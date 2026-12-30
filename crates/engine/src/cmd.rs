//! The command registry. Each area module exposes `specs()`; [`all_commands`] collects them once.

pub mod arrange;
pub mod ask;
pub mod background;
pub mod browse;
pub mod card;
pub mod changes;
pub mod check;
pub mod clock;
pub mod components;
pub mod connection;
pub mod data;
pub mod design;
pub mod failures;
mod fit;
pub mod font;
pub mod intake;
pub mod library;
pub mod media;
pub(crate) mod names;
pub mod note;
pub mod pages;
pub mod params;
pub mod plan;
pub mod prebuilt;
pub mod release;
pub mod rows;
pub mod screen;
pub mod section;
pub mod session;
pub mod sheet;
pub mod sign_in;
pub mod stack;
pub mod svg;
pub mod switch;
pub mod tokens;
pub mod tries;
pub mod variants;
pub mod versions;
pub mod watch;
pub mod widget;
pub mod windows;

use std::sync::OnceLock;

use serde_json::Value;

use crate::{Result, Session};

/// What a command runs: the session and its JSON params in, a JSON result out.
pub type RunFn = fn(&mut Session, &Value) -> Result<Value>;

/// A registered command.
pub struct CommandSpec {
    /// Stable id, `area.verb` (`card.new`). Menus, shortcuts, the CLI, the control channel and MCP
    /// all use it.
    pub id: &'static str,
    /// Menu and palette label.
    pub label: &'static str,
    /// Parameter documentation for people and agents (`session.commands`).
    pub params: &'static str,
    /// Whether the command edits the stack (one undo step when it changes something).
    pub history: bool,
    pub run: RunFn,
}

impl std::fmt::Debug for CommandSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandSpec").field("id", &self.id).field("history", &self.history).finish()
    }
}

/// Defines a command spec: `spec!(id, label, params_doc, history, run)`.
#[macro_export]
macro_rules! spec {
    ($id:expr, $label:expr, $params:expr, $hist:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, params: $params, history: $hist, run: $run }
    };
}

/// Every command, in registration order.
pub fn all_commands() -> &'static [CommandSpec] {
    static ALL: OnceLock<Vec<CommandSpec>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut list = Vec::new();
        list.extend(stack::specs());
        list.extend(rows::specs());
        list.extend(pages::specs());
        list.extend(screen::specs());
        list.extend(check::specs());
        list.extend(card::specs());
        list.extend(background::specs());
        list.extend(section::specs());
        list.extend(widget::specs());
        list.extend(windows::specs());
        list.extend(design::specs());
        list.extend(arrange::specs());
        list.extend(svg::specs());
        list.extend(data::specs());
        list.extend(connection::specs());
        list.extend(prebuilt::specs());
        list.extend(tokens::specs());
        list.extend(components::specs());
        list.extend(variants::specs());
        list.extend(intake::specs());
        list.extend(library::specs());
        list.extend(plan::specs());
        list.extend(sheet::specs());
        list.extend(note::specs());
        list.extend(ask::specs());
        list.extend(browse::specs());
        list.extend(switch::specs());
        list.extend(clock::specs());
        list.extend(watch::specs());
        list.extend(tries::specs());
        list.extend(media::specs());
        list.extend(font::specs());
        list.extend(session::specs());
        list.extend(versions::specs());
        list
    })
}

/// The commands that only look. Running one changes nothing, so nothing is worked out or drawn anew
/// after it: a front end may ask as often as it draws.
pub const LOOKS: &[&str] = &[
    "component.list",
    "connection.list",
    "data.look",
    "data.source.list",
    "data.tables",
    "font.list",
    "font.used",
    "library.compare",
    "library.list",
    "logic.can",
    "logic.get",
    "logic.list",
    "logic.pending",
    "media.list",
    "note.list",
    "plan.asked",
    "plan.get",
    "plan.map",
    "rows.look",
    "screen.list",
    "session.commands",
    "stack.check",
    "stack.get",
    "stack.info",
    "stack.try",
    "token.audit",
    "token.export",
    "token.list",
    "version.compare",
    "version.list",
    "watch.list",
    "window.list",
];

/// The command with `id`.
pub fn find_command(id: &str) -> Option<&'static CommandSpec> {
    all_commands().iter().find(|c| c.id == id)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::all_commands;

    #[test]
    fn looking_changes_nothing() {
        let mut s = crate::Session::untitled();
        s.execute("widget.prebuilt", &serde_json::json!({"kind": "button"})).unwrap();
        for id in super::LOOKS {
            let c = super::find_command(id).unwrap_or_else(|| panic!("{id} is no command"));
            assert!(!c.history, "{id} is an undo step");
            let (stack, revision) = (s.stack().clone(), s.revision());
            // Some want parameters or a saved stack; either way they leave it as it is.
            let _ = s.execute(id, &serde_json::json!({}));
            assert!(s.stack() == &stack && s.revision() == revision, "{id}");
        }
    }

    #[test]
    fn ids_are_unique_and_well_formed() {
        let mut seen = BTreeSet::new();
        for c in all_commands() {
            assert!(seen.insert(c.id), "duplicate command id {}", c.id);
            let (area, verb) = c.id.split_once('.').unwrap_or_default();
            assert!(!area.is_empty() && !verb.is_empty(), "{} is not area.verb", c.id);
            assert!(!c.label.is_empty() && !c.params.is_empty(), "{} lacks a label or params doc", c.id);
        }
    }
}
