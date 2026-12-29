//! The fonts words are drawn in, the list to pick one from, and File > Fonts.
//!
//! Drawing asks for letters by name ([`drawn`]) and gets the usual ones until the file is read: what was asked
//! for is given to egui between two frames ([`EditorApp::sync_fonts`]), so only fonts that are looked at are read.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use egui::epaint::text::{FontData, FontTweak, VariationCoords};
use egui::{FontDefinitions, FontFamily, FontId, RichText, Sense, Ui, vec2};
use hs_doc::fonts::{BOLD, Pick, REGULAR, WEIGHTS, weight_name};
use hs_engine::fonts::{self, Source};
use serde_json::json;

use crate::app::EditorApp;
use crate::sections::row;

/// Fonts read between two frames at most: a list that is scrolled through must not stop.
const AT_ONCE: usize = 6;
/// No font of its own: the letters HyperSpace comes with.
const USUAL: &str = "Usual letters";
/// How wide the choice of a weight is.
const WEIGHT: f32 = 84.0;
/// So many fonts that are only in the list are kept, before those the stack does not use are put away.
const MANY: usize = 80;

/// How letters that were asked for are drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawn {
    pub(crate) family: FontFamily,
    /// The font has no slanted, no bold letters: the ones it has are leaned over, drawn thicker.
    pub(crate) lean: bool,
    pub(crate) thicken: bool,
    /// It has signs where other fonts have letters.
    signs: bool,
}

impl Fonts {
    /// Whether a list to pick one from is open.
    pub(crate) fn is_listed(&self) -> bool {
        self.listed.is_some()
    }
}

impl Drawn {
    fn usual(pick: &Pick) -> Drawn {
        Drawn { family: FontFamily::Proportional, lean: pick.italic, thicken: pick.weight >= 600, signs: false }
    }
}

/// What can be drawn in now, and what was asked for and is not there yet.
#[derive(Clone, Default)]
struct Shelf {
    ready: Arc<BTreeMap<Pick, Drawn>>,
    asked: BTreeSet<Pick>,
}

fn shelf_id() -> egui::Id {
    egui::Id::unique("hyperspace-fonts")
}

/// How to draw the letters of `pick`. The first time it is asked for, the usual letters stand in for a frame.
pub(crate) fn drawn(ctx: &egui::Context, pick: &Pick) -> Drawn {
    if pick.family.is_empty() {
        return Drawn::usual(pick);
    }
    let found = ctx.data_mut(|d| {
        let shelf = d.get_temp_mut_or_default::<Shelf>(shelf_id());
        let found = shelf.ready.get(pick).cloned();
        if found.is_none() {
            shelf.asked.insert(pick.clone());
        }
        found
    });
    found.unwrap_or_else(|| {
        ctx.request_repaint();
        Drawn::usual(pick)
    })
}

/// The letters of `pick` for a box words are typed in.
pub(crate) fn font_id(ctx: &egui::Context, pick: &Pick, size: f32) -> FontId {
    FontId::new(size, drawn(ctx, pick).family)
}

/// The fonts egui was given, and the list and window about them.
#[derive(Default)]
pub(crate) struct Fonts {
    given: BTreeMap<Pick, (Option<Arc<FontData>>, Drawn)>,
    /// Given in the last frame: drawn in from the next.
    next: Option<Arc<BTreeMap<Pick, Drawn>>>,
    /// What is typed to find one, and the button whose list was open in the last frame.
    find: String,
    listed: Option<egui::Id>,
    /// The list has just been opened: its box takes the keys as soon as it shows.
    opening: bool,
    /// File > Fonts is open.
    pub(crate) open: bool,
}

/// The file of `pick` ready for egui; `None` when it is nowhere, or is no font egui can read.
fn read(file: &hs_format::StackFile, pick: &Pick, known: &BTreeMap<Pick, (Option<Arc<FontData>>, Drawn)>) -> Option<(FontData, Drawn)> {
    let source = fonts::find(file, pick)?;
    let face = source.face();
    let bytes: egui::epaint::text::Blob = match &source {
        // Its other weights may be in the same file.
        Source::Installed(..) if face.weights.0 < face.weights.1 => {
            let same = known.iter().find(|(p, (data, _))| p.family == pick.family && p.italic == pick.italic && data.is_some());
            match same.and_then(|(_, (data, _))| data.as_ref()) {
                Some(data) => Arc::clone(&data.font),
                None => Arc::new(source.bytes(file)?),
            }
        }
        _ => Arc::new(source.bytes(file)?),
    };
    skrifa::FontRef::from_index((*bytes).as_ref(), face.index).ok()?;
    let mut data = FontData::from_blob(bytes, face.index);
    let (low, high) = face.weights;
    if low < high {
        let coords = VariationCoords::new([(b"wght", f32::from(pick.weight.clamp(low, high)))]);
        data = data.tweak(FontTweak { coords, ..FontTweak::default() });
    }
    let signs = hs_format::font::widths(data.bytes(), face.index).is_none();
    let name = format!("{}|{}|{}", pick.family.to_lowercase(), pick.weight, pick.italic);
    let thicken = pick.weight >= 600 && high.saturating_add(100) < pick.weight;
    Some((data, Drawn { family: FontFamily::Name(name.into()), lean: pick.italic && !face.italic, thicken, signs }))
}

impl Fonts {
    /// Gives egui the fonts that were asked for since the last frame, as `file` or this computer has them. At the
    /// start of a frame.
    pub(crate) fn sync(&mut self, ctx: &egui::Context, file: &hs_format::StackFile) {
        let asked = ctx.data_mut(|d| {
            let shelf = d.get_temp_mut_or_default::<Shelf>(shelf_id());
            if let Some(ready) = self.next.take() {
                shelf.ready = ready;
            }
            std::mem::take(&mut shelf.asked)
        });
        let (mut any, mut new) = (false, false);
        for pick in asked.into_iter().filter(|p| !self.given.contains_key(p)).take(AT_ONCE).collect::<Vec<_>>() {
            let found = read(file, &pick, &self.given);
            let (data, how) = found.map_or_else(|| (None, Drawn::usual(&pick)), |(data, how)| (Some(Arc::new(data)), how));
            (any, new) = (true, new || data.is_some());
            self.given.insert(pick, (data, how));
        }
        if !any {
            return;
        }
        if new {
            self.give(ctx);
        }
        self.next = Some(Arc::new(self.given.iter().map(|(p, (_, how))| (p.clone(), how.clone())).collect()));
        ctx.request_repaint();
    }

    /// Whether every font that was asked for is there, or known to be nowhere.
    pub(crate) fn is_settled(&self, ctx: &egui::Context) -> bool {
        self.next.is_none() && ctx.data_mut(|d| d.get_temp_mut_or_default::<Shelf>(shelf_id()).asked.is_empty())
    }

    fn give(&self, ctx: &egui::Context) {
        let mut all = FontDefinitions::default();
        let usual = all.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
        for (data, how) in self.given.values() {
            if let (Some(data), FontFamily::Name(name)) = (data, &how.family) {
                all.font_data.insert(name.to_string(), Arc::clone(data));
                // What a font has no letter for is drawn in the usual ones.
                all.families.insert(how.family.clone(), std::iter::once(name.to_string()).chain(usual.iter().cloned()).collect());
            }
        }
        ctx.set_fonts(all);
    }
}

impl EditorApp {
    pub(crate) fn sync_fonts(&mut self, ctx: &egui::Context) {
        self.fonts.sync(ctx, &self.session.file);
    }

    /// Another stack: it may carry fonts of its own by the same names.
    pub(crate) fn fonts_of_another_stack(&mut self) {
        self.fonts.given.clear();
        self.fonts.next = Some(Arc::default());
    }

    /// The list is closed: fonts that were only looked at in it are put away.
    fn put_fonts_away(&mut self) {
        self.fonts.find.clear();
        if self.fonts.given.len() > MANY {
            let used = fonts::used(self.session.stack());
            self.fonts.given.retain(|p, _| used.contains_key(p));
            self.fonts.next = Some(Arc::default());
        }
    }

    /// The families there are, in the order the list has them: those of the stack, those used lately, then all.
    fn listed_families(&self, find: &str) -> Vec<Line> {
        let find = find.trim().to_lowercase();
        let installed = fonts::installed();
        let mut all: Vec<&str> = installed.iter().map(|i| i.face.family.as_str()).collect();
        let carried = fonts::carried(&self.session.file);
        all.extend(carried.iter().map(|(_, f)| f.family.as_str()));
        all.sort_by_key(|f| f.to_lowercase());
        all.dedup_by_key(|f| f.to_lowercase());
        if !find.is_empty() {
            // Those that begin with it first.
            let mut hits: Vec<&str> = all.into_iter().filter(|f| f.to_lowercase().contains(&find)).collect();
            hits.sort_by_key(|f| !f.to_lowercase().starts_with(&find));
            return hits.into_iter().map(|f| Line::Family(f.to_string())).collect();
        }
        let there = |name: &str| all.iter().find(|f| f.eq_ignore_ascii_case(name)).map(|f| (*f).to_string());
        let mut own: Vec<String> = fonts::used(self.session.stack()).into_keys().filter_map(|p| there(&p.family)).collect();
        own.extend(there(&self.session.stack().font));
        own.sort();
        own.dedup();
        let lately: Vec<String> = self.settings.fonts().iter().filter_map(|f| there(f)).filter(|f| !own.contains(f)).collect();
        let mut out = Vec::new();
        for (head, some) in [("In this stack", own), ("Used lately", lately)] {
            if !some.is_empty() {
                out.push(Line::Head(head));
                out.extend(some.into_iter().map(Line::Family));
            }
        }
        out.push(Line::Head("All fonts on this computer"));
        out.extend(all.into_iter().map(|f| Line::Family(f.to_string())));
        out
    }

    /// A button with the font `now`, which opens the list of all there are, each in its own letters. What was picked,
    /// if anything: `""` for `none`, the words for no font of its own.
    pub(crate) fn font_button(&mut self, ui: &mut Ui, now: &str, none: &str, width: f32) -> Option<String> {
        let button = egui::Button::new(if now.is_empty() { none } else { now }).truncate();
        let stays = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let menu = egui::containers::menu::MenuButton::from_button(button).config(stays);
        let room = vec2(width, ui.spacing().interact_size.y);
        let across = egui::Layout::top_down_justified(egui::Align::Min);
        let (r, inside) = ui.allocate_ui_with_layout(room, across, |ui| menu.ui(ui, |ui| self.font_list(ui, now, none))).inner;
        let (id, open) = (r.id, inside.is_some());
        r.on_hover_text("Which letters: any font on this computer. A finished program takes it along");
        if !open && self.fonts.listed == Some(id) {
            self.fonts.listed = None;
            self.put_fonts_away();
        } else if open {
            self.fonts.listed = Some(id);
        }
        let picked = inside.and_then(|i| i.inner);
        if let Some(name) = picked.as_ref().filter(|n| !n.is_empty()) {
            self.settings.used_font(name);
        }
        picked
    }

    /// The list, with a box to find one by its name.
    fn font_list(&mut self, ui: &mut Ui, now: &str, none: &str) -> Option<String> {
        let mut picked = None;
        ui.set_width(270.0);
        let r = ui.add(egui::TextEdit::singleline(&mut self.fonts.find).hint_text("Find a font").desired_width(f32::INFINITY));
        if self.fonts.listed.is_none() {
            // One may have been installed since the list was last open.
            fonts::look_again();
            self.fonts.opening = true;
        }
        // Not in the frame that only measures the list: what is not shown cannot keep the keys.
        if self.fonts.opening && !ui.is_sizing_pass() {
            self.fonts.opening = false;
            r.request_focus();
        }
        let find = self.fonts.find.trim().to_string();
        let lines = self.listed_families(&find);
        if r.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && let Some(Line::Family(first)) = lines.first()
        {
            picked = Some(first.clone());
        }
        if find.is_empty() && ui.selectable_label(now.is_empty(), none).clicked() {
            picked = Some(String::new());
        }
        if lines.is_empty() {
            ui.label(RichText::new("No font by that name on this computer.").color(self.palette.text_muted));
        }
        let height = 26.0;
        egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show_rows(ui, height, lines.len(), |ui, seen: Range<usize>| {
            for line in lines.get(seen).unwrap_or_default() {
                match line {
                    Line::Head(words) => {
                        let words = RichText::new(*words).small().color(self.palette.text_muted);
                        let across = vec2(ui.available_width(), height);
                        ui.allocate_ui_with_layout(across, egui::Layout::left_to_right(egui::Align::Max), |ui| {
                            ui.set_min_size(across);
                            ui.add_space(4.0);
                            ui.label(words);
                        });
                    }
                    Line::Family(name) => {
                        if self.family_line(ui, name, name.eq_ignore_ascii_case(now), height) {
                            picked = Some(name.clone());
                        }
                    }
                }
            }
        });
        if picked.is_some() {
            ui.close();
        }
        picked
    }

    /// One family of the list, written in itself; `true` when it is clicked.
    fn family_line(&self, ui: &mut Ui, name: &str, on: bool, height: f32) -> bool {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::MenuItem, true, on, name));
        if on || r.hovered() {
            ui.painter().rect_filled(rect, 3.0, if on { self.palette.selected } else { self.palette.hover });
        }
        let how = drawn(ui.ctx(), &Pick { family: name.into(), weight: REGULAR, italic: false });
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let mut at = rect.left_center() + vec2(6.0, 0.0);
        let usual = FontId::proportional(14.0);
        if how.signs {
            // Its name in its own signs could not be read.
            at.x = painter.text(at, egui::Align2::LEFT_CENTER, name, usual, self.palette.text).right() + 10.0;
            painter.text(at, egui::Align2::LEFT_CENTER, "abc", FontId::new(15.0, how.family), self.palette.text_muted);
        } else {
            painter.text(at, egui::Align2::LEFT_CENTER, name, FontId::new(15.0, how.family), self.palette.text);
        }
        r.clicked()
    }

    /// The weights the letters of `family` come in.
    fn weights_of(&self, family: &str) -> BTreeSet<u16> {
        if family.is_empty() {
            return [REGULAR, BOLD].into();
        }
        let (installed, carried) = (fonts::installed(), fonts::carried(&self.session.file));
        let faces = installed.iter().map(|i| &i.face).chain(carried.iter().map(|(_, f)| f)).filter(|f| f.family.eq_ignore_ascii_case(family));
        let mut out = BTreeSet::new();
        for f in faces {
            let (low, high) = f.weights;
            out.extend(if low == high { vec![low] } else { WEIGHTS.iter().map(|(w, _)| *w).filter(|w| (low..=high).contains(w)).collect() });
        }
        // One that has no bold letters gets thicker ones.
        if out.iter().all(|w| *w < 600) {
            out.insert(BOLD);
        }
        out
    }

    /// The row for a text's font: which, and how heavy.
    pub(crate) fn font_row(&mut self, ui: &mut Ui, s: &mut hs_doc::Style) {
        let whole = self.session.stack().font.clone();
        let none = if whole.is_empty() { USUAL.to_string() } else { format!("{whole}, the app's") };
        let show = |ui: &mut Ui| {
            let mut weights = self.weights_of(if s.font.is_empty() { &whole } else { &s.font });
            weights.insert(s.font_weight);
            egui::ComboBox::from_id_salt("weight").width(WEIGHT).truncate().selected_text(weight_name(s.font_weight)).show_ui(ui, |ui| {
                for w in weights {
                    ui.selectable_value(&mut s.font_weight, w, weight_name(w));
                }
            });
            // Laid out from the right: the name has the room that is left.
            let room = ui.available_width();
            if let Some(name) = self.font_button(ui, &s.font.clone(), &none, room) {
                s.font = name;
            }
        };
        row(ui, "Font", "Which letters, and how heavy: any font on this computer", |ui| crate::needs::beside(ui, show));
    }

    /// The font of all words that have none of their own: with nothing selected.
    pub(crate) fn app_font_row(&mut self, ui: &mut Ui) {
        let now = self.session.stack().font.clone();
        row(ui, "App font", "The font of all words in the app that have none of their own", |ui| {
            if let Some(name) = self.font_button(ui, &now, USUAL, ui.available_width())
                && name != now
            {
                self.run("stack.set", json!({"font": name}));
            }
        });
    }

    /// File > Fonts: what the stack uses, whether it is here, and what goes along.
    pub(crate) fn fonts_window(&mut self, ctx: &egui::Context) {
        if !self.fonts.open {
            return;
        }
        let families = fonts::families(&self.session.file);
        let mut open = true;
        let mut act: Option<(&'static str, serde_json::Value)> = None;
        egui::Window::new("Fonts").open(&mut open).collapsible(false).default_width(430.0).default_pos([560.0, 60.0]).show(ctx, |ui| {
            let muted = self.palette.text_muted;
            if families.is_empty() {
                ui.label("Every word is in HyperSpace's own letters. Pick a font under Text in the panel, or one for the whole app with nothing selected.");
            }
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for f in &families {
                    ui.push_id(&f.name, |ui| {
                        let letters = font_id(ui.ctx(), &Pick { family: f.name.clone(), weight: REGULAR, italic: false }, 18.0);
                        ui.label(RichText::new(&f.name).font(letters));
                        let things = if f.objects == 1 { "1 object".to_string() } else { format!("{} objects", f.objects) };
                        ui.label(RichText::new(if f.faces.is_empty() { "used by nothing".into() } else { format!("{} · {things}", f.faces.join(", ")) }).color(muted));
                        ui.horizontal(|ui| {
                            if !f.here {
                                ui.label(RichText::new("Not on this computer: its words are shown in the usual letters.").color(self.palette.action));
                            } else if f.carried > 0 {
                                ui.label(format!("In this stack, {}", size(f.carried)));
                                if ui.small_button("Take it out").on_hover_text("The stack finds it on the computer it is opened on, or shows the usual letters").clicked() {
                                    act = Some(("font.keep", json!({"family": f.name, "keep": false})));
                                }
                            } else {
                                ui.label("On this computer");
                                if ui.small_button("Keep it in the stack").on_hover_text("For whoever opens the stack itself without having the font. A finished program takes it along anyway").clicked() {
                                    act = Some(("font.keep", json!({"family": f.name})));
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Use instead");
                            if let Some(name) = self.font_button(ui, "", "Pick…", 60.0).filter(|n| !n.is_empty()) {
                                act = Some(("font.replace", json!({"family": f.name, "with": name})));
                            }
                        });
                        for said in licence(f) {
                            ui.add(egui::Label::new(RichText::new(&said).small().color(muted)).truncate()).on_hover_text(&said);
                        }
                        ui.separator();
                    });
                }
            });
            if !families.is_empty() {
                let words = "A finished program takes these fonts along, so that it looks the same everywhere. Whether a font may be given away is in its licence: that is for you to keep track of.";
                ui.label(RichText::new(words).small().color(muted));
            }
        });
        if let Some((cmd, p)) = act {
            self.run(cmd, p);
        }
        self.fonts.open = open;
    }
}

enum Line {
    Head(&'static str),
    Family(String),
}

/// Bytes as people say them.
pub(crate) fn size(bytes: usize) -> String {
    if bytes < 1 << 20 { format!("{} KB", bytes.div_ceil(1024)) } else { format!("{:.1} MB", bytes as f64 / f64::from(1 << 20)) }
}

/// What a font says about its use, in one line each.
pub(crate) fn licence(f: &fonts::Family) -> Vec<String> {
    let marked = f.restricted.then(|| "Its maker marks it as not to be put into other files.".to_string());
    let said = f.licence.split_whitespace().collect::<Vec<_>>().join(" ");
    marked.into_iter().chain((!said.is_empty()).then_some(said)).collect()
}

#[cfg(test)]
mod tests {
    use egui::FontFamily;
    use hs_doc::fonts::Pick;
    use serde_json::json;

    use super::{drawn, size};
    use crate::hand::Hand;

    fn family() -> Option<String> {
        let all = hs_engine::fonts::installed();
        ["Georgia", "Arial", "DejaVu Sans", "Liberation Sans"].into_iter().find(|f| all.iter().any(|i| i.face.family == *f)).map(str::to_string)
    }

    #[test]
    fn words_are_drawn_in_the_font_they_are_given() {
        let Some(family) = family() else { return };
        let mut h = Hand::new(hs_engine::Session::untitled());
        let id = h.run("widget.add", json!({"kind": "text", "text": "Welcome aboard", "x": 40, "y": 40, "width": 400, "height": 60, "style": {"font": family, "fontSize": 30}}))["id"].clone();
        h.rest(4);
        let pick = Pick { family: family.clone(), weight: 400, italic: false };
        let how = drawn(&h.ctx, &pick);
        assert!(matches!(&how.family, FontFamily::Name(_)) && !how.lean && !how.thicken, "{how:?}");
        // The width the check goes by is the width it is drawn with.
        let style = hs_doc::Style { font: family.clone(), font_size: 30.0, ..hs_doc::Style::default() };
        let told = hs_engine::fonts::letters(&h.app.session.file, &style).width("Welcome aboard", &style);
        let real = h
            .ctx
            .fonts_mut(|f| f.layout_no_wrap("Welcome aboard".into(), egui::FontId::new(30.0, how.family.clone()), egui::Color32::WHITE).size().x);
        assert!((f64::from(real) - told).abs() < 0.03 * told, "{told}, and really {real}");
        // Bold and slanted ones are other files of it.
        h.run("widget.set", json!({"id": id, "style": {"fontWeight": 700, "italic": true}}));
        h.rest(4);
        assert_ne!(drawn(&h.ctx, &Pick { weight: 700, italic: true, ..pick }).family, how.family);
        // One that is nowhere is drawn in the usual letters, and asked for once.
        h.run("widget.set", json!({"id": id, "style": {"font": "No Such Font", "italic": true}}));
        h.rest(4);
        let gone = drawn(&h.ctx, &Pick { family: "No Such Font".into(), weight: 700, italic: true });
        assert!(gone.family == FontFamily::Proportional && gone.lean && gone.thicken);
    }

    #[test]
    fn a_font_is_picked_from_the_list_by_typing() {
        let Some(family) = family() else { return };
        let mut h = Hand::new(hs_engine::Session::untitled());
        let id = h.run("widget.add", json!({"kind": "text", "text": "Hello", "x": 40, "y": 40, "width": 200, "height": 40}))["id"].as_u64().unwrap();
        h.run("widget.select", json!({"ids": [id]}));
        h.rest(3);
        h.press(super::USUAL);
        assert!(h.sees("All fonts on this computer"), "{:?}", h.panel());
        h.type_text(&family.to_lowercase());
        h.rest(3);
        h.key(egui::Key::Enter, egui::Modifiers::NONE);
        h.rest(3);
        assert_eq!(h.widget(id).style.font, family);
        assert_eq!(h.app.settings.fonts(), std::slice::from_ref(&family));
        // The whole app's, with nothing selected.
        h.run("widget.select", json!({"ids": []}));
        h.rest(2);
        assert!(h.sees("App font"));
        h.app.fonts.open = true;
        h.rest(3);
        assert!(h.sees("Keep it in the stack") && h.sees("On this computer"));
    }

    #[test]
    fn sizes_are_said_in_words() {
        assert_eq!((size(10), size(300 * 1024), size(3 << 20)), ("1 KB".to_string(), "300 KB".into(), "3.0 MB".into()));
    }
}
