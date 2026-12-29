//! An object's formulas in the panel: a row for each, named in words, and a + that offers what of
//! this object a formula can fill in.

use egui::Ui;
use hs_doc::{Role, Stack, Widget, WidgetId, WidgetKind};
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::sections::{add_menu, row, take_away};

/// What of `w` a formula can fill in: the property and its name in words, the likeliest first.
fn can_fill(w: &Widget) -> Vec<(&'static str, &'static str)> {
    let main = match (w.role, w.kind) {
        (Some(Role::Checkbox | Role::Toggle), _) | (None, WidgetKind::Checkbox) => vec![("checked", "Checked")],
        (Some(Role::Slider), _) | (None, WidgetKind::Slider) => vec![("value", "Value")],
        (Some(Role::TextInput), _) => vec![("text", "Text")],
        (Some(Role::List), _) | (None, WidgetKind::Dropdown) => vec![("selected", "Which one")],
        _ => vec![],
    };
    let words = match w.kind {
        WidgetKind::Button | WidgetKind::Checkbox => vec![("label", "Words")],
        WidgetKind::Text | WidgetKind::Field => vec![("text", "Words")],
        _ => vec![],
    };
    let every =
        [("visible", "Shown"), ("left", "From the left"), ("top", "From the top"), ("width", "Width"), ("height", "Height"), ("rotation", "Turned")];
    main.into_iter().chain(words).chain(every).collect()
}

/// What of the object `id` a rule can change, each with its name in words: the same, and what a copy of a
/// component lets be set.
pub(crate) fn properties(stack: &Stack, id: WidgetId) -> Vec<(String, String)> {
    let Some((_, w)) = stack.find_widget(id) else { return Vec::new() };
    let own = w.instance_of.and_then(|c| stack.components.get(&c)).into_iter().flat_map(|c| &c.properties);
    let own = own.map(|p| (p.name.clone(), p.name.clone()));
    own.chain(can_fill(w).into_iter().map(|(p, n)| (p.to_string(), n.to_string()))).collect()
}

/// `text` as a formula is written: it starts with `=`.
fn written(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty() && text != "=").then(|| if text.starts_with('=') { text.to_string() } else { format!("= {text}") })
}

/// What + Formula remembers until something is typed.
fn asked(id: WidgetId, prop: &str) -> String {
    format!("formula of {prop} of {id}")
}

impl EditorApp {
    /// The object's formulas, a row each.
    pub(crate) fn formula_rows(&mut self, ui: &mut Ui, id: WidgetId) {
        let Some((_, w)) = self.session.stack().find_widget(id) else { return };
        let names = can_fill(w);
        let mut rows: Vec<(String, String)> = w.logic.formulas.iter().map(|(p, f)| (p.clone(), f.clone())).collect();
        for (prop, _) in &names {
            if self.logic.asked.contains(&asked(id, prop)) && !rows.iter().any(|(p, _)| p == prop) {
                rows.push(((*prop).to_string(), String::new()));
            }
        }
        let mut set: Option<(String, Value)> = None;
        for (prop, now) in &rows {
            let name = names.iter().find(|(p, _)| p == prop).map_or(prop.as_str(), |(_, n)| n);
            row(ui, name, "Filled in by this formula, and again whenever something in it changes", |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if take_away(ui, "Take the formula away; the value it gave stays") {
                        self.logic.asked.remove(&asked(id, prop));
                        set = Some((prop.clone(), Value::Null));
                    }
                    let key = egui::Id::unique(("formula", id, prop.as_str()));
                    if let Some(f) = Self::kept_text_like(ui, key, now.clone(), false, "= price * 1.2").and_then(|t| written(&t)) {
                        set = Some((prop.clone(), json!(f)));
                    }
                });
            });
        }
        if let Some((prop, formula)) = set {
            let taken = formula.is_null();
            if self.run("widget.set", json!({"id": id.0, "formulas": {prop.as_str(): formula}})).is_some() && !taken {
                // A formula that does not work says so where its value would be: also say it here.
                let shows = self.session.stack().widget_value(self.session.current, id, &prop).as_text();
                if shows.starts_with("#error") || shows.starts_with("#cycle") {
                    self.status = format!("That formula does not work yet: {shows}");
                }
            }
        }
    }

    /// + for one more formula, from a menu of what of the object it can fill in.
    pub(crate) fn add_formula(&mut self, ui: &mut Ui, id: WidgetId) {
        let Some((_, w)) = self.session.stack().find_widget(id) else { return };
        let left: Vec<_> = can_fill(w).into_iter().filter(|(p, _)| !w.logic.formulas.contains_key(*p)).collect();
        add_menu(ui, "Formula", "Work something out, as a cell in a spreadsheet does: = price * count", |ui| {
            for (prop, name) in &left {
                if ui.button(*name).clicked() {
                    self.logic.asked.insert(asked(id, prop));
                    ui.close();
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::written;

    #[test]
    fn a_formula_may_be_typed_without_its_equals_sign() {
        assert_eq!(written(" price * 2 ").as_deref(), Some("= price * 2"));
        assert_eq!(written("=price").as_deref(), Some("=price"));
        assert_eq!((written("  "), written("=")), (None, None));
    }
}
