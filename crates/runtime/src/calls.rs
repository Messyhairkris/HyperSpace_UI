//! Calls: what a rule or a script can ask Windows about other programs and their windows, by a name and in
//! parentheses like any function, and the calls a stack brings along itself.
//!
//! Both are written in AutoHotkey and run in a program beside HyperSpace ([`crate::Host::call`]). Those in [`KNOWN`] are
//! HyperSpace's own: some only look, others take windows in hand, and a person allows each kind by itself. A stack's own
//! are the functions in a file of its maker's ([`calls_in`]).

/// What a call does, which is what a person allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// It tells how things are, and changes nothing.
    Look,
    /// It takes windows of other programs in hand: to the front, elsewhere, smaller, closed. It presses nothing in them.
    Windows,
}

/// Something that can be asked about other programs, or done with their windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    pub group: Group,
    pub name: &'static str,
    /// What it is given, and how many of those it cannot do without.
    pub takes: &'static [&'static str],
    pub needs: usize,
    /// It answers with yes or no, and not in words.
    pub yes_or_no: bool,
    /// What somebody would call it, other words to find it by, and what it does.
    pub title: &'static str,
    pub also: &'static str,
    pub says: &'static str,
    /// An example of each thing it is given.
    pub such_as: &'static [&'static str],
}

impl Known {
    /// How it is written, with its examples: `windowSnap("Notepad", "left")`.
    pub fn example(&self) -> String {
        let given: Vec<String> = self
            .such_as
            .iter()
            .take(self.needs.max(1))
            .map(|v| if v.parse::<f64>().is_ok() { (*v).to_string() } else { format!("\"{v}\"") })
            .collect();
        format!("{}({})", self.name, given.join(", "))
    }
}

const WINDOW: &str = "Notepad";

/// All there are. None of them presses a key or clicks.
pub const KNOWN: [Known; 11] = [
    Known {
        group: Group::Look,
        name: "isRunning",
        takes: &["program"],
        needs: 1,
        yes_or_no: true,
        title: "Is a program running?",
        also: "process exist check started open task exe autohotkey",
        says: "Whether a program is running, by the name of its file, or by the name of one of the stack's connections.",
        such_as: &["notepad.exe"],
    },
    Known {
        group: Group::Look,
        name: "windowOpen",
        takes: &["window"],
        needs: 1,
        yes_or_no: true,
        title: "Is a window open?",
        also: "exist check title winexist autohotkey",
        says: "Whether another program has such a window, by a part of its title or by its program.",
        such_as: &["Notepad"],
    },
    Known {
        group: Group::Look,
        name: "windowInFront",
        takes: &["window"],
        needs: 1,
        yes_or_no: true,
        title: "Is a window in front?",
        also: "active focus used winactive autohotkey",
        says: "Whether that window of another program is the one being used.",
        such_as: &["Notepad"],
    },
    Known {
        group: Group::Look,
        name: "windowTitle",
        takes: &["window"],
        needs: 0,
        yes_or_no: false,
        title: "Read the title of a window",
        also: "name caption which program front active wingettitle autohotkey",
        says: "What stands at the top of that window; with nothing given, of the window in front.",
        such_as: &["notepad.exe"],
    },
    Known {
        group: Group::Look,
        name: "windowPlace",
        takes: &["window"],
        needs: 1,
        yes_or_no: false,
        title: "Find out where a window is",
        also: "position size left top width height place wingetpos autohotkey",
        says: "Its place on the screen, as left,top,width,height: item 3 of it is the width. Nothing while it is minimized.",
        such_as: &[WINDOW],
    },
    Known {
        group: Group::Windows,
        name: "windowToFront",
        takes: &["window"],
        needs: 0,
        yes_or_no: true,
        title: "Bring a window to the front",
        also: "activate focus show restore raise switch winactivate autohotkey",
        says: "The window of another program, also when it is minimized; with nothing given, this app itself.",
        such_as: &[WINDOW],
    },
    Known {
        group: Group::Windows,
        name: "windowSnap",
        takes: &["window", "where", "screen"],
        needs: 2,
        yes_or_no: true,
        title: "Put a window on a part of the screen",
        also: "snap arrange tile left right half quarter side by side monitor maximize layout winmove autohotkey",
        says: "To the left, right, top or bottom half of the screen, to a quarter such as top left, or to the whole of it. The screen is 1 unless you say another.",
        such_as: &[WINDOW, "left", "1"],
    },
    Known {
        group: Group::Windows,
        name: "windowMove",
        takes: &["window", "left", "top", "width", "height"],
        needs: 3,
        yes_or_no: true,
        title: "Move or size a window",
        also: "position place resize width height winmove autohotkey",
        says: "To a place on the screen, in its points, and with a size. What is left empty stays as it is.",
        such_as: &[WINDOW, "100", "100", "800", "600"],
    },
    Known {
        group: Group::Windows,
        name: "windowMinimize",
        takes: &["window"],
        needs: 1,
        yes_or_no: true,
        title: "Minimize a window",
        also: "minimise hide small away taskbar winminimize autohotkey",
        says: "Down to the taskbar. Bringing it to the front brings it back.",
        such_as: &[WINDOW],
    },
    Known {
        group: Group::Windows,
        name: "windowOnTop",
        takes: &["window", "on"],
        needs: 1,
        yes_or_no: true,
        title: "Keep a window on top",
        also: "always over above pin stay alwaysontop autohotkey",
        says: "It lies over all others, also when you use another. With false as the second thing it no longer does.",
        such_as: &[WINDOW, "true"],
    },
    Known {
        group: Group::Windows,
        name: "windowClose",
        takes: &["window"],
        needs: 1,
        yes_or_no: true,
        title: "Close another program's window",
        also: "quit exit end winclose autohotkey",
        says: "As its own cross does it, so it can still ask whether to save. The result is false while it is open.",
        such_as: &[WINDOW],
    },
];

/// The one of [`KNOWN`] called `name`, whatever its capitals.
pub fn known(name: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|l| l.name.eq_ignore_ascii_case(name.trim()))
}

/// A function in a stack's own file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnCall {
    pub name: String,
    pub takes: Vec<String>,
    /// How many of those have no value of their own.
    pub needs: usize,
}

/// The most values a call can be given.
pub const MOST_GIVEN: usize = 10;

/// Words that have parentheses after them, and are no functions.
const NO_FUNCTION: [&str; 9] = ["if", "while", "for", "loop", "until", "switch", "catch", "return", "else"];

/// The functions `script`, which is AutoHotkey (version 1), has: `name(a, b := 5) {`. One whose name begins with `_` it
/// keeps to itself.
pub fn calls_in(script: &str) -> Vec<OwnCall> {
    let mut lines: Vec<&str> = Vec::new();
    let mut aside = false;
    for line in script.trim_start_matches('\u{feff}').lines() {
        let begins = line.trim_start();
        if begins.starts_with("/*") {
            aside = true;
        }
        if !aside && !without_remark(line).trim().is_empty() {
            lines.push(without_remark(line));
        }
        if aside && (begins.starts_with("*/") || line.trim_end().ends_with("*/")) {
            aside = false;
        }
    }
    let mut found: Vec<OwnCall> = Vec::new();
    let mut depth = 0i32;
    for (i, line) in lines.iter().enumerate() {
        let opens_next = lines.get(i + 1).is_some_and(|l| l.trim_start().starts_with('{'));
        // At the margin it is no matter what the braces before it add up to.
        let outside = depth == 0 || !line.starts_with(char::is_whitespace);
        if outside
            && let Some(call) = heading(line.trim(), opens_next)
            && !found.iter().any(|c| c.name.eq_ignore_ascii_case(&call.name))
        {
            found.push(call);
            depth = 0;
        }
        depth = (depth + braces(line)).max(0);
    }
    found.retain(|c| !c.name.starts_with('_'));
    found
}

/// `line` up to a remark: a semicolon at its beginning, or after a space.
fn without_remark(line: &str) -> &str {
    let mut before = ' ';
    for (i, c) in line.char_indices() {
        if c == ';' && before.is_whitespace() {
            return &line[..i];
        }
        before = c;
    }
    line
}

/// How many more braces a line opens than it closes, without those in quotes.
fn braces(line: &str) -> i32 {
    let mut quoted = false;
    line.chars().fold(0, |n, c| {
        quoted ^= c == '"';
        n + match c {
            '{' if !quoted => 1,
            '}' if !quoted => -1,
            _ => 0,
        }
    })
}

/// The function whose first line `line` is.
fn heading(line: &str, opens_next: bool) -> Option<OwnCall> {
    let (name, rest) = line.split_once('(')?;
    let is_name = !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    if !is_name || NO_FUNCTION.iter().any(|w| name.eq_ignore_ascii_case(w)) {
        return None;
    }
    let end = rest.rfind(')')?;
    let after = rest[end + 1..].trim();
    if after != "{" && !(after.is_empty() && opens_next) {
        return None;
    }
    let (mut takes, mut needs) = (Vec::new(), 0);
    for one in parts(&rest[..end]) {
        let one = one.trim();
        if one.is_empty() {
            continue;
        }
        let one = one.get(..6).filter(|w| w.eq_ignore_ascii_case("byref ")).map_or(one, |_| one[6..].trim_start());
        let (name, given) = one.split_once('=').map_or((one, false), |(n, _)| (n.trim_end().trim_end_matches(':'), true));
        let many = name.trim_end().ends_with('*');
        takes.push(name.trim_end().trim_end_matches('*').trim_end().to_string());
        if !given && !many {
            needs = takes.len();
        }
    }
    Some(OwnCall { name: name.to_string(), takes, needs })
}

/// `text` parted at its commas, but for those in quotes or parentheses.
fn parts(text: &str) -> Vec<&str> {
    let (mut out, mut from, mut quoted, mut depth) = (Vec::new(), 0, false, 0i32);
    for (i, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' | '[' | '{' if !quoted => depth += 1,
            ')' | ']' | '}' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                out.push(&text[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(&text[from..]);
    out
}

/// What stands behind the name of a function where it is called, as far as that can be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given<'a> {
    Nothing,
    /// A text in quotes, first of all it is given.
    Text(&'a str),
    /// Something that is worked out as it runs.
    Other,
}

/// Every place where `text` calls the function `name`, or gives it a line of its own, and what it is given there.
pub fn mentions<'a>(text: &'a str, name: &str) -> Vec<Given<'a>> {
    let mut found = Vec::new();
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(&name.to_ascii_lowercase()).map(|i| i + from) {
        let end = at + name.len();
        from = end;
        let joins = |c: char| c.is_alphanumeric() || c == '_';
        if text[..at].ends_with(joins) || text[end..].starts_with(joins) {
            continue;
        }
        let rest = text[end..].trim_start_matches(['(', ' ']);
        found.push(match rest.strip_prefix('"').and_then(|r| r.split_once('"')) {
            Some((given, _)) => Given::Text(given),
            None if rest.is_empty() || rest.starts_with([')', '\n', '\r']) => Given::Nothing,
            None => Given::Other,
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Given, KNOWN, calls_in, known, mentions};

    #[test]
    fn the_functions_of_a_file_are_found_and_nothing_else() {
        let script = "\u{feff}#NoEnv\r\n; hidden(x) {\r\ngreeting := {a: \"}\"}\r\nif (greeting) {\r\n  MsgBox, hi ; there(a) {\r\n}\r\n\
            return\r\n\r\nmine(a, b := \"x, (y\", ByRef c = 5) { ; adds\r\n  if (a) {\r\n    return b\r\n  }\r\n}\r\n\
            /* old(a) {\r\n}\r\n*/\r\nNextLine()\r\n{\r\n  other(1)\r\n}\r\n\tindented(all*)\r\n\t{\r\n\t}\r\n_own(x) {\r\n}\r\ncalled(1)\r\nMINE(z) {\r\n}\r\n\
            F1::Send {Enter}\r\nafter(n) {\r\n}";
        let found = calls_in(script);
        let said: Vec<String> = found.iter().map(|c| format!("{}({}) {}", c.name, c.takes.join(","), c.needs)).collect();
        assert_eq!(said, ["mine(a,b,c) 1", "NextLine() 0", "indented(all) 0", "after(n) 1"]);
        assert_eq!(calls_in("nothing here"), []);
    }

    #[test]
    fn what_asks_is_seen_in_a_text() {
        assert_eq!(known("ISRUNNING ").unwrap().name, "isRunning");
        assert!(known("isRun").is_none());
        let t = "if isRunning(\"notepad.exe\") and not isRunningNow then\n  isrunning x\n  put IsRunning( \"Backup\" ) into y";
        assert_eq!(mentions(t, "isRunning"), [Given::Text("notepad.exe"), Given::Other, Given::Text("Backup")]);
        assert!(mentions("thisRunning(1)", "isRunning").is_empty());
        assert_eq!(mentions("windowToFront\nget windowToFront( )", "windowToFront"), [Given::Nothing, Given::Nothing]);
    }

    #[test]
    fn each_has_an_example_of_all_it_takes() {
        for l in &KNOWN {
            assert_eq!(l.takes.len(), l.such_as.len(), "{}", l.name);
            assert!(l.needs <= l.takes.len(), "{}", l.name);
        }
        let written: Vec<String> = ["isRunning", "windowSnap", "windowMove"].map(|n| known(n).unwrap().example()).into();
        assert_eq!(written, ["isRunning(\"notepad.exe\")", "windowSnap(\"Notepad\", \"left\")", "windowMove(\"Notepad\", 100, 100)"]);
    }
}
