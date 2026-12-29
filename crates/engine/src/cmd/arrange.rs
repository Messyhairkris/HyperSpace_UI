//! Align and distribute (the style guide's precision tools), over the Crew's `hs_geom::align`:
//! the selected objects line up with each other or with their container, or the spaces between
//! them become equal. One undo step each.

use hs_doc::WidgetId;
use hs_geom::align::{self, Align, Axis, Rect as Box};
use serde_json::{Value, json};

use super::CommandSpec;
use super::params::{opt_f64, opt_str, req_str};
use super::widget::{ids_or_selection, parent_of};
use crate::{EngineError, Result, Session, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "widget.align",
            "Align",
            "{ids?: [widget id] (default the selection), to: left|centerX|right|top|centerY|bottom, within?: \"selection\"|\"container\"} (lines objects that share a container up with each other - the box round them all - or, for one object or with within container, with the frame, group or card holding them; returns {moved})",
            true,
            align_cmd
        ),
        spec!(
            "widget.distribute",
            "Distribute",
            "{ids?, axis: horizontal|vertical} (three or more objects that share a container: the first and last stay, the ones between move so every gap is equal; returns {moved})",
            true,
            distribute
        ),
        spec!(
            "widget.space",
            "Space evenly",
            "{ids?, axis: horizontal|vertical, gap: number} (objects that share a container, in order along the axis: the first stays, each next one sits `gap` after the one before; returns {moved})",
            true,
            space
        ),
    ]
}

/// The objects' frames, which must share a container that does not place them itself; and the
/// container's own box in the same coordinates.
fn boxes(cmd: &'static str, s: &Session, ids: &[WidgetId]) -> Result<(Vec<Box>, Box)> {
    let st = s.stack();
    let parent = parent_of(s, ids[0]);
    let owner = st.find_widget(ids[0]).map(|(o, _)| o);
    if ids.iter().any(|id| parent_of(s, *id) != parent || st.find_widget(*id).map(|(o, _)| o) != owner) {
        return Err(EngineError::BadParams { cmd, msg: "align objects that share a container: the same card layer, frame or group".into() });
    }
    let container = match parent {
        Some(pid) => {
            let (_, p) = st.find_widget(pid).ok_or_else(|| EngineError::NotFound(pid.to_string()))?;
            if p.layout.is_some() {
                return Err(EngineError::Refused("the objects are in an Auto Layout frame, which places them itself".into()));
            }
            Box { x0: 0.0, y0: 0.0, x1: p.frame.width(), y1: p.frame.height() }
        }
        None => Box { x0: 0.0, y0: 0.0, x1: st.card_size.width, y1: st.card_size.height },
    };
    let frames = ids
        .iter()
        .map(|id| st.find_widget(*id).map(|(_, w)| Box { x0: w.frame.x0, y0: w.frame.y0, x1: w.frame.x1, y1: w.frame.y1 }))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| EngineError::NotFound("widget".into()))?;
    Ok((frames, container))
}

/// Moves each object by its `(dx, dy)`, locked ones excepted; how many moved.
fn apply(s: &mut Session, ids: &[WidgetId], moves: &[(f64, f64)]) -> usize {
    let mut moved = 0;
    for (id, (dx, dy)) in ids.iter().zip(moves) {
        if (*dx, *dy) == (0.0, 0.0) {
            continue;
        }
        if let Some(w) = s.stack_mut().find_widget_mut(*id)
            && !w.locked
        {
            w.frame = w.frame + hs_geom::Vec2::new(*dx, *dy);
            moved += 1;
        }
    }
    moved
}

fn axis(cmd: &'static str, p: &Value) -> Result<Axis> {
    match req_str(cmd, p, "axis")? {
        "horizontal" => Ok(Axis::Horizontal),
        "vertical" => Ok(Axis::Vertical),
        other => Err(EngineError::BadParams { cmd, msg: format!("`axis` must be horizontal or vertical, not `{other}`") }),
    }
}

fn align_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.align";
    let ids = ids_or_selection(ID, s, p)?;
    let to = match req_str(ID, p, "to")? {
        "left" => Align::Left,
        "centerX" => Align::CenterX,
        "right" => Align::Right,
        "top" => Align::Top,
        "centerY" => Align::CenterY,
        "bottom" => Align::Bottom,
        other => {
            return Err(EngineError::BadParams { cmd: ID, msg: format!("`to` must be left, centerX, right, top, centerY or bottom, not `{other}`") });
        }
    };
    let (frames, container) = boxes(ID, s, &ids)?;
    let within = match opt_str(ID, p, "within")? {
        Some("container") => Some(container),
        Some("selection") => None,
        None if ids.len() == 1 => Some(container),
        None => None,
        Some(other) => return Err(EngineError::BadParams { cmd: ID, msg: format!("`within` must be selection or container, not `{other}`") }),
    };
    let moves = align::align(&frames, to, within);
    Ok(json!({"moved": apply(s, &ids, &moves)}))
}

fn distribute(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.distribute";
    let ids = ids_or_selection(ID, s, p)?;
    let axis = axis(ID, p)?;
    if ids.len() < 3 {
        return Err(EngineError::BadParams { cmd: ID, msg: "select three or more objects to distribute".into() });
    }
    let (frames, _) = boxes(ID, s, &ids)?;
    let moves = align::distribute(&frames, axis);
    Ok(json!({"moved": apply(s, &ids, &moves)}))
}

fn space(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "widget.space";
    let ids = ids_or_selection(ID, s, p)?;
    let axis = axis(ID, p)?;
    let gap = opt_f64(ID, p, "gap")?.unwrap_or(16.0);
    let (frames, _) = boxes(ID, s, &ids)?;
    let moves = align::space(&frames, axis, gap);
    Ok(json!({"moved": apply(s, &ids, &moves)}))
}

#[cfg(test)]
mod tests {
    use hs_doc::WidgetId;
    use serde_json::json;

    use crate::Session;

    fn add(s: &mut Session, x: f64, y: f64, w: f64) -> u64 {
        s.execute("widget.add", &json!({"kind": "rectangle", "x": x, "y": y, "width": w, "height": 20})).unwrap()["id"].as_u64().unwrap()
    }

    fn x(s: &Session, id: u64) -> (f64, f64) {
        let f = s.stack().find_widget(WidgetId(id)).unwrap().1.frame;
        (f.x0, f.y0)
    }

    #[test]
    fn align_distribute_and_space_move_the_selection() {
        let mut s = Session::untitled();
        let (a, b, c) = (add(&mut s, 0.0, 0.0, 10.0), add(&mut s, 22.0, 30.0, 10.0), add(&mut s, 100.0, 60.0, 10.0));
        s.execute("widget.distribute", &json!({"ids": [a, b, c], "axis": "horizontal"})).unwrap();
        assert_eq!(x(&s, b).0, 50.0, "equal gaps of 40");
        s.execute("widget.align", &json!({"ids": [a, b, c], "to": "top"})).unwrap();
        assert_eq!((x(&s, a).1, x(&s, b).1, x(&s, c).1), (0.0, 0.0, 0.0));
        s.execute("widget.space", &json!({"ids": [a, b, c], "axis": "horizontal", "gap": 5})).unwrap();
        assert_eq!((x(&s, b).0, x(&s, c).0), (15.0, 30.0));
        // One object aligns with the card: 800 wide by default, so its right edge at 800.
        s.execute("widget.align", &json!({"ids": [c], "to": "right"})).unwrap();
        assert_eq!(x(&s, c).0, 790.0);
        assert!(s.undo());
        assert_eq!(x(&s, c).0, 30.0, "one undo step");
        assert!(s.execute("widget.distribute", &json!({"ids": [a, b], "axis": "horizontal"})).is_err());
    }

    #[test]
    fn pinned_objects_follow_a_resized_frame_and_card() {
        let mut s = Session::untitled();
        let f = s.execute("widget.add", &json!({"kind": "frame", "x": 0, "y": 0, "width": 200, "height": 100})).unwrap()["id"].as_u64().unwrap();
        let close = s.execute("widget.add", &json!({"kind": "rectangle", "parent": f, "x": 170, "y": 10, "width": 20, "height": 20})).unwrap()["id"]
            .as_u64()
            .unwrap();
        s.execute("widget.set", &json!({"id": close, "pins": {"horizontal": "end"}})).unwrap();
        s.execute("widget.set", &json!({"id": f, "width": 300})).unwrap();
        assert_eq!(x(&s, close).0, 270.0, "still 10 from the right edge");
        // The card grows: a banner pinned to both sides stretches with it.
        let banner = add(&mut s, 0.0, 0.0, 800.0);
        s.execute("widget.set", &json!({"id": banner, "pins": {"horizontal": "both"}})).unwrap();
        s.execute("stack.set", &json!({"width": 1000})).unwrap();
        assert_eq!(s.stack().find_widget(WidgetId(banner)).unwrap().1.frame.width(), 1000.0);
        assert_eq!(x(&s, f).0, 0.0, "unpinned objects stay at the left");
        assert!(s.undo());
        assert_eq!(s.stack().find_widget(WidgetId(banner)).unwrap().1.frame.width(), 800.0);
    }
}
