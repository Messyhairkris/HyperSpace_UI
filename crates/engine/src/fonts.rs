//! Which font file the letters of a stack come from: one the stack carries with it (`media/fonts/…`), else one that
//! is installed on this computer. And what goes along when a program is made: the files of every font it uses, so
//! that it looks the same where they are not installed. Whether a font may be given away is in its licence, which
//! is for the person who makes the program to keep; what the file says of it is shown and not judged.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use hs_doc::fonts::{BOLD, Face, Pick, REGULAR, each_pick, nearest, weight_name};
use hs_doc::words::Letters;
use hs_doc::{Stack, Style};
use hs_format::StackFile;

/// Where the fonts a stack carries are among its media.
pub const FOLDER: &str = "fonts/";

/// A font of this computer.
#[derive(Clone, Debug)]
pub struct Installed {
    pub face: Face,
    pub path: PathBuf,
}

/// The folders fonts are installed in: for everybody, and for this person.
fn folders() -> Vec<PathBuf> {
    let under = |var: &str, rest: &str| std::env::var_os(var).map(|d| PathBuf::from(d).join(rest));
    if cfg!(windows) {
        return [under("WINDIR", "Fonts"), under("LOCALAPPDATA", "Microsoft\\Windows\\Fonts")].into_iter().flatten().collect();
    }
    let shared = ["/usr/share/fonts", "/usr/local/share/fonts", "/System/Library/Fonts", "/Library/Fonts"].map(|p| Some(PathBuf::from(p)));
    shared.into_iter().chain([".fonts", ".local/share/fonts", "Library/Fonts"].map(|rest| under("HOME", rest))).flatten().collect()
}

fn is_font(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["ttf", "otf", "ttc", "otc"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// The faces in the font files of `folders` and the folders in them.
fn in_folders(folders: Vec<PathBuf>) -> Vec<Installed> {
    let mut found = Vec::new();
    let mut open: Vec<(PathBuf, usize)> = folders.into_iter().map(|d| (d, 0)).collect();
    while let Some((dir, deep)) = open.pop() {
        for path in std::fs::read_dir(&dir).into_iter().flatten().filter_map(|e| Some(e.ok()?.path())) {
            if is_font(&path) {
                let faces = std::fs::File::open(&path).and_then(|f| hs_format::font::faces(&mut std::io::BufReader::new(f)));
                found.extend(faces.unwrap_or_default().into_iter().map(|face| Installed { face, path: path.clone() }));
            } else if deep < 4 && path.is_dir() {
                open.push((path, deep + 1));
            }
        }
    }
    found.sort_by(|a, b| {
        (a.face.family.to_lowercase(), a.face.italic, a.face.weights, &a.path).cmp(&(
            b.face.family.to_lowercase(),
            b.face.italic,
            b.face.weights,
            &b.path,
        ))
    });
    found
}

/// The fonts of this computer, and when its font folders were last changed as they were looked through.
type Known = (Vec<Option<std::time::SystemTime>>, Arc<Vec<Installed>>);
static INSTALLED: Mutex<Option<Known>> = Mutex::new(None);

fn changed_at() -> Vec<Option<std::time::SystemTime>> {
    folders().iter().map(|d| std::fs::metadata(d).and_then(|m| m.modified()).ok()).collect()
}

/// The fonts installed on this computer, by family. They are looked through the first time somebody asks.
pub fn installed() -> Arc<Vec<Installed>> {
    let Ok(mut known) = INSTALLED.lock() else { return Arc::default() };
    let (_, all) = known.get_or_insert_with(|| (changed_at(), Arc::new(in_folders(folders()))));
    Arc::clone(all)
}

/// Looks again when a font was installed or taken away since; `true` when there was something new.
pub fn look_again() -> bool {
    let now = changed_at();
    let Ok(mut known) = INSTALLED.lock() else { return false };
    if known.as_ref().is_some_and(|(then, _)| *then == now) {
        return false;
    }
    *known = Some((now, Arc::new(in_folders(folders()))));
    true
}

/// The faces of the fonts the stack carries, with their media names.
pub fn carried(file: &StackFile) -> Vec<(String, Face)> {
    let files = file.media.iter().filter(|(name, _)| name.starts_with(FOLDER));
    files
        .flat_map(|(name, bytes)| hs_format::font::faces(&mut Cursor::new(bytes)).unwrap_or_default().into_iter().map(|f| (name.clone(), f)))
        .collect()
}

/// Where the letters of a [`Pick`] are.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// In the stack, under this media name.
    Carried(String, Face),
    /// On this computer.
    Installed(PathBuf, Face),
}

impl Source {
    pub fn face(&self) -> &Face {
        match self {
            Source::Carried(_, f) | Source::Installed(_, f) => f,
        }
    }

    /// The font file.
    pub fn bytes(&self, file: &StackFile) -> Option<Vec<u8>> {
        match self {
            Source::Carried(name, _) => file.media.get(name).cloned(),
            Source::Installed(path, _) => std::fs::read(path).ok(),
        }
    }
}

/// The file nearest to `pick`: `None` for the letters HyperSpace brings along, and for a font that is nowhere. One
/// the stack carries comes first, unless this computer has the weight that is wanted and the stack has not.
pub fn find(file: &StackFile, pick: &Pick) -> Option<Source> {
    if pick.family.is_empty() {
        return None;
    }
    let own = carried(file);
    let carried = nearest(own.iter().map(|(_, f)| f), pick).map(|i| Source::Carried(own[i].0.clone(), own[i].1.clone()));
    let right = |f: &Face| f.italic == pick.italic && (f.weights.0..=f.weights.1).contains(&pick.weight);
    if carried.as_ref().is_some_and(|s| right(s.face())) {
        return carried;
    }
    let all = installed();
    let here = nearest(all.iter().map(|i| &i.face), pick).map(|i| Source::Installed(all[i].path.clone(), all[i].face.clone()));
    if carried.is_none() || here.as_ref().is_some_and(|s| right(s.face())) { here } else { carried }
}

/// How wide the letters of `style` are, for telling whether words fit.
pub fn letters(file: &StackFile, style: &Style) -> Letters {
    /// By file and face; for a stack's own by the length of the file as well, since another may take its name.
    type Known = BTreeMap<(String, u32, usize), Letters>;
    static KNOWN: OnceLock<Mutex<Known>> = OnceLock::new();
    let Some(source) = find(file, &Pick::of(&file.stack, style)) else { return Letters::default() };
    let key = match &source {
        Source::Carried(name, f) => (name.clone(), f.index, file.media.get(name).map_or(0, Vec::len)),
        Source::Installed(path, f) => (path.display().to_string(), f.index, 0),
    };
    let Ok(mut known) = KNOWN.get_or_init(Mutex::default).lock() else { return Letters::default() };
    let found = known.entry(key).or_insert_with(|| {
        let widths = source.bytes(file).and_then(|b| hs_format::font::widths(&b, source.face().index));
        widths.map_or_else(Letters::default, Letters::of)
    });
    found.clone()
}

/// Every font the stack's words are set in, and how many objects use it.
pub fn used(stack: &Stack) -> BTreeMap<Pick, usize> {
    let mut out = BTreeMap::new();
    each_pick(stack, &mut |pick, w| {
        if !pick.family.is_empty() && shows_words(w) {
            *out.entry(pick).or_insert(0) += 1;
        }
    });
    out
}

fn shows_words(w: &hs_doc::Widget) -> bool {
    use hs_doc::WidgetKind as K;
    matches!(w.kind, K::Text | K::Button | K::Field | K::Checkbox | K::Dropdown | K::Table)
}

/// The families that logic may set while the stack runs: those of this computer whose names stand in it in quotes.
fn said_in_logic(stack: &Stack) -> BTreeSet<String> {
    // A quote inside a script is written \" there. The looks of the objects are left out: they are counted already.
    let mut logic = String::new();
    super::cmd::release::each_logic(stack, &mut |l| {
        logic.push_str(&serde_json::to_string(l).unwrap_or_default().replace("\\\"", "\"").to_lowercase())
    });
    if !logic.contains("font") {
        return BTreeSet::new();
    }
    let said = |f: &&String| logic.contains(&format!("\"{}\"", f.to_lowercase()));
    installed().iter().map(|i| &i.face.family).filter(said).cloned().collect()
}

/// Puts the files of `picks` that are not in the stack yet into it; what they are called there.
fn take_along<'a>(file: &mut StackFile, picks: impl IntoIterator<Item = &'a Pick>) {
    for pick in picks {
        let Some(Source::Installed(path, _)) = find(file, pick) else { continue };
        let (Some(name), Ok(bytes)) = (path.file_name(), std::fs::read(&path)) else { continue };
        let name = format!("{FOLDER}{}", name.to_string_lossy());
        if hs_format::check_media_name(&name).is_ok() {
            file.media.entry(name).or_insert(bytes);
        }
    }
}

/// Puts every font the stack uses into it, for a program or a page of its own.
pub fn pack(file: &mut StackFile) {
    let mut picks: BTreeSet<Pick> = used(&file.stack).into_keys().collect();
    for family in said_in_logic(&file.stack) {
        picks.extend([REGULAR, BOLD].map(|weight| Pick { family: family.clone(), weight, italic: false }));
    }
    take_along(file, &picks);
}

/// Keeps the fonts of `family` that the stack uses in it, or takes them out again.
pub fn keep(file: &mut StackFile, family: &str, keep: bool) {
    if keep {
        let picks: Vec<Pick> = used(&file.stack).into_keys().filter(|p| p.family.eq_ignore_ascii_case(family)).collect();
        take_along(file, &picks);
    } else {
        for (name, face) in carried(file) {
            if face.family.eq_ignore_ascii_case(family) {
                file.media.remove(&name);
            }
        }
    }
}

/// One family a stack uses.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub name: String,
    /// In words: `Regular`, `Bold italic`.
    pub faces: Vec<String>,
    /// How many objects are set in it.
    pub objects: usize,
    /// The bytes of its files in the stack; 0 when it is not in it.
    pub carried: usize,
    /// Whether its letters are to be had here at all; else words are shown in the usual ones.
    pub here: bool,
    /// What the font says about using it, and whether its maker marks it as not to be put into other files.
    pub licence: String,
    pub restricted: bool,
}

/// What a weight and a slant are called together.
pub fn face_name(weight: u16, italic: bool) -> String {
    match (weight_name(weight), italic) {
        ("Regular", true) => "Italic".into(),
        (name, true) => format!("{name} italic"),
        (name, false) => name.into(),
    }
}

/// The families the stack uses or carries, by name.
pub fn families(file: &StackFile) -> Vec<Family> {
    let mut out: BTreeMap<String, Family> = BTreeMap::new();
    let carried = carried(file);
    let bytes = |family: &str| {
        let files: BTreeSet<&String> = carried.iter().filter(|(_, f)| f.family.eq_ignore_ascii_case(family)).map(|(name, _)| name).collect();
        files.into_iter().filter_map(|n| file.media.get(n)).map(Vec::len).sum()
    };
    let new = |name: &str, source: Option<&Face>| Family {
        name: source.map_or(name, |f| &f.family).to_string(),
        faces: Vec::new(),
        objects: 0,
        carried: bytes(name),
        here: source.is_some(),
        licence: source.map(|f| f.licence.clone()).unwrap_or_default(),
        restricted: source.is_some_and(|f| f.restricted),
    };
    for (pick, objects) in used(&file.stack) {
        let source = find(file, &pick);
        let family = out.entry(pick.family.to_lowercase()).or_insert_with(|| new(&pick.family, source.as_ref().map(Source::face)));
        family.objects += objects;
        family.faces.push(face_name(pick.weight, pick.italic));
    }
    for (_, face) in &carried {
        out.entry(face.family.to_lowercase()).or_insert_with(|| new(&face.family, Some(face)));
    }
    out.into_values().collect()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use hs_doc::fonts::Pick;
    use serde_json::json;

    use super::{FOLDER, Source, carried, families, find, installed, keep, letters, pack};
    use crate::Session;

    /// A family of this computer with a plain and a bold face, for tests that need a real font; most have one.
    fn some_family() -> Option<String> {
        let all = installed();
        let has = |f: &str, w| all.iter().any(|i| i.face.family == f && (i.face.weights.0..=i.face.weights.1).contains(&w));
        let measured = |f: &str| {
            let pick = Pick { family: f.into(), weight: 400, italic: false };
            let file = hs_format::StackFile::new(hs_doc::Stack::new("t"));
            find(&file, &pick).and_then(|s| hs_format::font::widths(&s.bytes(&file)?, s.face().index)).is_some()
        };
        all.iter().map(|i| &i.face.family).find(|f| f.is_ascii() && has(f, 400) && has(f, 700) && measured(f)).cloned()
    }

    #[test]
    fn a_program_takes_the_fonts_it_uses_along() {
        let Some(family) = some_family() else { return };
        let mut s = Session::untitled();
        let id =
            s.execute("widget.add", &json!({"kind": "text", "text": "Welcome", "style": {"font": family.to_uppercase()}})).unwrap()["id"].clone();
        s.execute("widget.set", &json!({"id": id, "style": {"spans": [{"start": 0, "end": 3, "bold": true}]}})).unwrap();
        s.execute("widget.add", &json!({"kind": "text", "text": "Here", "style": {"font": "No Such Font"}})).unwrap();
        s.execute("widget.add", &json!({"kind": "rectangle", "style": {"font": "Not Even Words"}})).unwrap();
        let all = families(&s.file);
        assert_eq!(all.iter().map(|f| (f.name.as_str(), f.here, f.carried)).collect::<Vec<_>>().len(), 2, "{all:?}");
        let it = all.iter().find(|f| f.name == family).unwrap();
        assert_eq!((it.faces.clone(), it.objects, it.here, it.carried), (vec!["Regular".to_string(), "Bold".into()], 2, true, 0));
        assert!(!all.iter().find(|f| f.name == "No Such Font").unwrap().here);

        let mut made = s.file.clone();
        pack(&mut made);
        let names: Vec<String> = made.media.keys().cloned().collect();
        assert!((1..=2).contains(&names.len()) && names.iter().all(|n| n.starts_with(FOLDER)), "{names:?}");
        let pick = |weight| Pick { family: family.clone(), weight, italic: false };
        assert!(matches!(find(&made, &pick(400)), Some(Source::Carried(..))) && matches!(find(&made, &pick(700)), Some(Source::Carried(..))));
        assert!(families(&made).iter().find(|f| f.name == family).unwrap().carried > 1000);
        pack(&mut made);
        assert_eq!(made.media.len(), names.len(), "once is enough");

        // By hand, for a stack that is given to somebody as it is.
        keep(&mut s.file, &family, true);
        assert!(!carried(&s.file).is_empty());
        keep(&mut s.file, &family, false);
        assert!(s.file.media.is_empty());
    }

    #[test]
    fn a_font_only_a_script_sets_goes_along_too() {
        let Some(family) = some_family() else { return };
        let mut s = Session::untitled();
        s.execute("widget.add", &json!({"kind": "text", "name": "Title", "text": "Hi"})).unwrap();
        let script = format!("on openCard\n  set the font of text \"Title\" to \"{family}\"\nend openCard");
        s.execute("logic.set", &json!({"target": "card", "script": script})).unwrap();
        let mut made = s.file.clone();
        pack(&mut made);
        assert!(!made.media.is_empty());
        s.execute("mode.set", &json!({"mode": "browse"})).unwrap();
        assert_eq!(s.stack().cards[0].widgets[0].style.font, family);
    }

    #[test]
    fn words_are_measured_in_their_own_letters() {
        let Some(family) = some_family() else { return };
        let mut s = Session::untitled();
        let style = |font: &str| hs_doc::Style { font: font.into(), ..hs_doc::Style::default() };
        let usual = letters(&s.file, &style(""));
        assert_ne!(letters(&s.file, &style(&family)), usual);
        assert_eq!(letters(&s.file, &style("No Such Font")), usual);
        s.execute("stack.set", &json!({"font": family})).unwrap();
        assert_ne!(letters(&s.file, &style("")), usual, "the font of the whole stack");
    }

    #[test]
    fn every_installed_font_is_read_as_one() {
        // Every fifth: reading all of all of them takes a while.
        for i in installed().iter().step_by(5) {
            let bytes = std::fs::read(&i.path).unwrap();
            let faces = hs_format::font::faces(&mut Cursor::new(&bytes)).unwrap();
            assert!(faces.contains(&i.face), "{}", i.path.display());
        }
    }
}
