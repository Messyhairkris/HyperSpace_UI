//! Windows: a frame at the top of a card or background that is not always there. It opens over the card, one of
//! three ways, and closes again; what is in it is drawn like anything else.
//!
//! What a window is belongs to the stack ([`Window`], in [`crate::Widget::window`]). Whether it is open does not:
//! [`Open`] is never written into a file, and two stacks that differ only in it are the same, so opening a window is
//! no step for Undo and nothing to save.

use serde::{Deserialize, Serialize};

use crate::{CardId, Owner, Rect, Size, Stack, Widget, WidgetId, WidgetKind};

/// How a window comes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowKind {
    /// Where it was drawn.
    #[default]
    PopUp,
    /// Under the object that opened it, or over it where there is no room below; where it was drawn when no object did.
    Dropdown,
    /// Along one edge of the card, as long as that is.
    Side,
}

impl WindowKind {
    pub const ALL: [WindowKind; 3] = [WindowKind::PopUp, WindowKind::Dropdown, WindowKind::Side];

    pub fn label(self) -> &'static str {
        match self {
            WindowKind::PopUp => "Pop-up",
            WindowKind::Dropdown => "Dropdown",
            WindowKind::Side => "Side panel",
        }
    }
}

/// The edge of the card a side panel is along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];

    pub fn label(self) -> &'static str {
        match self {
            Edge::Left => "Left",
            Edge::Right => "Right",
            Edge::Top => "Top",
            Edge::Bottom => "Bottom",
        }
    }

    /// The edge of a card `of` that `r` is nearest to.
    pub fn nearest(r: Rect, of: Size) -> Edge {
        let gaps = [(Edge::Left, r.x0), (Edge::Right, of.width - r.x1), (Edge::Top, r.y0), (Edge::Bottom, of.height - r.y1)];
        gaps.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).map_or(Edge::Left, |(e, _)| e)
    }
}

/// What makes a frame a window. Written as its kind alone (`"dropdown"`), the rest is as is usual for that kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Said", rename_all = "camelCase")]
pub struct Window {
    pub kind: WindowKind,
    /// For a side panel.
    #[serde(skip_serializing_if = "is_left")]
    pub edge: Edge,
    /// The card behind it is darker and cannot be used while it is open.
    pub dims: bool,
    /// A click beside it closes it, and so does Esc.
    pub click_away: bool,
}

fn is_left(e: &Edge) -> bool {
    *e == Edge::Left
}

/// A window as it may be written.
#[derive(Deserialize)]
#[serde(untagged)]
enum Said {
    Kind(WindowKind),
    #[serde(rename_all = "camelCase")]
    Full {
        #[serde(default)]
        kind: WindowKind,
        #[serde(default)]
        edge: Edge,
        dims: Option<bool>,
        click_away: Option<bool>,
    },
}

impl From<Said> for Window {
    fn from(s: Said) -> Window {
        match s {
            Said::Kind(kind) => Window::new(kind),
            Said::Full { kind, edge, dims, click_away } => {
                let usual = Window::new(kind);
                Window { edge, dims: dims.unwrap_or(usual.dims), click_away: click_away.unwrap_or(usual.click_away), ..usual }
            }
        }
    }
}

impl Window {
    /// As is usual for its kind: a menu leaves the card as it is, the others darken it; a click beside closes them all.
    pub fn new(kind: WindowKind) -> Window {
        Window { kind, edge: Edge::Left, dims: kind != WindowKind::Dropdown, click_away: true }
    }

    /// Where a side panel of `size` stands on a card `of`; none for the other kinds.
    pub fn along(&self, size: Size, of: Size) -> Option<Rect> {
        let (w, h) = (size.width.min(of.width), size.height.min(of.height));
        (self.kind == WindowKind::Side).then(|| match self.edge {
            Edge::Left => Rect::new(0.0, 0.0, w, of.height),
            Edge::Right => Rect::new(of.width - w, 0.0, of.width, of.height),
            Edge::Top => Rect::new(0.0, 0.0, of.width, h),
            Edge::Bottom => Rect::new(0.0, of.height - h, of.width, of.height),
        })
    }
}

/// The space between a dropdown and what opened it, in card units.
const GAP: f64 = 4.0;

/// Where a dropdown of `size` opens for an object at `by` on a card `of`: under it, its left edges in line; over it
/// where it does not fit below and does above; moved in from the card's edges.
pub fn under(by: Rect, size: Size, of: Size) -> Rect {
    let below = by.y1 + GAP;
    let y = if below + size.height > of.height && by.y0 - GAP - size.height >= 0.0 { by.y0 - GAP - size.height } else { below };
    let within = |at: f64, long: f64, room: f64| at.min(room - long).max(0.0);
    Rect::from_origin_size((within(by.x0, size.width, of.width), within(y, size.height, of.height)), size)
}

/// How a window came to be open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// The higher, the further to the front.
    pub order: u32,
    /// The object that opened it.
    pub by: Option<WidgetId>,
}

/// Whether a window is open: known while a stack is in use, and no part of what the stack is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Open(pub Option<Opening>);

impl PartialEq for Open {
    fn eq(&self, _: &Open) -> bool {
        true
    }
}

impl Widget {
    pub fn is_window(&self) -> bool {
        self.window.is_some() && self.kind == WidgetKind::Frame
    }

    /// Whether it shows, where what it is in does: a window while it is open, anything else unless it is hidden.
    pub fn shows(&self) -> bool {
        if self.is_window() { self.open.0.is_some() } else { self.visible }
    }
}

impl Stack {
    /// The windows of `card` and its background, open or not.
    pub fn windows(&self, card: CardId) -> Vec<(Owner, &Widget)> {
        let Some(c) = self.card(card) else { return Vec::new() };
        let behind = self.background(c.background).map_or(&[][..], |b| b.widgets.as_slice()).iter().map(|w| (Owner::Background(c.background), w));
        behind.chain(c.widgets.iter().map(|w| (Owner::Card(card), w))).filter(|(_, w)| w.is_window()).collect()
    }

    /// Those that are open, the front-most last.
    pub fn open_windows(&self, card: CardId) -> Vec<(Owner, &Widget)> {
        let mut open: Vec<_> = self.windows(card).into_iter().filter_map(|(o, w)| Some((w.open.0?.order, o, w))).collect();
        open.sort_by_key(|(order, ..)| *order);
        open.into_iter().map(|(_, o, w)| (o, w)).collect()
    }

    /// The window `id` is in, or is.
    pub fn window_of(&self, id: WidgetId) -> Option<&Widget> {
        let (owner, _) = self.find_widget(id)?;
        self.widgets(owner)?.iter().find(|w| w.is_window() && w.find(id).is_some())
    }

    /// Opens the window `id`, or brings it to the front. `false` when it is no window.
    pub fn open_window(&mut self, id: WidgetId, by: Option<WidgetId>) -> bool {
        let highest = self.each_top().filter_map(|w| w.open.0).map(|o| o.order).max().unwrap_or(0);
        let Some(w) = self.each_top_mut().find(|w| w.id == id && w.is_window()) else { return false };
        w.open = Open(Some(Opening { order: highest + 1, by }));
        true
    }

    /// Closes the windows `which` says; whether any was open.
    pub fn close_windows(&mut self, which: impl Fn(&Widget) -> bool) -> bool {
        let mut any = false;
        for w in self.each_top_mut().filter(|w| w.open.0.is_some()) {
            if which(w) {
                w.open = Open(None);
                any = true;
            }
        }
        any
    }

    fn each_top(&self) -> impl Iterator<Item = &Widget> {
        self.cards.iter().flat_map(|c| &c.widgets).chain(self.backgrounds.iter().flat_map(|b| &b.widgets))
    }

    fn each_top_mut(&mut self) -> impl Iterator<Item = &mut Widget> {
        self.cards.iter_mut().flat_map(|c| &mut c.widgets).chain(self.backgrounds.iter_mut().flat_map(|b| &mut b.widgets))
    }

    /// Keeps windows as they are to be after any change: a side panel along its edge, a frame inside another object a
    /// box again, and none open but on the card `shown`.
    pub fn settle_windows(&mut self, shown: CardId) {
        let of = self.card_size;
        for w in self.each_top_mut() {
            if let Some(r) = w.window.and_then(|win| win.along(w.frame.size(), of)).filter(|r| *r != w.frame) {
                let was = w.frame.size();
                w.frame = r;
                crate::pins::follow(w, was);
            }
            for c in &mut w.children {
                c.walk_mut(&mut |c| c.window = None);
            }
        }
        let here: Vec<WidgetId> = self.windows(shown).iter().map(|(_, w)| w.id).collect();
        self.close_windows(|w| !here.contains(&w.id));
    }
}

#[cfg(test)]
mod tests {
    use super::{Edge, Window, WindowKind, under};
    use crate::{Owner, Rect, Size, Stack, Widget, WidgetId, WidgetKind};

    fn stack(kinds: &[WindowKind]) -> (Stack, Vec<WidgetId>) {
        let mut s = Stack::new("S");
        let card = s.cards[0].id;
        let ids: Vec<WidgetId> = kinds.iter().map(|_| WidgetId(s.alloc_id())).collect();
        for (id, kind) in ids.iter().zip(kinds) {
            let mut w = Widget::new(*id, WidgetKind::Frame, "W", Rect::new(100.0, 100.0, 300.0, 250.0));
            w.window = Some(Window::new(*kind));
            s.widgets_mut(Owner::Card(card)).unwrap().push(w);
        }
        (s, ids)
    }

    #[test]
    fn a_window_is_written_short_or_in_full() {
        let read = |j: serde_json::Value| serde_json::from_value::<Window>(j).unwrap();
        assert_eq!(read(serde_json::json!("dropdown")), Window { kind: WindowKind::Dropdown, edge: Edge::Left, dims: false, click_away: true });
        let side = read(serde_json::json!({"kind": "side", "edge": "right", "clickAway": false}));
        assert_eq!(side, Window { kind: WindowKind::Side, edge: Edge::Right, dims: true, click_away: false });
        assert_eq!(serde_json::to_value(side).unwrap(), serde_json::json!({"kind": "side", "edge": "right", "dims": true, "clickAway": false}));
        assert!(serde_json::from_value::<Window>(serde_json::json!("cellar")).is_err());
    }

    #[test]
    fn whether_it_is_open_is_no_part_of_the_stack() {
        let (mut s, ids) = stack(&[WindowKind::PopUp, WindowKind::PopUp]);
        let (before, card) = (s.clone(), s.cards[0].id);
        assert!(s.open_window(ids[1], None) && s.open_window(ids[0], Some(ids[1])));
        let open = |s: &Stack| s.open_windows(card).iter().map(|(_, w)| w.id).collect::<Vec<_>>();
        assert_eq!(open(&s), [ids[1], ids[0]], "the last one opened is in front");
        assert!(s == before && !serde_json::to_string(&s).unwrap().contains("open"));
        assert!(!s.open_window(WidgetId(999), None));
        // On to the front again; then one is closed, and the rest when another card is shown.
        s.open_window(ids[1], None);
        assert_eq!(open(&s), [ids[0], ids[1]]);
        assert!(s.close_windows(|w| w.id == ids[0]));
        assert_eq!(open(&s), [ids[1]]);
        s.settle_windows(card);
        assert_eq!(open(&s), [ids[1]]);
        s.settle_windows(crate::CardId(999));
        assert!(open(&s).is_empty() && !s.close_windows(|_| true));
    }

    #[test]
    fn a_dropdown_finds_room_and_a_side_panel_its_edge() {
        let of = Size::new(800.0, 600.0);
        let size = Size::new(200.0, 150.0);
        // Each row: what opened it, and where the corner of the dropdown is.
        for (by, at) in [
            (Rect::new(100.0, 40.0, 180.0, 70.0), (100.0, 74.0)),
            (Rect::new(700.0, 40.0, 780.0, 70.0), (600.0, 74.0)),
            (Rect::new(100.0, 500.0, 180.0, 530.0), (100.0, 346.0)),
        ] {
            let r = under(by, size, of);
            assert_eq!(((r.x0, r.y0), r.size()), (at, size), "{by:?}");
        }
        // No room below or above: as far down as it goes.
        assert_eq!(under(Rect::new(0.0, 100.0, 50.0, 130.0), Size::new(100.0, 580.0), of).y0, 20.0);
        let (mut s, ids) = stack(&[WindowKind::Side]);
        let card = s.cards[0].id;
        for (edge, want) in [
            (Edge::Left, Rect::new(0.0, 0.0, 200.0, 600.0)),
            (Edge::Right, Rect::new(600.0, 0.0, 800.0, 600.0)),
            (Edge::Top, Rect::new(0.0, 0.0, 800.0, 600.0)),
        ] {
            s.find_widget_mut(ids[0]).unwrap().window.as_mut().unwrap().edge = edge;
            s.settle_windows(card);
            assert_eq!(s.find_widget(ids[0]).unwrap().1.frame, want, "{edge:?}");
        }
        assert_eq!(Edge::nearest(Rect::new(560.0, 100.0, 780.0, 500.0), of), Edge::Right);
        assert_eq!(Edge::nearest(Rect::new(300.0, 420.0, 500.0, 590.0), of), Edge::Bottom);
    }

    #[test]
    fn a_window_put_into_another_object_is_a_box() {
        let (mut s, ids) = stack(&[WindowKind::PopUp, WindowKind::PopUp]);
        let card = s.cards[0].id;
        let list = s.widgets_mut(Owner::Card(card)).unwrap();
        let inner = list.remove(1);
        list[0].children.push(inner);
        s.settle_windows(card);
        assert!(s.find_widget(ids[1]).unwrap().1.window.is_none() && s.window_of(ids[1]).is_some_and(|w| w.id == ids[0]));
    }
}
