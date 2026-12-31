//! `stack-cli`: create, inspect and change `.stack` files, serve them to agents, bundle them into
//! programs, and write the example stacks.

mod computer;
mod design_example;
mod examples;
mod harbour;
#[cfg(test)]
mod signed;
mod web;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use hs_doc::Stack;
use hs_engine::{Session, control};
use hs_format::StackFile;
use hs_runtime::{Host, Permissions};
use serde_json::Value;

#[derive(Parser)]
#[command(name = "stack-cli", version, about = "Create, inspect and build HyperSpace .stack files")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a new stack file with one card.
    New {
        path: PathBuf,
        #[arg(long)]
        name: Option<String>,
        /// The screen it is for, such as "iPhone 17" (`run <stack> screen.list` names them all),
        /// instead of a width and a height.
        #[arg(long, conflicts_with_all = ["width", "height"])]
        screen: Option<String>,
        #[arg(long, default_value_t = 800.0)]
        width: f64,
        #[arg(long, default_value_t = 600.0)]
        height: f64,
    },
    /// Print a stack's summary as JSON.
    Info { path: PathBuf },
    /// Check a stack's structure; exits with 1 when there are problems.
    Validate { path: PathBuf },
    /// Run one engine command on a stack file, e.g. `run app.stack widget.add '{"kind":"button"}' --save`.
    Run {
        path: PathBuf,
        command: String,
        /// JSON object of parameters.
        params: Option<String>,
        /// Write the stack back after the command.
        #[arg(long)]
        save: bool,
    },
    /// Serve the JSON control channel on stdin/stdout (one request per line).
    Control {
        /// Stack to open; a new untitled stack when omitted.
        path: Option<PathBuf>,
    },
    /// Serve MCP on stdin/stdout for AI agents.
    Mcp {
        /// Stack to open; a new untitled stack when omitted.
        path: Option<PathBuf>,
        /// Let the agent look but change nothing (stack.info, stack.get, stack.check, logic.get, ...).
        #[arg(long)]
        read_only: bool,
    },
    /// Bundle a stack with the runtime player as a standalone program (windows), or as one HTML
    /// file that runs in a browser (web).
    Build {
        path: PathBuf,
        #[arg(long, value_enum)]
        target: Target,
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// The player to bundle: for windows the hyperspace-player executable (default: next to
        /// stack-cli); for web the folder `cargo xtask web` writes (default: target/web).
        #[arg(long)]
        player: Option<PathBuf>,
    },
    /// Write one of the example stacks.
    Example {
        #[arg(value_enum)]
        name: examples::Example,
        out: PathBuf,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Target {
    Windows,
    Web,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("stack-cli: {e}");
            ExitCode::FAILURE
        }
    }
}

fn open(path: &Path) -> Result<Session, String> {
    let file = hs_format::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut s = Session::new(file);
    s.path = Some(path.to_path_buf());
    Ok(s)
}

fn open_or_new(path: Option<&Path>) -> Result<Session, String> {
    path.map_or_else(|| Ok(Session::untitled()), open).map(with_its_database)
}

/// A session whose stack may use the database it carries, so that an app that keeps something can be tried from
/// here. Nothing else is allowed: no files, no network, and no sound on somebody's computer while an agent tries things.
fn with_its_database(mut s: Session) -> Session {
    fn host(p: Permissions, base: Option<&Path>, database: Vec<u8>) -> Box<dyn Host + Send> {
        hs_host_desktop::factory(Permissions { files: false, network: false, audio: false, programs: false, look: false, ..p }, base, database)
    }
    s.set_host_factory(host);
    s.painter = Some(hs_ui_egui::snapshot::picture);
    s.reader = Some(read_tables);
    s.pager = Some(hs_ui_egui::printed::page);
    s.binder = Some(hs_pdf::write::binder);
    s
}

/// The sheets of a spreadsheet, or the tables of a PDF.
fn read_tables(bytes: &[u8]) -> Result<Vec<hs_pdf::read::Rows>, String> {
    if hs_pdf::read::is_pdf(bytes) { hs_pdf::read::tables(bytes) } else { hs_sheets::read(bytes) }
}

/// The findings under `key` of a `stack.check` report, a line each.
fn findings(report: &Value, key: &str) -> Vec<String> {
    let list = report[key].as_array().into_iter().flatten();
    list.map(|f| format!("  {}: {}", f["object"].as_str().unwrap_or("?"), f["message"].as_str().unwrap_or(""))).collect()
}

/// The secrets a stack's data sources need, from a `stack.check` report, a line each.
fn secrets(report: &Value) -> Vec<String> {
    let word = |s: &Value, key: &str| s[key].as_str().unwrap_or("?").to_string();
    let list = report["secrets"].as_array().into_iter().flatten();
    list.map(|s| format!("\u{201c}{}\u{201d} for {} (data source \u{201c}{}\u{201d})", word(s, "name"), word(s, "server"), word(s, "source")))
        .collect()
}

fn run(cli: Cli) -> Result<ExitCode, String> {
    match cli.command {
        Command::New { path, name, screen, width, height } => {
            if path.exists() {
                return Err(format!("{} already exists", path.display()));
            }
            let default_name = path.file_stem().map_or_else(|| "Untitled".into(), |s| s.to_string_lossy().into_owned());
            let mut s = Session::new(StackFile::new(Stack::new(name.unwrap_or(default_name))));
            match screen {
                Some(name) => s.execute("stack.screen", &serde_json::json!({"name": name})),
                None => s.execute("stack.set", &serde_json::json!({"width": width, "height": height})),
            }
            .map_err(|e| e.to_string())?;
            hs_format::save(&path, &s.file).map_err(|e| e.to_string())?;
            println!("created {}", path.display());
            Ok(ExitCode::SUCCESS)
        }
        Command::Info { path } => {
            let mut s = open(&path)?;
            let mut info = s.execute("stack.info", &Value::Null).map_err(|e| e.to_string())?;
            info["problems"] = s.stack().problems().iter().map(ToString::to_string).collect();
            info["media"] = s.file.media.keys().cloned().collect();
            info["database"] = Value::Bool(s.file.database.is_some());
            println!("{}", serde_json::to_string_pretty(&info).map_err(|e| e.to_string())?);
            Ok(ExitCode::SUCCESS)
        }
        Command::Validate { path } => {
            let s = open(&path)?;
            let problems = s.stack().problems();
            for p in &problems {
                println!("{}: {p}", path.display());
            }
            if problems.is_empty() {
                println!("{}: ok", path.display());
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::from(1))
            }
        }
        Command::Run { path, command, params, save } => {
            let mut s = with_its_database(open(&path)?);
            let params: Value = match params {
                Some(p) => serde_json::from_str(&p).map_err(|e| format!("params are not JSON: {e}"))?,
                None => Value::Null,
            };
            let result = s.execute_written(&command, &params).map_err(|e| e.to_string())?;
            s.sync_database();
            if save && s.dirty {
                hs_format::save(&path, &s.file).map_err(|e| e.to_string())?;
            }
            println!("{}", serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?);
            Ok(ExitCode::SUCCESS)
        }
        Command::Control { path } => {
            let mut s = open_or_new(path.as_deref())?;
            control::serve(&mut s, std::io::stdin().lock(), std::io::stdout().lock()).map_err(|e| e.to_string())?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Mcp { path, read_only } => {
            let s = open_or_new(path.as_deref())?;
            hs_mcp::serve_stdio(s, read_only).map_err(|e| e.to_string())?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Build { path, target: Target::Windows, out, player } => {
            let s = open(&path)?;
            // What the program will need and what will not work, before anything is written.
            let report = hs_engine::cmd::check::check_stack(&s);
            let (problems, warnings) = (findings(&report, "problems"), findings(&report, "warnings"));
            if !problems.is_empty() {
                return Err(format!("{} has problems; fix them first:\n{}", path.display(), problems.join("\n")));
            }
            let names = |key: &str| report[key].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", ");
            let (asks, uses) = (names("asks"), names("uses"));
            println!("asks the person for: {}", if asks.is_empty() { "nothing beyond its own database and sound" } else { asks.as_str() });
            println!("uses: {}", if uses.is_empty() { "no outside access" } else { uses.as_str() });
            for p in report["programs"].as_array().into_iter().flatten() {
                println!("starts, once each person has allowed it: {} ({})", p["command"].as_str().unwrap_or("?"), p["name"].as_str().unwrap_or("?"));
            }
            for secret in secrets(&report) {
                println!("each person is asked for: {secret}");
            }
            for w in &warnings {
                println!("warning: {}", w.trim_start());
            }
            let player = player.or_else(default_player).ok_or(
                "no hyperspace-player found next to stack-cli; build it (cargo build --profile player -p hyperspace-player) or pass --player",
            )?;
            let exe = std::fs::read(&player).map_err(|e| format!("{}: {e}", player.display()))?;
            let bundled = hs_engine::cmd::release::program(&exe, &s.file).map_err(|e| e.to_string())?;
            let out = out.unwrap_or_else(|| path.with_extension("exe"));
            std::fs::write(&out, &bundled).map_err(|e| format!("{}: {e}", out.display()))?;
            println!("built {} ({} KB: the player and the stack)", out.display(), bundled.len() / 1024);
            Ok(ExitCode::SUCCESS)
        }
        Command::Build { path, target: Target::Web, out, player } => {
            let s = open(&path)?;
            let report = hs_engine::cmd::check::check_stack(&s);
            let secrets = secrets(&report);
            if !secrets.is_empty() {
                return Err(format!(
                    "a web page cannot keep a secret, and {} needs:\n  {}\nBuild it with --target windows, or take the sign-in out of its data sources",
                    path.display(),
                    secrets.join("\n  ")
                ));
            }
            for w in findings(&report, "warnings") {
                println!("warning: {}", w.trim_start());
            }
            if s.stack().works_with_computer {
                println!("warning: a web page starts no programs and uses no files: what needs them will be refused");
            }
            let uses: Vec<String> = report["uses"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
            if !uses.is_empty() {
                println!("warning: in a browser the stack has no {}: what needs it will be refused", uses.join(", "));
            }
            let dir = player.or_else(default_web_player).ok_or("no web player found; build it with `cargo xtask web` or pass --player <folder>")?;
            let js = std::fs::read_to_string(dir.join("hyperspace_web.js")).map_err(|e| format!("{}: {e}", dir.display()))?;
            let wasm = std::fs::read(dir.join("hyperspace_web_bg.wasm")).map_err(|e| format!("{}: {e}", dir.display()))?;
            let stack = hs_format::write(&hs_engine::cmd::release::for_release(&s.file)).map_err(|e| e.to_string())?;
            let html = web::page(&s.stack().name, &js, &wasm, &stack);
            let out = out.unwrap_or_else(|| path.with_extension("html"));
            std::fs::write(&out, &html).map_err(|e| format!("{}: {e}", out.display()))?;
            println!(
                "built {} ({} KB: the player and a {} KB stack; open it in a browser)",
                out.display(),
                html.len() / 1024,
                stack.len().div_ceil(1024)
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Example { name, out } => {
            if out.exists() {
                return Err(format!("{} already exists", out.display()));
            }
            let file = examples::build(name).map_err(|e| e.to_string())?;
            // Its name says which kind of stack it is.
            let out = hs_format::rightly_named(&out, &file.stack);
            if out.exists() {
                return Err(format!("{} already exists", out.display()));
            }
            hs_format::save(&out, &file).map_err(|e| e.to_string())?;
            println!("wrote {}", out.display());
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// The web player `cargo xtask web` writes: `target/web`, next to the folder stack-cli is in.
fn default_web_player() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.parent()?.join("web");
    dir.join("hyperspace_web_bg.wasm").exists().then_some(dir)
}

/// `hyperspace-player` next to this program.
fn default_player() -> Option<PathBuf> {
    let name = if cfg!(windows) { "hyperspace-player.exe" } else { "hyperspace-player" };
    let p = std::env::current_exe().ok()?.with_file_name(name);
    p.exists().then_some(p)
}
