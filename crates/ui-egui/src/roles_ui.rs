//! The panel's Control: what an object works as, its state at the start and what that needs, whether
//! it is artwork with a role (the style guide's step 11) or one of the older ready-made kinds.

use egui::{ComboBox, RichText, TextEdit, Ui};
use hs_doc::{Role, Value as DocValue, Widget, WidgetId, WidgetKind};
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::sections::{number, row, tall_row};

/// The most rows of a table that are typed in the panel; a longer one comes from data.
const ROWS: usize = 50;

/// The parts a role uses, as direct children (On and Off may sit deeper).
fn parts(role: Role) -> &'static [&'static str] {
    match role {
        Role::Checkbox | Role::Toggle => &["On", "Off"],
        Role::Slider => &["Track", "Fill", "Thumb"],
        Role::TextInput => &["Text", "Placeholder"],
        Role::List => &["Items", "Highlight"],
        Role::Button | Role::Link => &[],
    }
}

/// What a list prop holds, one a line.
fn lines_of(v: &DocValue) -> String {
    match v {
        DocValue::List(items) => items.iter().map(DocValue::as_text).collect::<Vec<_>>().join("\n"),
        other => other.as_text(),
    }
}

/// The lines of `text` that say something.
fn listed(text: &str) -> Vec<&str> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
}

/// A table's rows as they are typed, a line each with | between the cells; `None` when there are
/// too many, or a cell holds what would be read back as something else.
fn typed_rows(v: &DocValue) -> Option<String> {
    let DocValue::List(rows) = v else { return Some(String::new()) };
    let mut lines = Vec::new();
    for r in rows {
        let DocValue::List(cells) = r else { return None };
        let cells: Vec<String> = cells.iter().map(DocValue::as_text).collect();
        if cells.iter().any(|c| c.contains(['|', '\n']) || c.trim() != c) {
            return None;
        }
        lines.push(cells.join(" | "));
    }
    (lines.len() <= ROWS).then(|| lines.join("\n"))
}

/// The rows typed as `text`: numbers where a cell is one.
fn read_rows(text: &str) -> Value {
    let cell = |c: &str| {
        let c = c.trim();
        c.parse::<f64>().ok().filter(|n| DocValue::Number(*n).as_text() == c).map_or_else(|| json!(c), |n| json!(n))
    };
    listed(text).into_iter().map(|l| l.split('|').map(cell).collect::<Vec<Value>>()).collect::<Vec<_>>().into()
}

impl EditorApp {
    /// A text box that keeps what is typed between frames, and gives it when it is left and is
    /// something else than `current`.
    pub(crate) fn kept_text(ui: &mut Ui, key: egui::Id, current: String, multiline: bool) -> Option<String> {
        Self::kept_text_like(ui, key, current, multiline, "")
    }

    /// The box of [`EditorApp::kept_text`], to give it the keys.
    pub(crate) fn box_id(key: egui::Id) -> egui::Id {
        key.with("box")
    }

    /// [`EditorApp::kept_text`] with an example of what to type, shown while it is empty.
    pub(crate) fn kept_text_like(ui: &mut Ui, key: egui::Id, current: String, multiline: bool, like: &str) -> Option<String> {
        let mut buf = ui.data_mut(|d| d.get_temp::<String>(key)).unwrap_or_else(|| current.clone());
        let edit = if multiline { TextEdit::multiline(&mut buf).desired_rows(3) } else { TextEdit::singleline(&mut buf) };
        let r = ui.add(edit.id(Self::box_id(key)).hint_text(like).desired_width(ui.available_width()));
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(key));
            // Esc gives up a line; a longer text is not thrown away by one key.
            return Some(buf).filter(|b| *b != current && (multiline || crate::words::left(&r)));
        }
        if r.has_focus() {
            ui.data_mut(|d| d.insert_temp(key, buf));
        }
        None
    }

    /// The older ready-made kinds that have something to set, by name.
    pub(crate) fn control_kind(&self, kind: WidgetKind) -> Option<&'static str> {
        use WidgetKind as K;
        matches!(kind, K::Button | K::Field | K::Checkbox | K::Slider | K::Dropdown | K::Table | K::Chart | K::Media | K::Canvas)
            .then(|| crate::tools::name(kind))
    }

    /// What Control says in its title; `None` when there is nothing to set.
    pub(crate) fn control_summary(&self, w: &Widget) -> Option<String> {
        let kind = match (w.role, w.kind) {
            (Some(r), _) => r.label(),
            (None, WidgetKind::Button | WidgetKind::Media | WidgetKind::Canvas) => return None,
            (None, kind) => self.control_kind(kind)?,
        };
        let off = !hs_doc::variants::enabled(w);
        Some(if off { format!("{kind}, switched off") } else { kind.to_string() })
    }

    /// Control: what it works as and its state when the card opens.
    pub(crate) fn control_section(&mut self, ui: &mut Ui, id: WidgetId) {
        let Some((_, w)) = self.session.stack().find_widget(id) else { return };
        let w = w.clone();
        if let Some(role) = w.role {
            row(ui, "Works as", "What it is to the person using it; how it looks does not change", |ui| {
                ComboBox::from_id_salt(("role", id)).width(110.0).selected_text(role.label()).show_ui(ui, |ui| {
                    for r in Role::ALL {
                        if ui.selectable_label(role == r, r.label()).clicked() && role != r {
                            self.run("widget.role", json!({"ids": [id.0], "role": serde_json::to_value(r).unwrap_or_default()}));
                        }
                    }
                    ui.separator();
                    if ui.selectable_label(false, "Nothing, only artwork").clicked() {
                        self.run("widget.role", json!({"ids": [id.0], "role": null}));
                    }
                });
            });
            // Disabled: no clicks in Browse mode, and its Disabled variant when it has one.
            row(ui, "Usable", "Off: it takes no clicks, and shows its Disabled variant if it has one", |ui| {
                let mut on = hs_doc::variants::enabled(&w);
                if ui.checkbox(&mut on, "from the start").changed() {
                    self.run("widget.set", json!({"id": id.0, "props": {"enabled": on}}));
                }
            });
        }
        let props = match (w.role, w.kind) {
            (Some(Role::Checkbox | Role::Toggle), _) | (None, WidgetKind::Checkbox) => Self::checked_row(ui, &w),
            (Some(Role::Slider), _) | (None, WidgetKind::Slider) => Self::slider_rows(ui, &w),
            (Some(Role::TextInput), _) => row(ui, "Typed", "What is typed in it already; empty, its example words show", |ui| {
                Self::kept_text(ui, egui::Id::unique(("role-text", id)), w.prop("text").as_text(), false)
            })
            .map(|t| json!({"text": t})),
            (Some(Role::List), _) => tall_row(ui, "Items", "One a line", |ui| {
                Self::kept_text(ui, egui::Id::unique(("role-items", id)), hs_doc::roles::items(&w).join("\n"), true)
            })
            .map(|t| json!({"items": listed(&t)})),
            (None, WidgetKind::Dropdown) => Self::dropdown_rows(ui, &w),
            (None, WidgetKind::Field) => row(ui, "Lines", "Enter starts a new line instead of ending the typing", |ui| {
                let mut many = w.prop("multiline").is_truthy();
                ui.checkbox(&mut many, "more than one").changed().then(|| json!({"multiline": many}))
            }),
            (None, WidgetKind::Table) => self.table_rows(ui, &w),
            (None, WidgetKind::Chart) => self.chart_rows(ui, &w),
            _ => None,
        };
        if let Some(role) = w.role {
            self.parts_hint(ui, &w, parts(role));
        }
        if let Some(props) = props {
            self.run("widget.set", json!({"id": id.0, "props": props}));
        }
    }

    fn checked_row(ui: &mut Ui, w: &Widget) -> Option<Value> {
        row(ui, "Checked", "", |ui| {
            let mut on = w.prop("checked").is_truthy();
            ui.checkbox(&mut on, "from the start").changed().then(|| json!({"checked": on}))
        })
    }

    fn slider_rows(ui: &mut Ui, w: &Widget) -> Option<Value> {
        let num = |k: &str, d: f64| w.prop(k).as_number().unwrap_or(d);
        // Kept between frames, so that a number being dragged or typed is set once, at the end.
        let key = egui::Id::unique(("slider", w.id));
        let held = ui.data_mut(|d| d.get_temp::<[f64; 4]>(key));
        let now = [num("value", 0.0), num("min", 0.0), num("max", 100.0), num("step", 1.0)];
        let mut v = held.unwrap_or(now);
        let (mut busy, mut done) = (false, false);
        let mut value = |ui: &mut Ui, v: &mut f64, range: std::ops::RangeInclusive<f64>| {
            let r = ui.add(number(v, 0.5, 3).range(range));
            busy |= r.dragged() || r.has_focus();
            done |= r.drag_stopped() || r.lost_focus();
        };
        row(ui, "Goes from", "Its lowest and highest value", |ui| {
            value(ui, &mut v[1], f64::MIN..=f64::MAX);
            ui.label("to");
            value(ui, &mut v[2], f64::MIN..=f64::MAX);
        });
        let (low, high) = (v[1].min(v[2]), v[1].max(v[2]));
        row(ui, "Starts at", "", |ui| value(ui, &mut v[0], low..=high));
        row(ui, "In steps of", "0: any value", |ui| value(ui, &mut v[3], 0.0..=f64::MAX));
        ui.data_mut(|d| {
            if busy && !done {
                d.insert_temp(key, v);
            } else {
                d.remove::<[f64; 4]>(key);
            }
        });
        (done && v != now).then(|| json!({"value": v[0], "min": v[1], "max": v[2], "step": v[3]}))
    }

    fn dropdown_rows(ui: &mut Ui, w: &Widget) -> Option<Value> {
        let options = lines_of(w.prop("options"));
        let typed = tall_row(ui, "Choices", "One a line", |ui| Self::kept_text(ui, egui::Id::unique(("options", w.id)), options.clone(), true));
        let choices: Vec<&str> = options.lines().collect();
        let at = w.prop("selected").as_number().unwrap_or(0.0).max(0.0) as usize;
        let mut chosen = at;
        row(ui, "Starts at", "The one chosen when the card opens", |ui| {
            ComboBox::from_id_salt(("chosen", w.id)).width(120.0).truncate().selected_text(choices.get(at).copied().unwrap_or("")).show_ui(
                ui,
                |ui| {
                    for (i, c) in choices.iter().enumerate() {
                        ui.selectable_value(&mut chosen, i, *c);
                    }
                },
            );
        });
        typed.map(|t| json!({"options": listed(&t)})).or_else(|| (chosen != at).then(|| json!({"selected": chosen})))
    }

    fn chart_rows(&self, ui: &mut Ui, w: &Widget) -> Option<Value> {
        let now = w.prop("shows").as_text();
        let mut shows = if ["bars", "line"].contains(&now.as_str()) { now.clone() } else { "columns".to_string() };
        let was = shows.clone();
        row(ui, "Shows", "How its numbers are drawn", |ui| {
            for (word, name) in [("columns", "Columns"), ("bars", "Bars"), ("line", "Lines")] {
                ui.selectable_value(&mut shows, word.to_string(), name);
            }
        });
        let rows = self.table_rows(ui, w);
        let colours = row(ui, "Colours", "One for each column of numbers, such as #257de0, orange; empty: the usual ones", |ui| {
            Self::kept_text_like(ui, egui::Id::unique(("colours", w.id)), w.prop("colors").as_text(), false, "the usual ones")
        });
        rows.or_else(|| colours.map(|c| json!({"colors": c}))).or_else(|| (shows != was).then(|| json!({"shows": shows})))
    }

    fn table_rows(&self, ui: &mut Ui, w: &Widget) -> Option<Value> {
        let columns = match w.prop("columns") {
            DocValue::List(names) => names.iter().map(DocValue::as_text).collect::<Vec<_>>().join(" | "),
            other => other.as_text(),
        };
        let named = row(ui, "Columns", "Their names, with | between them", |ui| {
            Self::kept_text_like(ui, egui::Id::unique(("columns", w.id)), columns, false, "Name | Price")
        });
        let rows = w.prop("rows");
        let typed = match typed_rows(rows) {
            Some(text) => tall_row(ui, "Rows", "One a line, with | between the cells", |ui| {
                Self::kept_text_like(ui, egui::Id::unique(("rows", w.id)), text, true, "Apples | 1.20\nPears | 2.10")
            }),
            None => {
                let n = if let DocValue::List(r) = rows { r.len() } else { 0 };
                row(ui, "Rows", "", |ui| ui.label(RichText::new(format!("{n}, from its data")).color(self.palette.text_muted)));
                None
            }
        };
        let names = |t: &str| t.split('|').map(str::trim).filter(|c| !c.is_empty()).map(str::to_string).collect::<Vec<_>>();
        named.map(|t| json!({"columns": names(&t)})).or_else(|| typed.map(|t| json!({"rows": read_rows(&t)})))
    }

    /// The parts its role moves or shows, and any that are missing.
    fn parts_hint(&self, ui: &mut Ui, w: &Widget, names: &[&str]) {
        if names.is_empty() {
            return;
        }
        let mut there: Vec<String> = Vec::new();
        w.walk(&mut |c| {
            if c.id != w.id {
                there.push(c.name.clone());
            }
        });
        let missing: Vec<&str> = names.iter().copied().filter(|n| !there.iter().any(|t| t.eq_ignore_ascii_case(n))).collect();
        // With all of them there it needs no saying.
        if !missing.is_empty() {
            let hint = format!("It needs parts named {}; missing: {}", names.join(", "), missing.join(", "));
            ui.label(RichText::new(hint).small().color(self.palette.action));
        }
    }
}

#[cfg(test)]
mod tests {
    use hs_doc::Value;
    use serde_json::json;

    use super::{read_rows, typed_rows};

    #[test]
    fn a_table_is_read_back_as_it_was_typed() {
        let text = "Apples | 1.5 | 007\nPears | -2 | ";
        let rows = read_rows(text);
        assert_eq!(rows, json!([["Apples", 1.5, "007"], ["Pears", -2.0, ""]]), "007 is not the number 7");
        let v: Value = serde_json::from_value(rows.clone()).unwrap();
        assert_eq!(read_rows(&typed_rows(&v).unwrap()), rows);
        // What would come back as something else is left to its data.
        let odd: Value = serde_json::from_value(json!([["a|b"]])).unwrap();
        assert_eq!(typed_rows(&odd), None);
        let long: Value = serde_json::from_value(json!(vec![vec!["x"]; 51])).unwrap();
        assert_eq!(typed_rows(&long), None);
        assert_eq!(typed_rows(&Value::Null).as_deref(), Some(""));
    }
}
