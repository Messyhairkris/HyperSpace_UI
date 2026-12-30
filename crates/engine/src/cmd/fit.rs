//! For `stack.check`: words that do not fit where they are. An agent sees nothing of what it makes, and a person
//! does not see the card they are not on: so words that are cut off, words that lie over other words, and words too
//! pale for what they are on, are said.
//! How much room they take comes from [`hs_doc::words`].

use hs_doc::words::{INSET, height};
use hs_doc::{CardId, Color, Owner, Paint, Rect, TextAlign, Widget, WidgetId, WidgetKind};
use hs_format::StackFile;

/// Something shown on a card, in the order it is painted.
struct Shown<'a> {
    /// The object, or the control it is a part of.
    of: &'a Widget,
    at: Rect,
    /// Where its words are, when it has any.
    ink: Option<Rect>,
    /// Whether nothing can be seen through it.
    solid: bool,
    /// What it is painted with, when that is one colour and an opacity; `Err` for a picture or a gradient, on which
    /// no one colour is under the words.
    paint: Result<Option<(Color, f64)>, ()>,
}

/// Words that stand out less than this from what is under them are hard to read, large ones less than that; and
/// what is easy to read. The guideline for web pages asks 4.5 of small and 3 of large ones; quiet captions below that
/// are common and wanted, so only what is hard to read is said.
const PALE: f64 = 3.0;
const PALE_LARGE: f64 = 2.3;
const EASY: f64 = 4.5;
const LARGE: f64 = 24.0;

/// Says so when the words of `w`, painted at `ink`, are too pale for what is `under` them on a card of colour `fill`.
fn pale((w, of): (&Widget, &Widget), ink: Rect, under: &[Shown], fill: Color, out: &mut Vec<(WidgetId, String)>) {
    // The example in an empty input is meant to be faint.
    if w.name.eq_ignore_ascii_case("placeholder") || w.style.opacity < 0.3 {
        return;
    }
    let middle = ink.center();
    let mut on = Some(fill);
    for s in under.iter().filter(|s| s.at.contains(middle)) {
        on = match s.paint {
            Err(()) => None,
            // Something that covers all of it hides what was there, also a picture.
            Ok(Some((c, opacity))) if c.a == 255 && opacity >= 0.99 => Some(c),
            Ok(Some((c, opacity))) => on.map(|on| hs_doc::style::blend(c, on, opacity)),
            Ok(None) => on,
        };
    }
    let Some(on) = on else { return };
    let seen = hs_doc::style::blend(w.style.text_color, on, w.style.opacity);
    let (stands, least) = (hs_doc::style::contrast(seen, on), if w.style.font_size >= LARGE { PALE_LARGE } else { PALE });
    if stands < least {
        let better = hs_doc::style::readable(w.style.text_color, on, EASY);
        out.push((of.id, format!("its words are hard to read: {} on {} is too pale; {} would do", seen.to_hex(), on.to_hex(), better.to_hex())));
    }
}

/// Calls `f` on `w` and all it holds, in the order they are painted, with the control each belongs to: the words of
/// a ready-made button are said to be the button's.
fn each<'a>(w: &'a Widget, of: Option<&'a Widget>, f: &mut impl FnMut(&'a Widget, &'a Widget)) {
    let of = of.or(w.role.map(|_| w));
    f(w, of.unwrap_or(w));
    w.children.iter().for_each(|c| each(c, of, f));
}

/// What is said of a card's words: about whom, and what. What is in a window is looked at while that is open.
pub(super) fn remarks(file: &StackFile, card: CardId) -> Vec<(WidgetId, String)> {
    let stack = &file.stack;
    let windows = stack.windows(card);
    if windows.is_empty() {
        return seen(file, stack, card);
    }
    let mut shut = stack.clone();
    shut.close_windows(|_| true);
    let mut out = seen(file, &shut, card);
    for (_, w) in windows {
        let open = super::windows::with_open(stack, w.id);
        out.extend(seen(file, &open, card).into_iter().filter(|(id, _)| w.find(*id).is_some()));
    }
    out
}

/// The same of what shows on the card in `stack`, which has the fonts of `file`.
fn seen(file: &StackFile, stack: &hs_doc::Stack, card: CardId) -> Vec<(WidgetId, String)> {
    let (Some(layout), Some(c)) = (hs_layout::layout_card(stack, card), stack.card(card)) else { return Vec::new() };
    let mut out = Vec::new();
    let mut shown: Vec<Shown> = Vec::new();
    let fill = stack.background(c.background).map_or(Color::WHITE, |b| b.fill);
    let on_card =
        [Owner::Background(c.background), Owner::Card(card)].into_iter().filter_map(|o| stack.widgets(o)).flatten().filter(|w| !w.is_window());
    for top in on_card.chain(stack.open_windows(card).into_iter().map(|(_, w)| w)) {
        each(top, None, &mut |w, of| {
            let Some(at) = layout.placed(w.id).filter(|p| p.visible && p.rotation == 0.0).map(|p| p.rect) else { return };
            let text = match w.kind {
                WidgetKind::Text => stack.widget_value(card, w.id, "text").as_text(),
                WidgetKind::Button => stack.widget_value(card, w.id, "label").as_text(),
                _ => String::new(),
            };
            if matches!(text.as_str(), "Button" | "Checkbox" | "Type here" | "Text") && of.name != text {
                out.push((of.id, format!("its words are still \"{text}\", as it was made: say what it is for")));
            }
            let ink = (!text.trim().is_empty()).then(|| ink(file, (w, of), &text, at, &mut out));
            let s = &w.style;
            let boxy = matches!(w.kind, WidgetKind::Rectangle | WidgetKind::Frame | WidgetKind::Button | WidgetKind::Field | WidgetKind::Image);
            let solid = boxy && s.opacity >= 0.99 && (s.fill.is_some_and(|f| f.a == 255) || !s.fills.is_empty() || w.kind == WidgetKind::Image);
            shown.push(Shown { of, at, ink, solid, paint: paint_of(w) });
            if let Some(ink) = ink {
                pale((w, of), ink, &shown, fill, &mut out);
            }
        });
    }
    for (i, under) in shown.iter().enumerate() {
        let Some(a) = under.ink else { continue };
        for (j, over) in shown.iter().enumerate().skip(i + 1) {
            let Some(b) = over.ink else { continue };
            let both = a.intersect(b);
            // Lines that only touch are not on top of each other.
            if both.width() < 4.0 || both.height() < 0.3 * a.height().min(b.height()).min(30.0) {
                continue;
            }
            // Something in between hides what is under it, as a dialog does.
            let hidden =
                shown[i + 1..=j].iter().any(|s| s.solid && s.at.x0 <= both.x0 && s.at.x1 >= both.x1 && s.at.y0 <= both.y0 && s.at.y1 >= both.y1);
            if !hidden {
                out.push((over.of.id, format!("its words lie over those of \"{}\"", under.of.name)));
            }
        }
    }
    out
}

/// What `w` paints its box with.
fn paint_of(w: &Widget) -> Result<Option<(Color, f64)>, ()> {
    let s = &w.style;
    if matches!(w.kind, WidgetKind::Line | WidgetKind::Path | WidgetKind::Star | WidgetKind::Polygon) {
        // Its box is not all of it: what is in the middle may be beside it.
        return Ok(None);
    }
    match s.fill_layers().last() {
        Some(Paint::Solid(c)) => Ok(Some((*c, s.opacity))),
        Some(Paint::Linear(_)) => Err(()),
        None if w.kind == WidgetKind::Image => Err(()),
        None => Ok(None),
    }
}

/// Where the words of `w` are in its box; says so in `out` when they do not fit it.
fn ink(file: &StackFile, (w, of): (&Widget, &Widget), text: &str, at: Rect, out: &mut Vec<(WidgetId, String)>) -> Rect {
    let (s, room) = (&w.style, (at.width() - 2.0 * INSET).max(1.0));
    let letters = crate::fonts::letters(file, s);
    let (wide, lines) = if w.kind == WidgetKind::Button { (letters.width(text, s), 1) } else { letters.wrapped(text, s, room) };
    let line = height(1, s).max(1.0);
    let top = hs_doc::roles::TEXT_TOP;
    let fit = (((at.height() - top) / line + 0.35).floor() as usize).max(1);
    if lines > fit {
        let needs = (height(lines, s) + 2.0 * top).ceil();
        out.push((
            of.id,
            format!("its words take {lines} lines, and there is room for {fit}: the rest is cut off (at this width it needs a height of {needs})"),
        ));
    } else if w.kind == WidgetKind::Button && wide > at.width() {
        out.push((of.id, format!("its words are wider than it is: {wide:.0}, where it has {:.0}", at.width())));
    }
    let high = if lines == 1 { line } else { height(lines.min(fit), s).min(at.height()) };
    let wide = wide.min(room);
    let x = match s.text_align {
        TextAlign::Left => at.x0 + INSET,
        TextAlign::Center => at.center().x - wide / 2.0,
        TextAlign::Right => at.x1 - INSET - wide,
    };
    // As it is drawn: from the top, or in the middle when there is only room for one line.
    let y = if lines > 1 || hs_doc::words::from_the_top(at.height(), line) { at.y0 + top } else { at.center().y - high / 2.0 };
    Rect::new(x, y, x + wide, y + high)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::Session;

    fn warned(s: &mut Session) -> Vec<String> {
        let r = s.execute("stack.check", &json!({})).unwrap();
        r["warnings"].as_array().unwrap().iter().filter_map(|w| w["message"].as_str().map(str::to_string)).collect()
    }

    fn text(s: &mut Session, name: &str, at: [f64; 4], says: &str) -> Value {
        let p = json!({"kind": "text", "name": name, "x": at[0], "y": at[1], "width": at[2], "height": at[3], "props": {"text": says}, "style": {"fontSize": 20}});
        s.execute("widget.add", &p).unwrap()["id"].clone()
    }

    #[test]
    fn words_that_are_cut_off_are_said() {
        let mut s = Session::untitled();
        let id = text(&mut s, "Story", [20.0, 20.0, 200.0, 30.0], "The harbour is grey and the lamp has gone dark");
        let found = warned(&mut s);
        assert!(found.len() == 1 && found[0].contains("3 lines, and there is room for 1") && found[0].contains("height of"), "{found:?}");
        s.execute("widget.set", &json!({"id": id, "height": 90})).unwrap();
        assert_eq!(warned(&mut s), Vec::<String>::new());
        // One line is shown whole, however low its box.
        s.execute("widget.set", &json!({"id": id, "text": "Gone", "height": 30, "style": {"fontSize": 40}})).unwrap();
        assert_eq!(warned(&mut s), Vec::<String>::new());
    }

    #[test]
    fn words_too_pale_for_what_they_are_on_are_said() {
        let mut s = Session::untitled();
        let id = text(&mut s, "Note", [20.0, 20.0, 300.0, 30.0], "Quietly said");
        let mut looks = |style: serde_json::Value| {
            s.execute("widget.set", &json!({"id": id, "style": style})).unwrap();
            warned(&mut s)
        };
        assert_eq!(looks(json!({"textColor": "#767676"})), Vec::<String>::new());
        let found = looks(json!({"textColor": "#c4c8cc"}));
        assert!(found.len() == 1 && found[0].starts_with("its words are hard to read: #c4c8cc on #ffffff is too pale"), "{found:?}");
        // What is under them counts, also when it lets something through; on a picture nobody can say.
        let under = |s: &mut Session, p: serde_json::Value| {
            let id = s.execute("widget.add", &p).unwrap()["id"].clone();
            s.execute("widget.arrange", &json!({"id": id, "to": "back"})).unwrap();
            let found = warned(s);
            s.execute("widget.delete", &json!({"id": id})).unwrap();
            found
        };
        let panel = |style: serde_json::Value| json!({"kind": "rectangle", "x": 0, "y": 0, "width": 400, "height": 80, "style": style});
        assert_eq!(under(&mut s, panel(json!({"fill": "#1b2a5c"}))), Vec::<String>::new());
        assert_eq!(under(&mut s, panel(json!({"fill": "#1b2a5c", "opacity": 0.1}))).len(), 1);
        assert_eq!(under(&mut s, json!({"kind": "image", "x": 0, "y": 0, "width": 400, "height": 80})), Vec::<String>::new());
    }

    #[test]
    fn a_control_nobody_gave_words_is_said() {
        let mut s = Session::untitled();
        s.execute("widget.prebuilt", &json!({"kind": "checkbox", "name": "Socks"})).unwrap();
        assert!(warned(&mut s)[0].starts_with("its words are still \"Checkbox\""));
        s.execute("widget.prebuilt", &json!({"kind": "checkbox", "name": "Shoes", "y": 100, "words": "Shoes"})).unwrap();
        assert_eq!(warned(&mut s).len(), 1);
    }

    #[test]
    fn words_over_words_are_said_unless_something_hides_them() {
        let mut s = Session::untitled();
        text(&mut s, "Title", [20.0, 20.0, 200.0, 30.0], "Lighthouse");
        text(&mut s, "Below", [20.0, 50.0, 200.0, 30.0], "Under it");
        assert_eq!(warned(&mut s), Vec::<String>::new());
        let over = text(&mut s, "Hint", [60.0, 24.0, 200.0, 30.0], "Press here");
        assert_eq!(warned(&mut s), ["its words lie over those of \"Title\""]);
        s.execute("widget.set", &json!({"id": over, "visible": false})).unwrap();
        assert_eq!(warned(&mut s), Vec::<String>::new());
        s.execute("widget.set", &json!({"id": over, "visible": true})).unwrap();
        let panel = json!({"kind": "rectangle", "name": "Panel", "x": 10, "y": 10, "width": 300, "height": 60, "style": {"fill": "#ffffff"}});
        s.execute("widget.add", &panel).unwrap();
        s.execute("widget.arrange", &json!({"id": over, "to": "front"})).unwrap();
        assert_eq!(warned(&mut s), Vec::<String>::new());
    }
}
