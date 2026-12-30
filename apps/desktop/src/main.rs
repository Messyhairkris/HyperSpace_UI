//! HyperSpace desktop: `hyperspace [file.stack]`, or `hyperspace --photos plan.json` to take
//! the screenshots a photo plan asks for and close (see `hs_ui_egui::photos`).
#![cfg_attr(any(not(debug_assertions), feature = "windowed"), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;

use hs_engine::Session;

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if args.first().is_some_and(|a| a.as_os_str() == "--photos") {
        let Some(plan_path) = args.get(1) else {
            eprintln!("hyperspace: --photos needs a plan file");
            return ExitCode::FAILURE;
        };
        return match hs_ui_egui::photos::Plan::load(plan_path) {
            Ok((plan, base)) => {
                let mut session = Session::untitled();
                session.set_host_factory(hs_host_desktop::factory);
                finish(hs_ui_egui::run_photos(session, plan, base))
            }
            Err(e) => {
                eprintln!("hyperspace: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let session = match args.first() {
        Some(path) => {
            let mut s = Session::untitled();
            if let Err(e) = s.execute("file.open", &serde_json::json!({"path": path})) {
                eprintln!("hyperspace: cannot open {}: {e}", path.display());
                return ExitCode::FAILURE;
            }
            s
        }
        None => Session::untitled(),
    };
    let mut session = session;
    session.set_host_factory(hs_host_desktop::factory);
    session.set_secret_store(hs_host_desktop::secret_store());
    session.set_grants(hs_host_desktop::grant_store());
    session.reader = Some(read_tables);
    session.pager = Some(hs_ui_egui::printed::page);
    session.binder = Some(hs_pdf::write::binder);
    finish(hs_ui_egui::run(session))
}

/// The sheets of a spreadsheet, or the tables of a PDF.
fn read_tables(bytes: &[u8]) -> Result<Vec<hs_pdf::read::Rows>, String> {
    if hs_pdf::read::is_pdf(bytes) { hs_pdf::read::tables(bytes) } else { hs_sheets::read(bytes) }
}

fn finish<E: std::fmt::Display>(r: Result<(), E>) -> ExitCode {
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hyperspace: {e}");
            ExitCode::FAILURE
        }
    }
}
