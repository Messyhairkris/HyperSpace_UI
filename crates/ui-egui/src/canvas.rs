//! The card canvas: painting the current card, and Edit- and Browse-mode interaction.

use egui::{Color32, Pos2, RichText, Sense, Stroke, Vec2};
use hs_doc::{Owner, Role, WidgetId, WidgetKind, line_through};
use hs_engine::Mode;
use hs_geom::Point;
use hs_layout::snap::{self, Guide};
use hs_layout::{CardLayout, Placed};
use hs_render::render_card;
use serde_json::json;

use crate::app::{Corner, Drag, DragKind, EditorApp, Layer};
use crate::band::Band;
use crate::paint::{self, View};
use crate::tools::Tool;

/// How close (screen pixels) the pointer must be to a corner handle to grab it.
const HANDLE_REACH: f32 = 7.0;
/// The smallest side a resize leaves, in card units.
const MIN_SIDE: f64 = 4.0;
/// How close (screen pixels) an edge or centre line must come to another to snap to it.
pub(crate) const SNAP_REACH: f32 = 6.0;

/// [`EditorApp::pick`] on the path of ids from the top-level object down to the one hit:
/// `whole` says which are taken whole (groups and instances).
fn pick_on(path: &[WidgetId], selection: &[WidgetId], whole: impl Fn(&WidgetId) -> bool, deeper: bool) -> WidgetId {
    let Some(&hit) = path.last() else { return WidgetId(0) };
    let selected = path.iter().rposition(|id| selection.contains(id));
    match (selected, deeper) {
        (Some(j), false) => path[j],
        (Some(j), true) => path.get(j + 1..).and_then(|rest| rest.iter().find(|id| whole(id)).copied()).unwrap_or(hit),
        (None, _) => path.iter().find(|id| whole(id)).copied().unwrap_or(hit),
    }
}

impl EditorApp {
    pub(crate) fn canvas(&mut self, ui: &mut egui::Ui) {
        // Putting the pen down (another tool, Esc, Enter, Browse) keeps the path drawn so far.
        if self.pen.is_some() && (self.tool != Tool::Pen || self.session.mode != Mode::Edit) {
            self.finish_pen(false);
        }
        // Point editing ends when its path is no longer the one object selected, or another tool
        // or Browse mode is picked.
        if let Some(n) = &self.nodes
            && (self.session.selection != [n.id] || self.tool != Tool::Select || self.session.mode != Mode::Edit)
        {
            self.nodes = None;
        }
        let size = self.session.stack().card_size;
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let area = response.rect;
        self.asking.canvas = Some(area);
        let Some(layout) = self.layout().cloned() else { return };
        // The player fits the card to the window, centred; the editor's canvas is a workspace
        // round the card that pans and zooms (crate::viewport).
        let (view, panning) = if self.player {
            let zoom = (area.width() / size.width as f32).min(area.height() / size.height as f32).max(0.05);
            let card_size = Vec2::new(size.width as f32 * zoom, size.height as f32 * zoom);
            (View { origin: area.min + ((area.size() - card_size) / 2.0).max(Vec2::ZERO), zoom }, false)
        } else {
            if let Some(request) = self.view_request.take() {
                self.apply_view(request, area, &layout);
            }
            let panning = self.navigate(ui, &response, area);
            (View { origin: crate::viewport::origin(area, self.pan), zoom: self.zoom }, panning)
        };
        let card_rect = view.rect(hs_geom::Rect::new(0.0, 0.0, size.width, size.height));
        #[cfg(test)]
        {
            self.windows.card = Some(card_rect);
        }
        if self.session.mode == Mode::Edit && self.band == Band::Plan && self.sheet.map {
            self.paint_surroundings(&painter, area, card_rect);
            self.map_canvas(ui, &response, &painter, view, panning);
            return self.paint_place(ui.painter(), area);
        }
        self.paint_workspace(&painter, area, card_rect);
        let current = self.session.current;
        match self.session.mode {
            Mode::Edit if self.band == Band::Plan => {
                self.paint_plan(&painter, view, card_rect, &layout);
                self.paint_edges(&painter, view);
                self.paint_plan_note(&painter, card_rect);
                self.paint_sheet(&painter, view);
                if !panning {
                    self.sheet_interaction(ui, &response, view, &layout);
                }
                self.paint_picked(&painter, view, &layout);
            }
            Mode::Edit => {
                let typed = self.without_typed();
                if let Some(cmds) = render_card(typed.as_ref().unwrap_or(self.session.stack()), current, &layout) {
                    // What lies outside the card shows dimmed: kept, but not part of the running app.
                    if self.anything_outside(&layout) {
                        paint::paint(&painter, view, &hs_render::transition::faded(&cmds, 0.35));
                    }
                    paint::paint(&painter.with_clip_rect(card_rect), view, &cmds);
                }
                self.paint_edges(&painter, view);
                painter.rect_stroke(card_rect, 0.0, Stroke::new(1.0, self.palette.border), egui::StrokeKind::Outside);
                if self.layer == Layer::Background {
                    self.background_badge(&painter, card_rect);
                }
                let noted = !panning && self.note_interaction(ui, &response, view, &layout);
                let left = noted || (!panning && self.leaves_window(ui, &response, view, &layout));
                if self.band == Band::Logic {
                    if !panning && !left {
                        self.pick_interaction(ui, &response, view, &layout);
                    }
                    self.paint_picked(&painter, view, &layout);
                    self.paint_logic(&painter, view, &layout);
                    return self.canvas_done(ui, view, area, &layout);
                }
                if !panning && !left {
                    self.edit_interaction(ui, &response, view, &layout);
                }
                self.paint_selection(&painter, view, &layout);
                self.paint_remarks(&painter, view, &layout);
                self.paint_guides(&painter, view, &layout);
                self.paint_drawing(&painter, view);
                self.paint_pen(&painter, view);
                self.paint_nodes(&painter, view, &layout, card_rect);
                self.words_box(ui, view, &layout);
                self.window_question(&ui.ctx().clone(), view, area, &layout);
            }
            Mode::Browse => {
                self.commit_words();
                let now = ui.input(|i| i.time);
                // Scripts read the pointer as mouseH / mouseV (games).
                self.session.pointer = ui.input(|i| i.pointer.hover_pos()).filter(|p| card_rect.contains(*p)).map(|p| {
                    let c = view.card_point(p);
                    (c.x, c.y)
                });
                self.watch_windows(&layout, now);
                self.paint_browse(&painter, view, card_rect, &layout, now);
                if !panning {
                    self.browse_interaction(ui, &response, view, &layout);
                }
                // In the editor a right-click offers what can be watched, also while it runs.
                if !self.player {
                    if response.secondary_clicked() {
                        self.watches.target =
                            response.interact_pointer_pos().and_then(|p| layout.hit(view.card_point(p))).map(|hit| self.pick(hit, false));
                    }
                    crate::watches::lasting_menu(&response, |ui| self.watch_menu(ui, self.watches.target));
                }
            }
        }
        self.canvas_done(ui, view, area, &layout);
    }

    /// What every layer and mode has on its canvas last.
    fn canvas_done(&mut self, ui: &mut egui::Ui, view: View, area: egui::Rect, layout: &CardLayout) {
        if !self.player {
            let size = self.session.stack().card_size;
            self.window_tabs(ui, view.rect(hs_geom::Rect::new(0.0, 0.0, size.width, size.height)));
            self.paint_pointed(ui.painter(), view, layout);
            self.paint_part(ui.painter(), view, layout);
            self.paint_place(ui.painter(), area);
            self.watches(ui, view, area);
            self.notes_on_canvas(ui, view, area, layout);
        }
        if let Some(crate::photos::Poke::Object(id)) = self.poke {
            self.poke = layout.placed(id).map(|p| crate::photos::Poke::At(view.rect(p.bounds()).center(), 0));
        }
    }

    /// In the plan and the logic the canvas only picks: a click selects as in the design, a
    /// double-click goes into a group, and nothing moves.
    pub(crate) fn pick_interaction(&mut self, ui: &egui::Ui, response: &egui::Response, view: View, layout: &CardLayout) {
        // A press that slipped a little still means the object under it.
        if response.clicked() || response.drag_started_by(egui::PointerButton::Primary) {
            let at = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos());
            self.click_selects(layout, view, at, ui.input(|i| i.modifiers.shift));
        }
        if response.double_clicked()
            && let Some(hit) = self.hit(layout, view, response.interact_pointer_pos())
        {
            let id = self.pick(hit, true);
            self.select(vec![id]);
        }
        if response.secondary_clicked() {
            self.watches.target = self.hit(layout, view, response.interact_pointer_pos()).map(|h| self.pick(h, false));
        }
        crate::watches::lasting_menu(response, |ui| self.watch_menu(ui, self.watches.target));
    }

    /// Selects what is at `at`, or nothing; with Shift, adds it to the selection or takes it out.
    fn click_selects(&mut self, layout: &CardLayout, view: View, at: Option<Pos2>, shift: bool) {
        match self.hit(layout, view, at).map(|h| self.pick(h, false)) {
            Some(id) if shift => {
                let mut ids = self.session.selection.clone();
                if let Some(at) = ids.iter().position(|w| *w == id) {
                    ids.remove(at);
                } else {
                    ids.push(id);
                }
                self.select(ids);
            }
            Some(id) => self.select(vec![id]),
            None if !shift => self.select(Vec::new()),
            None => {}
        }
    }

    /// What is selected, outlined without the handles that would change it.
    fn paint_picked(&self, painter: &egui::Painter, view: View, layout: &CardLayout) {
        for p in self.session.selection.iter().filter_map(|id| layout.placed(*id)) {
            // Light under it, to be seen on an object of the same blue.
            crate::turn::paint_quad(painter, view, p.corners(), Stroke::new(5.0, Color32::from_white_alpha(230)));
            crate::turn::paint_quad(painter, view, p.corners(), Stroke::new(2.0, self.palette.accent));
        }
    }

    /// The object whose line in the list the pointer is on.
    fn paint_pointed(&self, painter: &egui::Painter, view: View, layout: &CardLayout) {
        if let Some(p) = self.outline.pointed.and_then(|id| layout.placed(id)) {
            crate::turn::paint_quad(painter, view, p.corners(), Stroke::new(3.0, Color32::from_white_alpha(200)));
            crate::turn::paint_quad(painter, view, p.corners(), Stroke::new(1.5, self.palette.accent));
        }
    }

    /// Marks the canvas while the background layer is being edited.
    fn background_badge(&self, painter: &egui::Painter, card_rect: egui::Rect) {
        painter.rect_stroke(card_rect.expand(2.0), 0.0, Stroke::new(2.0, self.palette.accent), egui::StrokeKind::Outside);
        let name = self
            .session
            .stack()
            .card(self.session.current)
            .and_then(|c| self.session.stack().background(c.background))
            .map_or("", |b| b.name.as_str());
        painter.text(
            card_rect.left_top() - Vec2::new(0.0, 6.0),
            egui::Align2::LEFT_BOTTOM,
            format!("Editing background: {name}"),
            egui::FontId::proportional(12.0),
            self.palette.accent,
        );
    }

    /// Whether `p` belongs to the layer being edited.
    pub(crate) fn on_layer(&self, p: &Placed) -> bool {
        matches!((self.layer, p.owner), (Layer::Card, Owner::Card(_)) | (Layer::Background, Owner::Background(_)))
    }

    fn hit(&self, layout: &CardLayout, view: View, pos: Option<Pos2>) -> Option<WidgetId> {
        let point = view.card_point(pos?);
        layout.hit_where(point, |p| self.on_layer(p))
    }

    /// The single selected widget when it is a line, with its two ends (card units, as it shows).
    fn selected_line(&self, layout: &CardLayout) -> Option<(WidgetId, Point, Point)> {
        let [id] = self.session.selection.as_slice() else { return None };
        let p = layout.placed(*id)?;
        let (a, b) = hs_doc::line_ends(p.rect, p.line?);
        Some((*id, p.transform * a, p.transform * b))
    }

    /// Which end of the single selected line is under `pos`: `true` for its first end.
    fn line_end_at(&self, layout: &CardLayout, view: View, pos: Pos2) -> Option<bool> {
        let (_, a, b) = self.selected_line(layout)?;
        [(true, a), (false, b)].into_iter().find(|(_, e)| view.pos(e.x, e.y).distance(pos) <= HANDLE_REACH).map(|(first, _)| first)
    }

    /// The selected line's ends while one of them is dragged by `d` (Shift: the moving end goes
    /// round the other to the nearest 45 degrees).
    fn dragged_line(&self, d: &Drag, layout: &CardLayout) -> Option<(Point, Point)> {
        let DragKind::LineEnd(first) = d.kind else { return None };
        let (_, a, b) = self.selected_line(layout)?;
        let (moving, fixed) = if first { (a, b) } else { (b, a) };
        let mut moved = moving + hs_geom::Vec2::new(f64::from(d.total().x), f64::from(d.total().y));
        if d.square {
            moved = fixed + crate::tools::octant(moved - fixed);
        }
        Some(if first { (moved, fixed) } else { (fixed, moved) })
    }

    /// The corner handle of the single selected widget under `pos`, if any (a line has end
    /// handles instead).
    fn handle_at(&self, layout: &CardLayout, view: View, pos: Pos2) -> Option<Corner> {
        if self.selected_line(layout).is_some() {
            return None;
        }
        let [id] = self.session.selection.as_slice() else { return None };
        // On its corners as it shows, turned or not.
        let [tl, tr, br, bl] = layout.placed(*id)?.corners();
        [(Corner::TopLeft, tl), (Corner::TopRight, tr), (Corner::BottomLeft, bl), (Corner::BottomRight, br)]
            .into_iter()
            .find(|(_, p)| view.pos(p.x, p.y).distance(pos) <= HANDLE_REACH)
            .map(|(c, _)| c)
    }

    /// Whether `pos` is on something that changes what is selected: a corner, the knob, the end of a line.
    pub(crate) fn on_a_handle(&self, layout: &CardLayout, view: View, pos: Pos2) -> bool {
        self.handle_at(layout, view, pos).is_some() || self.knob_at(layout, view, pos) || self.line_end_at(layout, view, pos).is_some()
    }

    /// What a click on `hit` selects. Groups and instances are taken whole: the outermost one
    /// holding `hit`, unless something on the way down to it is already selected, which stays.
    /// With `deeper` (a double-click) the next group or instance inside the selected one, or
    /// `hit` itself.
    pub(crate) fn pick(&self, hit: WidgetId, deeper: bool) -> WidgetId {
        let st = self.session.stack();
        let Some(path) = st.find_widget(hit).and_then(|(owner, _)| st.widget_path(owner, hit)) else { return hit };
        let whole = |id: &WidgetId| st.find_widget(*id).is_some_and(|(_, w)| w.kind == WidgetKind::Group || w.instance_of.is_some());
        pick_on(&path, &self.session.selection, whole, deeper)
    }

    fn select(&mut self, ids: Vec<WidgetId>) {
        let ids: Vec<u64> = ids.into_iter().map(|w| w.0).collect();
        self.run("widget.select", json!({"ids": ids}));
    }

    fn edit_interaction(&mut self, ui: &egui::Ui, response: &egui::Response, view: View, layout: &CardLayout) {
        match self.tool {
            Tool::Draw(kind) => return self.draw_interaction(ui, response, view, layout, kind),
            Tool::Pen => return self.pen_interaction(ui, response, view, layout),
            Tool::Select if self.nodes.is_some() => return self.node_interaction(ui, response, view, layout),
            // The view moves (crate::viewport); nothing on the card does.
            Tool::Hand | Tool::Note => return,
            Tool::Select => {}
        }
        let shift = ui.input(|i| i.modifiers.shift);
        if response.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos());
            if let Some(first) = origin.and_then(|p| self.line_end_at(layout, view, p)) {
                self.drag = Some(Drag::new(DragKind::LineEnd(first), self.session.selection.clone()));
            } else if let Some(at) = origin.filter(|p| self.knob_at(layout, view, *p)) {
                let mut d = Drag::new(DragKind::Rotate, self.session.selection.clone());
                d.start = view.card_point(at);
                self.drag = Some(d);
            } else if let Some(corner) = origin.and_then(|p| self.handle_at(layout, view, p)) {
                self.drag = Some(Drag::new(DragKind::Resize(corner), self.session.selection.clone()));
            } else if let Some(id) = self.hit(layout, view, origin).map(|h| self.pick(h, false)) {
                if !self.session.selection.contains(&id) {
                    let mut ids = if shift { self.session.selection.clone() } else { Vec::new() };
                    ids.push(id);
                    self.select(ids);
                }
                let stack = self.session.stack();
                let movable: Vec<WidgetId> =
                    self.session.selection.iter().copied().filter(|w| stack.find_widget(*w).is_some_and(|(_, w)| !w.locked)).collect();
                if !movable.is_empty() {
                    self.drag = Some(Drag::new(DragKind::Move, movable));
                }
            } else if let Some(at) = origin {
                // On empty space: an area to select, added to what is selected when Shift is held.
                let mut d = Drag::new(DragKind::Marquee, if shift { self.session.selection.clone() } else { Vec::new() });
                d.start = view.card_point(at);
                self.drag = Some(d);
            }
        }
        if response.dragged()
            && let Some(mut d) = self.drag.take()
        {
            d.delta += response.drag_delta() / view.zoom;
            let free = ui.input(|i| i.modifiers.alt);
            d.square = shift;
            // A line end turned to 45 degrees by Shift is not also pulled onto a guide; a turn
            // never is.
            let exact = (d.square && matches!(d.kind, DragKind::LineEnd(_))) || d.kind == DragKind::Rotate;
            self.snap_drag(&mut d, layout, if free || exact { 0.0 } else { f64::from(SNAP_REACH / view.zoom) });
            d.into = match (d.kind, d.ids.as_slice(), ui.input(|i| i.pointer.latest_pos())) {
                (DragKind::Move, [one], Some(pos)) => {
                    let target = self.container_at(layout, view.card_point(pos), *one);
                    (target != hs_engine::cmd::widget::parent_of(&self.session, *one)).then_some(target)
                }
                _ => None,
            };
            self.drag = Some(d);
        }
        if response.drag_stopped()
            && let Some(d) = self.drag.take()
            && d.total() != Vec2::ZERO
        {
            self.commit_drag(&d, layout);
        }
        // A click on the knob without a turn leaves the selection as it is.
        let on_knob = response.interact_pointer_pos().is_some_and(|p| self.knob_at(layout, view, p));
        if response.clicked() && !on_knob {
            self.click_selects(layout, view, response.interact_pointer_pos(), shift);
        }
        // A double-click on words types them; elsewhere it goes into a group or instance, and on a
        // path already selected it edits its points.
        if response.double_clicked()
            && let Some(hit) = self.hit(layout, view, response.interact_pointer_pos())
            && !self.type_words(hit)
        {
            let id = self.pick(hit, true);
            if self.session.selection == [id] {
                self.edit_points(id);
            } else {
                self.select(vec![id]);
            }
        }
        if response.secondary_clicked()
            && let Some(id) = self.hit(layout, view, response.interact_pointer_pos()).map(|h| self.pick(h, false))
            && !self.session.selection.contains(&id)
        {
            self.select(vec![id]);
        }
        crate::watches::lasting_menu(response, |ui| self.widget_menu(ui));
    }

    pub(crate) fn widget_menu(&mut self, ui: &mut egui::Ui) {
        let selection = self.session.selection.clone();
        if selection.is_empty() {
            ui.label(RichText::new("Nothing selected").color(self.palette.text_muted));
            self.menu_note(ui);
            ui.separator();
            self.watch_menu(ui, None);
            return;
        }
        if ui.button("Duplicate          Ctrl+D").clicked() {
            self.run("widget.duplicate", json!({}));
            ui.close();
        }
        if selection.len() > 1 && ui.button("Group              Ctrl+G").clicked() {
            self.run("widget.group", json!({}));
            ui.close();
        }
        self.menu_note(ui);
        // The style guide's way to interactivity: the artwork stays, a role is attached.
        let (one_kind, one_role) = match selection.as_slice() {
            [one] => self.session.stack().find_widget(*one).map_or((None, None), |(_, w)| (Some(w.kind), w.role)),
            _ => (None, None),
        };
        if one_kind == Some(WidgetKind::Group) && one_role.is_none() && ui.button("Ungroup      Ctrl+Shift+G").clicked() {
            self.run("widget.ungroup", json!({}));
            ui.close();
        }
        if one_kind.is_some() {
            let st = self.session.stack();
            let id = selection[0];
            let is_instance = st.find_widget(id).is_some_and(|(_, w)| w.instance_of.is_some());
            let is_main = hs_doc::components::component_of_main(st, id).is_some();
            if is_instance {
                if ui.button("Reset overrides").clicked() {
                    self.run("component.reset", json!({}));
                    ui.close();
                }
                if ui.button("Detach instance").clicked() {
                    self.run("component.detach", json!({}));
                    ui.close();
                }
            } else if !is_main && ui.button("Create component  Ctrl+Alt+K").clicked() {
                self.run("component.create", json!({}));
                ui.close();
            }
        }
        ui.menu_button("Align", |ui| {
            for (to, label) in [
                ("left", "Left       Alt+A"),
                ("centerX", "Centre     Alt+H"),
                ("right", "Right      Alt+D"),
                ("top", "Top        Alt+W"),
                ("centerY", "Middle     Alt+V"),
                ("bottom", "Bottom     Alt+S"),
            ] {
                if ui.button(label).clicked() {
                    self.run("widget.align", json!({"to": to}));
                    ui.close();
                }
            }
            ui.separator();
            for (axis, label) in [("horizontal", "Distribute across"), ("vertical", "Distribute down")] {
                if ui.add_enabled(selection.len() >= 3, egui::Button::new(label)).clicked() {
                    self.run("widget.distribute", json!({"axis": axis}));
                    ui.close();
                }
            }
        });
        if let [one] = selection.as_slice() {
            ui.menu_button("Watch", |ui| self.watch_properties(ui, *one));
        }
        ui.separator();
        ui.menu_button("Make interactive", |ui| {
            for role in Role::ALL {
                let word = serde_json::to_value(role).unwrap_or_default();
                if ui.selectable_label(one_role == Some(role), role.label()).clicked() {
                    self.run("widget.role", json!({"role": word}));
                    ui.close();
                }
            }
        });
        if one_role.is_some() && ui.button("Detach behavior").on_hover_text("Remove the role; the artwork and its logic stay").clicked() {
            self.run("widget.role", json!({"role": null}));
            ui.close();
        }
        if one_kind == Some(WidgetKind::Button)
            && ui.button("Convert to editable shapes").on_hover_text("A rectangle and a text in a group with the button role").clicked()
        {
            self.run("widget.shapes", json!({}));
            ui.close();
        }
        // The style guide's vector editing: any shape becomes a path whose points can be moved.
        let stack = self.session.stack();
        let shapes = selection.iter().any(|id| {
            stack.find_widget(*id).is_some_and(|(_, w)| {
                matches!(w.kind, WidgetKind::Rectangle | WidgetKind::Ellipse | WidgetKind::Line | WidgetKind::Polygon | WidgetKind::Star)
            })
        });
        if shapes && ui.button("Convert to path").on_hover_text("The same outline as a path, whose points you can edit").clicked() {
            self.run("widget.path", json!({}));
            ui.close();
        }
        if let ([one], Some(WidgetKind::Path)) = (selection.as_slice(), one_kind)
            && ui.button("Edit points          Enter").on_hover_text("Or double-click the path").clicked()
        {
            self.edit_points(*one);
            ui.close();
        }
        ui.separator();
        if let [one] = selection.as_slice() {
            for (label, to) in [("Bring to front", "front"), ("Bring forward", "forward"), ("Send backward", "backward"), ("Send to back", "back")] {
                if ui.button(label).clicked() {
                    self.run("widget.arrange", json!({"id": one.0, "to": to}));
                    ui.close();
                }
            }
        }
        ui.separator();
        if ui.button("Delete             Del").clicked() {
            self.run("widget.delete", json!({}));
            ui.close();
        }
    }

    /// Snaps the gesture in `d` to the edges and centre lines of the layer's other widgets and of
    /// the card, within `reach` card units (0: free), and records the guides to draw.
    fn snap_drag(&self, d: &mut Drag, layout: &CardLayout, reach: f64) {
        let stack = self.session.stack();
        // Neither the dragged widgets nor anything inside them is a target.
        let dragged = |id: WidgetId| d.ids.iter().any(|m| stack.find_widget(*m).is_some_and(|(_, w)| w.find(id).is_some()));
        let targets = self.snap_targets(layout, dragged);
        let delta = d.delta;
        let shifted = |v: Vec2| hs_geom::Vec2::new(f64::from(v.x), f64::from(v.y));
        let free = |d: &mut Drag| {
            d.snap = Vec2::ZERO;
            d.guides.clear();
        };
        let (moving, lines_x, lines_y) = match d.kind {
            DragKind::Move => {
                // The upright box round everything moved, turned or not.
                let Some(r) = d.ids.iter().filter_map(|id| layout.placed(*id).map(Placed::bounds)).reduce(|a, b| a.union(b)) else { return };
                let r = r + shifted(delta);
                (r, snap::xs(r).to_vec(), snap::ys(r).to_vec())
            }
            DragKind::Resize(corner) => {
                let Some(p) = d.ids.first().and_then(|id| layout.placed(*id)) else { return };
                // A turned object's corner moves along its own sides: no guide lines up with it.
                if p.turned() {
                    return free(d);
                }
                let r = resized(p.rect, corner, delta);
                let x = if matches!(corner, Corner::TopLeft | Corner::BottomLeft) { r.x0 } else { r.x1 };
                let y = if matches!(corner, Corner::TopLeft | Corner::TopRight) { r.y0 } else { r.y1 };
                (r, vec![x], vec![y])
            }
            DragKind::LineEnd(first) => {
                let Some((_, a, b)) = self.selected_line(layout) else { return };
                let p = (if first { a } else { b }) + shifted(delta);
                (hs_geom::Rect::from_points(p, p), vec![p.x], vec![p.y])
            }
            DragKind::Rotate | DragKind::Marquee => return free(d),
        };
        let (dx, dy) = if reach > 0.0 { snap::snap(&lines_x, &lines_y, &targets, reach) } else { (0.0, 0.0) };
        d.snap = Vec2::new(dx as f32, dy as f32);
        d.guides = if reach > 0.0 {
            let done = match d.kind {
                DragKind::Move | DragKind::LineEnd(_) => moving + hs_geom::Vec2::new(dx, dy),
                DragKind::Resize(corner) => d.ids.first().and_then(|id| layout.rect(*id)).map_or(moving, |r| resized(r, corner, d.total())),
                DragKind::Rotate | DragKind::Marquee => moving,
            };
            snap::guides(done, &targets)
        } else {
            Vec::new()
        };
    }

    /// What a gesture can snap to: the edges and centre lines of the visible widgets on the layer
    /// being edited (except those `skip` names), of the card, and of what of it the screen leaves free.
    pub(crate) fn snap_targets(&self, layout: &CardLayout, skip: impl Fn(WidgetId) -> bool) -> Vec<hs_geom::Rect> {
        let size = self.session.stack().card_size;
        let mut targets: Vec<hs_geom::Rect> =
            layout.placed.iter().filter(|p| p.visible && self.on_layer(p) && !skip(p.id)).map(Placed::bounds).collect();
        targets.push(hs_geom::Rect::new(0.0, 0.0, size.width, size.height));
        targets.extend(self.session.stack().screen.as_ref().and_then(|s| s.free(size)));
        targets
    }

    fn paint_guides(&self, painter: &egui::Painter, view: View, layout: &CardLayout) {
        let Some(d) = &self.drag else { return };
        // The frame the dragged widget will drop into.
        if let Some(Some(target)) = d.into
            && let Some(p) = layout.placed(target)
        {
            crate::turn::paint_quad(painter, view, p.corners(), Stroke::new(2.5, self.palette.accent));
        }
        paint_guide_lines(painter, view, &d.guides);
        // A marquee: the area, and an outline on each object it would select.
        if d.kind == DragKind::Marquee {
            let (area, ids) = self.marquee(d, layout);
            for p in ids.iter().filter_map(|id| layout.placed(*id)) {
                crate::turn::paint_quad(painter, view, p.corners(), Stroke::new(1.0, self.palette.accent));
            }
            let shown = view.rect(area);
            painter.rect_filled(shown, 0.0, self.palette.accent.gamma_multiply(0.12));
            painter.rect_stroke(shown, 0.0, Stroke::new(1.0, self.palette.accent), egui::StrokeKind::Middle);
        }
    }

    /// The front-most frame or group under `at` on the layer being edited that `moving` could go
    /// into (not itself or anything inside it).
    fn container_at(&self, layout: &CardLayout, at: hs_geom::Point, moving: WidgetId) -> Option<WidgetId> {
        let stack = self.session.stack();
        // A window stays on the card itself.
        if stack.find_widget(moving).is_some_and(|(_, w)| w.is_window()) {
            return None;
        }
        let inside_moving = |id: WidgetId| stack.find_widget(moving).is_some_and(|(_, w)| w.find(id).is_some());
        layout
            .placed
            .iter()
            .rev()
            .find(|p| {
                p.visible
                    && self.on_layer(p)
                    && p.contains(at)
                    && !inside_moving(p.id)
                    // Inside an instance only a slot takes content.
                    && stack.find_widget(p.id).is_some_and(|(_, w)| w.kind.is_container() && (w.master.is_none() || w.slot))
            })
            .map(|p| p.id)
    }

    /// Turns a finished gesture into one command: a move of every dragged widget, a move into or
    /// out of a frame, or a resize.
    fn commit_drag(&mut self, d: &Drag, layout: &CardLayout) {
        if let (Some(target), [id]) = (d.into, d.ids.as_slice())
            && let Some(r) = layout.rect(*id)
        {
            let (x, y) = (r.x0 + f64::from(d.total().x), r.y0 + f64::from(d.total().y));
            self.run("widget.reparent", json!({"id": id.0, "parent": target.map(|t| t.0), "x": x.round(), "y": y.round()}));
            return;
        }
        // A marquee selects; it may start with nothing selected.
        if d.kind == DragKind::Marquee {
            let (_, ids) = self.marquee(d, layout);
            return self.select(ids);
        }
        let Some(p) = d.ids.first().and_then(|id| layout.placed(*id)) else { return };
        let Some((_, w)) = self.session.stack().find_widget(p.id) else { return };
        // A frame is relative to its parent and the layout's rectangle is in layout space: their
        // difference is the parent's corner.
        let offset = p.rect.origin() - w.frame.origin();
        let id = p.id.0;
        match d.kind {
            DragKind::Move => {
                let ids: Vec<u64> = d.ids.iter().map(|w| w.0).collect();
                // Frames move in their parent's space, which a turned parent turns.
                let along = hs_layout::turn(card_vec(d.total()), -(p.angle() - p.rotation));
                let (dx, dy) = (along.x.round(), along.y.round());
                if dx != 0.0 || dy != 0.0 {
                    self.run("widget.nudge", json!({"ids": ids, "dx": dx, "dy": dy}));
                }
            }
            DragKind::Resize(_) if self.settings.in_proportion() => {
                let r = self.reshaped(d, p).0;
                let by = if p.rect.width() > 0.0 { r.width() / p.rect.width() } else { r.height() / p.rect.height().max(1.0) };
                let at = r.origin() - offset;
                self.run("widget.scale", json!({"id": id, "by": by, "x": at.x.round(), "y": at.y.round()}));
            }
            DragKind::Resize(_) => {
                let r = self.reshaped(d, p).0 - offset;
                self.run(
                    "widget.set",
                    json!({"id": id, "x": r.x0.round(), "y": r.y0.round(), "width": r.width().round(), "height": r.height().round()}),
                );
            }
            DragKind::Rotate => {
                let rotation = (self.reshaped(d, p).1 * 10.0).round() / 10.0;
                self.run("widget.set", json!({"id": id, "rotation": rotation}));
            }
            DragKind::LineEnd(_) => {
                let Some((a, b)) = self.dragged_line(d, layout) else { return };
                // The ends as they show, back in the parent's space: the line takes no turn of its own.
                let back = p.parent_transform().inverse();
                let (r, rising) = line_through(back * a, back * b);
                let r = r - offset;
                self.run(
                    "widget.set",
                    json!({
                        "id": id, "x": r.x0.round(), "y": r.y0.round(), "width": r.width().round(), "height": r.height().round(),
                        "rotation": 0, "props": {"rising": rising}
                    }),
                );
            }
            DragKind::Marquee => {}
        }
    }

    /// The rectangle (layout space) and rotation `p` has during the resize or turn in `d`.
    fn reshaped(&self, d: &Drag, p: &Placed) -> (hs_geom::Rect, f64) {
        // In proportion, measured along the object's own sides.
        let even = |corner, delta: hs_geom::Vec2| {
            if self.settings.in_proportion() {
                hs_layout::turn(in_shape(p.rect, corner, hs_layout::turn(delta, -p.angle())), p.angle())
            } else {
                delta
            }
        };
        match d.kind {
            DragKind::Resize(corner) if p.turned() => {
                (crate::turn::resized_turned(p.rect, corner, even(corner, card_vec(d.delta)), p.rotation, p.angle()), p.rotation)
            }
            DragKind::Resize(corner) => {
                let by = even(corner, card_vec(d.total()));
                (resized(p.rect, corner, Vec2::new(by.x as f32, by.y as f32)), p.rotation)
            }
            DragKind::Rotate => (p.rect, crate::turn::turned_to(p.rotation, p.centre(), d.start, d.start + card_vec(d.delta), d.square)),
            DragKind::Move | DragKind::LineEnd(_) | DragKind::Marquee => (p.rect, p.rotation),
        }
    }

    /// The area a marquee drag covers (card units), and the objects it selects: those it starts
    /// with, and every visible top-level object on the layer being edited that it touches.
    fn marquee(&self, d: &Drag, layout: &CardLayout) -> (hs_geom::Rect, Vec<WidgetId>) {
        let area = hs_geom::Rect::from_points(d.start, d.start + card_vec(d.delta));
        let mut ids = d.ids.clone();
        for p in layout.placed.iter().filter(|p| p.visible && p.depth == 0 && self.on_layer(p)) {
            let b = p.bounds();
            let touches = b.x0 <= area.x1 && b.x1 >= area.x0 && b.y0 <= area.y1 && b.y1 >= area.y0;
            if touches && !ids.contains(&p.id) {
                ids.push(p.id);
            }
        }
        (area, ids)
    }

    fn paint_selection(&self, painter: &egui::Painter, view: View, layout: &CardLayout) {
        // Editing a path's points shows the points instead (crate::pen).
        if self.nodes.is_some() {
            return;
        }
        let accent = self.palette.accent;
        // One line: the line itself and a handle on each end (a box round it says little).
        if let Some((_, a, b)) = self.selected_line(layout)
            && !matches!(&self.drag, Some(d) if d.kind == DragKind::Move)
        {
            let (a, b) = self.drag.as_ref().and_then(|d| self.dragged_line(d, layout)).unwrap_or((a, b));
            let (a, b) = (view.pos(a.x, a.y), view.pos(b.x, b.y));
            painter.line_segment([a, b], Stroke::new(1.5, accent));
            paint::handle(painter, a, accent);
            paint::handle(painter, b, accent);
            return;
        }
        for id in &self.session.selection {
            let Some(p) = layout.placed(*id) else { continue };
            // Components and their instances are outlined in violet, as design tools do.
            let st = self.session.stack();
            let component =
                st.find_widget(*id).is_some_and(|(_, w)| w.instance_of.is_some()) || hs_doc::components::component_of_main(st, *id).is_some();
            let accent = if component { crate::components_ui::COMPONENT } else { accent };
            let stroke = Stroke::new(1.5, accent);
            match &self.drag {
                Some(d) if d.kind == DragKind::Move && d.ids.contains(id) => {
                    let shift = card_vec(d.total());
                    crate::turn::paint_quad(painter, view, p.corners().map(|c| c + shift), stroke);
                }
                Some(d) if matches!(d.kind, DragKind::Resize(_) | DragKind::Rotate) && d.ids.contains(id) => {
                    let (rect, rotation) = self.reshaped(d, p);
                    let after = Placed { transform: p.transform_at(rect, rotation), rect, rotation, ..p.clone() };
                    crate::turn::paint_quad(painter, view, after.corners(), stroke);
                    if d.kind == DragKind::Rotate {
                        let at = crate::turn::knob(&after, view).1 + Vec2::new(10.0, -10.0);
                        painter.text(at, egui::Align2::LEFT_BOTTOM, format!("{rotation:.0}°"), egui::FontId::proportional(12.0), accent);
                    }
                }
                _ if self.session.selection.len() == 1 => crate::turn::paint_selected(painter, view, p, self.turnable(layout).is_some(), accent),
                _ => crate::turn::paint_quad(painter, view, p.corners(), stroke),
            }
        }
    }
}

/// An egui movement as a card vector.
fn card_vec(v: Vec2) -> hs_geom::Vec2 {
    hs_geom::Vec2::new(f64::from(v.x), f64::from(v.y))
}

/// Smart guides: thin pink lines where edges or centres line up.
pub(crate) fn paint_guide_lines(painter: &egui::Painter, view: View, guides: &[Guide]) {
    let stroke = Stroke::new(1.0, Color32::from_rgb(0xff, 0x4f, 0x8b));
    for g in guides {
        let (a, b) = match *g {
            Guide::Vertical { x, y0, y1 } => (view.pos(x, y0), view.pos(x, y1)),
            Guide::Horizontal { y, x0, x1 } => (view.pos(x0, y), view.pos(x1, y)),
        };
        painter.line_segment([a, b], stroke);
    }
}

/// `delta` for `corner` of `r` turned into the nearest one that keeps the shape of `r`: the side that
/// changes the most says how much.
fn in_shape(r: hs_geom::Rect, corner: Corner, delta: hs_geom::Vec2) -> hs_geom::Vec2 {
    let (w, h) = (r.width().max(1.0), r.height().max(1.0));
    let sx = if matches!(corner, Corner::TopLeft | Corner::BottomLeft) { -1.0 } else { 1.0 };
    let sy = if matches!(corner, Corner::TopLeft | Corner::TopRight) { -1.0 } else { 1.0 };
    let (across, down) = (sx * delta.x / w, sy * delta.y / h);
    let more = if across.abs() >= down.abs() { across } else { down }.max(MIN_SIDE / w.min(h) - 1.0);
    hs_geom::Vec2::new(sx * more * w, sy * more * h)
}

/// `r` with `corner` moved by `delta` (card units), never smaller than [`MIN_SIDE`].
pub(crate) fn resized(r: hs_geom::Rect, corner: Corner, delta: Vec2) -> hs_geom::Rect {
    let (dx, dy) = (f64::from(delta.x), f64::from(delta.y));
    let (mut x0, mut y0, mut x1, mut y1) = (r.x0, r.y0, r.x1, r.y1);
    match corner {
        Corner::TopLeft => {
            x0 = (x0 + dx).min(x1 - MIN_SIDE);
            y0 = (y0 + dy).min(y1 - MIN_SIDE);
        }
        Corner::TopRight => {
            x1 = (x1 + dx).max(x0 + MIN_SIDE);
            y0 = (y0 + dy).min(y1 - MIN_SIDE);
        }
        Corner::BottomLeft => {
            x0 = (x0 + dx).min(x1 - MIN_SIDE);
            y1 = (y1 + dy).max(y0 + MIN_SIDE);
        }
        Corner::BottomRight => {
            x1 = (x1 + dx).max(x0 + MIN_SIDE);
            y1 = (y1 + dy).max(y0 + MIN_SIDE);
        }
    }
    hs_geom::Rect::new(x0, y0, x1, y1)
}

#[cfg(test)]
mod tests {
    use egui::Vec2;
    use hs_geom::Rect;

    use super::{pick_on, resized};
    use crate::app::Corner;

    #[test]
    fn a_click_takes_groups_whole_and_a_double_click_goes_in() {
        use hs_doc::WidgetId as W;
        // A group (1) holding a group (2) holding a text (3); 1 and 2 are taken whole.
        let path = [W(1), W(2), W(3)];
        let whole = |id: &W| id.0 < 3;
        assert_eq!(pick_on(&path, &[], whole, false), W(1), "the outermost group");
        assert_eq!(pick_on(&path, &[W(1)], whole, false), W(1), "a selected group stays");
        assert_eq!(pick_on(&path, &[W(1)], whole, true), W(2), "a double-click goes one group in");
        assert_eq!(pick_on(&path, &[W(2)], whole, true), W(3), "then to the shape itself");
        assert_eq!(pick_on(&path, &[W(3)], whole, false), W(3), "a selected shape stays");
        assert_eq!(pick_on(&path, &[W(9)], whole, false), W(1), "something else selected: back out");
        // A shape on its own, or in a frame (not taken whole), is taken directly.
        assert_eq!(pick_on(&[W(5)], &[], |_| false, false), W(5));
        assert_eq!(pick_on(&[W(4), W(5)], &[], |_| false, false), W(5));
    }

    #[test]
    fn a_corner_pulled_in_proportion_keeps_the_shape() {
        let r = Rect::new(10.0, 10.0, 110.0, 60.0);
        let v = hs_geom::Vec2::new;
        // The side that changes the most says how much, from every corner.
        assert_eq!(super::in_shape(r, Corner::BottomRight, v(20.0, 0.0)), v(20.0, 10.0));
        assert_eq!(super::in_shape(r, Corner::BottomRight, v(5.0, 25.0)), v(50.0, 25.0));
        assert_eq!(super::in_shape(r, Corner::TopLeft, v(-20.0, 3.0)), v(-20.0, -10.0));
        assert_eq!(super::in_shape(r, Corner::TopRight, v(-1000.0, 0.0)), v(-92.0, 46.0), "no smaller than it can be");
    }

    #[test]
    fn resize_moves_one_corner_and_keeps_a_minimum() {
        let r = Rect::new(10.0, 10.0, 110.0, 60.0);
        assert_eq!(resized(r, Corner::BottomRight, Vec2::new(20.0, -10.0)), Rect::new(10.0, 10.0, 130.0, 50.0));
        assert_eq!(resized(r, Corner::TopLeft, Vec2::new(-5.0, 5.0)), Rect::new(5.0, 15.0, 110.0, 60.0));
        assert_eq!(resized(r, Corner::TopRight, Vec2::new(-500.0, 0.0)), Rect::new(10.0, 10.0, 14.0, 60.0));
    }
}
