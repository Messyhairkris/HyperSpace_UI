//! The workspace round the card (the style guide's step 7: "the card's runtime bounds are a
//! previewable frame, not a wall around the creative process").
//!
//! The canvas is a viewport onto card coordinates that go on past the card in every direction.
//! The scroll wheel pans (Shift: sideways), Ctrl+wheel or a pinch zooms about the pointer, and a
//! middle-button drag, Space held while dragging, or the Hand tool (H) moves the view. Shift+1
//! fits everything, Shift+2 the selection, Shift+0 is 100 %, + and - zoom in and out; the
//! toolbar's zoom menu has the same. A stack opens fitted to its card. What lies outside the card
//! shows dimmed in Edit mode: it is kept, but the running app (Browse mode, the player) shows the
//! card alone.

use egui::{Key, PointerButton, Pos2, Rect as ERect, Response, Vec2};
use hs_geom::Rect;
use hs_layout::{CardLayout, Placed};

use crate::app::EditorApp;
use crate::tools::Tool;

/// The least and most the canvas zooms.
pub(crate) const ZOOM: (f32, f32) = (0.1, 8.0);

/// One step of + or -.
const STEP: f32 = 1.25;

/// Room (screen points) kept round what a fit shows.
const FIT_MARGIN: f32 = 40.0;

/// A change of view asked for by a key, the zoom menu or opening a stack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ViewRequest {
    /// The card filling the view (a stack just opened).
    FitCard,
    /// The card and everything round it.
    FitAll,
    /// The selection, or the card when nothing is selected.
    Selection,
    /// The card in what is left of the view beside a window this wide at its left.
    Beside(f32),
    /// 100 %, about the middle of the view.
    Actual,
    In,
    Out,
}

/// The zoom and pan (the card's corner from the view's corner, in screen points) after zooming
/// by `factor` about `at` (from the view's corner): the card point under `at` stays under it.
pub(crate) fn zoom_about(zoom: f32, pan: Vec2, at: Vec2, factor: f32) -> (f32, Vec2) {
    let z = (zoom * factor).clamp(ZOOM.0, ZOOM.1);
    let card = (at - pan) / zoom;
    (z, at - card * z)
}

/// The zoom and pan that show `content` (card units) whole and centred in a view of `size`, never
/// above `most`.
pub(crate) fn fit(content: Rect, size: Vec2, most: f32) -> (f32, Vec2) {
    let room = (size - Vec2::splat(FIT_MARGIN * 2.0)).max(Vec2::splat(1.0));
    let (w, h) = (content.width().max(1.0) as f32, content.height().max(1.0) as f32);
    let z = (room.x / w).min(room.y / h).clamp(ZOOM.0, most.max(ZOOM.0));
    let centre = Vec2::new(content.center().x as f32, content.center().y as f32);
    (z, size / 2.0 - centre * z)
}

/// Whether `key` was pressed this frame with Shift as `shift` and no Ctrl or Alt, judged by where
/// it is on the keyboard as well as by what it types (Shift+1 types "!").
fn pressed(i: &egui::InputState, key: Key, shift: bool) -> bool {
    i.events.iter().any(|e| {
        matches!(e, egui::Event::Key { key: k, physical_key, pressed: true, modifiers, .. }
            if (*k == key || *physical_key == Some(key)) && modifiers.shift == shift && !modifiers.command && !modifiers.alt)
    })
}

impl EditorApp {
    /// The keys that change the view: Shift+0, Shift+1, Shift+2, + and -.
    pub(crate) fn view_keys(&mut self, ctx: &egui::Context) {
        let asked = ctx.input(|i| {
            if pressed(i, Key::Num1, true) {
                Some(ViewRequest::FitAll)
            } else if pressed(i, Key::Num2, true) {
                Some(ViewRequest::Selection)
            } else if pressed(i, Key::Num0, true) {
                Some(ViewRequest::Actual)
            } else if pressed(i, Key::Plus, false) || pressed(i, Key::Plus, true) || pressed(i, Key::Equals, false) {
                Some(ViewRequest::In)
            } else if pressed(i, Key::Minus, false) {
                Some(ViewRequest::Out)
            } else {
                None
            }
        });
        if asked.is_some() {
            self.view_request = asked;
        }
    }

    /// Carries out a view request in a view of `area`.
    pub(crate) fn apply_view(&mut self, request: ViewRequest, area: ERect, layout: &CardLayout) {
        let size = self.session.stack().card_size;
        let card = Rect::new(0.0, 0.0, size.width, size.height);
        let middle = area.size() / 2.0;
        // On the map there is no one card to fit to.
        if self.sheet.map && matches!(request, ViewRequest::FitCard | ViewRequest::FitAll | ViewRequest::Selection) {
            let m = hs_engine::map::map(self.session.stack());
            let one = m.cards.iter().find(|(id, _)| *id == self.session.current && request == ViewRequest::Selection).map(|(_, r)| *r);
            (self.zoom, self.pan) = fit(one.unwrap_or_else(|| crate::map_ui::bounds(&m)), area.size(), 1.5);
            return;
        }
        // In the plan, what is on the sheet counts too.
        let plan = self.session.stack().card(self.session.current).filter(|_| self.band == crate::band::Band::Plan);
        let sheet: Vec<Rect> = plan.map(|c| c.plan.sheet.iter().map(|i| i.frame).collect()).unwrap_or_default();
        (self.zoom, self.pan) = match request {
            ViewRequest::FitCard => fit(card, area.size(), 1.0),
            ViewRequest::Beside(window) => {
                let room = Vec2::new((area.width() - window).max(area.width() * 0.3), area.height());
                let (zoom, pan) = fit(card, room, 1.0);
                (zoom, pan + Vec2::new(area.width() - room.x, 0.0))
            }
            ViewRequest::FitAll => {
                let all = layout.placed.iter().filter(|p| p.visible).map(Placed::bounds).chain(sheet);
                fit(all.fold(card, |a, b| a.union(b)), area.size(), 1.0)
            }
            ViewRequest::Selection => {
                let chosen = self.session.selection.iter().filter_map(|id| layout.placed(*id).map(Placed::bounds)).reduce(|a, b| a.union(b));
                fit(chosen.or(self.picked_item().map(|i| i.frame)).unwrap_or(card), area.size(), ZOOM.1)
            }
            ViewRequest::Actual => zoom_about(self.zoom, self.pan, middle, 1.0 / self.zoom),
            ViewRequest::In => zoom_about(self.zoom, self.pan, middle, STEP),
            ViewRequest::Out => zoom_about(self.zoom, self.pan, middle, 1.0 / STEP),
        };
    }

    /// Pans and zooms from the wheel, a pinch, a middle-button drag, or a drag with Space held or
    /// the Hand tool. `true` while the view is being dragged, so the drag does nothing else.
    pub(crate) fn navigate(&mut self, ui: &egui::Ui, response: &Response, area: ERect) -> bool {
        let edit = self.session.mode == hs_engine::Mode::Edit;
        let typing = ui.ctx().egui_wants_keyboard_input();
        let (scroll, zoom, space, middle) =
            ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.key_down(Key::Space) && !typing, i.pointer.button_down(PointerButton::Middle)));
        let hand = edit && (space || self.tool == Tool::Hand);
        if response.hovered() {
            if zoom != 1.0
                && let Some(p) = ui.input(|i| i.pointer.hover_pos())
            {
                (self.zoom, self.pan) = zoom_about(self.zoom, self.pan, p - area.min, zoom);
            } else if scroll != Vec2::ZERO {
                self.pan += scroll;
            }
            if hand {
                let grabbing = response.dragged_by(PointerButton::Primary);
                ui.ctx().set_cursor_icon(if grabbing { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
            }
        }
        let dragging = (hand && response.dragged_by(PointerButton::Primary)) || response.dragged_by(PointerButton::Middle);
        if dragging {
            self.pan += response.drag_delta();
        }
        hand || middle || dragging
    }

    /// The zoom in the toolbar: the percentage, opening a menu of the view's moves.
    pub(crate) fn zoom_menu(&mut self, ui: &mut egui::Ui) {
        let label = format!("{:.0} %", self.zoom * 100.0);
        ui.menu_button(label, |ui| {
            for (text, request) in [
                ("Zoom in                  +", ViewRequest::In),
                ("Zoom out                 -", ViewRequest::Out),
                ("Zoom to fit        Shift+1", ViewRequest::FitAll),
                ("Zoom to selection  Shift+2", ViewRequest::Selection),
                ("Zoom to 100 %      Shift+0", ViewRequest::Actual),
            ] {
                if ui.button(text).clicked() {
                    self.view_request = Some(request);
                    ui.close();
                }
            }
            ui.separator();
            ui.label(
                egui::RichText::new("Pan: scroll (Shift: sideways), drag with the middle button,\nhold Space and drag, or the Hand tool (H).\nZoom: Ctrl+scroll or pinch, about the pointer.")
                    .small()
                    .color(self.palette.text_muted),
            );
        })
        .response
        .on_hover_text("Zoom and pan the canvas");
    }

    /// The workspace round the card: its colour, the card's shadow and edge, and the card's name.
    pub(crate) fn paint_workspace(&self, painter: &egui::Painter, area: ERect, card_rect: ERect) {
        self.paint_surroundings(painter, area, card_rect);
        painter.rect_filled(card_rect.translate(Vec2::new(3.0, 4.0)), 2.0, egui::Color32::from_black_alpha(90));
        if self.player {
            return;
        }
        let title = self.card_title();
        painter.text(
            card_rect.left_top() - Vec2::new(0.0, 6.0),
            egui::Align2::LEFT_BOTTOM,
            title,
            egui::FontId::proportional(12.0),
            self.palette.text_muted,
        );
    }

    /// What is written over the card: which it is.
    pub(crate) fn card_title(&self) -> String {
        let stack = self.session.stack();
        let current = self.session.current;
        let index = stack.card_index(current).map_or(0, |i| i + 1);
        let name = stack.card(current).map_or("", |c| c.name.as_str());
        if name.is_empty() { format!("Card {index}") } else { format!("Card {index} · {name}") }
    }

    /// Whether anything on the card lies (partly) outside it.
    pub(crate) fn anything_outside(&self, layout: &CardLayout) -> bool {
        let size = self.session.stack().card_size;
        let card = Rect::new(0.0, 0.0, size.width, size.height);
        layout.placed.iter().any(|p| {
            let b = p.bounds();
            p.visible && (b.x0 < card.x0 || b.y0 < card.y0 || b.x1 > card.x1 || b.y1 > card.y1)
        })
    }
}

/// Where the card's top-left corner shows for a view origin: kept as a free function so the
/// canvas and the tests agree.
pub(crate) fn origin(area: ERect, pan: Vec2) -> Pos2 {
    area.min + pan
}

#[cfg(test)]
mod tests {
    use egui::Vec2;
    use hs_geom::Rect;

    use super::{ZOOM, fit, zoom_about};

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let (zoom, pan) = (1.0, Vec2::new(40.0, 30.0));
        let at = Vec2::new(240.0, 130.0);
        // The card point under the pointer: (200, 100).
        let (z, p) = zoom_about(zoom, pan, at, 2.0);
        assert_eq!(z, 2.0);
        assert_eq!((at - p) / z, Vec2::new(200.0, 100.0));
        // Held to the limits.
        assert_eq!(zoom_about(1.0, pan, at, 100.0).0, ZOOM.1);
        assert_eq!(zoom_about(1.0, pan, at, 0.001).0, ZOOM.0);
    }

    #[test]
    fn a_fit_shows_it_whole_and_centred() {
        let card = Rect::new(0.0, 0.0, 800.0, 600.0);
        // A view twice as wide as it is high: the height decides.
        let (z, pan) = fit(card, Vec2::new(1680.0, 680.0), 8.0);
        assert!((z - 1.0).abs() < 1e-6, "{z}");
        assert_eq!(pan, Vec2::new(440.0, 40.0));
        // Never above 100 % when asked: a small card in a big view stays actual size.
        assert_eq!(fit(Rect::new(0.0, 0.0, 100.0, 100.0), Vec2::new(2000.0, 2000.0), 1.0).0, 1.0);
        // Something off to the left of the card is shown too.
        let (z, pan) = fit(Rect::new(-400.0, 0.0, 800.0, 600.0), Vec2::new(1280.0, 680.0), 1.0);
        assert!(pan.x + -400.0 * z >= 39.9, "the left edge is inside the margin");
    }
}
