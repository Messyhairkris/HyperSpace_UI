//! The example stacks: `stack-cli example installer|inventory|arcade|harbour|design|computer <out.stack>`.
//!
//! Each is built through engine commands only (plus the media they carry: the installer's
//! payload, the arcade's sounds), so it is exactly what a person could make in the editor or an
//! agent over MCP.
//!
//! - **installer**: a five-card setup wizard that checks a license box, asks for a folder,
//!   extracts a ZIP payload carried inside the stack and writes an install log (files permission).
//! - **inventory**: an inventory and contacts manager on the stack's own SQLite database, with a
//!   live formula preview (database permission).
//! - **arcade**: Star Catcher, a 60 FPS game driven by `on tick dt` and the pointer, with sound
//!   effects it carries as media.
//! - **harbour** ([`crate::harbour`]): keys, timers, waits and messages, in rules made from
//!   English sentences and no script.
//! - **computer** ([`crate::computer`]): a front end for programs every Windows has.
//!
//! The installer and the last one work with this computer: their files end in `.toolstack`.

use std::io::Write;

use clap::ValueEnum;
use hs_engine::{EngineError, Session};
use hs_format::StackFile;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Example {
    Installer,
    Inventory,
    Arcade,
    /// Keys, timers, waits and messages, all in rules made from English sentences.
    Harbour,
    /// The style guide's acceptance card: design objects only, one of them made interactive.
    Design,
    /// A front end for programs every Windows has: a table from one, another watched and stopped.
    Computer,
}

pub fn build(which: Example) -> Result<StackFile, EngineError> {
    let mut b = Builder { s: Session::untitled() };
    match which {
        Example::Installer => installer(&mut b)?,
        Example::Inventory => inventory(&mut b)?,
        Example::Arcade => arcade(&mut b)?,
        Example::Harbour => crate::harbour::harbour(&mut b)?,
        Example::Design => crate::design_example::design(&mut b)?,
        Example::Computer => crate::computer::computer(&mut b)?,
    }
    b.run("card.go", json!({"to": "first"}))?;
    Ok(b.s.file)
}

pub(crate) struct Builder {
    pub(crate) s: Session,
}

impl Builder {
    pub(crate) fn run(&mut self, cmd: &str, params: Value) -> Result<Value, EngineError> {
        self.s.execute(cmd, &params)
    }

    /// Adds a widget to the current card (or its background) and returns its id.
    pub(crate) fn add(&mut self, kind: &str, name: &str, layer: &str, frame: [f64; 4], props: Value) -> Result<u64, EngineError> {
        let [x, y, width, height] = frame;
        let r = self.run(
            "widget.add",
            json!({"kind": kind, "name": name, "layer": layer, "x": x, "y": y, "width": width, "height": height, "props": props}),
        )?;
        r["id"].as_u64().ok_or_else(|| EngineError::Refused("widget.add returned no id".into()))
    }

    pub(crate) fn set(&mut self, id: u64, params: Value) -> Result<(), EngineError> {
        let mut p = params;
        p["id"] = json!(id);
        self.run("widget.set", p).map(|_| ())
    }

    pub(crate) fn text(&mut self, name: &str, layer: &str, frame: [f64; 4], text: &str, style: Value) -> Result<u64, EngineError> {
        let id = self.add("text", name, layer, frame, json!({"text": text}))?;
        self.set(id, json!({"style": style}))?;
        Ok(id)
    }

    pub(crate) fn script(&mut self, target: Value, script: &str) -> Result<(), EngineError> {
        self.run("logic.set", json!({"target": target, "script": script})).map(|_| ())
    }

    pub(crate) fn new_card(&mut self, name: &str, transition: Option<&str>) -> Result<(), EngineError> {
        self.run("card.new", json!({}))?;
        self.run("card.rename", json!({"name": name}))?;
        if let Some(kind) = transition {
            self.run("card.transition", json!({"kind": kind, "durationMs": 350}))?;
        }
        Ok(())
    }
}

/// Clear, plain text styles.
fn style(size: f64, color: &str) -> Value {
    json!({"fontSize": size, "textColor": color})
}

fn payload() -> Result<Vec<u8>, EngineError> {
    let fail = |e: &dyn std::fmt::Display| EngineError::Refused(format!("building the payload: {e}"));
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
    for (name, body) in [
        ("README.txt", "Acme Tools 1.0\r\n\r\nInstalled by a HyperSpace stack.\r\n"),
        ("bin/acme.cmd", "@echo Acme Tools 1.0\r\n"),
        ("config/settings.ini", "[acme]\r\ntheme=dark\r\n"),
    ] {
        z.start_file(name, opts).map_err(|e| fail(&e))?;
        z.write_all(body.as_bytes()).map_err(|e| fail(&e))?;
    }
    Ok(z.finish().map_err(|e| fail(&e))?.into_inner())
}

fn installer(b: &mut Builder) -> Result<(), EngineError> {
    b.s.work_with_computer(true);
    b.run("stack.set", json!({"name": "Acme Tools Setup", "width": 640, "height": 420, "requests": ["files"]}))?;
    b.s.file.media.insert("acme-tools.zip".into(), payload()?);
    b.run("background.set", json!({"name": "Wizard", "fill": "#f4f5f8"}))?;
    let header = b.add("rectangle", "Header", "background", [0.0, 0.0, 640.0, 64.0], json!({}))?;
    b.set(header, json!({"style": {"fill": "#2b3a67", "stroke": null}}))?;
    b.text("Title", "background", [24.0, 12.0, 592.0, 40.0], "Acme Tools Setup", style(22.0, "#ffffff"))?;
    let back = b.add("button", "Back", "background", [372.0, 368.0, 120.0, 32.0], json!({"label": "\u{2039} Back"}))?;
    b.script(json!(back), "on mouseUp\n  previousStep\nend mouseUp")?;
    let next = b.add("button", "Next", "background", [500.0, 368.0, 120.0, 32.0], json!({"label": "Next \u{203a}"}))?;
    b.script(json!(next), "on mouseUp\n  nextStep\nend mouseUp")?;
    b.script(
        json!("background"),
        "-- Every card moves on with Next and back with Back, unless it says otherwise.\non nextStep\n  go to the next card\nend nextStep\n\non previousStep\n  go to the previous card\nend previousStep",
    )?;

    b.run("card.rename", json!({"name": "Welcome"}))?;
    b.text("Welcome text", "card", [40.0, 100.0, 560.0, 40.0], "Welcome! This wizard installs Acme Tools on your computer.", style(17.0, "#1f2430"))?;
    b.text("Hint", "card", [40.0, 150.0, 560.0, 30.0], "Click Next to continue.", style(14.0, "#5b6170"))?;
    b.script(json!("card"), "on previousStep\n  beep\nend previousStep")?;

    b.new_card("License", Some("pushLeft"))?;
    let license = b.add(
        "field",
        "License",
        "card",
        [40.0, 84.0, 560.0, 200.0],
        json!({"text": "ACME TOOLS LICENSE\n\nYou may use, copy and share Acme Tools.\nIt comes with no warranty of any kind.", "locktext": true}),
    )?;
    b.set(license, json!({"style": {"fontSize": 13}}))?;
    b.add("checkbox", "Accept", "card", [40.0, 300.0, 400.0, 28.0], json!({"label": "I accept the license agreement", "checked": false}))?;
    b.script(
        json!("card"),
        "on nextStep\n  if the checked of checkbox \"Accept\" then\n    go to the next card\n  else\n    answer \"Please accept the license agreement to continue.\"\n  end if\nend nextStep",
    )?;

    b.new_card("Folder", Some("pushLeft"))?;
    b.text("Prompt", "card", [40.0, 92.0, 560.0, 30.0], "Install Acme Tools to this folder:", style(16.0, "#1f2430"))?;
    b.add("field", "Folder", "card", [40.0, 130.0, 560.0, 30.0], json!({"text": "AcmeTools"}))?;
    b.text("Note", "card", [40.0, 170.0, 560.0, 40.0], "A plain name is a folder next to this stack.", style(13.0, "#5b6170"))?;
    b.script(
        json!("card"),
        "on nextStep\n  global installTo\n  put field \"Folder\" into installTo\n  if installTo = empty then\n    answer \"Choose a folder to install to.\"\n  else\n    go to the next card\n  end if\nend nextStep",
    )?;

    b.new_card("Install", Some("pushLeft"))?;
    b.text("Ready", "card", [40.0, 92.0, 560.0, 30.0], "Ready to install.", style(16.0, "#1f2430"))?;
    let install = b.add("button", "Install", "card", [40.0, 140.0, 160.0, 36.0], json!({"label": "Install"}))?;
    b.script(
        json!(install),
        "on mouseUp\n  global installTo\n  put \"Installing...\" into text \"Progress\"\n  extract \"media:acme-tools.zip\" to installTo\n  put it into count\n  write \"Acme Tools 1.0\" & return & \"files: \" & count & return to file installTo & \"/install.log\"\n  put \"Installed \" & count & \" files.\" into text \"Progress\"\n  go to the next card\nend mouseUp",
    )?;
    b.text("Progress", "card", [40.0, 190.0, 560.0, 30.0], "", style(14.0, "#2b3a67"))?;
    b.script(
        json!("card"),
        "on nextStep\n  answer \"Click Install first.\"\nend nextStep\n\n-- Whatever fails on this card is put back; then it says why.\non error what\n  put \"The installation did not finish: \" & what & \".\" into text \"Progress\"\nend error",
    )?;

    b.new_card("Done", Some("dissolve"))?;
    b.text("Complete", "card", [40.0, 92.0, 560.0, 30.0], "Setup is complete.", style(18.0, "#1f2430"))?;
    b.text("Where", "card", [40.0, 130.0, 560.0, 30.0], "", style(14.0, "#5b6170"))?;
    b.script(
        json!("card"),
        "on openCard\n  global installTo\n  put \"Acme Tools is in \" & installTo & \".\" into text \"Where\"\nend openCard\n\non nextStep\n  answer \"Setup is complete. You can close this window.\"\nend nextStep",
    )
}

fn inventory(b: &mut Builder) -> Result<(), EngineError> {
    b.run("stack.set", json!({"name": "Inventory", "width": 900, "height": 600, "requests": ["database"]}))?;
    b.run("background.set", json!({"name": "Plain", "fill": "#fbfbfd"}))?;
    b.run("card.rename", json!({"name": "Inventory"}))?;
    b.text("Heading", "card", [32.0, 16.0, 600.0, 40.0], "Inventory", style(26.0, "#1f2430"))?;
    for (label, x) in [("Item", 32.0), ("Qty", 272.0), ("Price", 372.0)] {
        b.text(&format!("{label} label"), "card", [x, 60.0, 100.0, 20.0], label, style(12.0, "#5b6170"))?;
    }
    b.add("field", "Name", "card", [32.0, 82.0, 228.0, 30.0], json!({"text": ""}))?;
    b.add("field", "Qty", "card", [272.0, 82.0, 88.0, 30.0], json!({"text": ""}))?;
    b.add("field", "Price", "card", [372.0, 82.0, 100.0, 30.0], json!({"text": ""}))?;
    let save = b.add("button", "Save item", "card", [488.0, 81.0, 120.0, 32.0], json!({"label": "Save item"}))?;
    b.script(
        json!(save),
        "on mouseUp\n  if name = empty then\n    answer \"Give the item a name.\"\n    exit mouseUp\n  end if\n  query \"INSERT OR REPLACE INTO items (name, qty, price) VALUES (?1, ?2, ?3)\" with name, qty, price\n  refreshList\n  put empty into field \"Name\"\n  put empty into field \"Qty\"\n  put empty into field \"Price\"\nend mouseUp",
    )?;
    let delete = b.add("button", "Delete", "card", [616.0, 81.0, 100.0, 32.0], json!({"label": "Delete"}))?;
    b.script(json!(delete), "on mouseUp\n  query \"DELETE FROM items WHERE name = ?1\" with name\n  refreshList\nend mouseUp")?;
    let preview = b.text("Preview", "card", [32.0, 118.0, 600.0, 24.0], "", style(13.0, "#2b3a67"))?;
    // A live formula: recalculated whenever Qty or Price changes, before anything is saved.
    b.set(preview, json!({"formulas": {"text": "= if(len(qty) * len(price) = 0, \"\", \"Line value: \" & round(qty * price, 2))"}}))?;
    b.add("table", "Items", "card", [32.0, 150.0, 836.0, 380.0], json!({}))?;
    b.text("Summary", "card", [32.0, 544.0, 836.0, 28.0], "", style(14.0, "#1f2430"))?;
    b.script(
        json!("card"),
        "on openCard\n  query \"CREATE TABLE IF NOT EXISTS items (name TEXT PRIMARY KEY, qty INTEGER NOT NULL, price REAL NOT NULL)\"\n  query \"SELECT count(*) FROM items\" into n\n  if n = 0 then\n    query \"INSERT INTO items VALUES ('Hex bolt M6', 120, 0.15), ('Washer M6', 300, 0.04), ('Hinge, steel', 12, 2.4)\"\n  end if\n  refreshList\nend openCard\n\non refreshList\n  query \"SELECT name AS Item, qty AS Qty, price AS Price, round(qty * price, 2) AS Value FROM items ORDER BY name\" into table \"Items\"\n  query \"SELECT count(*) FROM items\" into n\n  query \"SELECT round(coalesce(sum(qty * price), 0), 2) FROM items\" into total\n  put n & \" items, worth \" & total & \" in all\" into text \"Summary\"\nend refreshList",
    )?;
    let to_contacts = b.add("button", "Contacts", "card", [748.0, 20.0, 120.0, 30.0], json!({"label": "Contacts \u{203a}"}))?;
    b.script(json!(to_contacts), "on mouseUp\n  go to card \"Contacts\"\nend mouseUp")?;

    b.new_card("Contacts", Some("pushLeft"))?;
    b.text("Heading", "card", [32.0, 16.0, 600.0, 40.0], "Contacts", style(26.0, "#1f2430"))?;
    b.add("field", "Contact", "card", [32.0, 82.0, 228.0, 30.0], json!({"text": ""}))?;
    b.add("field", "Email", "card", [272.0, 82.0, 260.0, 30.0], json!({"text": ""}))?;
    let add = b.add("button", "Add contact", "card", [548.0, 81.0, 130.0, 32.0], json!({"label": "Add contact"}))?;
    b.script(
        json!(add),
        "on mouseUp\n  if contact = empty then\n    answer \"Give the contact a name.\"\n    exit mouseUp\n  end if\n  query \"INSERT INTO contacts (name, email) VALUES (?1, ?2)\" with contact, email\n  showContacts\n  put empty into field \"Contact\"\n  put empty into field \"Email\"\nend mouseUp",
    )?;
    b.add("table", "People", "card", [32.0, 130.0, 836.0, 400.0], json!({}))?;
    let back = b.add("button", "Back", "card", [748.0, 20.0, 120.0, 30.0], json!({"label": "\u{2039} Inventory"}))?;
    b.script(json!(back), "on mouseUp\n  go to card \"Inventory\"\nend mouseUp")?;
    b.script(
        json!("card"),
        "on openCard\n  query \"CREATE TABLE IF NOT EXISTS contacts (id INTEGER PRIMARY KEY, name TEXT NOT NULL, email TEXT)\"\n  showContacts\nend openCard\n\non showContacts\n  query \"SELECT name AS Name, email AS Email FROM contacts ORDER BY name\" into table \"People\"\nend showContacts",
    )
}

/// A WAV file (16-bit mono, 22,050 Hz) of `notes` played one after another, each `(hertz,
/// seconds)` fading out: the arcade's sound effects, made here so the example has no outside files.
pub(crate) fn tones(notes: &[(f64, f64)]) -> Vec<u8> {
    const RATE: u32 = 22_050;
    let mut samples: Vec<i16> = Vec::new();
    for &(hz, secs) in notes {
        let n = (secs * f64::from(RATE)) as usize;
        for i in 0..n {
            let t = i as f64 / f64::from(RATE);
            let fade = 1.0 - i as f64 / n as f64;
            let attack = (i as f64 / 60.0).min(1.0);
            samples.push(((2.0 * std::f64::consts::PI * hz * t).sin() * fade * attack * 9000.0) as i16);
        }
    }
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // format block size
    for v in [1u16, 1] {
        out.extend_from_slice(&v.to_le_bytes()); // PCM, mono
    }
    for v in [RATE, RATE * 2] {
        out.extend_from_slice(&v.to_le_bytes()); // sample rate, bytes per second
    }
    for v in [2u16, 16] {
        out.extend_from_slice(&v.to_le_bytes()); // block align, bits per sample
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

fn arcade(b: &mut Builder) -> Result<(), EngineError> {
    b.run("stack.set", json!({"name": "Star Catcher", "width": 800, "height": 600}))?;
    b.s.file.media.insert("catch.wav".into(), tones(&[(660.0, 0.07), (990.0, 0.12)]));
    b.s.file.media.insert("miss.wav".into(), tones(&[(220.0, 0.12), (160.0, 0.2)]));
    b.run("background.set", json!({"name": "Night", "fill": "#0b1020"}))?;
    b.run("card.rename", json!({"name": "Title"}))?;
    let title = b.text("Title", "card", [0.0, 170.0, 800.0, 80.0], "Star Catcher", style(56.0, "#ffe066"))?;
    b.set(title, json!({"style": {"textAlign": "center"}}))?;
    let how = b.text(
        "How",
        "card",
        [0.0, 260.0, 800.0, 30.0],
        "Move the basket with the mouse. Catch the stars; miss three and the night is over.",
        style(16.0, "#c8cde0"),
    )?;
    b.set(how, json!({"style": {"textAlign": "center"}}))?;
    let play = b.add("button", "Play", "card", [340.0, 340.0, 120.0, 44.0], json!({"label": "Play"}))?;
    b.script(json!(play), "on mouseUp\n  go to card \"Game\"\nend mouseUp")?;

    b.new_card("Game", Some("dissolve"))?;
    let basket = b.add("rectangle", "Basket", "card", [340.0, 552.0, 120.0, 24.0], json!({}))?;
    b.set(basket, json!({"style": {"fill": "#e0a040", "cornerRadius": 6, "stroke": null}}))?;
    let star = b.add("ellipse", "Star", "card", [385.0, -40.0, 30.0, 30.0], json!({}))?;
    b.set(star, json!({"style": {"fill": "#ffe066", "stroke": null}}))?;
    b.text("Score", "card", [16.0, 12.0, 300.0, 30.0], "Score: 0", style(20.0, "#ffffff"))?;
    let lives = b.text("Lives", "card", [484.0, 12.0, 300.0, 30.0], "Misses: 0 of 3", style(20.0, "#ffffff"))?;
    b.set(lives, json!({"style": {"textAlign": "right"}}))?;
    b.script(
        json!("card"),
        "on openCard\n  global score, misses, speed\n  put 0 into score\n  put 0 into misses\n  put 240 into speed\n  put \"Score: 0\" into text \"Score\"\n  put \"Misses: 0 of 3\" into text \"Lives\"\n  dropStar\nend openCard\n\non dropStar\n  set the top of ellipse \"Star\" to -40\n  set the left of ellipse \"Star\" to round(random * 760)\nend dropStar\n\n-- 60 times a second; dt is the step in seconds, so speeds are in pixels per second.\non tick dt\n  global score, misses, speed\n  if mouseH >= 0 then set the left of rectangle \"Basket\" to max(0, min(680, mouseH - 60))\n  set the top of ellipse \"Star\" to the top of ellipse \"Star\" + speed * dt\n  put the left of ellipse \"Star\" + 15 into sx\n  put the top of ellipse \"Star\" + 30 into sy\n  put the left of rectangle \"Basket\" into bx\n  if sy >= 552 and sy <= 580 and sx >= bx and sx <= bx + 120 then\n    add 1 to score\n    add 20 to speed\n    play \"catch\"\n    put \"Score: \" & score into text \"Score\"\n    dropStar\n  else if sy > 600 then\n    add 1 to misses\n    play \"miss\"\n    put \"Misses: \" & misses & \" of 3\" into text \"Lives\"\n    if misses >= 3 then\n      go to card \"Game over\"\n    else\n      dropStar\n    end if\n  end if\nend tick",
    )?;

    b.new_card("Game over", Some("dissolve"))?;
    let over = b.text("Over", "card", [0.0, 190.0, 800.0, 60.0], "The night is over", style(40.0, "#ffe066"))?;
    b.set(over, json!({"style": {"textAlign": "center"}}))?;
    let fin = b.text("Final", "card", [0.0, 260.0, 800.0, 30.0], "", style(18.0, "#c8cde0"))?;
    b.set(fin, json!({"style": {"textAlign": "center"}}))?;
    let again = b.add("button", "Again", "card", [330.0, 330.0, 140.0, 44.0], json!({"label": "Play again"}))?;
    b.script(json!(again), "on mouseUp\n  go to card \"Game\"\nend mouseUp")?;
    b.script(json!("card"), "on openCard\n  global score\n  put \"You caught \" & score & \" stars.\" into text \"Final\"\nend openCard")
}

/// What tests run with: sound is denied, which is silence, so a test makes no noise.
#[cfg(test)]
pub(crate) const SILENT: hs_runtime::Permissions = hs_runtime::Permissions { audio: false, ..hs_runtime::Permissions::SAFE };

#[cfg(test)]
pub(crate) mod tests {
    use hs_doc::{Value, WidgetId};
    use hs_engine::{Output, Session};
    use hs_runtime::Permissions;
    use serde_json::json;

    use super::{Example, build};

    pub(crate) fn session(which: Example, dir: &std::path::Path) -> Session {
        let file = build(which).unwrap();
        assert_eq!(file.stack.problems(), vec![], "{which:?}");
        let mut s = Session::untitled();
        let path = dir.join("example").with_extension(hs_format::extension_of(&file.stack));
        hs_format::save(&path, &file).unwrap();
        s.replace_file(hs_format::load(&path).unwrap(), Some(path));
        s.set_host_factory(hs_host_desktop::factory);
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        s
    }

    pub(crate) fn named(s: &Session, name: &str) -> WidgetId {
        let mut found = None;
        for c in &s.stack().cards {
            for w in &c.widgets {
                w.walk(&mut |w| {
                    if w.name == name && found.is_none() {
                        found = Some(w.id);
                    }
                });
            }
        }
        for b in &s.stack().backgrounds {
            for w in &b.widgets {
                if w.name == name && found.is_none() {
                    found = Some(w.id);
                }
            }
        }
        found.unwrap()
    }

    fn click(s: &mut Session, name: &str) {
        let id = named(s, name);
        s.execute("message.send", &json!({"target": id.0, "message": "mouseUp"})).unwrap();
    }

    pub(crate) fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hs-example-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_installer_checks_the_license_and_installs_its_payload() {
        let dir = scratch("installer");
        let mut s = session(Example::Installer, &dir);
        click(&mut s, "Next");
        assert_eq!(s.stack().card(s.current).unwrap().name, "License");
        click(&mut s, "Next");
        assert_eq!(s.output.pop(), Some(Output::Answer("Please accept the license agreement to continue.".into())));
        let accept = named(&s, "Accept");
        s.execute("browse.set", &json!({"id": accept.0, "value": true})).unwrap();
        click(&mut s, "Next");
        click(&mut s, "Next");
        assert_eq!(s.stack().card(s.current).unwrap().name, "Install");
        // Without the files permission the install is refused, and the wizard says so itself.
        let refused = s.execute("message.send", &json!({"target": named(&s, "Install").0, "message": "mouseUp"}));
        assert!(refused.unwrap_err().was_told());
        let progress = named(&s, "Progress");
        let said = s.stack().widget_value(s.current, progress, "text");
        assert_eq!(said, Value::from("The installation did not finish: this stack is not allowed files access."));
        assert!(!dir.join("AcmeTools").exists());
        s.set_permissions(Permissions { files: true, ..Permissions::SAFE });
        click(&mut s, "Install");
        assert_eq!(s.stack().card(s.current).unwrap().name, "Done");
        assert!(dir.join("AcmeTools/bin/acme.cmd").exists());
        assert_eq!(std::fs::read_to_string(dir.join("AcmeTools/install.log")).unwrap(), "Acme Tools 1.0\nfiles: 3\n");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_inventory_keeps_items_in_its_database() {
        let dir = scratch("inventory");
        let mut s = session(Example::Inventory, &dir);
        s.execute("message.send", &json!({"message": "openCard"})).unwrap();
        let items = named(&s, "Items");
        let rows = |s: &Session| match s.stack().widget_value(s.current, items, "rows") {
            Value::List(r) => r.len(),
            _ => 0,
        };
        assert_eq!(rows(&s), 3);
        for (field, v) in [("Name", "Spring"), ("Qty", "4"), ("Price", "1.25")] {
            let id = named(&s, field);
            s.execute("browse.set", &json!({"id": id.0, "value": v})).unwrap();
        }
        assert_eq!(s.stack().widget_value(s.current, named(&s, "Preview"), "text"), Value::from("Line value: 5"));
        click(&mut s, "Save item");
        assert_eq!(rows(&s), 4);
        assert!(s.stack().widget_value(s.current, named(&s, "Summary"), "text").as_text().starts_with("4 items"));
        // Saved and reopened, the database still has the new item.
        s.execute("file.save", &json!({})).unwrap();
        let mut again = Session::untitled();
        let path = s.path.clone().unwrap();
        again.replace_file(hs_format::load(&path).unwrap(), Some(path));
        again.set_host_factory(hs_host_desktop::factory);
        let n = again.host.query("SELECT count(*) FROM items", &[]).unwrap();
        assert_eq!(n.rows[0][0], Value::Number(4.0));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn star_catcher_plays_on_ticks() {
        let dir = scratch("arcade");
        let mut s = session(Example::Arcade, &dir);
        // Quiet: a test must not make noise. Denied sound is silent, so the game still runs.
        s.set_permissions(super::SILENT);
        s.seed_random(7);
        click(&mut s, "Play");
        assert_eq!(s.stack().card(s.current).unwrap().name, "Game");
        assert!(hs_engine::wants_ticks(&s));
        let star = named(&s, "Star");
        let top = |s: &Session| s.stack().find_widget(star).unwrap().1.frame.y0;
        assert_eq!(top(&s), -40.0);
        s.pointer = Some((400.0, 500.0));
        for _ in 0..30 {
            s.execute("browse.tick", &json!({"dt": 1.0 / 60.0})).unwrap();
        }
        // Half a second at 240 px/s.
        assert!((top(&s) - 80.0).abs() < 1e-6, "{}", top(&s));
        let basket = named(&s, "Basket");
        assert_eq!(s.stack().find_widget(basket).unwrap().1.frame.x0, 340.0);
        // Let three stars fall past: the night ends.
        s.pointer = Some((-100.0, -100.0));
        for _ in 0..2000 {
            if s.stack().card(s.current).unwrap().name != "Game" {
                break;
            }
            s.execute("browse.tick", &json!({"dt": 1.0 / 60.0})).unwrap();
        }
        assert_eq!(s.stack().card(s.current).unwrap().name, "Game over");
        assert!(s.stack().widget_value(s.current, named(&s, "Final"), "text").as_text().starts_with("You caught"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// What agents made with HyperSpace, and people get with it: nothing in them is wrong as far as it can be
    /// checked, and every card opens and runs for a while with none of its logic failing.
    #[test]
    fn what_agents_made_works_on_every_card() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/agents");
        let stacks: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path()).filter(|p| hs_format::is_stack_file(p)).collect();
        assert!(stacks.len() > 5, "{}: {stacks:?}", folder.display());
        for path in stacks {
            let who = path.file_name().unwrap().to_string_lossy().into_owned();
            let mut s = crate::with_its_database(crate::open(&path).unwrap());
            let r = s.execute("stack.check", &json!({})).unwrap();
            assert_eq!((&r["problems"], &r["warnings"]), (&json!([]), &json!([])), "{who}");
            let went = s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
            assert_eq!(went["failed"], json!(null), "{who}: {went}");
            let cards: Vec<u64> = s.stack().cards.iter().map(|c| c.id.0).collect();
            for card in cards {
                s.execute("card.go", &json!({"to": card})).unwrap_or_else(|e| panic!("{who}, card {card}: {e}"));
                for _ in 0..30 {
                    s.execute("browse.tick", &json!({"dt": 0.05})).unwrap_or_else(|e| panic!("{who}, card {card}: {e}"));
                    let r = s.execute("browse.clock", &json!({"dt": 0.05})).unwrap();
                    assert_eq!(r["errors"], json!([]), "{who}, card {card}");
                }
            }
            let failed: Vec<_> = s.output.iter().filter(|o| matches!(o, hs_engine::Output::Failed(_))).collect();
            assert!(failed.is_empty(), "{who}: {failed:?}");
        }
    }

    #[test]
    fn csv_and_json_import_into_the_stacks_database() {
        let dir = scratch("data");
        let mut s = session(Example::Design, &dir);
        let r = s.execute("data.import", &json!({"text": "fruit,price\nApple,1.2\n\"Cherry, red\",4\n", "table": "fruit"})).unwrap();
        assert_eq!((r["rows"].clone(), r["columns"].clone()), (json!(2), json!(["fruit", "price"])));
        s.execute("data.import", &json!({"text": "[{\"fruit\": \"Damson\", \"price\": 3}]", "table": "fruit"})).unwrap();
        let n = s.host.query("SELECT count(*), sum(price) FROM fruit", &[]).unwrap();
        assert_eq!(n.rows[0], vec![Value::Number(3.0), Value::Number(8.2)]);
        s.execute("data.import", &json!({"text": "fruit,price\nElder,2\n", "table": "fruit", "replace": true})).unwrap();
        assert_eq!(s.host.query("SELECT count(*) FROM fruit", &[]).unwrap().rows[0][0], Value::Number(1.0));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A web server on this machine giving each request the next of `replies` (status, body), then
    /// closing: nothing leaves the machine. Returns its address.
    fn serve(replies: Vec<(u16, &'static str)>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for (status, body) in replies {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut request = [0u8; 4096];
                let _ = std::io::Read::read(&mut stream, &mut request);
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = std::io::Write::write_all(&mut stream, reply.as_bytes());
            }
        });
        format!("http://{addr}/weather")
    }

    #[test]
    fn a_data_source_fills_its_table_and_tells_the_card() {
        let dir = scratch("source");
        let mut s = session(Example::Design, &dir);
        let url = serve(vec![
            (200, r#"{"data": {"items": [{"city": "Oslo", "temp": 3}, {"city": "Rome", "temp": 14.5}]}}"#),
            (200, r#"{"data": {"items": [{"city": "Oslo", "temp": 4, "wind": 7}]}}"#),
            (503, "busy"),
        ]);
        s.execute("data.source.set", &json!({"name": "Weather", "url": url, "path": "data.items"})).unwrap();
        s.execute("logic.set", &json!({"target": "card", "script": "on dataChanged which\n  put which into text \"Status\"\nend dataChanged"}))
            .unwrap();
        // Without network access it fails, and says why.
        let err = s.execute("data.refresh", &json!({"name": "Weather"})).unwrap_err().to_string();
        assert!(err.contains("network"), "{err}");
        s.set_permissions(Permissions { network: true, ..Permissions::SAFE });

        // Waiting for the reply: the table fills and the card hears of it.
        let r = s.execute("data.refresh", &json!({})).unwrap();
        assert_eq!(r["refreshed"], json!([{"name": "Weather", "rows": 2}]), "{r}");
        let rows = s.host.query("SELECT city, temp FROM Weather ORDER BY city", &[]).unwrap().rows;
        assert_eq!(rows, vec![vec![Value::from("Oslo"), Value::Number(3.0)], vec![Value::from("Rome"), Value::Number(14.5)]]);
        let status = named(&s, "Status");
        assert_eq!(s.stack().widget_value(s.current, status, "text"), Value::from("Weather"));

        // In the background, as the editor and player do it: the table is made afresh, so a new
        // column in the reply is a new column in the table.
        let (name, job) = hs_engine::cmd::data::source_job(&mut s, "Weather").unwrap();
        let reply = std::thread::spawn(job).join().unwrap().map_err(|e| e.to_string());
        assert_eq!(hs_engine::cmd::data::receive(&mut s, &name, reply, 0).unwrap(), 1);
        let rows = s.host.query("SELECT city, temp, wind FROM Weather", &[]).unwrap().rows;
        assert_eq!(rows, vec![vec![Value::from("Oslo"), Value::Number(4.0), Value::Number(7.0)]]);

        // From a script; a server error leaves the table as it was and is noted.
        let err = s.execute("script.run", &json!({"code": "refresh data \"Weather\""})).unwrap_err().to_string();
        assert!(err.contains("503"), "{err}");
        assert_eq!(s.host.query("SELECT count(*) FROM Weather", &[]).unwrap().rows[0][0], Value::Number(1.0));
        let list = s.execute("data.source.list", &json!({})).unwrap();
        assert!(list["sources"][0]["status"]["error"].as_str().is_some_and(|e| e.contains("503")), "{list}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_design_card_runs_its_button_and_turns_dark() {
        let dir = scratch("design");
        let mut s = session(Example::Design, &dir);
        s.execute("message.send", &json!({"message": "openCard"})).unwrap();
        let status = named(&s, "Status");
        assert_eq!(s.stack().widget_value(s.current, status, "text"), Value::from(""));
        click(&mut s, "Get started");
        assert!(s.stack().widget_value(s.current, status, "text").as_text().starts_with("Started"));
        // Only the button group is interactive.
        let roles = |s: &Session| {
            let mut n = 0;
            for w in &s.stack().cards[0].widgets {
                w.walk(&mut |w| n += usize::from(w.role.is_some()));
            }
            n
        };
        assert_eq!(roles(&s), 1);
        // The page follows its token into dark mode and back.
        let page = named(&s, "Page");
        let fill = |s: &Session| s.stack().find_widget(page).unwrap().1.style.fill;
        let light = fill(&s);
        s.execute("token.mode", &json!({"use": "dark"})).unwrap();
        assert_ne!(fill(&s), light);
        s.execute("token.mode", &json!({"use": "light"})).unwrap();
        assert_eq!(fill(&s), light);
        // The controls card: shapes with roles, read by a script.
        s.execute("card.go", &json!({"to": "Controls"})).unwrap();
        s.execute("browse.set", &json!({"id": named(&s, "Your name").0, "value": "Ada"})).unwrap();
        s.execute("browse.set", &json!({"id": named(&s, "Volume").0, "value": 70})).unwrap();
        click(&mut s, "Send");
        assert_eq!(s.stack().widget_value(s.current, named(&s, "Said"), "text"), Value::from("Hello Ada, volume 70"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
