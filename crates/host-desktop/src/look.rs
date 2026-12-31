//! Calls written in AutoHotkey ([`hs_runtime::calls`]): asking which programs run and which windows are open, and the
//! functions in a stack's own file.
//!
//! AutoHotkey runs beside HyperSpace, as a program of its own (`ahk/helper.ahk`), and puts the calls into the DLL
//! that [AutoHotkey_H](https://github.com/HotKeyIt/ahkdll-v1-release) is. HyperSpace tells it a line and hears a line.
//! So a call that hangs or crashes takes that program down and nothing of somebody's work, and neither AutoHotkey nor its
//! licence (the GPL) comes into HyperSpace: both are found on the computer, or beside HyperSpace in the folder
//! `windows-helper`.
//!
//! The calls of HyperSpace and those of a stack have a program each. A stack's own file is looked over by AutoHotkey
//! before it is run, because a mistake in it would open a box that waits for somebody. A program that was started ends
//! when nobody can tell it anything any more, also when HyperSpace itself is ended by force.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant, SystemTime};

use hs_runtime::HostError;

use crate::programs::is_elsewhere;

const HELPER: &str = include_str!("ahk/helper.ahk");
const BEFORE: &str = include_str!("ahk/before.ahk");
const LOOK: &str = include_str!("ahk/look.ahk");

/// So long it may take to begin, and so long a call may take. HyperSpace waits meanwhile.
const TO_BEGIN: Duration = Duration::from_secs(8);
const TO_ANSWER: Duration = Duration::from_secs(3);

/// Where AutoHotkey is: the program, and the DLL the calls run in.
struct AutoHotkey {
    program: PathBuf,
    dll: PathBuf,
}

fn autohotkey() -> Option<AutoHotkey> {
    const DLLS: [&str; 3] = ["AutoHotkey.dll", "x64w_MT\\AutoHotkey.dll", "x64w\\AutoHotkey.dll"];
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("windows-helper")));
    let installed = std::env::var_os("ProgramFiles").map(|p| Path::new(&p).join("AutoHotkey"));
    [beside, installed].into_iter().flatten().filter(|_| cfg!(windows)).find_map(|folder| {
        let program = folder.join("AutoHotkeyU64.exe");
        let dll = DLLS.iter().map(|d| folder.join(d)).find(|d| d.is_file())?;
        program.is_file().then_some(AutoHotkey { program, dll })
    })
}

/// Whether calls can be made on this computer.
pub(crate) fn is_there() -> bool {
    autohotkey().is_some()
}

fn failed(why: impl std::fmt::Display) -> HostError {
    HostError::Failed(why.to_string())
}

/// A value on a line: what `plain` in `helper.ahk` reads, and what its `escaped` writes.
fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            },
            (c, false) => out.push(c),
        }
    }
    out
}

/// `path` in a command of AutoHotkey, where a percent sign and a semicolon after a space mean something.
fn in_a_command(path: &Path) -> String {
    path.display().to_string().replace('`', "``").replace('%', "`%").replace(" ;", " `;")
}

/// `path` after `#Include`, which takes all but that semicolon as it stands.
fn in_an_include(path: &Path) -> String {
    path.display().to_string().replace(" ;", " `;")
}

/// What AutoHotkey says of a mistake: in UTF-8, or in the letters of this Windows.
fn letters(said: &[u8]) -> String {
    std::str::from_utf8(said).map_or_else(|_| said.iter().map(|b| char::from(*b)).collect(), str::to_string)
}

/// The words that bring in a stack's own file: it works in its own folder, and finds there what it brings in itself.
fn bring_in(file: &Path) -> String {
    let folder = file.parent().unwrap_or(Path::new("."));
    let (there, beside, file) = (in_a_command(folder), in_an_include(folder), in_an_include(file));
    format!("{BEFORE}\nSetWorkingDir, {there}\n#Include {beside}\n#Include {file}\nreturn\n")
}

/// A folder of its own for the files AutoHotkey is given; it goes with what was started from there.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Result<Folder, HostError> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("hyperspace-calls-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).map_err(failed)?;
        Ok(Folder(path))
    }

    /// AutoHotkey reads a file as UTF-8 only when it says so at its beginning.
    fn write(&self, name: &str, words: &str) -> Result<PathBuf, HostError> {
        let path = self.0.join(name);
        std::fs::write(&path, format!("\u{feff}{words}")).map_err(failed)?;
        Ok(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Windows lets go of a file a moment after the program that had it has ended.
        for _ in 0..10 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.arg("/ErrorStdOut").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    crate::programs::window(&mut command, false);
    command
}

/// Has AutoHotkey read the script `path` without running it; what is wrong with it, and where.
fn look_over(ahk: &AutoHotkey, path: &Path) -> Result<(), HostError> {
    let mut child = command(&ahk.program).args(["/iLib", "nul"]).arg(path).stderr(Stdio::piped()).spawn().map_err(failed)?;
    let mut err = child.stderr.take();
    let said = std::thread::spawn(move || {
        let mut words = Vec::new();
        err.as_mut().map(|e| e.read_to_end(&mut words));
        letters(&words)
    });
    let begun = Instant::now();
    let status = loop {
        match child.try_wait().map_err(failed)? {
            Some(status) => break status,
            None if begun.elapsed() > TO_BEGIN => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed("AutoHotkey does not get to the end of reading it"));
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    let said = said.join().unwrap_or_default();
    if status.success() { Ok(()) } else { Err(failed(mistake(&said))) }
}

/// `C:\x\mine.ahk (2) : ==> Missing "}"` and what follows it, for a person: the file, the line and what is wrong.
fn mistake(said: &str) -> String {
    let mut lines = said.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or("AutoHotkey cannot read it, and does not say why");
    let more = lines.next().and_then(|l| l.strip_prefix("Specifically:")).map(|m| format!(" ({})", m.trim())).unwrap_or_default();
    let Some((place, why)) = first.split_once(": ==>") else { return format!("{first}{more}") };
    let place = place.trim();
    let (file, line) = place.rsplit_once(" (").map_or((place, ""), |(f, n)| (f, n.trim_end_matches(')')));
    let name = file.rsplit(['\\', '/']).next().unwrap_or(file);
    let line = if line.is_empty() { String::new() } else { format!(", line {line}") };
    format!("{name}{line}: {}{more}", why.trim())
}

/// AutoHotkey as it runs, with some calls in it.
struct Helper {
    child: Child,
    tell: ChildStdin,
    heard: Receiver<String>,
    /// The file the calls are from, and when it was written; none for HyperSpace's own.
    of: Option<(PathBuf, Option<SystemTime>)>,
    _folder: Folder,
}

fn written_at(file: &Path) -> Option<SystemTime> {
    std::fs::metadata(file).and_then(|m| m.modified()).ok()
}

impl Helper {
    fn start(own: Option<&Path>) -> Result<Helper, HostError> {
        let ahk = autohotkey().ok_or(HostError::Unsupported("asking about other programs takes AutoHotkey_H, which is not on this computer"))?;
        let folder = Folder::new()?;
        let calls = own.map_or_else(|| format!("{BEFORE}\n{LOOK}"), bring_in);
        let of = own.map(|f| (f.to_path_buf(), written_at(f)));
        let calls = folder.write("calls.ahk", &calls)?;
        if own.is_some() {
            look_over(&ahk, &calls)?;
        }
        let mut child = command(&ahk.program)
            .arg(folder.write("helper.ahk", HELPER)?)
            .arg(&ahk.dll)
            .arg(&calls)
            .arg(std::process::id().to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        let (Some(tell), Some(out)) = (child.stdin.take(), child.stdout.take()) else { return Err(failed("AutoHotkey does not listen")) };
        let (say, heard) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if say.send(line).is_err() {
                    return;
                }
            }
        });
        let helper = Helper { child, tell, heard, of, _folder: folder };
        match helper.heard.recv_timeout(TO_BEGIN) {
            Ok(line) if line == "ready" => Ok(helper),
            Ok(line) => Err(failed(line.trim_start_matches("0\t"))),
            Err(_) => Err(failed("AutoHotkey does not begin with the calls")),
        }
    }

    /// What the call gives, or why it does not. `None`: it is of no use any more, with why.
    fn ask(&mut self, name: &str, give: &[String]) -> Result<Result<String, HostError>, String> {
        let words: Vec<String> = std::iter::once(name.to_string()).chain(give.iter().map(|g| escaped(g))).collect();
        let told = self.tell.write_all(format!("{}\n", words.join("\t")).as_bytes()).and_then(|()| self.tell.flush());
        if told.is_err() {
            return Err("AutoHotkey has ended".into());
        }
        match self.heard.recv_timeout(TO_ANSWER) {
            Ok(line) => Ok(match line.split_once('\t') {
                Some(("1", gave)) => Ok(plain(gave)),
                Some(("2", why)) => return Err(why.to_string()),
                Some((_, why)) => Err(failed(format!("{name}: {}", plain(why)))),
                None => Err(failed(format!("{name}: {line}"))),
            }),
            Err(RecvTimeoutError::Timeout) => Err(format!(
                "{name} took longer than {} seconds and was given up. What takes long is better a program of its own, in File > Connections",
                TO_ANSWER.as_secs()
            )),
            Err(RecvTimeoutError::Disconnected) => Err(format!("AutoHotkey ended while it did {name}")),
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // What a call has started for the person stays.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The programs calls are made through, each started when it is first needed.
#[derive(Default)]
pub(crate) struct Calls {
    look: Option<Helper>,
    own: Option<Helper>,
}

impl Calls {
    pub(crate) fn call(&mut self, own: Option<&Path>, name: &str, give: &[String]) -> Result<String, HostError> {
        let slot = if own.is_some() { &mut self.own } else { &mut self.look };
        // The file was written again, or it is another: what runs is of before.
        if let (Some(h), Some(file)) = (&*slot, own)
            && h.of.as_ref().is_none_or(|(f, at)| f != file || *at != written_at(file))
        {
            *slot = None;
        }
        let helper = match slot {
            Some(h) => h,
            None => slot.insert(Helper::start(own)?),
        };
        match helper.ask(name, give) {
            Ok(answer) => answer,
            Err(gone) => {
                *slot = None;
                Err(HostError::Failed(gone))
            }
        }
    }
}

/// The most of a file with calls that is read.
const MOST: u64 = 4 << 20;

/// The words of a stack's own file; the stack is in `home`. Only one that is AutoHotkey's is read: this is no way to any
/// other.
pub(crate) fn own_calls(file: &Path, home: &Path) -> Result<String, HostError> {
    if is_elsewhere(file) && !is_elsewhere(home) {
        return Err(failed(format!("{} is on another computer: put it beside the stack", file.display())));
    }
    if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("ahk")) {
        return Err(failed(format!("{} does not end in .ahk", file.display())));
    }
    let size = std::fs::metadata(file).map_err(|_| failed(format!("there is no file {}", file.display())))?.len();
    if size > MOST {
        return Err(failed(format!("{} is too large", file.display())));
    }
    std::fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::{Calls, escaped, is_there, mistake, own_calls, plain};

    #[test]
    fn values_and_mistakes_are_read_as_they_are_meant() {
        for text in ["", "a\tb\r\nc", "C:\\temp\\new", "\\", "\\\\t", "Grüße ✓"] {
            assert_eq!(plain(&escaped(text)), text);
            assert!(!escaped(text).contains(['\t', '\n', '\r']));
        }
        let said = "C:\\a b (1)\\mine.ahk (12) : ==> Ambiguous or invalid use of \".\"\n     Specifically: .\n";
        assert_eq!(mistake(said), "mine.ahk, line 12: Ambiguous or invalid use of \".\" (.)");
        assert_eq!(mistake("What is this?"), "What is this?");
        assert!(mistake("").contains("does not say why"));
    }

    /// The program this test is, by its file.
    fn me() -> String {
        std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned()
    }

    fn give(values: &[&str]) -> Vec<String> {
        values.iter().map(ToString::to_string).collect()
    }

    // Those below ask the real AutoHotkey, where it is; on a computer without it there is nothing to ask.

    #[test]
    fn windows_is_asked_what_runs() {
        if !is_there() {
            return;
        }
        let mut calls = Calls::default();
        let mut ask = |name: &str, values: &[&str]| calls.call(None, name, &give(values));
        assert_eq!(ask("isRunning", &[&me()]).unwrap(), "1");
        assert_eq!(ask("isRunning", &["no such program here"]).unwrap(), "0");
        assert_eq!(ask("windowOpen", &["no window has \\E such\ta title"]).unwrap(), "0");
        assert_eq!(ask("windowTitle", &["no window has such a title"]).unwrap(), "");
        assert!(ask("nothing", &[]).unwrap_err().to_string().contains("there is no call nothing"));
        assert!(ask("isRunning", &[]).unwrap_err().to_string().contains("Too few"), "it goes on after a mistake");
        assert_eq!(ask("isRunning", &[&me()]).unwrap(), "1");
    }

    #[test]
    fn a_file_of_ones_own_is_looked_over_run_and_read_again() {
        if !is_there() {
            return;
        }
        // A folder with everything in its name that means something to AutoHotkey.
        let dir = std::env::temp_dir().join(format!("hs-own 50% ;calls `é {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("mine.ahk");
        std::fs::write(dir.join("part.ahk"), "part() {\n  return \"a part\"\n}\n").unwrap();
        let first = "\u{feff}Sleep, 300\ngreeting := \"Hello \"\n#Include part.ahk\nreturn\n\
            greet(who, end := \"!\") {\n  global greeting\n  return greeting . who . end\n}\n\
            where() {\n  return A_WorkingDir\n}\n\
            fails() {\n  throw Exception(\"no good\", -1, \"at all\")\n}\n\
            slow() {\n  Sleep, 60000\n}\n\
            leaves() {\n  ExitApp\n}\n";
        let endless = dir.join("endless.ahk");
        std::fs::write(&endless, "Loop {\n  Sleep, 50\n}\nmine() {\n}\n").unwrap();
        assert!(Calls::default().call(Some(&endless), "mine", &[]).unwrap_err().to_string().contains("does not come to an end"));
        std::fs::write(&file, first).unwrap();
        let mut calls = Calls::default();
        let mut ask = |name: &str, values: &[&str]| calls.call(Some(&file), name, &give(values));
        assert_eq!(ask("greet", &["Zoë\t✓\n"]).unwrap(), "Hello Zoë\t✓\n!");
        assert_eq!(ask("GREET", &["you", "?"]).unwrap(), "Hello you?");
        assert_eq!(ask("part", &[]).unwrap(), "a part");
        assert_eq!(ask("where", &[]).unwrap(), dir.display().to_string());
        assert_eq!(ask("fails", &[]).unwrap_err().to_string(), "fails: no good: at all");
        assert_eq!(ask("leaves", &[]).unwrap_err().to_string(), "leaves ended AutoHotkey");
        assert_eq!(ask("greet", &["again"]).unwrap(), "Hello again!", "it is started anew");
        let begun = std::time::Instant::now();
        assert!(ask("slow", &[]).unwrap_err().to_string().contains("longer than 3 seconds"));
        assert!(begun.elapsed().as_secs() < 6);
        // Written again, the new one counts; with a mistake in it, it is not run at all.
        std::fs::write(&file, "\u{feff}greet(who) {\n  return \"Bye \" . who\n}\n").unwrap();
        assert_eq!(ask("greet", &["you"]).unwrap(), "Bye you");
        std::fs::write(&file, "\u{feff}greet(who) {\n  return who .\n  if (\n").unwrap();
        let why = ask("greet", &["you"]).unwrap_err().to_string();
        assert!(why.starts_with("mine.ahk, line 2: "), "{why}");
        assert!(own_calls(&file, &dir).unwrap().contains("greet(who)"));
        assert!(own_calls(&dir.join("mine.txt"), &dir).is_err() && own_calls(&dir.join("gone.ahk"), &dir).is_err());
        drop(calls);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
