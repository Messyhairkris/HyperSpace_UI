//! The harbour: an example with no script at all. Every rule in it but one condition is an English
//! sentence, typed on the object it is about, so it shows what keys, timers, waits and messages
//! of a stack's own do together: the arrow keys steer the boat, the lamp blinks by itself, and
//! the horn is a message that the boat, the gulls and the sign each answer in their own way.

use hs_engine::EngineError;
use serde_json::{Value, json};

use crate::design_example::{group, shape};
use crate::examples::{Builder, tones};

const SIGN: &str = "Steer with the arrow keys. Space sounds the horn.";

/// Puts an English sentence on the object it is about.
fn say(b: &mut Builder, on: &Value, sentence: &str) -> Result<(), EngineError> {
    let r = b.run("logic.english", json!({"target": on, "sentence": sentence}))?;
    if r["understood"] == json!(true) && r["target"] == *on {
        Ok(())
    } else {
        Err(EngineError::Refused(format!("\"{sentence}\" was not understood, or went to another object: {r}")))
    }
}

pub(crate) fn harbour(b: &mut Builder) -> Result<(), EngineError> {
    b.run("stack.set", json!({"name": "The harbour", "width": 800, "height": 500}))?;
    b.s.file.media.insert("horn.wav".into(), tones(&[(110.0, 0.5), (98.0, 0.6)]));
    b.run("background.set", json!({"name": "Evening", "fill": "#f6d9b8"}))?;
    b.run("card.rename", json!({"name": "Harbour"}))?;
    let plain = |fill: &str| json!({"fill": fill, "stroke": null});

    shape(b, "ellipse", "Sun", [560.0, 210.0, 120.0, 120.0], json!({}), plain("#f2a65a"))?;
    let sea = json!({"fill": "#2f6690", "stroke": null});
    shape(b, "rectangle", "Sea", [0.0, 330.0, 800.0, 170.0], json!({}), sea)?;

    // The lighthouse, whose beam is a timer and a wait.
    shape(b, "rectangle", "Rock", [40.0, 316.0, 170.0, 40.0], json!({}), json!({"fill": "#5b5f66", "stroke": null, "cornerRadius": 18}))?;
    shape(b, "rectangle", "Tower", [100.0, 150.0, 46.0, 172.0], json!({}), json!({"fill": "#fbfaf6", "stroke": null, "cornerRadius": 4}))?;
    shape(b, "rectangle", "Stripe", [100.0, 210.0, 46.0, 34.0], json!({}), plain("#c8553d"))?;
    shape(b, "rectangle", "Lamp room", [94.0, 118.0, 58.0, 34.0], json!({}), json!({"fill": "#33363b", "stroke": null, "cornerRadius": 4}))?;
    let beam = shape(b, "ellipse", "Beam", [103.0, 115.0, 40.0, 40.0], json!({}), plain("#ffe066"))?;
    say(b, &json!(beam), "Every 2 seconds, show me, wait 0.6 seconds, hide me")?;

    // The gulls leave when the horn sounds, and come back.
    for (name, x, y) in [("First gull", 420.0, 120.0), ("Second gull", 470.0, 90.0), ("Third gull", 520.0, 132.0)] {
        let left = shape(b, "rectangle", "Left wing", [x, y, 22.0, 4.0], json!({}), json!({"fill": "#33363b", "stroke": null, "cornerRadius": 2}))?;
        let right =
            shape(b, "rectangle", "Right wing", [x + 18.0, y, 22.0, 4.0], json!({}), json!({"fill": "#33363b", "stroke": null, "cornerRadius": 2}))?;
        b.set(left, json!({"rotation": 24}))?;
        b.set(right, json!({"rotation": -24}))?;
        let gull = json!(group(b, &[left, right], name)?);
        say(b, &gull, "When I hear \"Fog horn\", hide me, wait 2 seconds, show me")?;
    }

    // The boat: keys move it, and the horn makes it bob.
    let sail = shape(b, "polygon", "Sail", [330.0, 250.0, 72.0, 76.0], json!({"sides": 3}), plain("#fbfaf6"))?;
    let mast = shape(b, "rectangle", "Mast", [364.0, 246.0, 4.0, 92.0], json!({}), plain("#6b4226"))?;
    let hull = shape(b, "rectangle", "Hull", [310.0, 334.0, 112.0, 30.0], json!({}), json!({"fill": "#8c3b2a", "stroke": null, "cornerRadius": 12}))?;
    let boat = json!(group(b, &[mast, sail, hull], "Boat")?);
    say(b, &boat, "When the right arrow key is pressed, move me right by 12")?;
    say(b, &boat, "When the left arrow key is pressed, move me left by 12")?;
    say(b, &boat, "When I hear \"Fog horn\", move me up by 8, wait 0.25 seconds, move me down by 8")?;
    // It stays between the rock and the edge of the card.
    let mut rules = b.run("logic.get", json!({"target": boat}))?["rules"].take();
    rules[0]["condition"] = json!("the left of me < 670");
    rules[1]["condition"] = json!("the left of me > 230");
    b.run("logic.set", json!({"target": boat, "rules": rules}))?;

    // The horn: a button and the Space key send one message, and need not know who listens.
    let horn = json!(b.add("button", "Horn", "card", [330.0, 436.0, 140.0, 36.0], json!({"label": "Sound the horn"}))?);
    say(b, &horn, "When the Horn button is clicked, send \"Fog horn\"")?;
    say(b, &horn, "When the space key is pressed, send \"Fog horn\"")?;
    say(b, &json!({"card": b.s.current.0}), "When I hear \"Fog horn\", play the sound Horn")?;
    let sign = b.text("Sign", "card", [0.0, 28.0, 800.0, 30.0], SIGN, json!({"fontSize": 18, "textColor": "#33363b", "textAlign": "center"}))?;
    say(
        b,
        &json!(sign),
        &format!("When I hear \"Fog horn\", set the text of me to \"The gulls take off.\", wait 2 seconds, set the text of me to \"{SIGN}\""),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::examples::tests::{named, scratch, session};
    use crate::examples::{Example, SILENT};

    #[test]
    fn the_harbour_answers_keys_time_and_the_horn() {
        let dir = scratch("harbour");
        let mut s = session(Example::Harbour, &dir);
        s.set_permissions(SILENT);
        assert_eq!(s.execute("stack.check", &json!({})).unwrap()["warnings"], json!([]));
        let frame = |s: &hs_engine::Session, name: &str| s.stack().find_widget(named(s, name)).unwrap().1.frame;
        let seen = |s: &hs_engine::Session, name: &str| s.stack().find_widget(named(s, name)).unwrap().1.visible;
        let (x, y) = (frame(&s, "Boat").x0, frame(&s, "Boat").y0);
        // The arrows steer, and only within the harbour.
        s.execute("browse.key", &json!({"key": "Right"})).unwrap();
        assert_eq!(frame(&s, "Boat").x0, x + 12.0);
        for _ in 0..60 {
            s.execute("browse.key", &json!({"key": "Left"})).unwrap();
        }
        assert!((218.0..=230.0).contains(&frame(&s, "Boat").x0), "{}", frame(&s, "Boat").x0);
        // The lamp blinks by itself.
        s.execute("browse.clock", &json!({"dt": 1.9})).unwrap();
        s.execute("browse.clock", &json!({"dt": 0.2})).unwrap();
        assert!(seen(&s, "Beam"));
        s.execute("browse.clock", &json!({"dt": 0.6})).unwrap();
        assert!(!seen(&s, "Beam"));
        // Space sounds the horn: the gulls go, the boat bobs, the sign says so; then all is as before.
        let sign = |s: &hs_engine::Session| s.stack().widget_value(s.current, named(s, "Sign"), "text").as_text();
        assert_eq!(s.execute("browse.key", &json!({"key": "Space"})).unwrap()["handled"], json!(true));
        assert!(!seen(&s, "First gull") && !seen(&s, "Third gull"));
        assert_eq!((frame(&s, "Boat").y0, sign(&s)), (y - 8.0, "The gulls take off.".to_string()));
        let r = s.execute("browse.clock", &json!({"dt": 2.1})).unwrap();
        assert_eq!(r["errors"], json!([]));
        assert!(seen(&s, "First gull") && seen(&s, "Third gull"));
        assert_eq!((frame(&s, "Boat").y0, sign(&s)), (y, super::SIGN.to_string()));
        let _ = std::fs::remove_dir_all(dir);
    }
}
