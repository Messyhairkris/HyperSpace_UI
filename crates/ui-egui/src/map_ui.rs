//! The map in the plan: every card, with an arrow for everything that leads from one to another; a line when a
//! rule or a script does it, dashes when it is only planned. Cards are moved about, and an arrow is drawn from
//! one to the other.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect as ERect, RichText, Shape, Stroke, StrokeKind, Ui, Vec2, vec2};
use hs_doc::CardId;
use hs_engine::map::{Map, Way, in_words, map};
use hs_geom::arrows::{self, Arrow, Route};
use hs_geom::{Point, Rect};
use serde_json::json;

use crate::app::EditorApp;
use crate::band::PAPER;
use crate::paint::{self, View};
use crate::sheet::{Grip, Held, PlanTool};

/// How far an arrow stays from the cards it goes round.
const STUB: f64 = 30.0;

/// Room over a card for its name, and under it for what it is for.
const NAME: f64 = 20.0;
const WORDS: f64 = 38.0;

/// The arrows of the map as they were last drawn: what they were made for, and how each goes.
pub(crate) struct Drawn {
    cards: Vec<(CardId, Rect)>,
    arrows: Vec<Arrow>,
    routes: Vec<Option<Route>>,
}

/// What an arrow says: who leads there, when, and how the card comes in.
fn says(w: &Way) -> String {
    let how = w.transition.map(|t| in_words(t.kind));
    let all = [w.who.as_str(), w.when.as_str(), how.unwrap_or_default()];
    all.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
}

/// The point of an arrow at `tip`, going in the direction `d` (of length 1).
pub(crate) fn arrow_head(painter: &Painter, tip: Pos2, d: Vec2, ink: Color32) {
    let side = vec2(-d.y, d.x) * 4.0;
    painter.add(Shape::convex_polygon(vec![tip, tip - d * 7.0 + side, tip - d * 7.0 - side], ink, Stroke::NONE));
}

/// Where the words of an arrow go: at `first`, or further along it when they would cover a card, other words
/// or another arrow there.
fn free_place(first: Pos2, points: &[Pos2], size: Vec2, taken: &[ERect], others: &[(Pos2, Pos2)]) -> ERect {
    let along = points.windows(2).flat_map(|l| [0.5, 0.35, 0.65, 0.2, 0.8].map(|t| l[0] + (l[1] - l[0]) * t));
    let covers = |chip: &ERect| {
        let on = taken.iter().filter(|r| r.intersects(*chip)).count();
        let across = others.iter().filter(|(a, b)| ERect::from_two_pos(*a, *b).intersects(*chip)).count();
        on * 10 + across
    };
    let places = std::iter::once(first).chain(along).map(|at| ERect::from_center_size(at, size));
    places.min_by_key(covers).unwrap_or(ERect::from_center_size(first, size))
}

/// The bounds of everything on the map.
pub(crate) fn bounds(m: &Map) -> Rect {
    // Room for the names over the cards and the words under them.
    let room = |r: Rect| Rect::new(r.x0, r.y0 - NAME, r.x1, r.y1 + WORDS);
    m.cards.iter().map(|(_, r)| room(*r)).reduce(|a, b| a.union(b)).unwrap_or(Rect::new(0.0, 0.0, 400.0, 300.0))
}

impl EditorApp {
    /// The map on the canvas, and what the pointer does there.
    pub(crate) fn map_canvas(&mut self, ui: &Ui, response: &egui::Response, painter: &Painter, view: View, panning: bool) {
        let mut m = map(self.session.stack());
        if let Some(Held { grip: Grip::Card(card), .. }) = self.sheet.held
            && let Some(h) = self.sheet.held
            && let Some((_, r)) = m.cards.iter_mut().find(|(id, _)| *id == card)
        {
            *r = *r + h.by();
        }
        self.route_ways(&m);
        let words = self.paint_ways(painter, view, &m);
        for (id, r) in &m.cards {
            self.paint_card(painter, *id, view.rect(*r), view.zoom);
        }
        painter.extend(words);
        if let Some(Held { grip: Grip::Arrow(from), to, .. }) = self.sheet.held
            && let Some((_, r)) = m.cards.iter().find(|(id, _)| *id == from)
        {
            let (a, b) = (view.rect(*r).center(), view.pos(to.x, to.y));
            painter.extend(Shape::dashed_line(&[a, b], Stroke::new(2.0, self.palette.accent), 7.0, 4.0));
            arrow_head(painter, b, (b - a).normalized(), self.palette.accent);
        }
        if !panning {
            self.map_interaction(ui, response, view, &m);
        }
    }

    fn map_interaction(&mut self, ui: &Ui, response: &egui::Response, view: View, m: &Map) {
        let origin = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos()).map(|p| view.card_point(p));
        let here = response.interact_pointer_pos().map(|p| view.card_point(p)).or(origin);
        let card_at = |p: Option<Point>| p.and_then(|p| m.cards.iter().rev().find(|(_, r)| r.contains(p)).map(|(id, _)| *id));
        if self.sheet.tool == PlanTool::Arrow {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some((card, p)) = card_at(origin).zip(origin)
        {
            let grip = if self.sheet.tool == PlanTool::Arrow { Grip::Arrow(card) } else { Grip::Card(card) };
            self.sheet.held = Some(Held { grip, from: p, to: p });
        }
        if let (Some(h), Some(to)) = (&mut self.sheet.held, here) {
            h.to = to;
        }
        if response.drag_stopped() {
            match self.sheet.held.take() {
                Some(Held { grip: Grip::Card(card), .. }) => {
                    // As it was drawn a moment ago.
                    if let Some((_, r)) = m.cards.iter().find(|(id, _)| *id == card) {
                        self.run("plan.place", json!({"card": card.0, "x": r.x0.round(), "y": r.y0.round()}));
                    }
                }
                Some(Held { grip: Grip::Arrow(from), to, .. }) => match card_at(Some(to)) {
                    Some(to) if to != from => {
                        self.run("plan.lead", json!({"target": {"card": from.0}, "to": to.0}));
                        self.run("card.go", json!({"to": from.0}));
                        self.sheet.tool = PlanTool::Pick;
                    }
                    _ => self.status = "An arrow goes from one card to another".into(),
                },
                _ => {}
            }
        }
        if response.double_clicked() && card_at(origin).is_some() {
            return self.show_map(false);
        }
        if response.clicked()
            && let Some(card) = card_at(origin).filter(|c| *c != self.session.current)
        {
            self.run("card.go", json!({"to": card.0}));
        }
    }

    /// One card of the map: its picture on paper, its name over it, and what it is for under it.
    fn paint_card(&self, painter: &Painter, id: CardId, r: ERect, zoom: f32) {
        let stack = self.session.stack();
        let Some(card) = stack.card(id) else { return };
        painter.rect_filled(r.translate(vec2(2.0, 3.0)), 3.0, Color32::from_black_alpha(80));
        painter.rect_filled(r, 2.0, PAPER);
        if let Some((_, cmds)) = self.thumbs.as_ref().and_then(|(_, all)| all.iter().find(|(c, _)| *c == id)) {
            let small = r.width() / stack.card_size.width.max(1.0) as f32;
            paint::paint(&painter.with_clip_rect(r.intersect(painter.clip_rect())), View { origin: r.min, zoom: small }, cmds);
        }
        let here = id == self.session.current;
        let (edge, width) = if here { (self.palette.accent, 3.0) } else { (self.palette.plan, 1.0) };
        painter.rect_stroke(r, 2.0, Stroke::new(width, edge), StrokeKind::Outside);
        let size = (13.0 * zoom).clamp(8.0, 15.0);
        let n = stack.card_index(id).map_or(0, |i| i + 1);
        painter.text(
            r.left_top() - vec2(0.0, 5.0),
            Align2::LEFT_BOTTOM,
            format!("{n}  {}", card.name),
            FontId::proportional(size),
            self.palette.text,
        );
        let waits = card.plan.sheet.iter().filter(|i| i.what == hs_doc::Sketched::Box).count();
        let mut under = card.plan.purpose.lines().next().unwrap_or_default().to_string();
        if waits > 0 {
            let boxes = if waits == 1 { "1 box to be made".to_string() } else { format!("{waits} boxes to be made") };
            under = if under.is_empty() { boxes } else { format!("{under} ({boxes})") };
        }
        if !under.is_empty() {
            let mut job = egui::text::LayoutJob::simple(under, FontId::proportional((size - 2.0).max(8.0)), self.palette.plan, r.width());
            job.wrap.max_rows = 2;
            painter.galley(r.left_bottom() + vec2(0.0, 5.0), painter.layout_job(job), self.palette.plan);
        }
    }

    /// Work out how the arrows go, when a card or an arrow is not where it was.
    fn route_ways(&mut self, m: &Map) {
        let place = |id: CardId| m.cards.iter().position(|(c, _)| *c == id);
        // One from or to a card that is not on the map leads nowhere, and is not drawn.
        let nowhere = usize::MAX;
        let to_arrow = |w: &Way| Arrow { from: place(w.from).unwrap_or(nowhere), to: place(w.to).unwrap_or(nowhere) };
        let arrows: Vec<Arrow> = m.ways.iter().map(to_arrow).collect();
        if self.sheet.ways.as_ref().is_some_and(|d| d.cards == m.cards && d.arrows == arrows) {
            return;
        }
        let boxed = |r: Rect, over: f64, under: f64| arrows::Rect { x0: r.x0, y0: r.y0 - over, x1: r.x1, y1: r.y1 + under };
        let boxes: Vec<arrows::Rect> = m.cards.iter().map(|(_, r)| boxed(*r, 0.0, 0.0)).collect();
        let rooms: Vec<arrows::Rect> = m.cards.iter().map(|(_, r)| boxed(*r, NAME, WORDS)).collect();
        let routes = arrows::routes_round(&boxes, &rooms, &arrows, STUB);
        self.sheet.ways = Some(Drawn { cards: m.cards.clone(), arrows, routes });
    }

    /// Draw the arrows; what is written on them is given back, to go over the cards.
    fn paint_ways(&self, painter: &Painter, view: View, m: &Map) -> Vec<Shape> {
        let mut words = Vec::new();
        let routes: &[Option<Route>] = self.sheet.ways.as_ref().map_or(&[], |d| &d.routes);
        // A card, its name over it and what it is for under it.
        let mut taken: Vec<ERect> = m.cards.iter().map(|(_, r)| view.rect(Rect::new(r.x0, r.y0 - NAME, r.x1, r.y1 + WORDS))).collect();
        for (i, (w, route)) in m.ways.iter().zip(routes).enumerate() {
            let Some(route) = route else { continue };
            // Those of the card being looked at stand out.
            let near = w.from == self.session.current;
            let ink = if near { self.palette.plan } else { self.palette.plan.gamma_multiply(0.55) };
            let points: Vec<Pos2> = route.points.iter().map(|(x, y)| view.pos(*x, *y)).collect();
            let line = Stroke::new(if near { 2.5 } else { 1.5 }, ink);
            if w.built {
                painter.add(Shape::line(points.clone(), line));
            } else {
                painter.extend(Shape::dashed_line(&points, line, 7.0, 5.0));
            }
            if let [.., a, b] = points.as_slice() {
                arrow_head(painter, *b, (*b - *a).normalized(), ink);
            }
            let text = says(w);
            if text.is_empty() {
                continue;
            }
            let mut job = egui::text::LayoutJob::simple(text, FontId::proportional(11.0), self.palette.text, 118.0);
            job.halign = egui::Align::Center;
            job.wrap.max_rows = 2;
            let galley = painter.layout_job(job);
            let others: Vec<(Pos2, Pos2)> = routes
                .iter()
                .enumerate()
                .filter(|(n, _)| *n != i)
                .filter_map(|(_, r)| r.as_ref())
                .flat_map(|r| r.points.windows(2).map(|l| (view.pos(l[0].0, l[0].1), view.pos(l[1].0, l[1].1))))
                .collect();
            let first = view.pos(route.label.0, route.label.1);
            let chip = free_place(first, &points, galley.size() + vec2(10.0, 4.0), &taken, &others);
            taken.push(chip);
            words.push(egui::epaint::RectShape::new(chip, 4.0, self.palette.panel, Stroke::new(1.0, ink), StrokeKind::Inside).into());
            words.push(Shape::galley(chip.center_top() + vec2(0.0, 2.0), galley, self.palette.text));
        }
        words
    }
    /// The panel beside the map: where the card being looked at leads.
    pub(crate) fn map_panel(&mut self, ui: &mut Ui) {
        self.band_heading(ui, "All cards");
        ui.label(
            RichText::new("Click a card to look at it, drag it to where it belongs, double-click it to open its sheet.")
                .color(self.palette.text_muted),
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open its sheet").on_hover_text("Plan the card that is marked (M)").clicked() {
                self.show_map(false);
            }
            if ui.button("Draw an arrow").on_hover_text("Then drag from one card to another (A)").clicked() {
                self.sheet.tool = PlanTool::Arrow;
                self.status = "Drag from one card to another".into();
            }
        });
        let stack = self.session.stack();
        let Some(card) = stack.card(self.session.current) else { return };
        let (name, leads) = (card.name.clone(), card.plan.leads.clone());
        let others: Vec<(String, bool)> = map(stack)
            .ways
            .iter()
            .filter(|w| w.from == card.id && !(w.who.is_empty() && !w.built))
            .map(|w| {
                let to = stack.card(w.to).map_or("", |c| c.name.as_str());
                let by = says(w);
                (if by.is_empty() { format!("to {to}") } else { format!("to {to}: {by}") }, w.built)
            })
            .collect();
        ui.add_space(8.0);
        ui.label(RichText::new(name).strong());
        for (line, built) in others {
            ui.horizontal(|ui| {
                let (mark, hint) = if built { ("done", "A rule or a script does this") } else { ("planned", "Nothing does this yet") };
                ui.label(RichText::new(mark).small().color(if built { self.palette.logic } else { self.palette.plan })).on_hover_text(hint);
                ui.add(egui::Label::new(line).truncate());
            });
        }
        self.leads_section(ui, &json!("card"), &leads);
    }
}
