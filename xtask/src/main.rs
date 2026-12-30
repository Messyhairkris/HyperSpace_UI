//! Repository tasks. `cargo xtask layers` enforces the crate layering in docs/ARCHITECTURE.md, and that GitHub's
//! build fetches every part of craft-libs that is used;
//! `cargo xtask web` builds the web player into target/web for `stack-cli build --target web`;
//! `cargo xtask licences <file>` writes whose parts are in the programs.

mod licences;

use std::process::{Command, ExitCode};

use serde_json::Value;

/// Each workspace crate's layer. Apps sit above every layer.
const LAYERS: &[(&str, u8)] = &[
    ("hs-geom", 0),
    ("hs-doc", 1),
    ("hs-layout", 2),
    ("hs-render", 3),
    ("hs-format", 3),
    ("hs-sheets", 3),
    ("hs-pdf", 3),
    ("hs-runtime", 4),
    ("hs-engine", 5),
    ("hs-ui-egui", 6),
    ("hs-mcp", 6),
    ("hs-sync", 6),
    ("hs-host-desktop", 6),
    ("hyperspace-desktop", 7),
    ("hyperspace-player", 7),
    ("hyperspace-web", 7),
    ("stack-cli", 7),
    ("xtask", 7),
];

/// Crates that tie a crate to a desktop windowing stack: only L6 and the apps may use them.
const DESKTOP_ONLY: &[&str] = &["egui", "eframe", "egui-winit", "egui_glow", "winit", "glow", "glutin", "rfd", "wgpu"];

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("layers") => match layers() {
            Ok(()) => {
                println!("layers: ok");
                ExitCode::SUCCESS
            }
            Err(problems) => {
                for p in problems {
                    eprintln!("layers: {p}");
                }
                ExitCode::FAILURE
            }
        },
        Some("web") => match web() {
            Ok(dir) => {
                println!("web player: {dir}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("web: {e}");
                ExitCode::FAILURE
            }
        },
        Some("licences") => match licences::licences().and_then(|list| {
            let file = std::env::args().nth(2).unwrap_or_else(|| "target/THIRD-PARTY.txt".into());
            std::fs::write(&file, list).map(|()| file.clone()).map_err(|e| format!("{file}: {e}"))
        }) {
            Ok(file) => {
                println!("licences: {file}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("licences: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: cargo xtask layers | web | licences [file]");
            ExitCode::from(2)
        }
    }
}

/// Builds hyperspace-web for WebAssembly (release) and makes its JavaScript with wasm-bindgen,
/// whose version must equal the wasm-bindgen crate's (`cargo install wasm-bindgen-cli --version
/// 0.2.130`). Returns the folder written.
fn web() -> Result<String, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let built = Command::new(&cargo)
        .args(["build", "-p", "hyperspace-web", "--target", "wasm32-unknown-unknown", "--release"])
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if !built.success() {
        return Err("the WebAssembly build failed".into());
    }
    let target = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".into());
    let wasm = format!("{target}/wasm32-unknown-unknown/release/hyperspace_web.wasm");
    let out = format!("{target}/web");
    let bound = Command::new("wasm-bindgen")
        .args(["--target", "web", "--no-typescript", "--out-dir", &out, &wasm])
        .status()
        .map_err(|e| format!("wasm-bindgen (cargo install wasm-bindgen-cli --version 0.2.130): {e}"))?;
    if !bound.success() {
        return Err("wasm-bindgen failed".into());
    }
    Ok(out)
}

fn layer(name: &str) -> Option<u8> {
    LAYERS.iter().find(|(n, _)| *n == name).map(|(_, l)| *l)
}

fn layers() -> Result<(), Vec<String>> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .map_err(|e| vec![format!("cannot run cargo metadata: {e}")])?;
    if !out.status.success() {
        return Err(vec![String::from_utf8_lossy(&out.stderr).into_owned()]);
    }
    let meta: Value = serde_json::from_slice(&out.stdout).map_err(|e| vec![format!("cargo metadata output: {e}")])?;
    let mut problems = Vec::new();
    for pkg in meta["packages"].as_array().into_iter().flatten() {
        let name = pkg["name"].as_str().unwrap_or_default();
        let Some(own) = layer(name) else {
            problems.push(format!("{name} has no layer in xtask's LAYERS table"));
            continue;
        };
        for dep in pkg["dependencies"].as_array().into_iter().flatten() {
            if dep["kind"].as_str() == Some("dev") {
                continue;
            }
            let dep_name = dep["name"].as_str().unwrap_or_default();
            if let Some(theirs) = layer(dep_name)
                && theirs > own
            {
                problems.push(format!("{name} (L{own}) depends on {dep_name} (L{theirs}), a higher layer"));
            }
            if own < 6 && DESKTOP_ONLY.contains(&dep_name) {
                problems.push(format!("{name} (L{own}) depends on {dep_name}; only L6 crates and apps may"));
            }
        }
    }
    match all_packages().and_then(|all| std::fs::read_to_string(READY).map(|r| not_fetched(&all, &r)).map_err(|e| format!("{READY}: {e}"))) {
        Ok(missing) => problems.extend(missing.into_iter().map(|part| format!("{part} of craft-libs is used, and not in the list in {READY}"))),
        Err(e) => problems.push(e),
    }
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

/// Where GitHub's build is told which parts of craft-libs to fetch.
const READY: &str = ".github/actions/ready/action.yml";

/// What the programs are built from, by others too.
fn all_packages() -> Result<Value, String> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"])
        .output()
        .map_err(|e| format!("cannot run cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata output: {e}"))
}

/// The parts of craft-libs that are used and that the list in `ready` does not have.
fn not_fetched(all: &Value, ready: &str) -> Vec<String> {
    let folders = all["packages"].as_array().into_iter().flatten().filter_map(|p| p["manifest_path"].as_str()).filter_map(|path| {
        let path = path.replace('\\', "/");
        Some(path.split_once("/craft-libs/")?.1.strip_suffix("/Cargo.toml")?.to_string())
    });
    folders.filter(|folder| !ready.lines().any(|l| l.trim() == folder)).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_part_that_is_not_fetched_is_named() {
        let all = serde_json::json!({"packages": [
            {"manifest_path": "C:\\code\\craft-libs\\crates\\geom\\Cargo.toml"},
            {"manifest_path": "/code/craft-libs/crates/xls/Cargo.toml"},
            {"manifest_path": "/code/hyperspace/crates/doc/Cargo.toml"},
        ]});
        assert_eq!(super::not_fetched(&all, "parts: |\n    crates/geom\n    crates/xlsx\n"), ["crates/xls"]);
    }
}
