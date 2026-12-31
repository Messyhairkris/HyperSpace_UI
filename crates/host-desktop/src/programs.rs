//! Finding, starting, hearing, telling and ending programs.
//!
//! A program is started from its file, found beforehand, with what it is given one by one: no shell is asked,
//! and Windows is not left to look for a file of that name in the current folder. What it says is read on
//! threads of its own, so that neither a silent nor a talkative program holds anybody up: one that says more
//! than is listened to waits, as it would for a full pipe.
//!
//! Ending one ends what it has started too (`taskkill /T`): many programs, those written in Python and Node
//! among them, are a small one that starts the real one.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, SyncSender, TryRecvError, channel, sync_channel};
use std::time::{Duration, Instant};

use hs_runtime::HostError;
use hs_runtime::host::{Heard, Launch, Running};

/// How much is read at once, and how many of those may lie unheard.
const PIECE: usize = 8 * 1024;
const PIECES: usize = 64;
/// How many pieces are handed on at a time: the rest is for the next time somebody listens.
const AT_ONCE: usize = 16;
/// So long is still listened after the end of a program: another it started may keep the way open for good.
const LAST_WORDS: Duration = Duration::from_millis(300);

/// The endings of programs, in the order Windows looks for them.
const ENDINGS: [&str; 4] = ["com", "exe", "bat", "cmd"];

/// Whether there is a file `path` to start. The programs from Microsoft's store are no ordinary files, and only
/// this way of asking sees them.
fn is_there(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| !m.is_dir())
}

/// Whether `path` is on another computer (`\\server\folder`). To look there already tells that one who is asking.
pub(crate) fn is_elsewhere(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)))
}

/// `path` itself, or with one of the endings of programs.
fn with_ending(path: &Path) -> Option<PathBuf> {
    let has = path.extension().and_then(|e| e.to_str()).is_some_and(|e| ENDINGS.iter().any(|x| e.eq_ignore_ascii_case(x)));
    if (has || !cfg!(windows)) && is_there(path) {
        return Some(path.to_path_buf());
    }
    let add = |e: &str| {
        let mut name = path.as_os_str().to_os_string();
        name.push(".");
        name.push(e);
        PathBuf::from(name)
    };
    if cfg!(windows) { ENDINGS.iter().map(|e| add(e)).find(|p| is_there(p)) } else { None }
}

/// The file of `program`: a whole path; a path from the folder `beside`; or a name, looked for where this computer
/// has its programs (`PATH`) and only then in that folder, so that a file somebody put there takes no known
/// program's place.
pub(crate) fn find(program: &str, beside: &Path) -> Option<PathBuf> {
    let program = program.trim();
    if program.is_empty() {
        return None;
    }
    let path = Path::new(program);
    if path.is_absolute() || program.contains(['\\', '/']) {
        let path = beside.join(path);
        if is_elsewhere(&path) && !is_elsewhere(beside) {
            // The person sees where it is and decides; whether it is there is seen when it starts.
            return path.extension().is_some().then_some(path);
        }
        return with_ending(&path);
    }
    let known = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&known).filter(|dir| dir.is_absolute()).chain([beside.to_path_buf()]).find_map(|dir| with_ending(&dir.join(program)))
}

fn failed(launch: &Launch, e: &std::io::Error) -> HostError {
    HostError::Failed(format!("{} does not start: {e}", launch.program.display()))
}

/// What a batch file is not given. It puts what it is given into commands of its own, where these begin another
/// one: whoever types them into the app would decide what runs. No quoting on the way there helps against that.
const NOT_FOR_A_BATCH_FILE: [char; 7] = ['"', '&', '|', '<', '>', '\r', '\n'];

fn is_safe(launch: &Launch) -> Result<(), HostError> {
    let batch = launch.program.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"));
    if batch && launch.give.iter().any(|g| g.contains(NOT_FOR_A_BATCH_FILE)) {
        return Err(HostError::Failed(format!(
            "{} is a batch file, which cannot be given anything with a quote, &, |, <, > or a line end in it: it could be taken for a command. Tell it that once it runs instead",
            launch.program.display()
        )));
    }
    Ok(())
}

/// Starts it; `None` for one that is left on its own.
pub(crate) fn start(launch: &Launch) -> Result<Option<Box<dyn Running>>, HostError> {
    if !launch.folder.is_dir() {
        return Err(HostError::Failed(format!("there is no folder {} for it to work in", launch.folder.display())));
    }
    is_safe(launch)?;
    let mut command = Command::new(&launch.program);
    command.args(&launch.give).current_dir(&launch.folder);
    if launch.on_its_own {
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        window(&mut command, true);
        return command.spawn().map(|_| None).map_err(|e| failed(launch, &e));
    }
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Python keeps what it says to itself until there is a lot of it, unless it is told not to, and writes it in
    // the letters of an old Windows. To any other program this says nothing.
    command.env("PYTHONUNBUFFERED", "1").env("PYTHONIOENCODING", "utf-8");
    window(&mut command, false);
    let mut child = command.spawn().map_err(|e| failed(launch, &e))?;
    let (say, words) = sync_channel(PIECES);
    let mut open = 0;
    if let Some(out) = child.stdout.take() {
        listen(out, say.clone(), Heard::Said);
        open += 1;
    }
    if let Some(err) = child.stderr.take() {
        listen(err, say, Heard::Trouble);
        open += 1;
    }
    let told = child.stdin.take().map(speak);
    Ok(Some(Box::new(Started { child, words, open, told, gone: None, done: false })))
}

/// No black window for a program that is listened to, and one of its own for one that is not.
#[cfg(windows)]
pub(crate) fn window(command: &mut Command, own: bool) {
    use std::os::windows::process::CommandExt;
    const NEW_CONSOLE: u32 = 0x0000_0010;
    const NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(if own { NEW_CONSOLE } else { NO_WINDOW });
}
#[cfg(not(windows))]
pub(crate) fn window(_: &mut Command, _: bool) {}

/// Reads what comes until there is no more, on a thread of its own; `None` says that this way is closed.
fn listen(mut from: impl Read + Send + 'static, to: SyncSender<Option<Heard>>, what: fn(Vec<u8>) -> Heard) {
    std::thread::spawn(move || {
        let mut piece = vec![0; PIECE];
        loop {
            match from.read(&mut piece) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if to.send(Some(what(piece[..n].to_vec()))).is_err() {
                        return;
                    }
                }
            }
        }
        let _ = to.send(None);
    });
}

/// Writes what it is told, on a thread of its own, until there is nothing more to tell.
fn speak(mut to: impl Write + Send + 'static) -> Sender<String> {
    let (tell, told) = channel::<String>();
    std::thread::spawn(move || {
        for text in told {
            if to.write_all(text.as_bytes()).and_then(|()| to.flush()).is_err() {
                break;
            }
        }
    });
    tell
}

struct Started {
    child: Child,
    words: Receiver<Option<Heard>>,
    /// How many ways of saying something are still open.
    open: usize,
    told: Option<Sender<String>>,
    /// The number it ended with, and when that was seen.
    gone: Option<(Option<i32>, Instant)>,
    /// Its end has been told.
    done: bool,
}

impl Running for Started {
    fn heard(&mut self) -> Vec<Heard> {
        let mut out = Vec::new();
        let mut nothing_left = false;
        while out.len() < AT_ONCE && self.open > 0 {
            match self.words.try_recv() {
                Ok(Some(heard)) => out.push(heard),
                Ok(None) => self.open -= 1,
                Err(TryRecvError::Empty) => {
                    nothing_left = true;
                    break;
                }
                Err(TryRecvError::Disconnected) => self.open = 0,
            }
        }
        if self.gone.is_none()
            && let Ok(Some(status)) = self.child.try_wait()
        {
            self.gone = Some((status.code(), Instant::now()));
        }
        if let Some((number, since)) = self.gone
            && !self.done
            && (self.open == 0 || (nothing_left && since.elapsed() > LAST_WORDS))
        {
            self.done = true;
            out.push(Heard::Ended(number));
        }
        out
    }

    fn tell(&mut self, text: &str) -> Result<(), HostError> {
        let gone = || HostError::Failed("it does not listen any more".into());
        self.told.as_ref().ok_or_else(gone)?.send(text.to_string()).map_err(|_| gone())
    }

    fn no_more(&mut self) {
        self.told = None;
    }

    fn stop(&mut self) {
        self.told = None;
        // One that has ended is left alone: its number may be another program's by now.
        if self.gone.is_some() || !matches!(self.child.try_wait(), Ok(None)) {
            return;
        }
        end_with_all(self.child.id());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Ends the program with this number and those it has started.
#[cfg(windows)]
fn end_with_all(number: u32) {
    let Some(windows) = std::env::var_os("SystemRoot") else { return };
    let mut command = Command::new(Path::new(&windows).join("System32").join("taskkill.exe"));
    command.args(["/T", "/F", "/PID", &number.to_string()]);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    window(&mut command, false);
    let _ = command.status();
}
#[cfg(not(windows))]
fn end_with_all(_: u32) {}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use hs_runtime::host::{Heard, Launch, Running};

    use super::{find, start};

    fn here() -> PathBuf {
        std::env::temp_dir()
    }

    #[test]
    fn nobody_is_asked_on_another_computer_whether_something_is_there() {
        let begun = Instant::now();
        // A name that is reserved for nobody: to look for it would take seconds.
        let there = r"\\nobody.invalid\tools\x.exe";
        assert_eq!(find(there, &here()), Some(PathBuf::from(there)));
        assert_eq!(find(r"\\nobody.invalid\tools\x", &here()), None);
        assert!(crate::look::own_calls(Path::new(r"\\nobody.invalid\x.ahk"), &here()).unwrap_err().to_string().contains("another computer"));
        assert!(begun.elapsed() < Duration::from_millis(200), "{:?}", begun.elapsed());
    }

    fn launch(program: &str, give: &[&str]) -> Launch {
        let program = find(program, &here()).unwrap();
        Launch { program, give: give.iter().map(ToString::to_string).collect(), folder: here(), on_its_own: false }
    }

    /// Listens until `enough` has been heard, or the end; what was said, what went wrong, and the end.
    fn hear(p: &mut dyn Running, enough: &str) -> (String, String, Option<Option<i32>>) {
        let (mut said, mut wrong, mut ended) = (Vec::new(), Vec::new(), None);
        let begun = Instant::now();
        while ended.is_none() && begun.elapsed() < Duration::from_secs(60) {
            for h in p.heard() {
                match h {
                    Heard::Said(b) => said.extend(b),
                    Heard::Trouble(b) => wrong.extend(b),
                    Heard::Ended(n) => ended = Some(n),
                }
            }
            if !enough.is_empty() && String::from_utf8_lossy(&said).contains(enough) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        (String::from_utf8_lossy(&said).into_owned(), String::from_utf8_lossy(&wrong).into_owned(), ended)
    }

    #[test]
    fn programs_are_found_by_name_and_by_path() {
        let cmd = find("cmd", &here()).unwrap();
        assert!(cmd.is_absolute() && cmd.to_string_lossy().to_lowercase().ends_with("cmd.exe"), "{}", cmd.display());
        assert_eq!(find(&cmd.to_string_lossy(), &here()), Some(cmd.clone()));
        assert_eq!(find("no such program at all", &here()), None);
        assert_eq!(find("", &here()), None);
        // A file of a known name in the stack's folder does not take the known one's place; asked for as a path, it is it.
        let dir = here().join(format!("hs-programs-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("tools")).unwrap();
        std::fs::write(dir.join("cmd.exe"), b"not it").unwrap();
        std::fs::write(dir.join("only here.bat"), b"@echo hello\r\n").unwrap();
        std::fs::write(dir.join("tools").join("x.cmd"), b"@echo x\r\n").unwrap();
        assert_eq!(find("cmd", &dir), Some(cmd));
        assert_eq!(find(r".\cmd.exe", &dir), Some(dir.join(r".\cmd.exe")));
        assert_eq!(find("only here", &dir), Some(dir.join("only here.bat")));
        assert_eq!(find(r"tools\x", &dir), Some(dir.join(r"tools\x.cmd")));
        assert_eq!(find("tools", &dir), None, "a folder is no program");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_a_program_says_and_how_it_ends_is_heard() {
        let mut p = start(&launch("cmd", &["/c", "echo hello& echo oh no 1>&2& exit 3"])).unwrap().unwrap();
        let (said, wrong, ended) = hear(p.as_mut(), "");
        assert_eq!((said.trim(), wrong.trim(), ended), ("hello", "oh no", Some(Some(3))));
        assert!(p.heard().is_empty(), "the end is told once");
        assert!(start(&Launch { folder: here().join("not there"), ..launch("cmd", &[]) }).is_err());
    }

    #[test]
    fn what_it_is_given_is_given_as_it_is() {
        let dir = here().join(format!("hs-given-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // `findstr` looks for the very text; a shell would have made something else of it.
        std::fs::write(dir.join("a.txt"), "one & two | %PATH%\r\nother\r\n").unwrap();
        let give = ["/L", "/C:one & two | %PATH%", "a.txt"];
        let mut p = start(&Launch { folder: dir.clone(), ..launch("findstr", &give) }).unwrap().unwrap();
        assert_eq!(hear(p.as_mut(), "").0.trim(), "one & two | %PATH%");
        // Also through a batch file, which does have a shell behind it.
        std::fs::write(dir.join("say.bat"), "@echo off\r\necho [%~1]\r\n").unwrap();
        let say = |what: &str| {
            let l = Launch { program: dir.join("say.bat"), give: vec![what.into()], folder: dir.clone(), on_its_own: false };
            start(&l).map(|p| hear(p.unwrap().as_mut(), "").0.trim().to_string())
        };
        assert_eq!(say("two words").unwrap(), "[two words]");
        assert_eq!(say("100% (all) it's").unwrap(), "[100% (all) it's]");
        for tricky in ["x\" & echo broken out & rem \"", "x & echo out", "x|more", "x>made.txt", "x\r\necho out"] {
            assert!(say(tricky).unwrap_err().to_string().contains("batch file"), "{tricky}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_program_is_told_more_while_it_runs_and_ended_with_what_it_started() {
        let mut p = start(&launch("cmd", &["/q", "/k", "prompt $H"])).unwrap().unwrap();
        p.tell("echo first\n").unwrap();
        assert!(hear(p.as_mut(), "first").0.contains("first"));
        // One that starts another, which would go on for a minute.
        p.tell("ping -n 60 127.0.0.1\n").unwrap();
        assert!(hear(p.as_mut(), "127.0.0.1").0.contains("127.0.0.1"));
        let begun = Instant::now();
        p.stop();
        assert!(begun.elapsed() < Duration::from_secs(40), "that takes a minute by itself");
        assert!(p.tell("echo more\n").is_err());
        assert!(hear(p.as_mut(), "").2.is_some(), "its end is heard, though it was made to end");

        // One that is waited for until there is nothing more to tell.
        let mut p = start(&launch("sort", &[])).unwrap().unwrap();
        p.tell("the second line\nand the first\n").unwrap();
        p.no_more();
        let (said, _, ended) = hear(p.as_mut(), "");
        assert_eq!((said.lines().collect::<Vec<_>>(), ended), (vec!["and the first", "the second line"], Some(Some(0))));
    }

    #[test]
    fn a_talkative_program_waits_until_it_is_listened_to() {
        let mut p = start(&launch("cmd", &["/q", "/c", "for /L %i in (1,1,200000) do @echo line %i"])).unwrap().unwrap();
        let begun = Instant::now();
        let mut first = p.heard();
        while first.is_empty() && begun.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(5));
            first = p.heard();
        }
        assert!(!first.is_empty() && first.len() <= super::AT_ONCE);
        // Nobody listens for a while: what lies ready stays within bounds, and the program is still there.
        std::thread::sleep(Duration::from_millis(300));
        let more: Vec<_> = (0..super::PIECES).flat_map(|_| p.heard()).collect();
        assert!(!more.iter().any(|h| matches!(h, Heard::Ended(_))), "it says 200000 lines, and is not through with them");
        p.stop();
    }

    #[test]
    fn one_with_a_window_of_its_own_is_left_alone() {
        let dir = here().join(format!("hs-own-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let l = Launch { folder: dir.clone(), on_its_own: true, ..launch("cmd", &["/c", "echo x> made.txt"]) };
        assert!(start(&l).unwrap().is_none());
        let begun = Instant::now();
        while !Path::new(&dir).join("made.txt").exists() && begun.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(dir.join("made.txt").exists());
        std::thread::sleep(Duration::from_millis(200));
        let _ = std::fs::remove_dir_all(dir);
    }
}
