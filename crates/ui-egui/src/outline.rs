//! Layers, under the list of cards: everything on the card shown, the front-most first, with what a
//! group holds and an object's effects folded under it. A click selects, a double-click renames, a
//! drag puts an object in front of another, behind it or into it; the eye hides it and the lock keeps
//! it in place.

use std::collections::BTreeSet;

use egui::{Color32, Painter, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use hs_doc::{Owner, Paint, Widget, WidgetId, WidgetKind};
use hs_engine::Mode;
use serde_json::{Value, json};

use crate::app::{EditorApp, Layer};
use crate::paint::color;
use crate::sections::{Title, line};

const ROW: f32 = 22.0;
const INDENT: f32 = 14.0;

#[derive(Default)]
pub(crate) struct Outline {
    /// The objects whose contents show.
    open: BTreeSet<WidgetId>,
    /// The selection the list was last brought in line with.
    followed: Vec<WidgetId>,
    /// An object being renamed, its new name, and whether its box has the keys yet.
    renaming: Option<(WidgetId, String, bool)>,
    /// The object the pointer is on, outlined on the card.
    pub(crate) pointed: Option<WidgetId>,
}

/// One line of the list.
struct Line {
    id: WidgetId,
    depth: usize,
    what: What,
}

enum What {
    Object {
        name: String,
        kind: WidgetKind,
        holds: bool,
        open: bool,
        visible: bool,
        locked: bool,
        component: bool,
        part: bool,
        /// A window, which shows while it is open.
        window: bool,
    },
    /// One of the object's effects, and its colour.
    Effect { words: String, colour: Option<Color32> },
}

/// Where a dragged object goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drop {
    Before,
    Behind,
    Into,
}

/// The effects of `w`, the front-most first: what is more than a plain fill.
fn effects(w: &Widget) -> Vec<(String, Option<Color32>)> {
    let numbered = |what: &str, i: usize, n: usize| if n > 1 { format!("{what} {}", i + 1) } else { what.to_string() };
    let s = &w.style;
    let mut out = Vec::new();
    if s.opacity < 1.0 {
        out.push((format!("Opacity {:.0} %", s.opacity * 100.0), None));
    }
    if !s.spans.is_empty() {
        out.push(("Styled letters".into(), s.spans.iter().find_map(|run| run.color).map(color)));
    }
    let strokes = s.stroke_layers();
    out.extend(strokes.iter().enumerate().rev().map(|(i, l)| (numbered("Outline", i, strokes.len()), Some(color(l.color)))));
    let fills = s.fill_layers();
    let n = fills.len();
    out.extend(fills.iter().enumerate().rev().filter_map(|(i, f)| match f {
        Paint::Linear(g) => Some((numbered("Gradient", i, n), g.stops.first().map(|s| color(s.color)))),
        Paint::Solid(c) => (n > 1).then(|| (numbered("Fill", i, n), Some(color(*c)))),
    }));
    out.extend(s.shadows.iter().enumerate().rev().map(|(i, l)| (numbered("Shadow", i, s.shadows.len()), Some(color(l.color)))));
    out
}

/// The lines for `list`, the front-most first.
fn lines(list: &[Widget], depth: usize, open: &BTreeSet<WidgetId>, out: &mut Vec<Line>) {
    for w in list.iter().rev() {
        let effects = effects(w);
        let holds = !w.children.is_empty() || !effects.is_empty();
        let is_open = holds && open.contains(&w.id);
        out.push(Line {
            id: w.id,
            depth,
            what: What::Object {
                name: w.name.clone(),
                kind: w.kind,
                holds,
                open: is_open,
                visible: w.shows(),
                locked: w.locked,
                component: w.instance_of.is_some(),
                part: w.master.is_some(),
                window: depth == 0 && w.is_window(),
            },
        });
        if is_open {
            out.extend(effects.into_iter().map(|(words, colour)| Line { id: w.id, depth: depth + 1, what: What::Effect { words, colour } }));
            lines(&w.children, depth + 1, open, out);
        }
    }
}

/// An eye, with a line through it when `closed`.
fn eye(p: &Painter, at: Pos2, ink: Color32, closed: bool) {
    let s = Stroke::new(1.2, ink);
    p.add(egui::Shape::ellipse_stroke(at, vec2(6.0, 3.8), s));
    p.circle_filled(at, 1.8, ink);
    if closed {
        p.line_segment([at + vec2(-5.0, 5.0), at + vec2(5.0, -5.0)], Stroke::new(1.6, ink));
    }
}

/// A padlock, its bow lifted when `open`.
fn lock(p: &Painter, at: Pos2, ink: Color32, open: bool) {
    let body = Rect::from_center_size(at + vec2(0.0, 2.0), vec2(9.0, 6.5));
    if open {
        p.rect_stroke(body, 1.0, Stroke::new(1.2, ink), StrokeKind::Inside)
    } else {
        p.rect_filled(body, 1.0, ink)
    };
    let (left, right, top) = (at.x - 2.8, at.x + 2.8, at.y - if open { 6.0 } else { 4.5 });
    let foot = if open { top + 3.0 } else { body.top() };
    p.line(
        vec![pos2(left, body.top()), pos2(left, top + 1.0), pos2(left + 1.5, top), pos2(right - 1.5, top), pos2(right, top + 1.0), pos2(right, foot)],
        Stroke::new(1.2, ink),
    );
}

impl EditorApp {
    /// How the list opens and folds, at the bottom of the panel with the cards.
    pub(crate) fn outline_panel(&mut self, ui: &mut Ui) {
        self.outline.pointed = None;
        let open = self.settings.is_open("layers", true);
        let panel = if open {
            egui::Panel::bottom("layers").resizable(true).default_size(270.0).min_size(90.0)
        } else {
            egui::Panel::bottom("layers folded").resizable(false).exact_size(34.0)
        };
        panel.show(ui, |ui| {
            let n = self.stack_layer().map_or(0, |o| self.session.stack().widgets(o).map_or(0, Vec::len));
            let summary = if n == 1 { "1 object".to_string() } else { format!("{n} objects") };
            let title = Title { text: "Layers", summary: &summary, open: Some(open), dim: false, room: 0.0, colour: None };
            let r = title.show(ui, &self.palette);
            if r.on_hover_text("What is on the card, the front-most first").clicked() {
                self.settings.set_open("layers", !open);
            }
            if open {
                self.outline_rows(ui);
            }
        });
    }

    /// The card, or its background while that is worked on.
    fn stack_layer(&self) -> Option<Owner> {
        let card = self.session.stack().card(self.session.current)?;
        Some(if self.layer == Layer::Background { Owner::Background(card.background) } else { Owner::Card(card.id) })
    }

    fn outline_rows(&mut self, ui: &mut Ui) {
        let Some(owner) = self.stack_layer() else { return };
        let stack = self.session.stack();
        let selected = self.session.selection.clone();
        // What is selected shows, however deep it is.
        let moved = selected != self.outline.followed;
        if moved {
            for id in &selected {
                let path = stack.widget_path(owner, *id).unwrap_or_default();
                self.outline.open.extend(path.iter().filter(|p| *p != id));
            }
            self.outline.followed.clone_from(&selected);
        }
        let mut rows = Vec::new();
        lines(stack.widgets(owner).map_or(&[], Vec::as_slice), 0, &self.outline.open, &mut rows);
        let other = self.other_layer();
        let quiet = self.session.mode == Mode::Browse;
        let mut dropped = None;
        egui::ScrollArea::vertical().id_salt("layers").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            if rows.is_empty() {
                ui.label(egui::RichText::new("Nothing on it yet.").color(self.palette.text_muted));
            }
            ui.add_enabled_ui(!quiet, |ui| {
                for row in &rows {
                    let r = self.outline_row(ui, row, selected.contains(&row.id));
                    if moved && selected.first() == Some(&row.id) && matches!(row.what, What::Object { .. }) {
                        r.scroll_to_me(None);
                    }
                    if matches!(row.what, What::Object { .. })
                        && let Some(d) = self.dropped_on(ui, &r, row.id)
                    {
                        dropped = Some(d);
                    }
                }
            });
            if let Some((layer, words)) = other {
                ui.add_space(4.0);
                let text = egui::RichText::new(words).color(self.palette.text_muted);
                if ui.add(egui::Button::new(text).frame(false).truncate()).on_hover_text("Work on it").clicked() {
                    self.layer = layer;
                    self.run("widget.select", json!({"ids": []}));
                }
            }
        });
        if let Some(params) = dropped {
            // What it went into opens, to show it there.
            let into = params["parent"].as_u64().map(WidgetId);
            if self.run("widget.reparent", params).is_some() {
                self.outline.open.extend(into);
            }
        }
    }

    /// The layer not being worked on, and what is there.
    fn other_layer(&self) -> Option<(Layer, String)> {
        let stack = self.session.stack();
        let card = stack.card(self.session.current)?;
        if self.layer == Layer::Background {
            return Some((Layer::Card, format!("The card: {} on it", card.widgets.len())));
        }
        let b = stack.background(card.background).filter(|b| !b.widgets.is_empty())?;
        Some((Layer::Background, format!("Behind it, {}: {} on it", b.name, b.widgets.len())))
    }

    fn outline_row(&mut self, ui: &mut Ui, row: &Line, selected: bool) -> Response {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click_and_drag());
        let p = self.palette;
        if selected {
            ui.painter().rect_filled(rect, 3.0, p.selected);
        } else if r.hovered() {
            ui.painter().rect_filled(rect, 3.0, p.hover);
        }
        if r.has_focus() {
            ui.painter().rect_stroke(rect, 3.0, Stroke::new(1.0, p.focus), StrokeKind::Inside);
        }
        if r.hovered() {
            self.outline.pointed = Some(row.id);
        }
        let left = rect.left() + 4.0 + INDENT * row.depth as f32;
        match &row.what {
            What::Effect { words, colour } => {
                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, words));
                let swatch = Rect::from_center_size(pos2(left + 20.0, rect.center().y), Vec2::splat(9.0));
                if let Some(c) = colour {
                    ui.painter().rect_filled(swatch, 2.0, c.to_opaque());
                }
                ui.painter().rect_stroke(swatch, 2.0, Stroke::new(1.0, p.border), StrokeKind::Outside);
                line(ui, words, rect.with_min_x(left + 32.0), false, p.text_muted);
                if r.clicked() {
                    self.pick_row(ui, row.id);
                    // Where it is changed.
                    self.settings.set_open("look", true);
                }
                r.on_hover_text("Change it under Look")
            }
            What::Object { .. } => {
                self.object_row(ui, row, rect, left, &r);
                r
            }
        }
    }

    /// An object's line: a fold when there is something in it, its kind, its name, the eye and the
    /// lock.
    fn object_row(&mut self, ui: &mut Ui, row: &Line, rect: Rect, left: f32, r: &Response) {
        let What::Object { name, kind, holds, open, visible, locked, component, part, window } = &row.what else { return };
        let p = self.palette;
        let id = row.id;
        r.widget_info(|| WidgetInfo::selected(Role::TreeItem, true, self.session.selection.contains(&id), name));
        #[cfg(test)]
        self.lights.buttons.push((format!("layer {}", id.0), rect));
        let ink = match (*visible || *window, *component) {
            (false, _) => p.text_muted.gamma_multiply(0.7),
            (_, true) => crate::components_ui::COMPONENT,
            _ => p.text,
        };
        if *holds {
            let at = Rect::from_center_size(pos2(left + 5.0, rect.center().y), vec2(14.0, ROW));
            let fold = ui.interact(at, r.id.with("fold"), Sense::click());
            fold.widget_info(|| WidgetInfo::selected(Role::DisclosureTriangle, true, *open, format!("What is in {name}")));
            #[cfg(test)]
            self.lights.buttons.push((format!("fold {}", id.0), at));
            let arrow = fold.clone().with_new_rect(Rect::from_center_size(at.center(), Vec2::splat(8.0)));
            egui::collapsing_header::paint_default_icon(ui, if *open { 1.0 } else { 0.0 }, &arrow);
            if fold.clicked() && !self.outline.open.remove(&id) {
                self.outline.open.insert(id);
            }
        }
        let sign = Rect::from_center_size(pos2(left + 21.0, rect.center().y), Vec2::splat(12.0));
        if *window {
            crate::windows_ui::icon(ui.painter(), sign, ink);
        } else {
            crate::tools::kind_icon(ui.painter(), sign, *kind, ink);
        }
        // The eye and the lock show where they say something, and on the line the pointer is on.
        let here = ui.rect_contains_pointer(rect);
        let mut right = rect.right() - 10.0;
        for (what, shows) in [("lock", here || *locked), ("eye", here || !*visible)] {
            if !shows {
                right -= 18.0;
                continue;
            }
            let at = Rect::from_center_size(pos2(right, rect.center().y), vec2(17.0, ROW));
            let b = ui.interact(at, r.id.with(what), if self.designing() { Sense::click() } else { Sense::hover() });
            #[cfg(test)]
            self.lights.buttons.push((format!("{what} {}", id.0), at));
            let ink = if b.hovered() { p.text } else { p.text_muted };
            let (hint, change) = if what == "eye" && *window {
                eye(ui.painter(), at.center(), ink, !*visible);
                (if *visible { "Put it away again" } else { "Show it, to work on it" }, json!({"window": id.0}))
            } else if what == "eye" {
                eye(ui.painter(), at.center(), ink, !*visible);
                (if *visible { "Hide it when the card opens" } else { "Show it when the card opens" }, json!({"id": id.0, "visible": !*visible}))
            } else {
                lock(ui.painter(), at.center(), ink, !*locked);
                (if *locked { "Let it be moved again" } else { "Keep it where it is" }, json!({"id": id.0, "locked": !*locked}))
            };
            b.widget_info(|| WidgetInfo::selected(Role::Button, true, if what == "eye" { *visible } else { *locked }, format!("{hint}: {name}")));
            if b.on_hover_text(hint).clicked() {
                match (what == "eye" && *window, *visible) {
                    (true, true) => self.put_away(id),
                    (true, false) => drop(self.run("window.open", change)),
                    _ => drop(self.run("widget.set", change)),
                }
            }
            right -= 18.0;
        }
        let words = Rect::from_min_max(pos2(left + 32.0, rect.top()), pos2(right + 8.0, rect.bottom()));
        if self.outline.renaming.as_ref().is_some_and(|(of, ..)| *of == id) {
            return self.rename_row(ui, words);
        }
        line(ui, name, words, false, ink);
        if r.double_clicked() && self.designing() {
            self.outline.renaming = Some((id, name.clone(), false));
        } else if r.clicked() {
            self.pick_row(ui, id);
        }
        if self.designing() {
            if !part {
                r.dnd_set_drag_payload(id);
            }
            if r.secondary_clicked() && !self.session.selection.contains(&id) {
                self.run("widget.select", json!({"ids": [id.0]}));
            }
            crate::watches::lasting_menu(r, |ui| self.widget_menu(ui));
        }
    }

    /// Selects `id`; with Ctrl or Shift, adds it to the selection or takes it out.
    fn pick_row(&mut self, ui: &Ui, id: WidgetId) {
        let more = ui.input(|i| i.modifiers.command || i.modifiers.shift);
        let mut ids: Vec<u64> = if more { self.session.selection.iter().map(|w| w.0).collect() } else { Vec::new() };
        match ids.iter().position(|w| *w == id.0) {
            Some(at) => drop(ids.remove(at)),
            None => ids.push(id.0),
        }
        self.run("widget.select", json!({"ids": ids}));
        // Already in sight: the list does not move under the pointer.
        self.outline.followed.clone_from(&self.session.selection);
    }

    fn rename_row(&mut self, ui: &mut Ui, rect: Rect) {
        let Some((id, text, ready)) = &mut self.outline.renaming else { return };
        let r = ui.put(rect, egui::TextEdit::singleline(text).margin(Vec2::new(2.0, 2.0)));
        if !*ready {
            *ready = true;
            r.request_focus();
            return;
        }
        if r.lost_focus() {
            let (id, name) = (*id, text.trim().to_string());
            let kept = crate::words::left(&r) && !name.is_empty();
            self.outline.renaming = None;
            if kept {
                self.run("widget.set", json!({"id": id.0, "name": name}));
            }
        }
    }

    /// Shows where an object dragged over the line of `on` would go, and says so when it is let go
    /// there: the change to make.
    fn dropped_on(&self, ui: &Ui, r: &Response, on: WidgetId) -> Option<Value> {
        let moving = *egui::DragAndDrop::payload::<WidgetId>(ui.ctx())?;
        let at = ui.input(|i| i.pointer.latest_pos()).filter(|at| r.rect.contains(*at))?;
        let (parent, index, drop) = self.destination(moving, on, (at.y - r.rect.top()) / r.rect.height())?;
        let accent = Stroke::new(2.0, self.palette.accent);
        match drop {
            Drop::Before => ui.painter().hline(r.rect.x_range(), r.rect.top(), accent),
            Drop::Behind => ui.painter().hline(r.rect.x_range(), r.rect.bottom(), accent),
            Drop::Into => ui.painter().rect_stroke(r.rect, 3.0, accent, StrokeKind::Inside),
        };
        r.dnd_release_payload::<WidgetId>()?;
        Some(json!({"id": moving.0, "parent": parent.map(|p| p.0), "index": index}))
    }

    /// Where `moving` goes when it is let go `down` the line of `on` (0 at its top, 1 at its bottom):
    /// the object it is then in, its place there from the back, and which that is of `on`.
    fn destination(&self, moving: WidgetId, on: WidgetId, down: f32) -> Option<(Option<WidgetId>, usize, Drop)> {
        let stack = self.session.stack();
        let (_, mover) = stack.find_widget(moving)?;
        if mover.find(on).is_some() {
            return None;
        }
        let owner = self.stack_layer()?;
        let (_, target) = stack.find_widget(on)?;
        let takes = target.kind.is_container() && target.instance_of.is_none() && (target.master.is_none() || target.slot);
        if takes && (0.3..=0.7).contains(&down) {
            return Some((Some(on), target.children.iter().filter(|c| c.id != moving).count(), Drop::Into));
        }
        let path = stack.widget_path(owner, on)?;
        let parent = path.len().checked_sub(2).map(|i| path[i]);
        let beside = match parent {
            // The parts of a component's copy are the component's.
            Some(p) if stack.find_widget(p).is_some_and(|(_, w)| w.instance_of.is_some() || (w.master.is_some() && !w.slot)) => return None,
            Some(p) => &stack.find_widget(p)?.1.children,
            None => stack.widgets(owner)?,
        };
        let at = beside.iter().filter(|w| w.id != moving).position(|w| w.id == on)?;
        // The list has the front-most first, the stack the back-most.
        Some(if down < 0.5 { (parent, at + 1, Drop::Before) } else { (parent, at, Drop::Behind) })
    }
}

#[cfg(test)]
mod tests {
    use egui::{Key, Modifiers, vec2};
    use hs_doc::WidgetId;
    use hs_engine::Session;
    use serde_json::json;

    use crate::hand::Hand;

    fn at(h: &Hand, what: &str) -> egui::Rect {
        h.app.lights.buttons.iter().rfind(|(n, _)| n == what).unwrap_or_else(|| panic!("no {what}")).1
    }

    /// The names in the list, from the top.
    fn listed(h: &Hand) -> Vec<String> {
        let title = h.texts().into_iter().find(|(t, r)| t == "Layers" && r.right() < 200.0).unwrap().1;
        let mut all: Vec<_> =
            h.texts().into_iter().filter(|(_, r)| r.top() > title.bottom() && r.right() < 200.0 && r.bottom() < h.size.y - 26.0).collect();
        all.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        all.into_iter().map(|(t, _)| t).collect()
    }

    fn card() -> (Hand, u64, u64, u64) {
        let mut s = Session::untitled();
        let mut add = |name: &str, y: f64| {
            s.execute("widget.add", &json!({"kind": "rectangle", "name": name, "x": 300, "y": y, "width": 100, "height": 50})).unwrap()["id"]
                .as_u64()
                .unwrap()
        };
        let (a, b, c) = (add("Back", 40.0), add("Middle", 140.0), add("Front", 240.0));
        s.selection.clear();
        (Hand::new(s), a, b, c)
    }

    fn click(h: &mut Hand, what: &str, times: usize) {
        let r = at(h, what);
        // Not where the eye and the lock are.
        let pos = if what.starts_with("layer") { r.left_center() + vec2(60.0, 0.0) } else { r.center() };
        h.click_at(pos, times);
        h.rest(2);
    }

    #[test]
    fn the_front_most_comes_first_and_effects_and_parts_are_under_their_object() {
        let (mut h, a, b, c) = card();
        assert_eq!(listed(&h), ["Front", "Middle", "Back"]);
        h.run("widget.set", json!({"id": c, "style": {"stroke": "#000000", "opacity": 0.5, "shadows": [{"color": "#00000066", "x": 0, "y": 4, "blur": 8, "spread": 0}]}}));
        click(&mut h, &format!("fold {c}"), 1);
        assert_eq!(listed(&h), ["Front", "Opacity 50 %", "Outline", "Shadow", "Middle", "Back"]);
        // An effect leads to where it is changed.
        h.app.settings.set_open("look", false);
        h.press_any("Shadow");
        assert!(h.app.session.selection == [WidgetId(c)] && !h.in_panel("Outline").is_empty(), "{:?}", h.panel());
        // A group folds what is in it, and opens for a part that is selected on the card.
        h.run("widget.group", json!({"ids": [a, b]}));
        assert_eq!(listed(&h).last().unwrap(), "Group");
        h.run("widget.select", json!({"ids": [a]}));
        assert_eq!(listed(&h)[4..], ["Group", "Middle", "Back"]);
    }

    #[test]
    fn it_selects_renames_hides_and_locks() {
        let (mut h, a, b, _) = card();
        click(&mut h, &format!("layer {b}"), 1);
        assert_eq!(h.app.session.selection, [WidgetId(b)]);
        click(&mut h, &format!("layer {a}"), 2);
        h.key(Key::A, Modifiers::COMMAND);
        h.type_text("Wall");
        h.key(Key::Enter, Modifiers::NONE);
        h.rest(2);
        assert_eq!(h.widget(a).name, "Wall");
        // The eye and the lock show on the line the pointer is on.
        for (what, hidden, locked) in [("eye", true, false), ("lock", true, true), ("eye", false, true), ("lock", false, false)] {
            click(&mut h, &format!("{what} {a}"), 1);
            let w = h.widget(a);
            assert_eq!((!w.visible, w.locked), (hidden, locked), "{what}");
        }
    }

    #[test]
    fn a_drag_changes_what_is_in_front_and_puts_things_into_groups() {
        let (mut h, a, b, c) = card();
        let order = |h: &Hand| h.app.session.stack().cards[0].widgets.iter().map(|w| w.id.0).collect::<Vec<_>>();
        let line = |h: &Hand, id: u64, down: f32| {
            let r = at(h, &format!("layer {id}"));
            r.left_top() + vec2(60.0, r.height() * down)
        };
        // The back-most in front of all, and then between the others.
        let (from, to) = (line(&h, a, 0.5), line(&h, c, 0.1));
        h.drag(from, to);
        assert_eq!(order(&h), [b, c, a]);
        let (from, to) = (line(&h, a, 0.5), line(&h, c, 0.9));
        h.drag(from, to);
        assert_eq!(order(&h), [b, a, c]);
        // Into a frame, where it stays in its place on the card, and out again.
        let frame =
            h.run("widget.add", json!({"kind": "frame", "name": "Box", "x": 280, "y": 20, "width": 300, "height": 300}))["id"].as_u64().unwrap();
        h.run("widget.select", json!({"ids": []}));
        let was = h.widget(a).frame;
        let (from, to) = (line(&h, a, 0.5), line(&h, frame, 0.5));
        h.drag(from, to);
        assert_eq!(h.widget(frame).children.iter().map(|w| w.id.0).collect::<Vec<_>>(), [a]);
        assert_eq!(h.widget(a).frame, was - hs_geom::Vec2::new(280.0, 20.0));
        let (from, to) = (line(&h, a, 0.5), line(&h, b, 0.9));
        h.drag(from, to);
        assert_eq!((order(&h), h.widget(a).frame), (vec![a, b, c, frame], was));
        // Nothing goes into itself.
        let (from, to) = (line(&h, frame, 0.5), line(&h, frame, 0.1));
        h.drag(from, to);
        assert_eq!(order(&h), [a, b, c, frame]);
    }
}
