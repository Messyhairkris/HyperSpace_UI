//! File > Take in data: a table from a file or from the clipboard, looked at before it is taken in. Which sheet, which
//! row has the names, what each column is: HyperSpace says what it found, and everything can be decided otherwise.
//! The same as an agent does with `data.look` and `data.take` ([`hs_engine::cmd::intake`]).

use std::path::{Path, PathBuf};

use egui::{RichText, Ui};
use hs_engine::cmd::intake::{self, Plan, Sheet, kind_name};
use hs_runtime::table_shape::Kind;
use serde_json::{Value, json};

use crate::app::EditorApp;
use crate::needs::dropdown;

/// The first rows are shown, and the first columns.
const ROWS: usize = 14;
const COLUMNS: usize = 40;
/// How wide a column of the preview is.
const WIDE: f32 = 128.0;

const FILES: [&str; 12] = ["xlsx", "xlsm", "xlsb", "xls", "ods", "pdf", "csv", "tsv", "tab", "txt", "json", "geojson"];

/// What a column can be, in words.
const KINDS: [(Kind, &str); 5] =
    [(Kind::Words, "words"), (Kind::Whole, "whole numbers"), (Kind::Number, "numbers"), (Kind::Date, "dates"), (Kind::YesNo, "yes or no")];

fn kind_words(kind: Kind) -> &'static str {
    KINDS.iter().find(|(k, _)| *k == kind).map_or("nothing in it", |(_, w)| w)
}

/// Where it came from.
#[derive(Clone, Debug, PartialEq)]
enum From {
    File(PathBuf),
    Pasted(String),
}

#[derive(Default)]
pub(crate) struct Intake {
    pub(crate) open: bool,
    from: Option<From>,
    sheets: Vec<Sheet>,
    plan: Option<Plan>,
    /// The names as they were found, for the command, which knows the columns by them.
    found: Vec<String>,
    /// The row with the names, when the person has said which, or that there is none.
    heading: Option<Option<usize>>,
    /// What to do when there is a table of that name.
    add: bool,
    /// The tables there are.
    tables: Vec<(String, Vec<String>, u64)>,
    pasted: String,
    trouble: String,
    /// What was taken last: the table, its rows, and the cells that do not fit.
    done: Option<(String, u64, u64)>,
}

/// What was pressed in the window.
enum Act {
    Pick,
    Paste(String),
    Look { sheet: usize, heading: Option<Option<usize>> },
    Take,
    Show(String, &'static str),
    Each,
    Again,
}

impl EditorApp {
    /// Opens the window; with a file when one was dropped or picked.
    pub(crate) fn take_data_in(&mut self, path: Option<PathBuf>) {
        self.intake.open = true;
        self.intake.done = None;
        if let Some(path) = path {
            self.look_into(From::File(path));
        }
    }

    /// A table somebody drops on the window is looked at.
    pub(crate) fn take_dropped(&mut self, ctx: &egui::Context) {
        if self.player {
            return;
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        match dropped.iter().find(|p| is_table(p)) {
            Some(path) => self.take_data_in(Some(path.clone())),
            None if !dropped.is_empty() => {
                self.status = "Tables can be dropped here: Excel, OpenDocument, PDF, CSV, TSV. Pictures and sounds go in with File > Media…".into()
            }
            None => {}
        }
    }

    fn look_into(&mut self, from: From) {
        let sheets = match &from {
            From::File(path) => intake::open(&self.session, path),
            From::Pasted(text) => intake::pasted(text),
        };
        let i = &mut self.intake;
        i.trouble.clear();
        match sheets {
            Ok(sheets) => {
                let first = sheets.iter().position(|s| !s.1.is_empty()).unwrap_or(0);
                (i.from, i.sheets, i.done) = (Some(from), sheets, None);
                self.find_shape(first, None);
            }
            Err(why) => i.trouble = why,
        }
    }

    fn find_shape(&mut self, sheet: usize, heading: Option<Option<usize>>) {
        let i = &mut self.intake;
        let file = match &i.from {
            Some(From::File(path)) => path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            _ => String::new(),
        };
        i.heading = heading;
        i.plan = intake::found(&i.sheets, sheet, heading, &file);
        i.found = i.plan.iter().flat_map(|p| p.columns.iter().map(|c| c.name.clone())).collect();
        self.intake.tables = intake::tables(&mut self.session).unwrap_or_default();
    }

    pub(crate) fn intake_window(&mut self, ctx: &egui::Context) {
        if !self.intake.open {
            return;
        }
        let mut open = true;
        let mut act = None;
        let window = egui::Window::new("Take in data").open(&mut open).collapsible(false).default_pos([300.0, 60.0]).default_width(680.0);
        window.show(ctx, |ui| {
            ui.set_min_width(420.0);
            if !self.intake.trouble.is_empty() {
                ui.label(RichText::new(&self.intake.trouble).color(self.palette.action));
                ui.add_space(4.0);
            }
            if self.intake.done.is_some() {
                self.taken(ui, &mut act);
            } else if self.intake.plan.is_some() {
                self.before_taking(ui, &mut act);
            } else {
                self.where_from(ui, &mut act);
            }
        });
        self.intake.open = open;
        match act {
            None => {}
            Some(Act::Pick) => {
                if let Some(path) = crate::dialogs::pick("Take in data", "Tables: Excel, OpenDocument, PDF, CSV, TSV, JSON", &FILES) {
                    self.look_into(From::File(path));
                }
            }
            Some(Act::Paste(text)) => self.look_into(From::Pasted(text)),
            Some(Act::Look { sheet, heading }) => self.find_shape(sheet, heading),
            Some(Act::Take) => self.take_it(),
            Some(Act::Show(table, how)) => {
                if self.run("data.show", json!({"table": table, "as": how})).is_some() {
                    self.intake.open = false;
                } else {
                    self.intake.trouble.clone_from(&self.status);
                }
            }
            Some(Act::Each) => {
                self.intake.open = false;
                self.each_row.open = true;
            }
            Some(Act::Again) => {
                let tables = std::mem::take(&mut self.intake.tables);
                self.intake = Intake { open: true, tables, ..Intake::default() };
            }
        }
    }

    fn where_from(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        ui.label("A table from Excel, LibreOffice, a PDF, a CSV, TSV or JSON file. You see it before anything is taken in.");
        ui.add_space(4.0);
        if ui.button("Open a file…").clicked() {
            *act = Some(Act::Pick);
        }
        ui.add_space(8.0);
        ui.label("Or copy the cells, also from Google Sheets or a web page, and paste them here:");
        let hint = "Click here and press Ctrl+V";
        let r = ui.add(egui::TextEdit::multiline(&mut self.intake.pasted).hint_text(hint).desired_rows(4).desired_width(f32::INFINITY));
        // As it came, whatever the box makes of it.
        let whole = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
        });
        if let Some(text) = whole.filter(|_| r.has_focus()) {
            self.intake.pasted.clear();
            *act = Some(Act::Paste(text));
        } else if r.lost_focus() && self.intake.pasted.contains(['\n', ',', ';']) {
            *act = Some(Act::Paste(std::mem::take(&mut self.intake.pasted)));
        }
        let muted = self.palette.text_muted;
        ui.label(
            RichText::new("A file dropped on the window works too. A private Google sheet: File > Download > CSV there, then open it here.")
                .small()
                .color(muted),
        );
    }

    fn before_taking(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let (muted, warn) = (self.palette.text_muted, self.palette.action);
        let selected = self.palette.selected;
        let i = &mut self.intake;
        let Some(plan) = &mut i.plan else { return };
        let rows = i.sheets.get(plan.sheet).map(|s| s.1.as_slice()).unwrap_or_default();
        let paged = matches!(&i.from, Some(From::File(path)) if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")));
        ui.horizontal(|ui| {
            let name = match &i.from {
                Some(From::File(path)) => path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                _ => "What you pasted".into(),
            };
            ui.label(RichText::new(name).strong());
            if ui.small_button("Another…").clicked() {
                *act = Some(Act::Again);
            }
            if i.sheets.len() > 1 {
                ui.label(if paged { "Table" } else { "Sheet" });
                egui::ComboBox::from_id_salt("sheet").selected_text(&i.sheets[plan.sheet].0).show_ui(ui, |ui| {
                    for (at, (name, rows)) in i.sheets.iter().enumerate() {
                        let words = format!("{name}  ({} rows)", rows.len());
                        if ui.selectable_label(at == plan.sheet, words).clicked() {
                            *act = Some(Act::Look { sheet: at, heading: None });
                        }
                    }
                });
            }
        });
        if paged {
            // The last is all of its text.
            let words = match (i.sheets.len(), plan.sheet + 1 == i.sheets.len()) {
                (1, _) => "No table was seen in this PDF. This is its text, line by line.",
                (_, true) => "This is all the text of the PDF, line by line.",
                _ => "A PDF has no tables, only letters at places: this one was found from where they stand. Compare it with the PDF.",
            };
            ui.label(RichText::new(words).color(muted));
        }
        ui.horizontal(|ui| {
            match plan.heading {
                Some(h) => ui.label(format!("Row {} has the names of the columns.", h + 1)),
                None => ui.label("No row has names, so the columns are called by their numbers."),
            };
            ui.label(RichText::new("Click the number of another row to change that.").color(muted));
            if plan.heading.is_some() && ui.small_button("No row has them").clicked() {
                *act = Some(Act::Look { sheet: plan.sheet, heading: Some(None) });
            }
        });
        ui.add_space(4.0);
        let shown = plan.columns.len().min(COLUMNS);
        egui::ScrollArea::both().id_salt("preview").max_height(360.0).show(ui, |ui| {
            egui::Grid::new("cells").striped(true).spacing([10.0, 3.0]).min_col_width(24.0).show(ui, |ui| {
                ui.label("");
                for (c, taken) in plan.columns.iter_mut().zip(&mut plan.taken).take(shown) {
                    ui.vertical(|ui| {
                        ui.set_width(WIDE);
                        ui.horizontal(|ui| {
                            ui.checkbox(taken, "").on_hover_text("Take this column in");
                            ui.add_enabled(*taken, egui::TextEdit::singleline(&mut c.name).desired_width(f32::INFINITY));
                        });
                        ui.add_enabled_ui(*taken, |ui| {
                            dropdown(ui, ("kind", c.name.as_str()), kind_words(c.kind)).show_ui(ui, |ui| {
                                for (kind, words) in KINDS {
                                    ui.selectable_value(&mut c.kind, kind, words);
                                }
                            });
                        });
                    });
                }
                ui.end_row();
                for (r, row) in rows.iter().enumerate().take(plan.first.max(1) + ROWS) {
                    let heading = plan.heading == Some(r);
                    let number = RichText::new(format!("{}", r + 1)).small().color(muted);
                    if ui.add(egui::Button::new(number).selected(heading)).on_hover_text("This row has the names").clicked() {
                        *act = Some(Act::Look { sheet: plan.sheet, heading: Some(Some(r)) });
                    }
                    for (at, c) in plan.columns.iter().enumerate().take(shown) {
                        let text = row.get(at).map_or("", |t| t.lines().next().unwrap_or_default());
                        let odd = r >= plan.first && c.odd.contains(&r);
                        let mut words = RichText::new(text);
                        if heading {
                            words = words.strong().background_color(selected);
                        } else if r < plan.first || !plan.taken[at] {
                            words = words.color(muted);
                        } else if odd {
                            words = words.color(warn);
                        }
                        ui.scope(|ui| {
                            ui.set_width(WIDE);
                            ui.add(egui::Label::new(words).truncate());
                        });
                    }
                    ui.end_row();
                }
            });
        });
        let count = rows.iter().skip(plan.first).filter(|r| r.iter().any(|t| !t.trim().is_empty())).count();
        if plan.columns.len() > shown {
            ui.label(RichText::new(format!("The first {shown} of {} columns are shown; all are taken in.", plan.columns.len())).small().color(muted));
        }
        for (at, c) in plan.columns.iter().enumerate().filter(|(at, c)| plan.taken[*at] && !c.odd.is_empty()).take(4) {
            let says: Vec<String> =
                c.odd.iter().take(3).map(|r| format!("\u{201c}{}\u{201d} in row {}", rows[*r].get(at).map_or("", String::as_str), r + 1)).collect();
            let more = if c.odd.len() > 3 { format!(" and {} more", c.odd.len() - 3) } else { String::new() };
            ui.label(
                RichText::new(format!("{} are {}, but for {}{more}. They stay as they are written.", c.name, kind_words(c.kind), says.join(", ")))
                    .color(warn),
            );
        }
        ui.separator();
        let mut ready = plan.taken.iter().any(|t| *t) && !plan.table.trim().is_empty();
        let there = i.tables.iter().find(|t| t.0.eq_ignore_ascii_case(plan.table.trim()));
        ui.horizontal(|ui| {
            ui.label("Into a table called");
            ui.add(egui::TextEdit::singleline(&mut plan.table).desired_width(170.0));
            if let Some(t) = there {
                ui.label(format!("There is one, with {} rows:", t.2));
                ui.selectable_value(&mut i.add, true, "add to it");
                ui.selectable_value(&mut i.add, false, "replace it");
            }
        });
        let twice = plan.columns.iter().enumerate().find(|(at, c)| {
            plan.taken[*at]
                && plan.columns.iter().enumerate().take(*at).any(|(b, d)| plan.taken[b] && d.name.trim().eq_ignore_ascii_case(c.name.trim()))
        });
        if let Some((_, c)) = twice {
            ui.label(RichText::new(format!("Two columns are called {}.", c.name)).color(warn));
            ready = false;
        }
        ui.add_space(4.0);
        let words = if count == 1 { "Take in 1 row".to_string() } else { format!("Take in {count} rows") };
        if ui.add_enabled(ready && count > 0, egui::Button::new(words)).clicked() {
            *act = Some(Act::Take);
        }
    }

    fn take_it(&mut self) {
        let i = &self.intake;
        let (Some(plan), Some(from)) = (&i.plan, &i.from) else { return };
        let there = i.tables.iter().any(|t| t.0.eq_ignore_ascii_case(plan.table.trim()));
        let columns: Vec<Value> = plan
            .columns
            .iter()
            .enumerate()
            .map(|(at, c)| json!({"column": at + 1, "name": c.name, "kind": kind_name(c.kind), "leave": !plan.taken[at]}))
            .collect();
        let mut p = json!({
            "sheet": plan.sheet + 1,
            "heading": plan.heading.map_or(0, |h| h + 1),
            "columns": columns,
            "table": plan.table,
            "how": match (there, i.add) { (false, _) => "new", (true, true) => "add", (true, false) => "replace" },
        });
        match from {
            From::File(path) => p["path"] = json!(path),
            From::Pasted(text) => p["text"] = json!(text),
        }
        if let Some(r) = self.run("data.take", p) {
            self.intake.trouble.clear();
            self.intake.done =
                Some((r["table"].as_str().unwrap_or_default().to_string(), r["rows"].as_u64().unwrap_or(0), r["odd"].as_u64().unwrap_or(0)));
        } else {
            self.intake.trouble.clone_from(&self.status);
        }
    }

    /// It is in: what can be done with it.
    fn taken(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let Some((table, rows, odd)) = self.intake.done.clone() else { return };
        let words = if rows == 1 { "1 row is".to_string() } else { format!("{rows} rows are") };
        ui.label(RichText::new(format!("{words} in the table \u{201c}{table}\u{201d}, inside this stack.")).strong());
        if odd > 0 {
            let words = if odd == 1 {
                "1 cell did not fit its column and stayed as it was written.".to_string()
            } else {
                format!("{odd} cells did not fit their columns and stayed as they were written.")
            };
            ui.label(RichText::new(words).color(self.palette.action));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Show it on this card").on_hover_text("A table object that shows its rows whenever the card opens").clicked() {
                *act = Some(Act::Show(table.clone(), "table"));
            }
            if ui.button("As a chart").on_hover_text("Its numbers as columns, bars or lines, by the words in its first column").clicked() {
                *act = Some(Act::Show(table.clone(), "chart"));
            }
            if ui.button("One for each row…").on_hover_text("A card, a picture or a page for each row, filled in").clicked() {
                *act = Some(Act::Each);
            }
            if ui.button("Take in more").clicked() {
                *act = Some(Act::Again);
            }
        });
        ui.add_space(4.0);
        let words = format!("In a script: query \"select * from {}\" into table \"…\"", in_query(&table));
        ui.label(RichText::new(words).small().color(self.palette.text_muted));
    }
}

/// The name of a table as it is written in a query: in brackets, unless it is one plain word that means nothing else.
fn in_query(table: &str) -> String {
    const TAKEN: [&str; 14] =
        ["all", "check", "default", "from", "group", "index", "join", "limit", "order", "select", "set", "table", "values", "where"];
    let plain = table.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && table.starts_with(|c: char| c.is_ascii_alphabetic());
    if plain && !TAKEN.contains(&table.to_ascii_lowercase().as_str()) { table.to_string() } else { format!("[{table}]") }
}

/// Whether a file dropped on the window is a table.
pub(crate) fn is_table(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| FILES.iter().any(|f| f.eq_ignore_ascii_case(e)) && !e.eq_ignore_ascii_case("txt"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::hand::Hand;

    #[test]
    fn the_line_for_a_script_works_with_any_name() {
        assert_eq!(["Guests", "Party 2026", "Order", "2026"].map(super::in_query), ["Guests", "[Party 2026]", "[Order]", "[2026]"]);
        let mut h = Hand::with_database();
        for name in ["Party 2026", "Order"] {
            h.run("data.take", json!({"text": "Dish\tFor\nSoup\t12\n", "table": name}));
            let code = format!("query \"select * from {}\"\nput it", super::in_query(name));
            assert!(h.run("script.run", json!({"code": code})).to_string().contains("Soup"));
        }
    }

    #[test]
    fn a_table_in_a_pdf_is_found_and_taken_in() {
        let mut h = Hand::with_database();
        let path = crate::hand::price_list("Our prices", 30);
        h.app.take_data_in(Some(path.clone()));
        h.rest(3);
        assert!(h.app.intake.trouble.contains("cannot be read here"), "{}", h.app.intake.trouble);
        h.app.session.reader = Some(hs_pdf::read::tables);
        h.app.take_data_in(Some(path.clone()));
        h.rest(3);
        // Thirty rows on two pages are one table, with the names once; its cells of two lines are one.
        assert!(h.sees("Pages 1 to 2") && h.sees("Row 1 has the names of the columns."), "{:?}", h.texts());
        assert!(h.texts().iter().any(|(t, _)| t.ends_with("Compare it with the PDF.")));
        h.press_any("Take in 30 rows");
        h.rest(2);
        let table = h.run("data.tables", json!({}))["tables"][0].clone();
        assert_eq!(table, json!({"name": "Our prices", "columns": ["No", "What", "Pieces", "Price"], "rows": 30}));
        let sum = h.run("script.run", json!({"code": "query \"select sum(Pieces) + sum(Price) from [Our prices]\" into x\nput x"}));
        assert_eq!(sum["output"], json!(["1935"]), "3 times 465, and 465 with 2.50 more for each");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_pasted_table_is_looked_at_and_taken_in() {
        let mut h = Hand::with_database();
        h.app.take_data_in(None);
        h.rest(3);
        h.press_any("Click here and press Ctrl+V");
        h.frame(vec![egui::Event::Paste("The guests\n\nName\tBorn\tSeat\nAda\t1985-12-10\t4\nBo\tsoon\t7\nCy\t1984-08-09\t12\n".into())]);
        h.rest(4);
        assert!(h.sees("Row 3 has the names of the columns.") && h.sees("whole numbers"), "{:?}", h.texts());
        // Another row, and back; then a column is left out and the table gets a name.
        h.press_any("No row has them");
        assert!(h.sees("No row has names, so the columns are called by their numbers."));
        h.press_any("3");
        assert!(h.sees("Row 3 has the names of the columns."));
        h.press_any("Pasted");
        h.retype("Guests");
        h.press_any("Take in 3 rows");
        h.rest(2);
        assert!(h.sees("3 rows are in the table \u{201c}Guests\u{201d}, inside this stack."), "{:?}", h.app.status);
        h.press_any("Show it on this card");
        h.rest(2);
        let w = h.app.session.stack().cards[0].widgets[0].clone();
        assert_eq!((w.name.as_str(), w.logic.rules.len()), ("Guests", 1));
        let shown = h.run("data.tables", json!({}))["tables"][0].clone();
        assert_eq!(shown, json!({"name": "Guests", "columns": ["Name", "Born", "Seat"], "rows": 3}));
    }
}
