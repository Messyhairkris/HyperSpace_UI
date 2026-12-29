//! The sheet a card is planned on: boxes for what is not made yet, notes, links and pictures, drawn, moved and
//! made bigger on the card or beside it. What is written on them is written in the panel (crate::plan_ui).

use egui::{Align2, Color32, FontId, Key, Pos2, Rect as ERect, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use hs_doc::{CardId, Item, Sketched, Thing};
use hs_engine::cmd::sheet::usual_size;
use hs_geom::{Point, Rect};
use hs_layout::CardLayout;
use serde_json::json;

use crate::app::EditorApp;
use crate::band::{PAPER, PENCIL, WRITING};
use crate::paint::View;
use crate::tools::Tool;

const NOTE: Color32 = Color32::from_rgb(0xFF, 0xF4, 0xC9);
const NOTE_EDGE: Color32 = Color32::from_rgb(0xD9, 0xC4, 0x73);
/// How close (screen pixels) the pointer must be to a corner to pull it.
const REACH: f32 = 8.0;
/// Below this many units both ways a drag counts as a click.
const CLICK: f64 = 4.0;
/// The smallest side a pull leaves.
const LEAST: f64 = 12.0;

/// What a press on the plan does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PlanTool {
    /// Pick, move and pull (the default).
    #[default]
    Pick,
    Put(Sketched),
    /// On the map: from one card to another.
    Arrow,
}

/// What is being dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Grip {
    Draw(Sketched),
    Move,
    /// A corner: whether it is on the right, and at the bottom.
    Pull(bool, bool),
    /// A card on the map, or an arrow from it.
    Card(CardId),
    Arrow(CardId),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Held {
    pub grip: Grip,
    pub from: Point,
    pub to: Point,
}

impl Held {
    pub(crate) fn by(&self) -> hs_geom::Vec2 {
        self.to - self.from
    }

    /// Where something at `f` is now.
    fn moved(&self, f: Rect) -> Rect {
        let d = self.by();
        let round = |r: Rect| Rect::new(r.x0.round(), r.y0.round(), r.x1.round(), r.y1.round());
        round(match self.grip {
            Grip::Move => f + d,
            Grip::Pull(right, bottom) => {
                let (mut x0, mut y0, mut x1, mut y1) = (f.x0, f.y0, f.x1, f.y1);
                if right {
                    x1 = (x1 + d.x).max(x0 + LEAST)
                } else {
                    x0 = (x0 + d.x).min(x1 - LEAST)
                }
                if bottom {
                    y1 = (y1 + d.y).max(y0 + LEAST)
                } else {
                    y0 = (y0 + d.y).min(y1 - LEAST)
                }
                Rect::new(x0, y0, x1, y1)
            }
            _ => f,
        })
    }
}

#[derive(Default)]
pub(crate) struct Sheet {
    pub tool: PlanTool,
    /// The item being worked on.
    pub picked: Option<(CardId, u32)>,
    /// The map of all cards instead of one card's sheet (crate::map_ui).
    pub map: bool,
    pub held: Option<Held>,
    /// The ways of the arrows on the map, kept while the cards stay where they are.
    pub ways: Option<crate::map_ui::Drawn>,
    /// The panel's first box takes the keys: something was just drawn.
    pub keys: bool,
}

/// What the panel remembers a text by while it is typed.
pub(crate) fn text_key(card: CardId, n: u32, field: &str) -> egui::Id {
    egui::Id::unique(("sheet", card, n, field))
}

/// The keys of the plan's tools.
pub(crate) const TOOLS: [(Sketched, Key, &str); 4] =
    [(Sketched::Box, Key::B, "B"), (Sketched::Note, Key::N, "N"), (Sketched::Link, Key::L, "L"), (Sketched::Picture, Key::K, "K")];

/// What kinds of thing are called.
pub(crate) fn kind_name(what: Sketched) -> &'static str {
    match what {
        Sketched::Box => "Box",
        Sketched::Note => "Note",
        Sketched::Link => "Link",
        Sketched::Picture => "Picture",
    }
}

/// What an item is called in a list.
pub(crate) fn title(i: &Item) -> String {
    let first = |t: &str| t.lines().next().unwrap_or_default().trim().to_string();
    let name = match i.what {
        Sketched::Box => first(&i.name),
        Sketched::Note => first(&i.text),
        Sketched::Link if i.text.is_empty() => site(&i.address).to_string(),
        Sketched::Picture if i.text.is_empty() => i.media.clone(),
        Sketched::Link | Sketched::Picture => first(&i.text),
    };
    if name.is_empty() { format!("{} {}", kind_name(i.what), i.n) } else { name }
}

/// The site of a web address: `example.com`.
fn site(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

impl EditorApp {
    /// The item being worked on, when it is on the sheet that is shown.
    pub(crate) fn picked_item(&self) -> Option<&Item> {
        let (card, n) = self.sheet.picked.filter(|(c, _)| *c == self.session.current)?;
        self.session.stack().card(card)?.plan.item(n)
    }

    /// Works on item `n` of this card's sheet, or on none.
    pub(crate) fn pick_item(&mut self, n: Option<u32>) {
        self.sheet.picked = n.map(|n| (self.session.current, n));
        if n.is_some() && !self.session.selection.is_empty() {
            self.run("widget.select", json!({"ids": []}));
        }
    }

    /// Goes to the map of all cards, or back to the sheet of the one shown.
    pub(crate) fn show_map(&mut self, map: bool) {
        self.sheet.map = map;
        self.sheet.held = None;
        self.sheet.tool = PlanTool::Pick;
        self.view_request = Some(if map { crate::viewport::ViewRequest::FitAll } else { crate::viewport::ViewRequest::FitCard });
    }

    /// The keys of the plan; whether one was taken.
    pub(crate) fn plan_keys(&mut self, ctx: &egui::Context, esc: bool, del: bool, step: hs_geom::Vec2) -> bool {
        let pressed = |k: Key| ctx.input(|i| i.modifiers.is_none() && i.key_pressed(k));
        if let Some((what, ..)) = TOOLS.into_iter().find(|(_, k, _)| !self.sheet.map && pressed(*k)) {
            (self.sheet.tool, self.tool) = (PlanTool::Put(what), Tool::Select);
            return true;
        }
        if pressed(Key::M) {
            self.show_map(!self.sheet.map);
            return true;
        }
        if self.sheet.map && pressed(Key::A) {
            (self.sheet.tool, self.tool) = (PlanTool::Arrow, Tool::Select);
            return true;
        }
        if pressed(Key::V) || pressed(Key::H) {
            self.sheet.tool = PlanTool::Pick;
            return false;
        }
        if esc {
            // A step at a time, as in the design.
            let busy =
                self.sheet.held.take().is_some() || std::mem::take(&mut self.sheet.tool) != PlanTool::Pick || self.sheet.picked.take().is_some();
            return busy;
        }
        let Some(item) = self.picked_item().filter(|_| !self.sheet.map).cloned() else { return false };
        if del {
            self.run("plan.erase", json!({"items": [item.n]}));
            self.sheet.picked = None;
        } else if step != hs_geom::Vec2::ZERO {
            self.run("plan.change", json!({"item": item.n, "x": item.frame.x0 + step.x, "y": item.frame.y0 + step.y}));
        } else if ctx.input(|i| i.key_pressed(Key::Enter)) {
            self.sheet.keys = true;
        } else {
            return false;
        }
        true
    }

    /// The corner of the item being worked on that is under `pos`.
    fn corner_at(&self, view: View, pos: Pos2) -> Option<Grip> {
        let r = view.rect(self.picked_item()?.frame);
        [(false, false), (true, false), (false, true), (true, true)]
            .into_iter()
            .find(|(right, bottom)| corner(r, *right, *bottom).distance(pos) <= REACH)
            .map(|(right, bottom)| Grip::Pull(right, bottom))
    }

    /// Drawing, moving and pulling what is on the sheet; what is on the card is picked as before.
    pub(crate) fn sheet_interaction(&mut self, ui: &Ui, response: &egui::Response, view: View, layout: &CardLayout) {
        let origin = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos());
        let here = response.interact_pointer_pos().or(origin).map(|p| view.card_point(p));
        let on_item = |app: &EditorApp, p: Option<Pos2>| {
            let card = app.session.stack().card(app.session.current)?;
            card.plan.item_at(view.card_point(p?)).map(|i| i.n)
        };
        if let PlanTool::Put(what) = self.sheet.tool {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            // Where it is pressed; once it is let go, only what is held still knows where that was.
            let Some(from) = origin.map(|p| view.card_point(p)) else { return };
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.sheet.held = Some(Held { grip: Grip::Draw(what), from, to: from });
            }
            if let (Some(h), Some(to)) = (&mut self.sheet.held, here) {
                h.to = to;
            }
            if response.drag_stopped() || response.clicked() {
                let (a, b) = self.sheet.held.take().map_or((from, from), |h| (h.from, h.to));
                self.put(what, a, b);
            }
            return;
        }
        if response.drag_started_by(egui::PointerButton::Primary) {
            let grip = origin.and_then(|p| self.corner_at(view, p)).or_else(|| {
                let n = on_item(self, origin)?;
                self.pick_item(Some(n));
                Some(Grip::Move)
            });
            self.sheet.held = grip.zip(origin).map(|(grip, p)| Held { grip, from: view.card_point(p), to: view.card_point(p) });
        }
        if let (Some(h), Some(to)) = (&mut self.sheet.held, here) {
            h.to = to;
            if response.drag_stopped() {
                let held = self.sheet.held.take();
                if let Some((h, i)) = held.zip(self.picked_item().cloned()) {
                    let f = h.moved(i.frame);
                    if f != i.frame {
                        self.run("plan.change", json!({"item": i.n, "x": f.x0, "y": f.y0, "width": f.width(), "height": f.height()}));
                    }
                }
            }
            return;
        }
        if response.clicked() || response.double_clicked() {
            if let Some(n) = on_item(self, origin) {
                self.pick_item(Some(n));
                self.sheet.keys |= response.double_clicked();
                return;
            }
            self.sheet.picked = None;
        }
        self.pick_interaction(ui, response, view, layout);
    }

    /// Puts something new on the sheet, from corner to corner or, for a click, as big as it usually is; and
    /// asks at once what it is.
    fn put(&mut self, what: Sketched, a: Point, b: Point) {
        let drawn = Rect::from_points(a, b);
        let size = if drawn.width() < CLICK && drawn.height() < CLICK { usual_size(what) } else { drawn.size() };
        let p = json!({"what": what, "x": drawn.x0.round(), "y": drawn.y0.round(), "width": size.width.round(), "height": size.height.round()});
        if let Some(n) = self.run("plan.draw", p).and_then(|r| r["item"].as_u64()).and_then(|n| u32::try_from(n).ok()) {
            self.pick_item(Some(n));
            self.sheet.keys = true;
        }
        // What is drawn wants words; the next one is a key away.
        self.sheet.tool = PlanTool::Pick;
    }

    /// Everything on the sheet, with what is being typed about it.
    pub(crate) fn paint_sheet(&self, painter: &egui::Painter, view: View) {
        let current = self.session.current;
        let Some(card) = self.session.stack().card(current) else { return };
        let picked = self.picked_item().map(|i| i.n);
        for item in &card.plan.sheet {
            let mut i = item.clone();
            if picked == Some(i.n) {
                if let Some(h) = &self.sheet.held {
                    i.frame = h.moved(i.frame);
                }
                for (field, now) in [("name", &mut i.name), ("text", &mut i.text), ("purpose", &mut i.purpose), ("address", &mut i.address)] {
                    if let Some(typed) = painter.ctx().data(|d| d.get_temp::<String>(text_key(current, item.n, field))) {
                        *now = typed;
                    }
                }
            }
            let r = view.rect(i.frame);
            self.paint_item(painter, &i, r);
            self.paint_leads(painter, r, &i.leads);
            if picked == Some(i.n) {
                painter.rect_stroke(r, 2.0, Stroke::new(2.0, self.palette.accent), StrokeKind::Outside);
                for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
                    crate::paint::handle(painter, corner(r, right, bottom), self.palette.accent);
                }
            }
        }
        if let Some(Held { grip: Grip::Draw(_), from, to }) = self.sheet.held {
            let r = view.rect(Rect::from_points(from, to));
            painter.rect(r, 2.0, self.palette.plan.gamma_multiply(0.25), Stroke::new(1.5, PENCIL), StrokeKind::Inside);
        }
    }

    fn paint_item(&self, painter: &egui::Painter, i: &Item, r: ERect) {
        let words = |text: &str, at: Pos2, size: f32, ink: Color32, room: ERect| {
            let galley = painter.layout(text.to_string(), FontId::proportional(size), ink, room.width().max(1.0));
            let end = at.y + galley.size().y;
            painter.with_clip_rect(room.intersect(painter.clip_rect())).galley(at, galley, ink);
            end
        };
        let inside = r.shrink(6.0);
        match i.what {
            Sketched::Box => {
                painter.rect_filled(r, 3.0, PAPER);
                if i.is == Thing::Picture {
                    // The cross a wireframe has for a picture.
                    let line = Stroke::new(1.0, PENCIL.gamma_multiply(0.45));
                    painter.line_segment([r.left_top(), r.right_bottom()], line);
                    painter.line_segment([r.right_top(), r.left_bottom()], line);
                }
                let edge = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                painter.extend(Shape::dashed_line(&edge, Stroke::new(2.0, PENCIL), 7.0, 4.0));
                let name = if i.name.is_empty() { i.is.label() } else { &i.name };
                self.plan_words(painter, r, [name, &i.purpose], false, WRITING);
                if i.is != Thing::Unsure && !i.name.is_empty() && r.height() > 34.0 {
                    painter.text(r.left_top() + vec2(5.0, 2.0), Align2::LEFT_TOP, i.is.label(), FontId::proportional(9.0), PENCIL);
                }
            }
            Sketched::Note => {
                let fold = 10.0_f32.min(r.width() / 3.0).min(r.height() / 3.0);
                let cut = pos2(r.right() - fold, r.top());
                let down = pos2(r.right(), r.top() + fold);
                let sheet = vec![r.left_top(), cut, down, r.right_bottom(), r.left_bottom()];
                painter.add(Shape::convex_polygon(sheet, NOTE, Stroke::new(1.0, NOTE_EDGE)));
                painter.add(Shape::convex_polygon(vec![cut, down, pos2(cut.x, down.y)], NOTE_EDGE.gamma_multiply(0.7), Stroke::NONE));
                let (text, ink) = if i.text.is_empty() { ("A note", WRITING.gamma_multiply(0.45)) } else { (i.text.as_str(), WRITING) };
                words(text, inside.left_top(), 13.0, ink, inside);
            }
            Sketched::Link => {
                painter.rect(r, 3.0, PAPER, Stroke::new(1.5, PENCIL), StrokeKind::Inside);
                let shown = if i.address.is_empty() { "A web address" } else { site(&i.address) };
                let y = words(shown, inside.left_top(), 13.0, PENCIL, inside);
                painter.hline(inside.left()..=(inside.left() + 7.0 * shown.chars().count() as f32).min(inside.right()), y, Stroke::new(1.0, PENCIL));
                words(&i.text, pos2(inside.left(), y + 3.0), 12.0, WRITING, inside);
            }
            Sketched::Picture => {
                let says = if i.text.is_empty() { 0.0 } else { 20.0_f32.min(r.height() / 3.0) };
                let frame = ERect::from_min_max(r.min, pos2(r.right(), r.bottom() - says));
                painter.rect_filled(r, 2.0, PAPER);
                match crate::images::texture(painter.ctx(), &i.media) {
                    Some((id, size)) => {
                        let (at, uv) = crate::images::place(frame, size, i.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]), "fit", (0.5, 0.5));
                        painter.image(id, at, uv, Color32::WHITE);
                    }
                    None => {
                        let line = Stroke::new(1.0, PENCIL.gamma_multiply(0.45));
                        painter.line_segment([frame.left_top(), frame.right_bottom()], line);
                        painter.line_segment([frame.right_top(), frame.left_bottom()], line);
                        painter.text(frame.center(), Align2::CENTER_CENTER, "Pick a picture", FontId::proportional(12.0), PENCIL);
                    }
                }
                painter.rect_stroke(r, 2.0, Stroke::new(1.0, PENCIL), StrokeKind::Inside);
                let below = ERect::from_min_max(pos2(r.left() + 5.0, frame.bottom() + 2.0), r.max);
                words(&i.text, below.min, 12.0, WRITING, below);
            }
        }
        if i.by_agent {
            painter.text(r.right_top() + vec2(-4.0, -2.0), Align2::RIGHT_BOTTOM, "from an agent", FontId::proportional(10.0), self.palette.accent);
        }
    }

    /// Where something leads: a small arrow with the card's name for each, under its right corner.
    pub(crate) fn paint_leads(&self, painter: &egui::Painter, r: ERect, leads: &[hs_doc::Lead]) {
        let mut at = r.right_bottom() + vec2(0.0, 3.0);
        for l in leads {
            let Some(card) = self.session.stack().card(l.to) else { continue };
            let how = l.transition.map(|t| format!(", {}", hs_engine::map::in_words(t.kind))).unwrap_or_default();
            let galley = painter.layout_no_wrap(format!("{}{how}", card.name), FontId::proportional(11.0), Color32::WHITE);
            let size = galley.size() + vec2(24.0, 4.0);
            let chip = ERect::from_min_size(at - vec2(size.x, 0.0), size);
            painter.rect_filled(chip, 4.0, PENCIL);
            let y = chip.center().y;
            crate::map_ui::arrow_head(painter, pos2(chip.left() + 15.0, y), vec2(1.0, 0.0), Color32::WHITE);
            painter.hline((chip.left() + 5.0)..=(chip.left() + 11.0), y, Stroke::new(1.5, Color32::WHITE));
            painter.galley(chip.min + vec2(20.0, 2.0), galley, Color32::WHITE);
            at.y = chip.bottom() + 2.0;
        }
    }
}

fn corner(r: ERect, right: bool, bottom: bool) -> Pos2 {
    pos2(if right { r.right() } else { r.left() }, if bottom { r.bottom() } else { r.top() })
}

#[cfg(test)]
mod tests {
    use hs_doc::{Item, Sketched};
    use hs_geom::{Point, Rect};

    use super::{Grip, Held, title};

    #[test]
    fn a_corner_is_pulled_and_never_past_the_other() {
        let f = Rect::new(10.0, 10.0, 110.0, 60.0);
        let pull = |grip, x: f64, y: f64| Held { grip, from: Point::new(100.0, 100.0), to: Point::new(100.0 + x, 100.0 + y) }.moved(f);
        assert_eq!(pull(Grip::Move, 5.4, -20.0), Rect::new(15.0, -10.0, 115.0, 40.0));
        assert_eq!(pull(Grip::Pull(true, true), 10.0, 5.0), Rect::new(10.0, 10.0, 120.0, 65.0));
        assert_eq!(pull(Grip::Pull(false, false), 10.0, 5.0), Rect::new(20.0, 15.0, 110.0, 60.0));
        assert_eq!(pull(Grip::Pull(true, false), -500.0, 500.0), Rect::new(10.0, 48.0, 22.0, 60.0));
    }

    #[test]
    fn everything_has_something_to_be_called() {
        let mut i = Item::new(3, Sketched::Link, Rect::ZERO);
        assert_eq!(title(&i), "Link 3");
        i.address = "https://example.com/a?b".into();
        assert_eq!(title(&i), "example.com");
        i.text = "Their menu\nand more".into();
        assert_eq!(title(&i), "Their menu");
        i.what = Sketched::Box;
        assert_eq!(title(&i), "Box 3");
    }
}
