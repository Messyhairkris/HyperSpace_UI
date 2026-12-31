//! Shortcuts a stack hears whatever program is in front: `Ctrl+Alt+N`. It hears those its rules name and nothing else, and
//! none that somebody presses while typing: one has Ctrl, Alt or Win in it, or is a key that writes nothing.

use std::fmt;

use crate::key_name;

/// A shortcut, by the keys held and the one pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// One of [`KEYS`].
    pub key: &'static str,
}

/// The keys one can have, as a person is offered them, and what AutoHotkey calls them.
pub const KEYS: [(&str, &str); 107] = [
    ("A", "a"),
    ("B", "b"),
    ("C", "c"),
    ("D", "d"),
    ("E", "e"),
    ("F", "f"),
    ("G", "g"),
    ("H", "h"),
    ("I", "i"),
    ("J", "j"),
    ("K", "k"),
    ("L", "l"),
    ("M", "m"),
    ("N", "n"),
    ("O", "o"),
    ("P", "p"),
    ("Q", "q"),
    ("R", "r"),
    ("S", "s"),
    ("T", "t"),
    ("U", "u"),
    ("V", "v"),
    ("W", "w"),
    ("X", "x"),
    ("Y", "y"),
    ("Z", "z"),
    ("0", "0"),
    ("1", "1"),
    ("2", "2"),
    ("3", "3"),
    ("4", "4"),
    ("5", "5"),
    ("6", "6"),
    ("7", "7"),
    ("8", "8"),
    ("9", "9"),
    ("F1", "F1"),
    ("F2", "F2"),
    ("F3", "F3"),
    ("F4", "F4"),
    ("F5", "F5"),
    ("F6", "F6"),
    ("F7", "F7"),
    ("F8", "F8"),
    ("F9", "F9"),
    ("F10", "F10"),
    ("F11", "F11"),
    ("F12", "F12"),
    ("Space", "Space"),
    ("Left", "Left"),
    ("Right", "Right"),
    ("Up", "Up"),
    ("Down", "Down"),
    ("Enter", "Enter"),
    ("Escape", "Escape"),
    ("Tab", "Tab"),
    ("Backspace", "Backspace"),
    ("Delete", "Delete"),
    ("Insert", "Insert"),
    ("Home", "Home"),
    ("End", "End"),
    ("PageUp", "PgUp"),
    ("PageDown", "PgDn"),
    ("Pause", "Pause"),
    ("ScrollLock", "ScrollLock"),
    ("PrintScreen", "PrintScreen"),
    ("[", "["),
    ("]", "]"),
    ("`", "`"),
    (";", ";"),
    ("'", "'"),
    ("\\", "\\"),
    ("-", "-"),
    ("=", "="),
    (",", ","),
    (".", "."),
    ("/", "/"),
    ("Num 0", "Numpad0"),
    ("Num 1", "Numpad1"),
    ("Num 2", "Numpad2"),
    ("Num 3", "Numpad3"),
    ("Num 4", "Numpad4"),
    ("Num 5", "Numpad5"),
    ("Num 6", "Numpad6"),
    ("Num 7", "Numpad7"),
    ("Num 8", "Numpad8"),
    ("Num 9", "Numpad9"),
    ("Num Add", "NumpadAdd"),
    ("Num Sub", "NumpadSub"),
    ("Num Mult", "NumpadMult"),
    ("Num Div", "NumpadDiv"),
    ("Num Enter", "NumpadEnter"),
    ("Num Dot", "NumpadDot"),
    ("F13", "F13"),
    ("F14", "F14"),
    ("F15", "F15"),
    ("F16", "F16"),
    ("F17", "F17"),
    ("F18", "F18"),
    ("F19", "F19"),
    ("F20", "F20"),
    ("F21", "F21"),
    ("F22", "F22"),
    ("F23", "F23"),
    ("F24", "F24"),
    ("Menu", "AppsKey"),
    ("Help", "Help"),
];

/// What a key is compared by: `Num 8`, `Numpad8` and `num8` are one, and so are `Esc` and `Escape`.
fn plain(key: &str) -> String {
    let k = key_name(key);
    k.strip_prefix("numpad").map(|n| format!("num{n}")).unwrap_or(k)
}

impl Shortcut {
    /// Nothing held and nothing pressed: one to begin with, and none that can be heard.
    pub const NONE: Shortcut = Shortcut { ctrl: false, alt: false, shift: false, win: false, key: "" };

    /// `Ctrl+Alt+N`, whatever its capitals and spaces, or as AutoHotkey has it, `^!n`. Errors are words for a person.
    pub fn parse(text: &str) -> Result<Shortcut, String> {
        let text = text.trim();
        let mut s = Shortcut::NONE;
        let mut rest = text;
        // AutoHotkey's signs stand right before the key.
        while let Some(c) = rest.chars().next().filter(|c| "^!+#".contains(*c) && rest.len() > 1) {
            let held = match c {
                '^' => &mut s.ctrl,
                '!' => &mut s.alt,
                '+' => &mut s.shift,
                _ => &mut s.win,
            };
            *held = true;
            rest = &rest[1..];
        }
        let mut parts: Vec<&str> = if rest.len() == text.len() { rest.split('+').map(str::trim).collect() } else { vec![rest] };
        let key = parts.pop().unwrap_or_default();
        for held in parts {
            match held.to_lowercase().as_str() {
                "ctrl" | "control" | "strg" => s.ctrl = true,
                "alt" | "option" => s.alt = true,
                "shift" => s.shift = true,
                "win" | "windows" | "super" | "meta" | "cmd" | "command" => s.win = true,
                "" => return Err(format!("\"{text}\" is no shortcut: write it as Ctrl+Alt+N")),
                other => return Err(format!("\"{other}\" is no key that is held: those are Ctrl, Alt, Shift and Win")),
            }
        }
        if key.is_empty() {
            return Err("a shortcut ends with the key that is pressed, as in Ctrl+Alt+N".into());
        }
        s.key = KEYS.iter().find(|(name, _)| plain(name) == plain(key)).map(|(name, _)| *name).ok_or_else(|| format!("there is no key called \"{key}\""))?;
        if !(s.ctrl || s.alt || s.win || s.writes_nothing()) {
            return Err(format!("{s} is pressed while somebody types: put Ctrl, Alt or Win before it"));
        }
        Ok(s)
    }

    /// Its key does nothing for whoever types.
    fn writes_nothing(self) -> bool {
        let is_f = self.key.len() > 1 && self.key.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok());
        is_f || ["Pause", "ScrollLock", "PrintScreen", "Help"].contains(&self.key)
    }

    /// Nearly every program does something at this one, and does not get it while a stack hears it.
    pub fn is_everyday(self) -> bool {
        let only = |ctrl: bool, alt: bool| self.ctrl == ctrl && self.alt == alt && !self.shift && !self.win;
        (only(true, false) && "ACFNOPSTVWXYZ".contains(self.key)) || (only(false, true) && ["Tab", "F4", "Space", "Left"].contains(&self.key))
    }

    /// The keys held, as Windows counts them: 1 Alt, 2 Ctrl, 4 Shift, 8 Win.
    pub fn held(self) -> u8 {
        u8::from(self.alt) | u8::from(self.ctrl) << 1 | u8::from(self.shift) << 2 | u8::from(self.win) << 3
    }

    /// AutoHotkey's name for its key.
    pub fn key_for_autohotkey(self) -> &'static str {
        KEYS.iter().find(|(name, _)| *name == self.key).map_or("", |(_, ahk)| ahk)
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+"), (self.win, "Win+")] {
            if held {
                f.write_str(name)?;
            }
        }
        f.write_str(self.key)
    }
}

/// Whether two texts mean the same shortcut.
pub fn same_shortcut(a: &str, b: &str) -> bool {
    match (Shortcut::parse(a), Shortcut::parse(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a.trim().eq_ignore_ascii_case(b.trim()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{KEYS, Shortcut, plain, same_shortcut};

    #[test]
    fn a_shortcut_is_read_however_it_is_written() {
        for (typed, is) in [
            ("ctrl + alt+n", "Ctrl+Alt+N"),
            ("^!n", "Ctrl+Alt+N"),
            ("#^C", "Ctrl+Win+C"),
            ("Win+Shift+Num 8", "Shift+Win+Num 8"),
            ("+#Numpad8", "Shift+Win+Num 8"),
            ("^!+Pause", "Ctrl+Alt+Shift+Pause"),
            ("^PgUp", "Ctrl+PageUp"),
            ("^+![", "Ctrl+Alt+Shift+["),
            ("^`", "Ctrl+`"),
            ("Ctrl+-", "Ctrl+-"),
            ("^Esc", "Ctrl+Escape"),
            ("F8", "F8"),
            ("shift+f5", "Shift+F5"),
            ("Alt+Left arrow", "Alt+Left"),
        ] {
            let s = Shortcut::parse(typed).unwrap_or_else(|e| panic!("{typed}: {e}"));
            assert_eq!(s.to_string(), is, "{typed}");
            assert_eq!(Shortcut::parse(is).unwrap(), s);
        }
        assert!(same_shortcut("^!n", "Alt+Ctrl+N") && !same_shortcut("^!n", "Ctrl+N"));
        assert_eq!(Shortcut::parse("^!+#PgDn").map(|s| (s.held(), s.key_for_autohotkey())), Ok((15, "PgDn")));
    }

    #[test]
    fn what_is_typed_is_none() {
        for (typed, why) in [
            ("N", "while somebody types"),
            ("Shift+N", "while somebody types"),
            ("Enter", "while somebody types"),
            ("+Tab", "while somebody types"),
            ("Num 5", "while somebody types"),
            ("Ctrl+", "ends with the key"),
            ("", "ends with the key"),
            ("Ctrl+Blue", "no key called \"Blue\""),
            ("Hyper+N", "no key that is held"),
            ("Ctrl++N", "write it as"),
        ] {
            let e = Shortcut::parse(typed).unwrap_err();
            assert!(e.contains(why), "{typed}: {e}");
        }
        assert!(Shortcut::parse("^c").unwrap().is_everyday() && Shortcut::parse("Alt+F4").unwrap().is_everyday());
        assert!(!Shortcut::parse("^!c").unwrap().is_everyday() && !Shortcut::parse("^F4").unwrap().is_everyday());
        assert_eq!(KEYS.iter().map(|(name, _)| plain(name)).collect::<BTreeSet<_>>().len(), KEYS.len(), "each has a name of its own");
    }
}
