//! Connections: the programs on this computer a stack may start, talk to and listen to.
//!
//! Only a stack that works with this computer ([`crate::Stack::works_with_computer`]) can use them, and each only
//! once the person has allowed it. What a program is given may hold blanks, `{{Folder}}`: what stands in the
//! object of that name on the card, or in the global, when it is started. Each is one thing the program is given,
//! whatever is in it: no shell reads it.

use serde::{Deserialize, Serialize};

use crate::WidgetId;
use crate::source::{Piece, pieces};

/// What a program is like, and so how it is dealt with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Manner {
    /// It does something, says what came of it, and ends.
    #[default]
    Runs,
    /// It goes on until it is stopped, and can be told more meanwhile.
    Talks,
    /// It opens a window of its own and is left to the person: not listened to, and not ended with the stack.
    Opens,
}

impl Manner {
    fn is_runs(&self) -> bool {
        *self == Manner::Runs
    }
}

/// A program, what it is given, and what becomes of what it says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    /// What rules and scripts call it by; no two of a stack have the same.
    pub name: String,
    /// The program: a name this computer knows (`git`, `python`), a whole path, or a path from the stack's folder
    /// (`tools\count.exe`). It has no blanks: what is started never depends on what somebody typed.
    pub program: String,
    /// What it is given, one thing each. They may have blanks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub give: Vec<String>,
    /// The folder it works in, from the stack's own; empty: that one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
    #[serde(default, skip_serializing_if = "Manner::is_runs")]
    pub manner: Manner,
    /// What it is told as soon as it runs, as if typed. It may have blanks.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub say: String,
    /// It starts by itself with the app.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub at_start: bool,
    /// It starts again by itself this many seconds after it has ended; 0: only when asked.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub every: u32,
    /// The object that shows what it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into: Option<WidgetId>,
    /// That object shows only the newest line, not all of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub newest: bool,
    /// The table of the stack's database that keeps what it says; empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub table: String,
    /// Each line is a row of that table, as it comes. Otherwise what it says is a table itself (CSV or JSON), which
    /// takes the place of the one before when it has ended.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lines: bool,
    /// What it says about things going wrong counts as said too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub errors: bool,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Programs that take all they are given for commands, by the name of their file.
const SHELLS: [&str; 8] = ["cmd", "powershell", "powershell_ise", "pwsh", "wsl", "mshta", "rundll32", "forfiles"];
/// Languages: the first thing they are given is what they run (a file, or the words themselves), and the rest is for
/// that to read.
const LANGUAGES: [&str; 15] =
    ["python", "pythonw", "python3", "py", "node", "deno", "bun", "perl", "ruby", "php", "lua", "bash", "sh", "zsh", "java"];
/// Options of languages that take the next thing along with them.
const WITH_ONE_MORE: [&str; 8] = ["-X", "-W", "-r", "--require", "-cp", "-classpath", "/include", "/ilib"];

/// Some of `text` comes from the app.
fn has_blank(text: &str) -> bool {
    pieces(text).iter().any(|p| matches!(p, Piece::Secret(_)))
}

/// It is said beforehand what a language runs: the first thing that is no option, nor goes with one. Until then a blank
/// may be anything. `slashes`: its options may begin with one, as those of Windows' own do.
fn runs_one_thing(give: &[String], slashes: bool) -> bool {
    let mut rest = give.iter();
    while let Some(g) = rest.next() {
        if has_blank(g) {
            return false;
        }
        if !g.starts_with('-') && !(slashes && g.starts_with('/')) {
            // A star is what AutoHotkey calls the words it is told, instead of a file.
            return g != "*";
        }
        let more = WITH_ONE_MORE.iter().any(|o| g == o || (slashes && g.eq_ignore_ascii_case(o)));
        if more && rest.next().is_some_and(|with| has_blank(with)) {
            return false;
        }
    }
    false
}

impl Connection {
    /// The blanks in what it is given and told, each once, in the order they come.
    pub fn blanks(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for piece in self.give.iter().chain([&self.say]).flat_map(|t| pieces(t)) {
            if let Piece::Secret(name) = piece
                && !out.iter().any(|n| n.eq_ignore_ascii_case(name))
            {
                out.push(name);
            }
        }
        out
    }

    /// The program does whatever it is told in words (a shell, a language), and the app has a say in the words: whoever
    /// uses the app decides what it does. A script that is always the same, and is only given something, is not that.
    pub fn takes_orders(&self) -> bool {
        let file = self.program.trim().rsplit(['\\', '/']).next().unwrap_or_default().to_ascii_lowercase();
        let name = file.rsplit_once('.').map_or(file.as_str(), |(stem, _)| stem);
        let script = match name {
            "powershell" | "pwsh" => {
                let at = self.give.iter().position(|g| g.len() > 1 && "-file".starts_with(&g.to_ascii_lowercase()));
                at.is_some_and(|at| !self.give[..at].iter().any(|g| has_blank(g)) && runs_one_thing(&self.give[at + 1..], false))
            }
            _ if SHELLS.contains(&name) => false,
            // It has a name for each kind of Windows: AutoHotkey64, AutoHotkeyU32.
            "cscript" | "wscript" => runs_one_thing(&self.give, true),
            _ if name.starts_with("autohotkey") => runs_one_thing(&self.give, true),
            _ if LANGUAGES.contains(&name) => runs_one_thing(&self.give, false),
            _ => return false,
        };
        !script && (self.manner == Manner::Talks || !self.blanks().is_empty())
    }
    /// The program and what it is given, as it would be typed.
    pub fn command(&self) -> String {
        std::iter::once(&self.program).chain(&self.give).map(|w| quoted(w)).collect::<Vec<_>>().join(" ")
    }

    /// Everything the person agrees to when they allow it: a change of any of these is asked about anew. `found` is
    /// the file the program is.
    pub fn agreed(&self, found: &str) -> String {
        let how = format!("{:?}", self.manner);
        let parts: Vec<&str> = [found, &self.folder, &self.say, &how].into_iter().chain(self.give.iter().map(String::as_str)).collect();
        // A list in JSON: no two lists are written alike.
        serde_json::to_string(&parts).unwrap_or_default()
    }
}

/// `word` as one thing of a command: in quotes when it has to be.
fn quoted(word: &str) -> String {
    if word.is_empty() || word.contains(|c: char| c.is_whitespace() || c == '"') { format!("\"{}\"", word.replace('"', "\"\"")) } else { word.into() }
}

/// The things a command as it is typed consists of: spaces part them, but for those between quotes. Two quotes
/// inside quotes are one; a backslash is a backslash, since it stands in every path. A blank stays whole.
pub fn words(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut word, mut begun, mut in_quotes, mut in_blank) = (String::new(), false, false, false);
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes && chars.peek() == Some(&'"') => {
                word.push('"');
                chars.next();
            }
            '"' => (in_quotes, begun) = (!in_quotes, true),
            c if c.is_whitespace() && !in_quotes && !in_blank => {
                if std::mem::take(&mut begun) {
                    out.push(std::mem::take(&mut word));
                }
            }
            c => {
                begun = true;
                word.push(c);
                // `{{My folder}}` needs no quotes, once its end is there.
                if word.ends_with("{{") {
                    let rest: String = chars.clone().collect();
                    in_blank = rest.find("}}").is_some_and(|end| crate::source::is_secret_name(&rest[..end]));
                } else if word.ends_with("}}") {
                    in_blank = false;
                }
            }
        }
    }
    if begun {
        out.push(word);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Connection, Manner, words};

    #[test]
    fn a_command_is_read_and_written_as_it_is_typed() {
        for (typed, parts) in [
            ("git status --short", vec!["git", "status", "--short"]),
            (r#""C:\Program Files\x\y.exe" -o "a b.txt""#, vec![r"C:\Program Files\x\y.exe", "-o", "a b.txt"]),
            (r#"say "he said ""hi""" "" end"#, vec!["say", "he said \"hi\"", "", "end"]),
            (r"copy C:\a\ D:\", vec!["copy", r"C:\a\", r"D:\"]),
            ("backup {{My folder}} --to={{Other place}}/x", vec!["backup", "{{My folder}}", "--to={{Other place}}/x"]),
            ("a {{ b", vec!["a", "{{", "b"]),
            ("   ", vec![]),
        ] {
            assert_eq!(words(typed), parts, "{typed}");
            let Some((program, give)) = parts.split_first() else { continue };
            let c = Connection { program: program.to_string(), give: give.iter().map(ToString::to_string).collect(), ..Connection::default() };
            assert_eq!(words(&c.command()), parts, "{} said again", c.command());
        }
    }

    #[test]
    fn who_decides_what_a_program_does() {
        let c = |typed: &str| {
            let mut all = words(typed).into_iter();
            Connection { program: all.next().unwrap(), give: all.collect(), ..Connection::default() }
        };
        assert_eq!(c("x {{A}} {{b}} {{a}}").blanks(), ["A", "b"]);
        assert!(!c("git log {{File}}").takes_orders(), "git does what git does");
        assert!(!c("python count.py").takes_orders(), "nothing in it comes from the app");
        for whatever in [
            r"C:\Python\python.exe -c {{Code}}",
            "python {{Script}}",
            "python -{{Option}} count.py",
            "node -e \"console.log({{x}})\"",
            "PowerShell {{x}}",
            "powershell -Command Get-Item {{x}}",
            "powershell -File {{x}}.ps1",
            "cmd /c dir {{Folder}}",
            "cmd /c \"my tool.bat\" {{Folder}}",
            "cscript //nologo {{Script}}",
            "node -r hook.js {{Script}}",
            "python -W {{How}} count.py",
            r"C:\AutoHotkey\v2\AutoHotkey64.exe /ErrorStdOut {{Script}}",
            "AutoHotkeyU32 /Include own.ahk {{Script}}",
            "AutoHotkey {{Script}}",
        ] {
            assert!(c(whatever).takes_orders(), "{whatever}");
        }
        for its_own in [
            "python \"count words.py\" {{Folder}}",
            "python -u -m http.server {{Port}}",
            "node tool.js {{a}} {{b}}",
            "pwsh -NoProfile -f x.ps1 {{Name}}",
            "cscript //nologo count.vbs {{Folder}}",
            "python -W ignore count.py {{Folder}}",
            "AutoHotkey64 /ErrorStdOut \"is it running.ahk\" {{Program}}",
        ] {
            assert!(!c(its_own).takes_orders(), "{its_own}");
        }
        assert!(!Connection { manner: Manner::Talks, ..c("python server.py") }.takes_orders(), "what it is told, that script reads");
        assert!(Connection { manner: Manner::Talks, ..c("python") }.takes_orders());
        assert!(!Connection { manner: Manner::Talks, ..c("autohotkey64 helper.ahk") }.takes_orders());
        assert!(Connection { manner: Manner::Talks, ..c("autohotkey64 /ErrorStdOut *") }.takes_orders(), "its script is what it is told");
        assert!(Connection { manner: Manner::Talks, ..c("cmd") }.takes_orders(), "it is told more while it runs");
        // What was agreed to is told apart to the letter.
        let (a, b) = (c("x a b"), c("x \"a b\""));
        assert_ne!(a.agreed("x.exe"), b.agreed("x.exe"));
        assert_ne!(a.agreed("x.exe"), a.agreed("y.exe"));
        assert_eq!(a.agreed("x.exe"), Connection { name: "Else".into(), every: 5, ..c("x a b") }.agreed("x.exe"));
    }

    #[test]
    fn what_is_not_said_is_left_out_of_the_file() {
        let c = Connection { name: "Status".into(), program: "git".into(), ..Connection::default() };
        let json = serde_json::to_value(&c).unwrap();
        assert_eq!(json, serde_json::json!({"name": "Status", "program": "git"}));
        assert_eq!(serde_json::from_value::<Connection>(json).unwrap(), c);
    }
}
