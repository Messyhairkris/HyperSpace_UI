//! A card's three layers and going between them: the plan (a non-photo blue band on the left of the
//! card in the list), the design (the card itself) and the logic (a green band on its right). The
//! canvas and the panel show what the layer is for; drawing and moving things is the design's.

use egui::{Align2, Color32, FontId, Key, Modifiers, RichText, Shape, Stroke, Ui, vec2};
use hs_doc::{CardId, Owner, WidgetId, WidgetKind};
use hs_engine::Mode;
use hs_engine::cmd::switch::listed;
use hs_layout::{CardLayout, Placed};
use serde_json::json;

use crate::app::{EditorApp, Layer};
use crate::paint::View;
use crate::sheet::PlanTool;
use crate::theme::Palette;
use crate::tools::Tool;

/// The layer of a card that is being worked on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Band {
    Plan,
    #[default]
    Design,
    Logic,
}

/// What a plan is drawn on, and with.
pub(crate) const PAPER: Color32 = Color32::from_rgb(0xF4, 0xFB, 0xFD);
pub(crate) const PENCIL: Color32 = Color32::from_rgb(0x3F, 0x97, 0xB2);
pub(crate) const WRITING: Color32 = Color32::from_rgb(0x17, 0x54, 0x67);

impl Band {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Band::Plan => "Plan",
            Band::Design => "Design",
            Band::Logic => "Logic",
        }
    }

    /// The key that goes to it, with Alt.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Band::Plan => "Alt+1",
            Band::Design => "Alt+2",
            Band::Logic => "Alt+3",
        }
    }

    pub(crate) fn colour(self, p: &Palette) -> Color32 {
        match self {
            Band::Plan => p.plan,
            Band::Design => p.accent,
            Band::Logic => p.logic,
        }
    }
}

impl EditorApp {
    /// Goes to a layer, of `card` or of the one shown, as soon as what is being typed in the panel
    /// has been kept.
    pub(crate) fn go_to(&mut self, card: Option<CardId>, band: Band) {
        self.going = Some((card, band));
    }

    /// Carries out [`EditorApp::go_to`]; not while a box of the panel has one more frame to say what
    /// was typed (`typing`).
    pub(crate) fn go_now(&mut self, ctx: &egui::Context, typing: bool) {
        let Some((card, band)) = self.going else { return };
        ctx.request_repaint();
        if typing {
            // By a key, the box still has the keys: it gives them up, and keeps what was typed.
            return ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        self.going = None;
        if let Some(card) = card.filter(|c| *c != self.session.current) {
            self.run("card.go", json!({"to": card.0}));
        }
        self.enter(band);
    }

    /// Works on `band` from now on.
    pub(crate) fn enter(&mut self, band: Band) {
        if band == self.band {
            return;
        }
        self.commit_words();
        self.drag = None;
        self.drawing = None;
        self.nodes = None;
        if band != Band::Design {
            self.tool = Tool::Select;
        }
        self.band = band;
        self.sheet.tool = PlanTool::Pick;
        self.sheet.held = None;
        if std::mem::take(&mut self.sheet.map) {
            self.view_request = Some(crate::viewport::ViewRequest::FitCard);
        }
        // A plan is for making the stack; logic is worth watching while it runs.
        if band == Band::Plan && self.session.mode == Mode::Browse {
            self.run("mode.set", json!({"mode": "edit"}));
        }
    }

    /// Whether what is on the card can be drawn, moved and deleted now.
    pub(crate) fn designing(&self) -> bool {
        self.session.mode == Mode::Edit && self.band == Band::Design
    }

    /// Alt+1, 2 and 3 go to the layers.
    pub(crate) fn band_keys(&mut self, ctx: &egui::Context) {
        let to = ctx.input_mut(|i| {
            [(Key::Num1, Band::Plan), (Key::Num2, Band::Design), (Key::Num3, Band::Logic)]
                .into_iter()
                .find(|(k, _)| i.consume_key(Modifiers::ALT, *k))
        });
        if let Some((_, band)) = to {
            self.go_to(None, band);
        }
    }

    /// A drawing tool picked in another layer goes to the design, where it draws.
    pub(crate) fn follow_tool(&mut self) {
        let draws = match self.tool {
            Tool::Select | Tool::Hand => false,
            // Notes are pinned in the logic as well.
            Tool::Note => self.band == Band::Plan,
            _ => true,
        };
        if self.band != Band::Design && draws && self.going.is_none() {
            self.status = "Drawing is done in the design, so that is where you are now".into();
            self.go_to(None, Band::Design);
        }
    }

    /// The panel's heading in the plan and the logic: the layer's colour, and `text`.
    pub(crate) fn band_heading(&self, ui: &mut Ui, text: &str) {
        ui.horizontal(|ui| {
            let (bar, _) = ui.allocate_exact_size(vec2(5.0, 20.0), egui::Sense::hover());
            ui.painter().rect_filled(bar, 2.0, self.band.colour(&self.palette));
            ui.add(egui::Label::new(RichText::new(text).heading()).truncate());
        });
    }

    /// The card as its plan: a sheet of paper with a box for everything on it, saying what it is and
    /// what is written about it. A box is dashed for as long as nothing is.
    pub(crate) fn paint_plan(&self, painter: &egui::Painter, view: View, card_rect: egui::Rect, layout: &CardLayout) {
        painter.rect_filled(card_rect, 0.0, PAPER);
        let stack = self.session.stack();
        let current = self.session.current;
        let Some(card) = stack.card(current) else { return };
        for owner in [Owner::Background(card.background), Owner::Card(current)] {
            // Each object, and of a group's parts those that something is written about.
            let written = |id: &WidgetId| stack.find_widget(*id).is_some_and(|(_, w)| !w.plan.is_empty());
            let ids = listed(stack, owner).into_iter().flat_map(|l| std::iter::once(l.id).chain(l.parts.into_iter().map(|p| p.id).filter(written)));
            let all: Vec<_> = ids.filter_map(|id| layout.placed(id).filter(|p| p.visible)).collect();
            // What belongs to the other layer of the card is fainter.
            let faint = matches!((self.layer, owner), (Layer::Card, Owner::Background(_)) | (Layer::Background, Owner::Card(_)));
            let ink = |c: Color32| if faint { c.gamma_multiply(0.45) } else { c };
            for p in &all {
                let Some((_, w)) = stack.find_widget(p.id) else { continue };
                let mut outline: Vec<egui::Pos2> = p.corners().iter().map(|c| view.pos(c.x, c.y)).collect();
                if w.kind != WidgetKind::Frame && p.line.is_none() {
                    painter.add(Shape::convex_polygon(outline.clone(), ink(self.palette.plan.gamma_multiply(0.22)), Stroke::NONE));
                }
                outline.extend(outline.first().copied());
                let line = Stroke::new(1.5, ink(PENCIL));
                if w.plan.is_empty() {
                    painter.extend(Shape::dashed_line(&outline, line, 6.0, 4.0));
                } else {
                    painter.add(Shape::line(outline, line));
                }
                if p.line.is_some() {
                    continue;
                }
                let words =
                    (w.kind == WidgetKind::Text).then(|| stack.widget_value(current, w.id, "text").as_text()).filter(|t| !t.trim().is_empty());
                let name = words.map_or_else(|| w.name.clone(), |t| t.lines().next().unwrap_or_default().to_string());
                let holds = all.iter().any(|o| o.id != p.id && holds(p, o));
                self.plan_words(painter, view.rect(p.bounds()), [&name, &w.plan.purpose], holds, ink(WRITING));
                self.paint_leads(painter, view.rect(p.bounds()), &w.plan.leads);
            }
        }
    }

    /// A box's name and what it is for, in its middle, or at its top when other boxes are in it.
    pub(crate) fn plan_words(&self, painter: &egui::Painter, rect: egui::Rect, [name, purpose]: [&str; 2], at_top: bool, ink: Color32) {
        let room = rect.shrink2(vec2(4.0, 1.0));
        if room.width() < 12.0 || room.height() < 8.0 {
            return;
        }
        let size = (room.height() * 0.8).clamp(8.0, 13.0);
        let lay = |text: &str, size: f32, colour: Color32| {
            let mut job = egui::text::LayoutJob::simple(text.to_string(), FontId::proportional(size), colour, room.width());
            job.halign = if at_top { egui::Align::LEFT } else { egui::Align::Center };
            job.wrap.max_rows = 4;
            painter.layout_job(job)
        };
        let name = lay(name, size, ink);
        let purpose = (!purpose.is_empty()).then(|| lay(purpose, (size - 2.0).max(8.0), ink.gamma_multiply(0.85)));
        let high = name.size().y + purpose.as_ref().map_or(0.0, |g| g.size().y);
        let x = if at_top { room.left() } else { room.center().x };
        let mut y = if at_top { room.top() } else { (room.center().y - high / 2.0).max(room.top()) };
        let clipped = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        for galley in [Some(name), purpose].into_iter().flatten() {
            let step = galley.size().y;
            clipped.galley(egui::pos2(x, y), galley, ink);
            y += step;
        }
    }

    /// The plan's note beside the card, when the card has one.
    pub(crate) fn paint_plan_note(&self, painter: &egui::Painter, card_rect: egui::Rect) {
        let Some(card) = self.session.stack().card(self.session.current).filter(|c| !c.plan.purpose.is_empty()) else { return };
        let at = card_rect.left_bottom() + vec2(0.0, 8.0);
        let galley = painter.layout(card.plan.purpose.clone(), FontId::proportional(13.0), self.palette.plan, card_rect.width().max(160.0));
        painter.galley(Align2::LEFT_TOP.anchor_size(at, galley.size()).min, galley, self.palette.plan);
    }
}

/// Whether `b` is on `a`, all of it.
fn holds(a: &Placed, b: &Placed) -> bool {
    let (a, b) = (a.bounds(), b.bounds());
    b.x0 >= a.x0 && b.y0 >= a.y0 && b.x1 <= a.x1 && b.y1 <= a.y1 && b.area() < a.area()
}
