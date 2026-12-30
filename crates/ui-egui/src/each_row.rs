//! File > One for each row: the card shown is a pattern with places such as `{{First name}}`, and every row of a table
//! makes its own copy of it: as cards, as pictures, or as the pages of a PDF. What each would look like is seen before
//! anything is made. The same as an agent does with `rows.look` and `rows.make` ([`hs_engine::cmd::rows`]).

use egui::{RichText, Stroke, StrokeKind, Ui, vec2};
use hs_engine::cmd::intake;
use hs_engine::cmd::rows::{Table, best, fill_card, names, places_on, table};
use hs_runtime::merge::same_name;
use serde_json::json;

use crate::app::EditorApp;
use crate::paint::{self, View};

/// How large the picture of one is, at most.
const PICTURE: egui::Vec2 = vec2(420.0, 300.0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum What {
    #[default]
    Cards,
    Pictures,
    Pdf,
}

#[derive(Default)]
pub(crate) struct EachRow {
    pub(crate) open: bool,
    what: What,
    /// The table chosen, else the one that fits best.
    chosen: Option<String>,
    /// The table as it was read, and at which revision.
    read: Option<(u64, Table)>,
    /// The row looked at.
    at: usize,
    /// What each is called, when the person says so.
    name: String,
    trouble: String,
    done: String,
}

impl EditorApp {
    /// The tables there are, and the one that is used, read once for each state of the stack.
    fn rows_table(&mut self, places: &[String]) -> (Vec<intake::Kept>, Option<Table>) {
        let tables = intake::tables(&mut self.session).unwrap_or_default();
        let chosen = self.each_row.chosen.clone().filter(|c| tables.iter().any(|t| t.0 == *c));
        let Some(name) = chosen.or_else(|| best(&tables, places)).or_else(|| tables.first().map(|t| t.0.clone())) else { return (tables, None) };
        let revision = self.session.revision();
        if !self.each_row.read.as_ref().is_some_and(|(r, t)| *r == revision && t.name == name) {
            self.each_row.read = table(&mut self.session, &name).ok().map(|t| (revision, t));
        }
        (tables, self.each_row.read.as_ref().map(|(_, t)| t.clone()))
    }

    pub(crate) fn rows_window(&mut self, ctx: &egui::Context) {
        if !self.each_row.open {
            return;
        }
        let card = self.session.current;
        let places = places_on(self.session.stack(), card);
        let (tables, table) = self.rows_table(&places);
        let (mut open, mut add, mut make, mut take) = (true, None, false, false);
        let window = egui::Window::new("One for each row").open(&mut open).collapsible(false).default_pos([300.0, 60.0]).default_width(470.0);
        window.show(ctx, |ui| {
            ui.set_min_width(400.0);
            let (muted, warn) = (self.palette.text_muted, self.palette.action);
            let Some(table) = &table else {
                ui.label("There is no table in this stack yet. Take one in first: names and addresses, a price list, a menu.");
                take = ui.button("Take in data…").clicked();
                return;
            };
            ui.horizontal(|ui| {
                ui.label("The rows of");
                egui::ComboBox::from_id_salt("rows table").selected_text(&table.name).show_ui(ui, |ui| {
                    for (name, columns, rows) in &tables {
                        if ui.selectable_label(*name == table.name, format!("{name}  ({rows} rows: {})", columns.join(", "))).clicked() {
                            self.each_row.chosen = Some(name.clone());
                            self.each_row.at = 0;
                        }
                    }
                });
                let name = self.session.stack().card(card).map_or("", |c| c.name.as_str());
                ui.label(format!("on the card \u{201c}{name}\u{201d}"));
            });
            ui.add_space(4.0);
            ui.label(if places.is_empty() {
                "This card has no places yet. Click a column to put one on the card, or write it into any text yourself, such as {{Name}}:"
            } else {
                "Put a column on the card, or write it into any text, such as Dear {{Name}},"
            });
            ui.horizontal_wrapped(|ui| {
                for c in &table.columns {
                    let used = places.iter().any(|p| same_name(p, c));
                    if ui.add(egui::Button::new(format!("+ {c}")).small().selected(used)).on_hover_text(format!("A text with {{{{{c}}}}}")).clicked()
                    {
                        add = Some(c.clone());
                    }
                }
            });
            for p in places.iter().filter(|p| !table.columns.iter().any(|c| same_name(c, p))) {
                ui.label(RichText::new(format!("No column is called \u{201c}{p}\u{201d}: that place stays empty.")).color(warn));
            }
            if places.is_empty() || table.rows.is_empty() {
                if table.rows.is_empty() {
                    ui.label(RichText::new("The table has no rows.").color(warn));
                }
                return;
            }
            ui.separator();
            self.one_of_them(ui, card, table, &places);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Make");
                for (what, words) in [(What::Cards, "cards"), (What::Pictures, "pictures"), (What::Pdf, "a PDF")] {
                    ui.selectable_value(&mut self.each_row.what, what, words);
                }
                let n = table.rows.len();
                let words = match self.each_row.what {
                    What::Cards => format!("Make {n} cards"),
                    What::Pictures => format!("Make {n} pictures…"),
                    What::Pdf => format!("Make a PDF of {n} pages…"),
                };
                make = ui.button(words).clicked();
            });
            ui.label(
                RichText::new(match self.each_row.what {
                    What::Cards => "New cards after this one, which stays as the pattern. One step for Undo.",
                    What::Pictures => "A PNG file for each, in a folder you choose, called by the names above.",
                    What::Pdf => "A page for each, in the size of the card. The pages are pictures: their words cannot be searched yet.",
                })
                .small()
                .color(muted),
            );
            if !self.each_row.trouble.is_empty() {
                ui.label(RichText::new(&self.each_row.trouble).color(warn));
            }
            if !self.each_row.done.is_empty() {
                ui.label(RichText::new(&self.each_row.done).strong());
            }
        });
        self.each_row.open = open;
        if take {
            self.each_row.open = false;
            self.take_data_in(None);
        }
        if let Some(column) = add {
            self.put_place(&column);
        }
        if make && let Some(table) = table {
            self.make_rows(&table);
        }
    }

    /// The card as one of the rows makes it, and the way through them.
    fn one_of_them(&mut self, ui: &mut Ui, card: hs_doc::CardId, table: &Table, places: &[String]) {
        let last = table.rows.len() - 1;
        let e = &mut self.each_row;
        e.at = e.at.min(last);
        let all = names(table, places, Some(&e.name));
        ui.horizontal(|ui| {
            if ui.add_enabled(e.at > 0, egui::Button::new("\u{25C0} Before")).clicked() {
                e.at -= 1;
            }
            if ui.add_enabled(e.at < last, egui::Button::new("Next \u{25B6}")).clicked() {
                e.at += 1;
            }
            ui.label(format!("{} of {}:", e.at + 1, last + 1));
            ui.add(egui::Label::new(RichText::new(&all[e.at]).strong()).truncate());
        });
        let mut stack = self.session.stack().clone();
        fill_card(&mut stack, card, table, self.each_row.at);
        if let Some(cmds) = hs_layout::layout_card(&stack, card).and_then(|l| hs_render::render_card(&stack, card, &l)) {
            let size = vec2(stack.card_size.width.max(1.0) as f32, stack.card_size.height.max(1.0) as f32);
            let zoom = (PICTURE.x / size.x).min(PICTURE.y / size.y);
            let (rect, _) = ui.allocate_exact_size(size * zoom, egui::Sense::hover());
            paint::paint(&ui.painter_at(rect), View { origin: rect.min, zoom }, &cmds);
            ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, self.palette.text_muted), StrokeKind::Outside);
        }
        ui.horizontal(|ui| {
            ui.label("Each is called");
            let hint = places.first().map(|p| format!("{{{{{p}}}}}")).unwrap_or_default();
            ui.add(egui::TextEdit::singleline(&mut self.each_row.name).hint_text(hint).desired_width(220.0));
        });
    }

    /// A text with the place for `column`, under what is on the card.
    fn put_place(&mut self, column: &str) {
        let stack = self.session.stack();
        let below = stack.card(self.session.current).into_iter().flat_map(|c| &c.widgets).map(|w| w.frame.y1 + 10.0).fold(40.0, f64::max);
        let y = below.min((stack.card_size.height - 50.0).max(0.0));
        let width = (stack.card_size.width - 80.0).clamp(60.0, 480.0);
        self.run("widget.add", json!({"kind": "text", "name": column, "text": format!("{{{{{column}}}}}"), "x": 40, "y": y, "width": width, "height": 36, "style": {"fontSize": 22}}));
    }

    fn make_rows(&mut self, table: &Table) {
        let mut p = json!({"card": self.session.current.0, "table": table.name});
        if !self.each_row.name.trim().is_empty() {
            p["name"] = json!(self.each_row.name.trim());
        }
        let what = self.each_row.what;
        match what {
            What::Cards => p["as"] = json!("cards"),
            What::Pictures => {
                let Some(folder) = crate::dialogs::folder("Where the pictures go") else { return };
                (p["as"], p["path"]) = (json!("pictures"), json!(folder));
            }
            What::Pdf => {
                let name = format!("{}.pdf", self.session.stack().card(self.session.current).map_or("Cards", |c| c.name.as_str()));
                let Some(path) = crate::dialogs::save("Save the PDF", "PDF", &["pdf"], &name) else { return };
                // The dialog has asked already whether a file that is there may go.
                (p["as"], p["path"], p["replace"]) = (json!("pdf"), json!(path), json!(true));
            }
        }
        let place = p["path"].as_str().map(str::to_string);
        let pattern = self.session.current;
        self.each_row.trouble.clear();
        self.each_row.done.clear();
        match self.run("rows.make", p) {
            Some(r) => {
                let n = r["made"].as_u64().unwrap_or(0);
                self.each_row.done = match (what, place) {
                    (What::Cards, _) => format!("{n} new cards, after this one."),
                    (What::Pictures, Some(p)) => format!("{n} pictures in {p}"),
                    (_, p) => format!("{n} pages in {}", p.unwrap_or_default()),
                };
                if self.session.current != pattern {
                    self.run("card.go", json!({"to": pattern.0}));
                }
            }
            None => self.each_row.trouble.clone_from(&self.status),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::hand::Hand;

    #[test]
    fn a_card_is_filled_from_each_row() {
        let mut h = Hand::with_database();
        h.app.each_row.open = true;
        h.rest(3);
        assert!(h.sees("Take in data…"));
        h.app.each_row.open = false;
        h.run("data.take", json!({"text": "First name,Seat\nAda,4\nBo,7\nCy,12\n", "table": "Guests"}));
        h.run("widget.add", json!({"kind": "text", "name": "Dear", "text": "Dear {{first_name}},\nyou sit at {{Seat}}\n{{Dish}}", "x": 60, "y": 60, "width": 400, "height": 120}));
        h.app.each_row.open = true;
        h.rest(3);
        assert!(h.sees("1 of 3:") && h.sees("Ada") && h.sees("No column is called \u{201c}Dish\u{201d}: that place stays empty."), "{:?}", h.texts());
        h.press_any("Next \u{25B6}");
        assert!(h.sees("2 of 3:") && h.sees("Bo"));
        // A place is put on the card by a click.
        h.press_any("+ Seat");
        assert_eq!(h.app.session.stack().cards[0].widgets.len(), 2);
        h.press_any("Make 3 cards");
        h.rest(2);
        let names: Vec<&str> = h.app.session.stack().cards.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Card 1", "Ada", "Bo", "Cy"]);
        let text = h.app.session.stack().cards[2].widgets[0].prop("text").as_text();
        assert_eq!(text, "Dear Bo,\nyou sit at 7", "a line whose only place has nothing in it is left out");
        assert_eq!(h.app.session.current, h.app.session.stack().cards[0].id, "the pattern stays in sight");
        assert!(h.app.session.undo());
        assert_eq!(h.app.session.stack().cards.len(), 1, "one step to undo");
    }
}
