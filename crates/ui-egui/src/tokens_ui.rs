//! Design tokens in the inspector (the style guide's step 9). With nothing selected: the stack's
//! tokens, the mode in use, add and delete, a starter set, and the audit. With an object
//! selected: which of its properties take a token, so a value shows where it comes from.

use std::collections::BTreeMap;

use egui::{RichText, Ui};
use hs_doc::tokens::{BINDABLE, TokenValue};
use hs_doc::{TokenId, WidgetId};
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::paint::{color, doc_color};

/// A property as the inspector names it.
pub(crate) fn label(property: &str) -> &'static str {
    match property {
        "fill" => "Fill",
        "stroke" => "Stroke",
        "textColor" => "Text colour",
        "strokeWidth" => "Stroke width",
        "cornerRadius" => "Corner radius",
        "fontSize" => "Font size",
        "gap" => "Gap",
        "padding" => "Padding",
        _ => "?",
    }
}

/// The token panel's own state: edits in progress and the last audit.
#[derive(Default)]
pub(crate) struct TokenPanel {
    /// Names being typed, by token.
    names: BTreeMap<TokenId, String>,
    /// A value being changed in the mode in use, committed when the gesture ends.
    pending: Option<(TokenId, TokenValue)>,
    /// What `token.audit` said last, as lines.
    audit: Vec<String>,
}

impl EditorApp {
    /// The stack's tokens (the card inspector's Tokens section).
    pub(crate) fn tokens_section(&mut self, ui: &mut Ui) {
        let tokens = self.session.stack().tokens.clone();
        let muted = self.palette.text_muted;
        ui.horizontal(|ui| {
            ui.label("Mode");
            let mut chosen = tokens.mode.clone();
            egui::ComboBox::from_id_salt("token-mode").selected_text(&chosen).show_ui(ui, |ui| {
                for m in &tokens.modes {
                    ui.selectable_value(&mut chosen, m.clone(), m);
                }
            });
            if chosen != tokens.mode {
                self.run("token.mode", json!({"use": chosen}));
            }
            let next = if tokens.modes.iter().any(|m| m == "dark") { format!("mode {}", tokens.modes.len() + 1) } else { "dark".into() };
            if ui.small_button("+ mode").on_hover_text(format!("Add `{next}`, starting from the values of `{}`", tokens.mode)).clicked() {
                self.run("token.mode", json!({"add": next}));
            }
        });
        if tokens.tokens.is_empty() {
            ui.label(RichText::new("No tokens yet: named colours and sizes that styles take their values from.").small().color(muted));
        }
        // By name, so the groups (color/..., spacing/...) sit together.
        let mut order: Vec<(&TokenId, &hs_doc::tokens::Token)> = tokens.tokens.iter().collect();
        order.sort_by(|a, b| a.1.name.cmp(&b.1.name));
        let uses = self.session.stack().token_uses();
        let mut commits: Vec<Value> = Vec::new();
        // Rows rather than a grid: a grid squeezed the names to a few letters.
        let name_width = (ui.available_width() - 96.0).max(80.0);
        for (id, t) in order {
            ui.horizontal(|ui| {
                let panel = &mut self.inspector.tokens;
                let name = panel.names.entry(*id).or_insert_with(|| t.name.clone());
                let r = ui.add(egui::TextEdit::singleline(name).desired_width(name_width));
                if r.lost_focus() && *name != t.name {
                    commits.push(json!({"cmd": "token.set", "id": id.0, "name": name.clone()}));
                }
                let current = match &panel.pending {
                    Some((p, v)) if p == id => Some(*v),
                    _ => t.values.get(&tokens.mode).or_else(|| tokens.modes.first().and_then(|m| t.values.get(m))).copied(),
                };
                match current {
                    Some(TokenValue::Color(c)) => {
                        let mut c32 = color(c);
                        if ui.color_edit_button_srgba(&mut c32).changed() {
                            panel.pending = Some((*id, TokenValue::Color(doc_color(c32))));
                        }
                    }
                    Some(TokenValue::Number(n)) => {
                        let mut v = n;
                        let r = ui.add(egui::DragValue::new(&mut v).speed(0.5));
                        if r.changed() {
                            panel.pending = Some((*id, TokenValue::Number(v)));
                        }
                    }
                    Some(TokenValue::Alias { alias }) => {
                        let target = tokens.tokens.get(&alias).map_or("missing", |a| a.name.as_str());
                        ui.label(RichText::new(format!("alias of {target}")).color(muted)).on_hover_text("An alias: it takes that token's value");
                    }
                    None => {
                        ui.label(RichText::new("no value").color(muted));
                    }
                }
                let used = uses.get(id).copied().unwrap_or(0);
                let hint = format!("Delete this token ({used} use{})", if used == 1 { "" } else { "s" });
                if ui.small_button("×").on_hover_text(hint).clicked() {
                    commits.push(json!({"cmd": "token.delete", "id": id.0}));
                }
            });
        }
        // A value gesture ends when the pointer is let go (pickers, drags) or the field is left.
        if !ui.input(|i| i.pointer.any_down())
            && let Some((id, v)) = self.inspector.tokens.pending.take()
        {
            commits.push(json!({"cmd": "token.set", "id": id.0, "value": serde_json::to_value(v).unwrap_or(Value::Null)}));
        }
        ui.horizontal(|ui| {
            let fresh = |prefix: &str| (1..).map(|n| format!("{prefix}/{n}")).find(|n| tokens.by_name(n).is_none()).unwrap_or_default();
            if ui.small_button("+ colour").clicked() {
                commits.push(json!({"cmd": "token.set", "name": fresh("color/new"), "value": "#4d91d1"}));
            }
            if ui.small_button("+ number").clicked() {
                commits.push(json!({"cmd": "token.set", "name": fresh("size/new"), "value": 8}));
            }
            if tokens.tokens.is_empty()
                && ui.small_button("Starter set").on_hover_text("Light and dark surfaces, text, accent, spacing, radius and type sizes").clicked()
            {
                commits.push(json!({"cmd": "token.starter"}));
            }
            if ui.small_button("Audit").on_hover_text("Unused tokens, duplicates, broken aliases, and text with weak contrast").clicked() {
                self.audit_tokens();
            }
        });
        for line in &self.inspector.tokens.audit {
            ui.label(RichText::new(line).small().color(muted));
        }
        for mut c in commits {
            let cmd = c["cmd"].as_str().unwrap_or_default().to_string();
            if let Some(o) = c.as_object_mut() {
                o.remove("cmd");
            }
            self.run(&cmd, c);
            self.inspector.tokens.names.clear();
        }
    }

    /// Runs the audit and keeps what it found as lines to show.
    fn audit_tokens(&mut self) {
        let Some(a) = self.run("token.audit", json!({})) else { return };
        let names = |v: &Value| v.as_array().map(|xs| xs.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        let mut lines = Vec::new();
        if a["unused"].as_array().is_some_and(|x| !x.is_empty()) {
            lines.push(format!("Unused: {}", names(&a["unused"])));
        }
        for group in a["duplicates"].as_array().into_iter().flatten() {
            lines.push(format!("Same values: {}", names(group)));
        }
        for b in a["broken"].as_array().into_iter().flatten() {
            lines.push(format!(
                "Broken in {}: {} ({})",
                b["mode"].as_str().unwrap_or(""),
                b["name"].as_str().unwrap_or(""),
                b["why"].as_str().unwrap_or("")
            ));
        }
        for b in a["bindings"].as_array().into_iter().flatten() {
            lines.push(format!(
                "{}'s {} has no value: {}",
                b["name"].as_str().unwrap_or(""),
                b["property"].as_str().unwrap_or(""),
                b["why"].as_str().unwrap_or("")
            ));
        }
        for c in a["contrast"].as_array().into_iter().flatten() {
            lines.push(format!("Weak contrast: {} at {}:1 (4.5 needed)", c["name"].as_str().unwrap_or(""), c["ratio"]));
        }
        if lines.is_empty() {
            lines.push("Nothing to report.".into());
        }
        self.inspector.tokens.audit = lines;
    }

    /// Which of the selected object's properties take a token (the widget inspector's Tokens).
    pub(crate) fn bindings_section(&mut self, ui: &mut Ui, id: WidgetId) {
        let stack = self.session.stack();
        let Some((_, w)) = stack.find_widget(id) else { return };
        let (bound, has_layout) = (w.tokens.clone(), w.layout.is_some());
        let tokens = stack.tokens.clone();
        if tokens.tokens.is_empty() {
            ui.label(RichText::new("The stack has no tokens yet: deselect everything to add some.").small().color(self.palette.text_muted));
            return;
        }
        let mut change: Option<(String, Value)> = None;
        egui::Grid::new("bindings").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            for (property, kind) in BINDABLE {
                if matches!(property, "gap" | "padding") && !has_layout {
                    continue;
                }
                ui.label(label(property));
                let current = bound.get(property).map(|t| tokens.tokens.get(t).map_or("missing", |x| x.name.as_str())).unwrap_or("—");
                egui::ComboBox::from_id_salt(("bind", property)).selected_text(current).width(170.0).show_ui(ui, |ui| {
                    if ui.selectable_label(!bound.contains_key(property), "— (a value of its own)").clicked() && bound.contains_key(property) {
                        change = Some((property.to_string(), Value::Null));
                    }
                    let mut of_kind: Vec<_> = tokens.tokens.iter().filter(|(_, t)| t.kind == kind).collect();
                    of_kind.sort_by(|a, b| a.1.name.cmp(&b.1.name));
                    for (tid, t) in of_kind {
                        if ui.selectable_label(bound.get(property) == Some(tid), &t.name).clicked() {
                            change = Some((property.to_string(), json!(tid.0)));
                        }
                    }
                });
                ui.end_row();
            }
        });
        ui.label(RichText::new("A value set by hand lets go of its token.").small().color(self.palette.text_muted));
        if let Some((property, token)) = change {
            self.run("widget.bind", json!({"ids": [id.0], "property": property, "token": token}));
        }
    }

    /// File > Export tokens: the stack's tokens as DTCG JSON, where the person picks.
    pub(crate) fn export_tokens(&mut self) {
        let Some(doc) = self.run("token.export", json!({})) else { return };
        let picked = crate::dialogs::save("Export tokens", "Design tokens", &["json"], "tokens.json");
        let Some(path) = picked else { return };
        let text = serde_json::to_string_pretty(&doc).unwrap_or_default();
        self.status = match std::fs::write(&path, text) {
            Ok(()) => format!("Tokens written to {}", path.display()),
            Err(e) => format!("Could not write {}: {e}", path.display()),
        };
    }

    /// File > Import tokens: DTCG JSON from a file the person picks.
    pub(crate) fn import_tokens(&mut self) {
        let picked = crate::dialogs::pick("Import tokens", "Design tokens", &["json"]);
        let Some(path) = picked else { return };
        let doc =
            std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
        match doc {
            Ok(doc) => {
                if let Some(r) = self.run("token.import", json!({"tokens": doc})) {
                    let skipped = r["skipped"].as_array().map_or(0, Vec::len);
                    self.status = format!("Tokens: {} new, {} updated, {skipped} left out", r["created"], r["updated"]);
                }
            }
            Err(e) => self.status = format!("Could not read {}: {e}", path.display()),
        }
    }
}
