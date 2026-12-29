//! The panel in the planning layer: what the card, or the object selected, is for and what should
//! happen, in plain words, for the people and the agents who make it.

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use hs_doc::{Item, Lead, Plan, Sketched, Thing, WidgetId};
use serde_json::{Map, Value, json};

use crate::app::EditorApp;
use crate::inspector::TRANSITIONS;
use crate::needs::{beside, dropdown};
use crate::sections::{add_menu, row, take_away};
use crate::sheet::{PlanTool, TOOLS, kind_name, text_key, title};

/// So many of the objects nothing is written about are listed before the rest is behind a +.
const QUIET: usize = 6;
/// The most objects listed under a card's plan.
const LISTED: usize = 30;

impl EditorApp {
    pub(crate) fn plan_panel(&mut self, ui: &mut Ui) {
        if !self.session.selection.is_empty() {
            self.sheet.picked = None;
        }
        let item = self.picked_item().cloned();
        match *self.session.selection.as_slice() {
            _ if self.sheet.map => self.map_panel(ui),
            _ if item.is_some() => item.iter().for_each(|i| self.item_panel(ui, i)),
            [] => self.card_plan(ui),
            [one] => self.object_plan(ui, one),
            ref several => {
                let n = several.len();
                self.band_heading(ui, &format!("{n} objects"));
                ui.label(RichText::new("Select one of them to write what it is for.").color(self.palette.text_muted));
            }
        }
        if self.sheet.map || (item.is_none() && self.session.selection.is_empty()) {
            self.ask_section(ui);
        }
        ui.add_space(10.0);
        let foot = "For you and for the agents that help you. None of it is in the finished app.";
        ui.label(RichText::new(foot).small().color(self.palette.text_muted));
    }

    fn object_plan(&mut self, ui: &mut Ui, id: WidgetId) {
        let stack = self.session.stack();
        let Some((_, w)) = stack.find_widget(id) else { return };
        let (name, plan) = (w.name.clone(), w.plan.clone());
        self.band_heading(ui, &format!("Plan of {name}"));
        if stack.is_mirrored(id) {
            let say = "A part of a copy: write about the whole copy, or about the component it follows.";
            ui.label(RichText::new(say).color(self.palette.text_muted));
            return;
        }
        self.plan_boxes(
            ui,
            &json!(id.0),
            &plan,
            ["What is it for?", "What should happen when it is used?"],
            ["Begins the story", "Press it: the light sweeps once, then the map slides in"],
        );
        self.leads_section(ui, &json!(id.0), &plan.leads);
    }

    fn card_plan(&mut self, ui: &mut Ui) {
        let stack = self.session.stack();
        let Some(card) = stack.card(self.session.current) else { return };
        let (name, plan) = (card.name.clone(), card.plan.clone());
        self.band_heading(ui, &format!("Plan of {name}"));
        self.sheet_buttons(ui);
        let hints = ["The first thing people see", "The title fades in, and the sea is heard"];
        self.plan_boxes(ui, &json!("card"), &plan, ["What is this card for?", "What should happen here?"], hints);
        let objects: Vec<(WidgetId, String, Plan, bool)> = {
            let Some(card) = self.session.stack().card(self.session.current) else { return };
            let mut all = Vec::new();
            let does = |w: &hs_doc::Widget| w.role.is_some() || !w.logic.is_empty();
            card.widgets.iter().for_each(|w| w.walk(&mut |w| all.push((w.id, w.name.clone(), w.plan.clone(), does(w), w.master.is_none()))));
            let top = |id: WidgetId| card.widgets.iter().any(|w| w.id == id);
            let mut all: Vec<_> = all
                .into_iter()
                .filter(|(id, _, plan, _, own)| *own && (top(*id) || !plan.is_empty()))
                .map(|(id, name, plan, does, _)| (id, name, plan, does))
                .collect();
            // First what something is written about, then what a person can use, then what is only to be seen.
            all.sort_by_key(|(_, _, plan, does)| (plan.is_empty(), !does));
            all
        };
        self.leads_section(ui, &json!("card"), &plan.leads);
        self.sheet_list(ui, &plan.sheet);
        if objects.is_empty() {
            return;
        }
        ui.add_space(8.0);
        ui.label(RichText::new("On this card").strong());
        let mut go = None;
        let written = objects.iter().filter(|o| !o.2.is_empty()).count();
        let all = self.inspector.asked("every object") || objects.len() <= written + QUIET + 1;
        let shown = if all { LISTED } else { written + QUIET };
        for (id, name, plan, _) in objects.iter().take(shown) {
            let (text, colour) = match (plan.purpose.is_empty(), plan.behaviour.is_empty()) {
                (false, _) => (plan.purpose.as_str(), self.palette.text),
                (true, false) => (plan.behaviour.as_str(), self.palette.text),
                (true, true) => ("nothing written yet", self.palette.text_muted),
            };
            let line = format!("{name}: {}", text.lines().next().unwrap_or_default());
            let r = ui.add(egui::Button::new(RichText::new(line).color(colour)).frame(false).truncate());
            if r.on_hover_text("Write about it").clicked() {
                go = Some(*id);
            }
        }
        if !all {
            let more = format!("+ {} more, nothing written yet", objects.len() - shown);
            if ui.small_button(more).on_hover_text("Everything else on the card").clicked() {
                self.inspector.ask("every object");
            }
        } else if objects.len() > LISTED {
            ui.label(RichText::new(format!("and {} more", objects.len() - LISTED)).color(self.palette.text_muted));
        }
        if let Some(id) = go {
            self.run("widget.select", json!({"ids": [id.0]}));
        }
    }

    /// The two boxes of a plan.
    fn plan_boxes(&mut self, ui: &mut Ui, target: &Value, plan: &Plan, questions: [&str; 2], hints: [&str; 2]) {
        let mut set = None;
        // The card shown is part of the name: the same box for another card is another box.
        let of = format!("{target} {}", self.session.current.0);
        for (i, (key, now)) in [("purpose", &plan.purpose), ("behaviour", &plan.behaviour)].into_iter().enumerate() {
            ui.add_space(6.0);
            ui.label(questions[i]);
            let id = egui::Id::unique(("plan", of.as_str(), key));
            if let Some(text) = Self::kept_text_like(ui, id, now.clone(), true, hints[i]) {
                set = Some((key, text));
            }
        }
        if let Some((key, text)) = set {
            self.run("plan.set", json!({"target": target, key: text}));
        }
    }

    /// What can be put on the sheet, and the way to the map.
    fn sheet_buttons(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for (what, _, key) in TOOLS {
                let hint = match what {
                    Sketched::Box => "Something that is to be made. Drag it where it goes, on the card or beside it",
                    Sketched::Note => "Anything you want to remember, on the card or beside it",
                    Sketched::Link => "A web address, and what is to be seen there",
                    Sketched::Picture => "A picture to look at, or the part of it you mean. It is not in the finished app",
                };
                let on = self.sheet.tool == PlanTool::Put(what);
                if ui.add(egui::Button::selectable(on, format!("+ {}", kind_name(what))).small()).on_hover_text(format!("{hint} ({key})")).clicked() {
                    self.sheet.tool = PlanTool::Put(what);
                    self.status = "Drag where it goes, or click".into();
                }
            }
            if ui.small_button("All cards").on_hover_text("The map: every card, and what leads where (M)").clicked() {
                self.show_map(true);
            }
        });
    }

    /// The things on the sheet, a line each.
    fn sheet_list(&mut self, ui: &mut Ui, sheet: &[Item]) {
        if sheet.is_empty() {
            return;
        }
        ui.add_space(8.0);
        ui.label(RichText::new("On this sheet").strong());
        let mut go = None;
        for i in sheet {
            let line = if i.what == Sketched::Box && !i.purpose.is_empty() { format!("{}: {}", title(i), i.purpose) } else { title(i) };
            ui.horizontal(|ui| {
                ui.label(RichText::new(kind_name(i.what)).small().color(self.palette.plan));
                if ui.add(egui::Button::new(line).frame(false).truncate()).on_hover_text("Work on it").clicked() {
                    go = Some(i.n);
                }
            });
        }
        if go.is_some() {
            self.pick_item(go);
        }
    }

    /// Where the card, or what is on it, leads: an arrow on the map for each.
    pub(crate) fn leads_section(&mut self, ui: &mut Ui, of: &Value, leads: &[Lead]) {
        let mut wishes: Vec<Value> = Vec::new();
        ui.add_space(8.0);
        ui.label("Where does it lead?");
        let cards: Vec<(u64, String)> = self.session.stack().cards.iter().map(|c| (c.id.0, c.name.clone())).collect();
        let here = self.session.current.0;
        for l in leads {
            let name = cards.iter().find(|(id, _)| *id == l.to.0).map_or("?", |(_, n)| n);
            ui.push_id(("lead", of.to_string(), l.to), |ui| {
                beside(ui, |ui| {
                    if take_away(ui, "It does not lead there after all") {
                        wishes.push(json!({"to": l.to.0, "off": true}));
                    }
                    let now = l.transition.map(|t| t.kind);
                    let word = now.map_or("comes in\u{2026}", hs_engine::map::in_words);
                    egui::ComboBox::from_id_salt("how").selected_text(word).width(116.0).truncate().show_ui(ui, |ui| {
                        for (kind, _) in TRANSITIONS {
                            let word = kind.map_or("not decided", hs_engine::map::in_words);
                            if ui.selectable_label(now == kind, word).clicked() {
                                let how = kind.map_or(Value::Null, |k| json!({"kind": k}));
                                wishes.push(json!({"to": l.to.0, "transition": how}));
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new("To").color(self.palette.text_muted));
                        ui.add(egui::Label::new(RichText::new(name).color(self.palette.plan)).truncate()).on_hover_text(name);
                    });
                });
                let key = egui::Id::unique(("lead when", of.to_string(), here, l.to));
                let typed = ui.horizontal(|ui| {
                    ui.label(RichText::new("when").color(self.palette.text_muted));
                    Self::kept_text_like(ui, key, l.when.clone(), false, "it is clicked, it is dark\u{2026}")
                });
                if let Some(text) = typed.inner {
                    wishes.push(json!({"to": l.to.0, "when": text}));
                }
            });
        }
        add_menu(ui, "Leads to", "An arrow on the map: dashed until a rule does it", |ui| {
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for (id, name) in cards.iter().filter(|(id, _)| *id != here && !leads.iter().any(|l| l.to.0 == *id)) {
                    if ui.button(name).clicked() {
                        wishes.push(json!({"to": id}));
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("A new card").on_hover_text("Made after this one, with nothing on it yet").clicked() {
                    wishes.push(json!({"new": ""}));
                    ui.close();
                }
            });
        });
        for mut w in wishes {
            match of.as_object() {
                Some(item) => item.iter().for_each(|(k, v)| w[k] = v.clone()),
                None => w["target"] = of.clone(),
            }
            self.run("plan.lead", w);
        }
    }

    /// One thing on the sheet: what it is called, what is meant by it, where it leads.
    fn item_panel(&mut self, ui: &mut Ui, i: &Item) {
        self.band_heading(ui, kind_name(i.what));
        if i.by_agent {
            ui.label(RichText::new("An agent put this here.").color(self.palette.accent));
        }
        let mut set = Map::new();
        match i.what {
            Sketched::Box => {
                self.item_text(ui, i, ("name", &i.name), "What is it called?", ("Start button", false), &mut set);
                ui.add_space(6.0);
                row(ui, "Is going to be", "What Make it makes of it", |ui| {
                    dropdown(ui, ("is", i.n), i.is.label()).show_ui(ui, |ui| {
                        for t in Thing::ALL {
                            if ui.selectable_label(i.is == t, t.label()).clicked() {
                                set.insert("is".into(), json!(t));
                            }
                        }
                    });
                });
                self.item_text(ui, i, ("purpose", &i.purpose), "What is it for?", ("Begins the story", true), &mut set);
                let hint = "Press it: the light sweeps once, then the map slides in";
                self.item_text(ui, i, ("behaviour", &i.behaviour), "What should happen when it is used?", (hint, true), &mut set);
            }
            Sketched::Note => self.item_text(
                ui,
                i,
                ("text", &i.text),
                "What do you want to remember?",
                ("Colder than the photo. Only the light moves", true),
                &mut set,
            ),
            Sketched::Link => {
                self.item_text(ui, i, ("address", &i.address), "Which address?", ("https://", false), &mut set);
                if let Some(a) = set.get_mut("address")
                    && let Some(typed) = a.as_str().map(str::trim).filter(|t| !t.is_empty() && !t.contains("://"))
                {
                    *a = json!(format!("https://{typed}"));
                }
                self.item_text(ui, i, ("text", &i.text), "What is to be seen there?", ("How their menu folds away", true), &mut set);
                ui.add_space(4.0);
                let open = ui.add_enabled(!i.address.is_empty(), egui::Button::new("Open in the browser"));
                if open.on_hover_text(&i.address).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&i.address));
                }
            }
            Sketched::Picture => {
                self.picture_choice(ui, i, &mut set);
                self.item_text(ui, i, ("text", &i.text), "What do you mean by it?", ("This light", true), &mut set);
            }
        }
        // Whatever has just been drawn has had its chance to take the keys.
        self.sheet.keys = false;
        if !set.is_empty() {
            set.insert("item".into(), json!(i.n));
            self.run("plan.change", Value::Object(set));
        }
        if i.what == Sketched::Box {
            self.leads_section(ui, &json!({"item": i.n}), &i.leads);
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if i.what == Sketched::Box {
                let hint = format!("Makes the real thing here, a {} as it stands. What you wrote about it goes along", i.is.label().to_lowercase());
                let hint = if i.is == Thing::Unsure {
                    "Makes a plain shape here, until you say what it is. What you wrote about it goes along".into()
                } else {
                    hint
                };
                if ui.button("Make it").on_hover_text(hint).clicked() && self.run("plan.make", json!({"item": i.n})).is_some() {
                    self.sheet.picked = None;
                    self.status = "Made: it is in the design now, and here it is its own box".into();
                }
            }
            if ui.button("Take it away").on_hover_text("Delete").clicked() && self.run("plan.erase", json!({"items": [i.n]})).is_some() {
                self.sheet.picked = None;
            }
        });
    }

    /// One text of an item. The first of the panel takes the keys when the item has just been drawn.
    fn item_text(
        &mut self,
        ui: &mut Ui,
        i: &Item,
        (field, now): (&str, &str),
        question: &str,
        (hint, many): (&str, bool),
        set: &mut Map<String, Value>,
    ) {
        ui.add_space(6.0);
        ui.label(question);
        let key = text_key(self.session.current, i.n, field);
        if let Some(text) = Self::kept_text_like(ui, key, now.to_string(), many, hint) {
            set.insert(field.into(), json!(text));
        }
        if std::mem::take(&mut self.sheet.keys) {
            ui.memory_mut(|m| m.request_focus(Self::box_id(key)));
        }
    }

    /// Which picture, and which part of it: a frame is drawn on the whole of it.
    fn picture_choice(&mut self, ui: &mut Ui, i: &Item, set: &mut Map<String, Value>) {
        let names: Vec<String> = self.session.file.media.keys().filter(|n| crate::images::is_picture(n)).cloned().collect();
        beside(ui, |ui| {
            if ui.small_button("Add…").on_hover_text("A PNG or JPEG file. It is kept with the stack, and left out of the finished app").clicked()
                && let Some(path) = crate::dialogs::pick("Add a picture", "Pictures", &["png", "jpg", "jpeg"])
                && let Some(r) = self.run("media.add", json!({"path": path.display().to_string()}))
            {
                set.insert("media".into(), r["name"].clone());
                set.insert("crop".into(), Value::Null);
            }
            let shown = if i.media.is_empty() { "Which picture?" } else { &i.media };
            dropdown(ui, ("pinned", i.n), shown).show_ui(ui, |ui| {
                for n in &names {
                    if ui.selectable_label(*n == i.media, n).clicked() {
                        set.insert("media".into(), json!(n));
                        set.insert("crop".into(), Value::Null);
                    }
                }
            });
        });
        let Some((texture, size)) = crate::images::texture(ui.ctx(), &i.media) else { return };
        ui.add_space(4.0);
        if let Some(crop) = crop_frame(ui, texture, size, i.crop) {
            set.insert("crop".into(), json!(crop));
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Drag on it to frame the part you mean.").small().color(self.palette.text_muted));
            if i.crop.is_some() && ui.small_button("All of it").clicked() {
                set.insert("crop".into(), Value::Null);
            }
        });
    }
}

/// The whole picture, with the part that is meant framed and the rest darker; a new part, once a drag on it has
/// ended.
fn crop_frame(ui: &mut Ui, texture: egui::TextureId, size: [usize; 2], crop: Option<[f64; 4]>) -> Option<[f64; 4]> {
    let (w, h) = (size[0].max(1) as f32, size[1].max(1) as f32);
    let scale = (ui.available_width() / w).min(180.0 / h);
    let (rect, r) = ui.allocate_exact_size(vec2(w, h) * scale, Sense::drag());
    let painter = ui.painter();
    painter.image(texture, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    let part = |p: Pos2| ((p - rect.min) / rect.size()).clamp(egui::Vec2::ZERO, egui::Vec2::splat(1.0));
    // Where the drag began is kept: once it is let go nothing else knows.
    if let Some(from) = r.drag_started().then(|| ui.input(|i| i.pointer.press_origin())).flatten() {
        ui.data_mut(|d| d.insert_temp(r.id, from));
    }
    let ends = ui.data(|d| d.get_temp::<Pos2>(r.id)).zip(r.interact_pointer_pos()).filter(|_| r.dragged() || r.drag_stopped());
    let drawn = ends.map(|(a, b)| {
        let (a, b) = (part(a), part(b));
        [a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)]
    });
    let [x0, y0, x1, y1] = drawn.or(crop.map(|c| c.map(|n| n as f32))).unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * rect.size();
    let framed = Rect::from_min_max(at(x0, y0), at(x1, y1));
    let dark = Color32::from_black_alpha(140);
    for side in [
        Rect::from_min_max(rect.min, Pos2::new(rect.right(), framed.top())),
        Rect::from_min_max(Pos2::new(rect.left(), framed.bottom()), rect.max),
        Rect::from_min_max(Pos2::new(rect.left(), framed.top()), framed.left_bottom()),
        Rect::from_min_max(framed.right_top(), Pos2::new(rect.right(), framed.bottom())),
    ] {
        painter.rect_filled(side, 0.0, dark);
    }
    painter.rect_stroke(framed, 0.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
    let r = r.on_hover_cursor(egui::CursorIcon::Crosshair);
    let big_enough = |c: &[f32; 4]| c[2] - c[0] >= 0.02 && c[3] - c[1] >= 0.02;
    drawn.filter(|c| r.drag_stopped() && big_enough(c)).map(|c| c.map(|n| (f64::from(n) * 1000.0).round() / 1000.0))
}
