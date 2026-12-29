//! The style guide's acceptance card (its section 13): an app card made of design objects
//! only - a header panel, a logo drawn from paths, a heading, a divider, a custom button group
//! and a decorative illustration - with only the button group made interactive, through a
//! Logic Card. Its colours and sizes come from design tokens with light and dark modes, and a
//! note lies off the card, on the workspace, where the running app never shows it.

use hs_engine::EngineError;
use serde_json::{Value, json};

use crate::examples::Builder;

/// Binds each (property, token name) of a widget.
fn bind(b: &mut Builder, id: u64, pairs: &[(&str, &str)]) -> Result<(), EngineError> {
    for (property, token) in pairs {
        b.run("widget.bind", json!({"ids": [id], "property": property, "token": token}))?;
    }
    Ok(())
}

pub(crate) fn shape(b: &mut Builder, kind: &str, name: &str, frame: [f64; 4], props: Value, style: Value) -> Result<u64, EngineError> {
    let id = b.add(kind, name, "card", frame, props)?;
    b.set(id, json!({"style": style}))?;
    Ok(id)
}

pub(crate) fn group(b: &mut Builder, ids: &[u64], name: &str) -> Result<u64, EngineError> {
    let r = b.run("widget.group", json!({"ids": ids}))?;
    let id = r["id"].as_u64().ok_or_else(|| EngineError::Refused("widget.group returned no id".into()))?;
    b.set(id, json!({"name": name}))?;
    Ok(id)
}

/// A pill-shaped button drawn from a rectangle and a text, grouped.
fn button(b: &mut Builder, name: &str, frame: [f64; 4], label: &str, filled: bool) -> Result<u64, EngineError> {
    let [x, y, w, h] = frame;
    let back = shape(b, "rectangle", "Back", frame, json!({}), json!({"stroke": null}))?;
    if filled {
        bind(b, back, &[("fill", "color/action"), ("cornerRadius", "radius/md")])?;
        b.set(back, json!({"style": {"shadows": [{"color": "#D17A4366", "x": 0, "y": 6, "blur": 16, "spread": 0}]}}))?;
    } else {
        b.set(back, json!({"style": {"fill": null, "strokeWidth": 2}}))?;
        bind(b, back, &[("stroke", "color/accent"), ("cornerRadius", "radius/md")])?;
    }
    let text = b.text("Label", "card", [x, y + (h - 22.0) / 2.0, w, 22.0], label, json!({"textAlign": "center"}))?;
    bind(b, text, &[("fontSize", "type/body")])?;
    if filled {
        b.set(text, json!({"style": {"textColor": "#FFFFFF"}}))?;
    } else {
        bind(b, text, &[("textColor", "color/accent")])?;
    }
    group(b, &[back, text], name)
}

pub(crate) fn design(b: &mut Builder) -> Result<(), EngineError> {
    b.run("stack.set", json!({"name": "Design objects", "width": 900, "height": 600}))?;
    b.run("card.rename", json!({"name": "Welcome"}))?;
    b.run("token.starter", json!({}))?;

    // The page itself, so dark mode turns the whole card.
    let page = shape(b, "rectangle", "Page", [0.0, 0.0, 900.0, 600.0], json!({}), json!({"stroke": null}))?;
    bind(b, page, &[("fill", "color/surface/base")])?;

    // Header panel: a gradient band with a soft shadow.
    let header = shape(
        b,
        "rectangle",
        "Header",
        [0.0, 0.0, 900.0, 88.0],
        json!({}),
        json!({
            "fill": "#2E5E8C",
            "stroke": null,
            "fills": [{"linear": {"angle": 0, "stops": [{"at": 0, "color": "#4D91D1"}, {"at": 1, "color": "#2E5E8C"}]}}],
            "shadows": [{"color": "#0000003C", "x": 0, "y": 4, "blur": 14, "spread": 0}]
        }),
    )?;
    let _ = header;

    // Logo: a hexagon and a zigzag path, grouped, beside the name.
    let hex = shape(b, "polygon", "Mark", [32.0, 20.0, 48.0, 48.0], json!({"sides": 6}), json!({"fill": "#FFFFFF", "stroke": null}))?;
    let zig = shape(
        b,
        "path",
        "Wave",
        [42.0, 36.0, 28.0, 16.0],
        json!({"d": "M0 16 L7 0 L14 16 L21 0 L28 16"}),
        json!({"fill": null, "stroke": "#4D91D1", "strokeWidth": 3}),
    )?;
    group(b, &[hex, zig], "Logo")?;
    b.text("Brand", "card", [92.0, 28.0, 260.0, 34.0], "HyperSpace", json!({"fontSize": 26, "textColor": "#FFFFFF"}))?;
    b.text("Tagline", "card", [600.0, 34.0, 268.0, 22.0], "design first", json!({"fontSize": 14, "textColor": "#E7EDF4", "textAlign": "right"}))?;

    // Heading, body and divider, all from tokens.
    let heading = b.text("Heading", "card", [48.0, 124.0, 480.0, 44.0], "Design objects first", json!({"fontSize": 34}))?;
    bind(b, heading, &[("textColor", "color/text/base")])?;
    let body = b.text(
        "Body",
        "card",
        [48.0, 184.0, 460.0, 66.0],
        "Everything on this card is an ordinary shape. The button below is a rounded rectangle and a text, grouped, with the button role and a Logic Card.",
        json!({}),
    )?;
    bind(b, body, &[("fontSize", "type/body"), ("textColor", "color/text/muted")])?;
    let rule = shape(b, "line", "Divider", [48.0, 272.0, 460.0, 0.0], json!({}), json!({"strokeWidth": 1}))?;
    bind(b, rule, &[("stroke", "color/text/muted")])?;

    // The custom button group: the only interactive object.
    let start = button(b, "Get started", [48.0, 304.0, 168.0, 48.0], "Get started", true)?;
    let more = button(b, "Learn more", [232.0, 304.0, 152.0, 48.0], "Learn more", false)?;
    let buttons = group(b, &[start, more], "Buttons")?;
    b.run("widget.role", json!({"ids": [start], "role": "button"}))?;
    b.script(json!(start), "on mouseUp\n  put \"Started: this button is two shapes and a script.\" into text \"Status\"\nend mouseUp")?;
    let _ = buttons;
    let status = b.text("Status", "card", [48.0, 372.0, 460.0, 24.0], "", json!({}))?;
    bind(b, status, &[("fontSize", "type/body"), ("textColor", "color/accent")])?;

    // Decorative illustration: overlapping circles, a turned star and a wave.
    let sun = shape(
        b,
        "ellipse",
        "Sun",
        [600.0, 140.0, 220.0, 220.0],
        json!({}),
        json!({"fill": "#F2C14E", "stroke": null, "fills": [{"linear": {"angle": 45, "stops": [{"at": 0, "color": "#F7D774"}, {"at": 1, "color": "#E8833A"}]}}]}),
    )?;
    let moon = shape(b, "ellipse", "Moon", [700.0, 300.0, 140.0, 140.0], json!({}), json!({"fill": "#4D91D1A0", "stroke": null}))?;
    let star = shape(
        b,
        "star",
        "Spark",
        [560.0, 330.0, 110.0, 110.0],
        json!({"points": 5, "ratio": 0.45}),
        json!({"fill": "#D17A43", "stroke": "#FFFFFF", "strokeWidth": 3, "shadows": [{"color": "#00000040", "x": 0, "y": 6, "blur": 10, "spread": 0}]}),
    )?;
    b.set(star, json!({"rotation": 14}))?;
    let wave = shape(
        b,
        "path",
        "Hills",
        [560.0, 450.0, 300.0, 90.0],
        json!({"d": "M0 90 L0 50 C50 10 100 10 150 50 S250 90 300 40 L300 90 Z"}),
        json!({"fill": "#5FAF7A", "stroke": null}),
    )?;
    group(b, &[sun, moon, star, wave], "Illustration")?;

    // A note on the workspace, off the card: Edit mode shows it dimmed, the app never.
    let note = shape(
        b,
        "rectangle",
        "Scratch note",
        [940.0, 40.0, 220.0, 120.0],
        json!({}),
        json!({"fill": "#FFF4B8", "stroke": null, "shadows": [{"color": "#00000030", "x": 2, "y": 4, "blur": 8, "spread": 0}]}),
    )?;
    let _ = note;
    b.text(
        "Scratch text",
        "card",
        [952.0, 52.0, 196.0, 96.0],
        "Off the card: ideas and spare parts live here, out of the running app.",
        json!({"fontSize": 14, "textColor": "#5A4A00"}),
    )?;

    b.script(json!("card"), "on openCard\n  put \"\" into text \"Status\"\nend openCard")?;
    b.run("widget.select", json!({"ids": []}))?;
    components_card(b)?;
    controls_card(b)?;
    text_card(b)?;
    properties_card(b)
}

/// An evening sea drawn in code: an orange sky darkening upwards, a low sun, the water.
fn sunset() -> Vec<u8> {
    let (w, h) = (400u32, 240u32);
    let mut px = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (f64::from(x), f64::from(y));
            let sun = ((fx - 130.0).powi(2) + (fy - 150.0).powi(2)).sqrt() < 30.0;
            let rgb = if fy > 160.0 {
                let t = (fy - 160.0) / 80.0;
                [(40.0 + 30.0 * (1.0 - t)) as u8, (60.0 + 20.0 * (1.0 - t)) as u8, (110.0 - 30.0 * t) as u8]
            } else if sun {
                [255, 214, 120]
            } else {
                let t = fy / 160.0;
                [(120.0 + 130.0 * t) as u8, (60.0 + 90.0 * t) as u8, (110.0 - 40.0 * t) as u8]
            };
            px.extend_from_slice(&rgb);
        }
    }
    let mut out = Vec::new();
    let _ = craft_png::write_8bit(&mut out, w, h, craft_png::Layout::Rgb, &px);
    out
}

/// A fifth card: a profile component whose name, picture and badge are properties and whose body
/// is a slot, and two instances that set them and fill the slot their own ways.
fn properties_card(b: &mut Builder) -> Result<(), EngineError> {
    b.s.file.media.insert("sunset.png".into(), sunset());
    b.new_card("Properties and slots", Some("dissolve"))?;
    let page = shape(b, "rectangle", "Page", [0.0, 0.0, 900.0, 600.0], json!({}), json!({"stroke": null}))?;
    bind(b, page, &[("fill", "color/surface/base")])?;
    let heading = b.text("Heading", "card", [48.0, 40.0, 700.0, 40.0], "One component, three ways", json!({"fontSize": 30}))?;
    bind(b, heading, &[("textColor", "color/text/base")])?;
    let note = b.text(
        "Note",
        "card",
        [48.0, 88.0, 800.0, 24.0],
        "The first card is the main: Title, Picture and Badge are its properties, and Body is a slot each card fills.",
        json!({}),
    )?;
    bind(b, note, &[("fontSize", "type/body"), ("textColor", "color/text/muted")])?;
    // The main, a group of shapes.
    let back =
        shape(b, "rectangle", "Back", [48.0, 140.0, 240.0, 300.0], json!({}), json!({"fill": "#FFFFFF", "stroke": "#D5DAE3", "cornerRadius": 12}))?;
    let photo = b.add("image", "Photo", "card", [64.0, 156.0, 208.0, 120.0], json!({"media": "landscape.png", "fit": "fill"}))?;
    let name = b.text("Name", "card", [64.0, 286.0, 208.0, 26.0], "Name", json!({"fontSize": 18}))?;
    let pill =
        shape(b, "rectangle", "Badge back", [220.0, 164.0, 44.0, 22.0], json!({}), json!({"fill": "#D17A43", "stroke": null, "cornerRadius": 11}))?;
    let new =
        b.text("Badge text", "card", [220.0, 167.0, 44.0, 18.0], "NEW", json!({"fontSize": 11, "textAlign": "center", "textColor": "#FFFFFF"}))?;
    let badge = group(b, &[pill, new], "Badge")?;
    let body = b.add("frame", "Body", "card", [64.0, 322.0, 208.0, 102.0], json!({}))?;
    b.set(body, json!({"style": {"fill": "#F3F5F9", "stroke": null, "cornerRadius": 8}, "slot": true}))?;
    b.run("widget.add", json!({"kind": "text", "name": "Hint", "parent": body, "x": 12, "y": 12, "width": 184, "height": 40, "props": {"text": "Each card puts its own content here."}}))?;
    let main = group(b, &[back, photo, name, badge, body], "Profile")?;
    let c = b.run("component.create", json!({"id": main}))?["component"].clone();
    for (prop, part) in [("Title", name), ("Picture", photo), ("Badge", badge)] {
        b.run("component.property", json!({"component": c, "name": prop, "part": part}))?;
    }
    // Two instances, each with its own values and its own body.
    let people =
        [("Ada", 330.0, "sunset.png", true, "Writes the engine; likes early starts."), ("Bo", 610.0, "landscape.png", false, "Draws the icons.")];
    for (who, x, picture, badge, about) in people {
        let id = b.run("component.instance", json!({"component": c, "x": x, "y": 140}))?["id"].as_u64().unwrap_or_default();
        b.set(id, json!({"name": format!("{who}'s card")}))?;
        b.run("instance.set", json!({"ids": [id], "values": {"Title": who, "Picture": picture, "Badge": badge}}))?;
        let slot =
            b.s.stack()
                .find_widget(hs_doc::WidgetId(id))
                .and_then(|(_, w)| w.children.iter().find(|p| p.name == "Body").map(|p| p.id.0))
                .unwrap_or_default();
        b.run(
            "widget.add",
            json!({"kind": "text", "name": "About", "parent": slot, "x": 12, "y": 10, "width": 184, "height": 44, "props": {"text": about}}),
        )?;
        if who == "Bo" {
            b.run("widget.add", json!({"kind": "button", "name": "Follow", "parent": slot, "x": 12, "y": 60, "width": 90, "height": 30, "props": {"label": "Follow"}}))?;
        }
    }
    b.run("widget.select", json!({"ids": []}))?;
    Ok(())
}

/// A landscape drawn in code: a sky going from blue to pale, a sun on the right, green hills.
fn landscape() -> Vec<u8> {
    let (w, h) = (400u32, 240u32);
    let mut px = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (f64::from(x), f64::from(y));
            let hill = 170.0 + 25.0 * (fx / 60.0).sin() + 10.0 * (fx / 23.0).cos();
            let sun = ((fx - 320.0).powi(2) + (fy - 70.0).powi(2)).sqrt() < 34.0;
            let rgb = if fy > hill {
                [70, 140 + ((fy - hill) / 2.0).min(40.0) as u8, 80]
            } else if sun {
                [250, 200, 90]
            } else {
                let t = fy / 200.0;
                [(90.0 + 140.0 * t) as u8, (150.0 + 80.0 * t) as u8, (220.0 + 25.0 * t).min(255.0) as u8]
            };
            px.extend_from_slice(&rgb);
        }
    }
    let mut out = Vec::new();
    let _ = craft_png::write_8bit(&mut out, w, h, craft_png::Layout::Rgb, &px);
    out
}

/// A fourth card: wrapped text with its spacing and styled runs, and one picture shown four ways.
fn text_card(b: &mut Builder) -> Result<(), EngineError> {
    b.s.file.media.insert("landscape.png".into(), landscape());
    b.new_card("Text and pictures", Some("dissolve"))?;
    let page = shape(b, "rectangle", "Page", [0.0, 0.0, 900.0, 600.0], json!({}), json!({"stroke": null}))?;
    bind(b, page, &[("fill", "color/surface/base")])?;
    let kicker = b.text("Kicker", "card", [48.0, 40.0, 400.0, 24.0], "TYPE AND PICTURES", json!({"fontSize": 13, "letterSpacing": 4}))?;
    bind(b, kicker, &[("textColor", "color/accent")])?;
    let body = b.text(
        "Body",
        "card",
        [48.0, 76.0, 380.0, 200.0],
        "Text now wraps at its box's width. Lines can sit further apart, letters can spread out, and runs of a text can take their own colour, size, italics or underline, while the words stay one text you can edit.",
        json!({"fontSize": 17, "lineHeight": 1.6}),
    )?;
    bind(b, body, &[("textColor", "color/text/base")])?;
    let words = b.s.stack().find_widget(hs_doc::WidgetId(body)).map(|(_, w)| w.prop("text").as_text()).unwrap_or_default();
    // A run over the first `phrase` in the words, counted in characters.
    let run = |phrase: &str, style: Value| -> Value {
        let at = words.find(phrase).map_or(0, |b| words[..b].chars().count());
        let mut s = style;
        s["start"] = json!(at);
        s["end"] = json!(at + phrase.chars().count());
        s
    };
    let spans = vec![
        run("wraps", json!({"color": "#D17A43"})),
        run("sit further apart", json!({"italic": true})),
        run("spread out", json!({"underline": true})),
        run("their own colour, size, italics or underline", json!({"color": "#4D91D1"})),
        run("size", json!({"size": 21})),
    ];
    b.set(body, json!({"style": {"spans": spans}}))?;
    let pictures: [(&str, f64, Value); 4] = [
        ("Fill, focus left", 470.0, json!({"fit": "fill", "focusX": 0.0})),
        ("Fill, focus right", 680.0, json!({"fit": "fill", "focusX": 1.0})),
        ("Fit", 470.0, json!({"fit": "fit"})),
        ("Cropped to the sun", 680.0, json!({"fit": "fill", "cropLeft": 0.65, "cropTop": 0.05, "cropRight": 0.95, "cropBottom": 0.55})),
    ];
    // An SVG drawing imported as editable paths; its text element is reported and left out.
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120" width="150" height="150">
  <defs><linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#7DBBF2"/><stop offset="1" stop-color="#2E5E8C"/></linearGradient></defs>
  <circle cx="60" cy="60" r="56" fill="url(#sky)"/>
  <path d="M30 70 L60 30 L90 70 Z" fill="#FFFFFF"/>
  <rect x="42" y="70" width="36" height="24" rx="4" fill="#F7D774"/>
  <polyline points="20,100 40,90 60,100 80,90 100,100" fill="none" stroke="#FFFFFF" stroke-width="4"/>
  <text x="10" y="10">a label</text>
</svg>"##;
    b.run("svg.import", json!({"text": svg, "name": "Badge", "x": 48, "y": 330}))?;
    let caption = b.text("Badge caption", "card", [48.0, 486.0, 300.0, 22.0], "Imported from SVG (its text left out)", json!({"fontSize": 13}))?;
    bind(b, caption, &[("textColor", "color/text/muted")])?;
    for (i, (name, x, props)) in pictures.into_iter().enumerate() {
        let y = if i < 2 { 76.0 } else { 300.0 };
        let id = b.add("image", name, "card", [x, y, 180.0, 180.0], json!({"media": "landscape.png"}))?;
        b.set(id, json!({"props": props}))?;
        let caption = b.text(&format!("{name} caption"), "card", [x, y + 186.0, 180.0, 22.0], name, json!({"fontSize": 13}))?;
        bind(b, caption, &[("textColor", "color/text/muted")])?;
    }
    b.run("widget.select", json!({"ids": []}))?;
    Ok(())
}

/// A third card: the prebuilt controls, made of shapes with roles.
fn controls_card(b: &mut Builder) -> Result<(), EngineError> {
    b.new_card("Controls", Some("dissolve"))?;
    let page = shape(b, "rectangle", "Page", [0.0, 0.0, 900.0, 600.0], json!({}), json!({"stroke": null}))?;
    bind(b, page, &[("fill", "color/surface/base")])?;
    let heading = b.text("Heading", "card", [48.0, 48.0, 700.0, 44.0], "Controls made of shapes", json!({"fontSize": 30}))?;
    bind(b, heading, &[("textColor", "color/text/base")])?;
    let note = b.text(
        "Note",
        "card",
        [48.0, 100.0, 800.0, 24.0],
        "Each is a group of ordinary shapes with a role; its parts are named for the role.",
        json!({}),
    )?;
    bind(b, note, &[("fontSize", "type/body"), ("textColor", "color/text/muted")])?;
    let mut place = |kind: &str, name: &str, x: f64, y: f64| -> Result<u64, EngineError> {
        let id = b.run("widget.prebuilt", json!({"kind": kind, "x": x, "y": y}))?["id"].as_u64().unwrap_or_default();
        b.set(id, json!({"name": name}))?;
        Ok(id)
    };
    place("checkbox", "Subscribe", 48.0, 160.0)?;
    place("toggle", "Dark mode", 48.0, 210.0)?;
    let slider = place("slider", "Volume", 48.0, 260.0)?;
    place("textInput", "Your name", 48.0, 310.0)?;
    let list = place("list", "Fruit", 320.0, 160.0)?;
    let button = place("button", "Send", 48.0, 370.0)?;
    b.set(list, json!({"props": {"items": ["Apple", "Banana", "Cherry", "Damson"]}}))?;
    b.set(slider, json!({"props": {"value": 30}}))?;
    let status = b.text("Said", "card", [48.0, 430.0, 600.0, 24.0], "", json!({}))?;
    bind(b, status, &[("fontSize", "type/body"), ("textColor", "color/accent")])?;
    b.script(
        json!(button),
        "on mouseUp\n  put \"Hello \" & the text of group \"Your name\" & \", volume \" & the value of group \"Volume\" into text \"Said\"\nend mouseUp",
    )?;
    b.run("widget.select", json!({"ids": []}))?;
    Ok(())
}

/// A second card: one component and three instances, each with its own words and one with its
/// own colour; the main's corners changed afterwards reach them all.
fn components_card(b: &mut Builder) -> Result<(), EngineError> {
    b.new_card("Components", Some("dissolve"))?;
    let page = shape(b, "rectangle", "Page", [0.0, 0.0, 900.0, 600.0], json!({}), json!({"stroke": null}))?;
    bind(b, page, &[("fill", "color/surface/base")])?;
    let heading = b.text("Heading", "card", [48.0, 48.0, 600.0, 44.0], "One component, four chips", json!({"fontSize": 30}))?;
    bind(b, heading, &[("textColor", "color/text/base")])?;
    let note = b.text(
        "Note",
        "card",
        [48.0, 100.0, 760.0, 24.0],
        "The first chip is the main component; the others are instances with their own words.",
        json!({}),
    )?;
    bind(b, note, &[("fontSize", "type/body"), ("textColor", "color/text/muted")])?;
    let back = shape(b, "rectangle", "Chip back", [48.0, 160.0, 150.0, 40.0], json!({}), json!({"stroke": null}))?;
    bind(b, back, &[("fill", "color/accent")])?;
    let label =
        b.text("Chip label", "card", [48.0, 169.0, 150.0, 22.0], "Design", json!({"textAlign": "center", "textColor": "#FFFFFF", "fontSize": 15}))?;
    let chip = group(b, &[back, label], "Chip")?;
    let c = b.run("component.create", json!({"id": chip}))?["component"].clone();
    for (i, (word, fill)) in [("Tokens", None), ("Components", Some("#D17A43")), ("Roles", Some("#5FAF7A"))].into_iter().enumerate() {
        let x = 48.0 + 180.0 * (i as f64 + 1.0);
        let id = b.run("component.instance", json!({"component": c, "x": x, "y": 160}))?["id"].as_u64().unwrap_or_default();
        let parts: Vec<u64> =
            b.s.stack().find_widget(hs_doc::WidgetId(id)).map(|(_, w)| w.children.iter().map(|p| p.id.0).collect()).unwrap_or_default();
        if let [back, label, ..] = parts[..] {
            b.set(label, json!({"props": {"text": word}}))?;
            if let Some(f) = fill {
                b.set(back, json!({"style": {"fill": f}}))?;
            }
        }
    }
    // The main changes after the instances were placed: round ends reach every chip.
    b.set(back, json!({"style": {"cornerRadius": 20}}))?;
    variants(b)?;
    b.run("widget.select", json!({"ids": []}))?;
    Ok(())
}

/// A button component with Default, Hover, Pressed and Disabled variants down the left, and two
/// instances on the right: Save, which shows Hover and Pressed in Browse mode, and Delete, disabled.
fn variants(b: &mut Builder) -> Result<(), EngineError> {
    let note = b.text(
        "Variants note",
        "card",
        [48.0, 228.0, 800.0, 24.0],
        "A variant set: Action in four states. In Browse mode Save shows Hover and Pressed; Delete is disabled.",
        json!({}),
    )?;
    bind(b, note, &[("fontSize", "type/body"), ("textColor", "color/text/muted")])?;
    let back = shape(b, "rectangle", "Back", [48.0, 268.0, 150.0, 40.0], json!({}), json!({"stroke": null, "fill": "#3B7DD8", "cornerRadius": 8}))?;
    let label =
        b.text("Label", "card", [48.0, 277.0, 150.0, 22.0], "Action", json!({"textAlign": "center", "textColor": "#FFFFFF", "fontSize": 15}))?;
    let main = group(b, &[back, label], "Action")?;
    b.run("widget.role", json!({"ids": [main], "role": "button"}))?;
    let c = b.run("component.create", json!({"id": main}))?["component"].clone();
    for fill in ["#5E9BEA", "#2A5DA6", "#B9C1CC"] {
        let v = b.run("component.add_variant", json!({"component": c}))?["id"].as_u64().unwrap_or_default();
        let back = b.s.stack().find_widget(hs_doc::WidgetId(v)).and_then(|(_, w)| w.children.first().map(|p| p.id.0)).unwrap_or_default();
        b.set(back, json!({"style": {"fill": fill}}))?;
    }
    for (word, y, enabled) in [("Save", 268.0, true), ("Delete", 324.0, false)] {
        let id = b.run("component.instance", json!({"component": c, "x": 420, "y": y}))?["id"].as_u64().unwrap_or_default();
        let label = b.s.stack().find_widget(hs_doc::WidgetId(id)).and_then(|(_, w)| w.children.get(1).map(|p| p.id.0)).unwrap_or_default();
        b.set(label, json!({"props": {"text": word}}))?;
        b.set(id, json!({"name": word, "props": {"enabled": enabled}}))?;
    }
    Ok(())
}
