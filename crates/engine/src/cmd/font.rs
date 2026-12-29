//! Font commands: which fonts there are, which the stack uses, and which it carries with it.

use std::collections::{BTreeMap, BTreeSet};

use hs_doc::fonts::WEIGHTS;
use serde_json::{Value, json};

use super::CommandSpec;
use super::params::{opt_bool, opt_str, req_str};
use crate::{EngineError, Result, Session, fonts, spec};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "font.list",
            "List fonts",
            "{find?: a part of the name} (the fonts installed on this computer: family, weights 100 to 900, whether there is an italic; a style takes the family as `font`, with `fontWeight` and `italic`)",
            false,
            list
        ),
        spec!(
            "font.used",
            "Fonts in use",
            "{} (every font the stack's words are set in: family, faces, objects, here: whether its letters are to be had on this computer, carried: the bytes of it that are in the stack, licence: what the font says about using it, restricted: its maker marks it as not to be put into other files)",
            false,
            used
        ),
        spec!(
            "font.keep",
            "Keep a font in the stack",
            "{family, keep?: default true} (puts the files of a font the stack uses into the stack, for whoever opens it without having the font, or takes them out again; a finished program always takes its fonts along)",
            false,
            keep
        ),
        spec!("font.replace", "Use another font", "{family, with: another family, or \"\" for the usual letters} (everywhere in the stack)", true, replace),
    ]
}

fn list(_: &mut Session, p: &Value) -> Result<Value> {
    let find = opt_str("font.list", p, "find")?.unwrap_or_default().trim().to_lowercase();
    let installed = fonts::installed();
    let mut all: BTreeMap<&str, (BTreeSet<u16>, bool)> = BTreeMap::new();
    for i in installed.iter().filter(|i| i.face.family.to_lowercase().contains(&find)) {
        let (weights, italic) = all.entry(&i.face.family).or_default();
        let (low, high) = i.face.weights;
        weights.extend(if low == high { vec![low] } else { WEIGHTS.iter().map(|(w, _)| *w).filter(|w| (low..=high).contains(w)).collect() });
        *italic |= i.face.italic;
    }
    Ok(all.into_iter().map(|(family, (weights, italic))| json!({"family": family, "weights": weights, "italic": italic})).collect())
}

fn used(s: &mut Session, _: &Value) -> Result<Value> {
    let one = |f: fonts::Family| json!({"family": f.name, "faces": f.faces, "objects": f.objects, "here": f.here, "carried": f.carried, "licence": f.licence, "restricted": f.restricted});
    Ok(fonts::families(&s.file).into_iter().map(one).collect())
}

fn keep(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "font.keep";
    let (family, keep) = (req_str(ID, p, "family")?, opt_bool(ID, p, "keep")?.unwrap_or(true));
    let known = fonts::families(&s.file).into_iter().find(|f| f.name.eq_ignore_ascii_case(family.trim()));
    let known = known.ok_or_else(|| EngineError::NotFound(format!("a font `{family}` in this stack")))?;
    if keep && !known.here {
        return Err(EngineError::Refused(format!("`{}` is not installed on this computer", known.name)));
    }
    fonts::keep(&mut s.file, &known.name, keep);
    s.dirty = true;
    Ok(json!({"carried": fonts::families(&s.file).into_iter().find(|f| f.name == known.name).map_or(0, |f| f.carried)}))
}

fn replace(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "font.replace";
    let (from, to) = (req_str(ID, p, "family")?.trim().to_string(), req_str(ID, p, "with")?.trim().to_string());
    let st = s.stack_mut();
    let mut n = 0;
    let mut change = |font: &mut String| {
        if font.trim().eq_ignore_ascii_case(&from) {
            font.clone_from(&to);
            n += 1;
        }
    };
    change(&mut st.font);
    let lists = st.backgrounds.iter_mut().map(|b| &mut b.widgets).chain(st.cards.iter_mut().map(|c| &mut c.widgets));
    lists.flatten().for_each(|w| w.walk_mut(&mut |w| change(&mut w.style.font)));
    if n == 0 {
        return Err(EngineError::NotFound(format!("a font `{from}` in this stack")));
    }
    Ok(json!({"changed": n}))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn a_style_takes_a_font_and_says_what_it_does_not_know() {
        let mut s = Session::untitled();
        let id = s.execute("widget.prebuilt", &json!({"kind": "button", "style": {"font": "Georgia", "fontWeight": "bold", "italic": true}})).unwrap()["id"].clone();
        let used = s.execute("font.used", &json!({})).unwrap();
        assert_eq!((used[0]["family"].as_str().map(str::to_lowercase), &used[0]["faces"]), (Some("georgia".into()), &json!(["Bold italic"])), "{used}");
        let err = s.execute("widget.set", &json!({"id": id, "style": {"fontWeight": "heavy"}})).unwrap_err();
        assert!(err.reason().contains("Semibold"), "{}", err.reason());
        let mut code = |c: &str| s.execute("script.run", &json!({"code": c})).unwrap()["output"].clone();
        let name = "button \"Button\"";
        assert_eq!(code(&format!("put the font of {name} && the fontWeight of {name}")), json!(["Georgia 700"]));
        assert_eq!(code(&format!("set the font of {name} to \"\"\nset the fontWeight of {name} to \"light\"\nset the italic of {name} to false\nput the fontWeight of {name} && the italic of {name}")), json!(["300 false"]));
        assert_eq!(s.execute("font.used", &json!({})).unwrap(), json!([]));
        s.execute("widget.set", &json!({"id": id, "style": {"font": "Old"}})).unwrap();
        assert_eq!(s.execute("font.replace", &json!({"family": "old", "with": "New"})).unwrap(), json!({"changed": 1}));
        assert_eq!(s.execute("font.used", &json!({})).unwrap()[0]["family"], "New");
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(s.execute("font.used", &json!({})).unwrap()[0]["family"], "Old");
        s.execute("font.replace", &json!({"family": "Old", "with": ""})).unwrap();
        assert!(s.execute("font.keep", &json!({"family": "Georgia"})).is_err());
        s.execute("font.list", &json!({"find": "zzz no such"})).unwrap();
    }
}
