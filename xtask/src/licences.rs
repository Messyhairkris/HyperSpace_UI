//! `cargo xtask licences`: the parts by others that HyperSpace's programs are built from, with their licences.
//! It goes along with every program that is given away, as those licences ask.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const PROGRAMS: &[&str] = &["hyperspace-desktop", "hyperspace-player", "stack-cli"];

/// How the files with a licence in them begin.
const NAMES: &[&str] = &["LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"];

const TOP: &str = "HyperSpace is under the MIT licence: see LICENSE. It is built from the parts below, which others made.\n\
    HyperSpace changes none of them, and their source code is at the addresses given. A part that comes without a\n\
    licence text of its own is marked *; where it gives a choice it is used under the Apache License 2.0, which is further down. The Mozilla\n\
    Public License 2.0 is at https://mozilla.org/MPL/2.0/.\n\n";

/// The list as text.
pub fn licences() -> Result<String, String> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"])
        .output()
        .map_err(|e| format!("cannot run cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    let meta: Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata output: {e}"))?;
    let root = Path::new(meta["workspace_root"].as_str().unwrap_or_default());
    let used = used(&meta);

    let mut list = String::from(TOP);
    // Each text once, with the parts that have it.
    let mut texts: BTreeMap<String, (String, BTreeSet<String>)> = BTreeMap::new();
    for part in items(&meta["packages"]).filter(|p| used.contains(text(&p["id"]))) {
        let folder = Path::new(text(&part["manifest_path"])).parent().unwrap_or(root);
        if folder.starts_with(root) {
            continue;
        }
        let name = format!("{} {}", text(&part["name"]), text(&part["version"]));
        let files = files(folder, part["source"].is_null());
        let mark = if files.is_empty() { " *" } else { "" };
        let _ = writeln!(list, "{name}{mark}\n    {}\n    {}", part["license"].as_str().unwrap_or("see its own text"), address(part));
        for file in files {
            let words = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let words = String::from_utf8_lossy(&words).replace('\r', "");
            let same = words.split_whitespace().collect::<Vec<_>>().join(" ");
            texts.entry(same).or_insert_with(|| (words, BTreeSet::new())).1.insert(name.clone());
        }
    }
    for (words, parts) in texts.values() {
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        let _ = write!(list, "\n{}\n{}\n\n{}\n", "=".repeat(100), parts.join(", "), words.trim_end());
    }
    Ok(list)
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// The ids of everything the programs are built from, but for what only helps to build or to test them.
fn used(meta: &Value) -> BTreeSet<&str> {
    let nodes: BTreeMap<&str, &Value> = items(&meta["resolve"]["nodes"]).map(|n| (text(&n["id"]), n)).collect();
    let mut next: Vec<&str> = items(&meta["packages"]).filter(|p| PROGRAMS.contains(&text(&p["name"]))).map(|p| text(&p["id"])).collect();
    let mut used = BTreeSet::new();
    while let Some(id) = next.pop() {
        if used.insert(id) {
            let needs = nodes.get(id).into_iter().flat_map(|n| items(&n["deps"]));
            next.extend(needs.filter(|d| items(&d["dep_kinds"]).any(|k| k["kind"].is_null())).map(|d| text(&d["pkg"])));
        }
    }
    used
}

/// Where a part's source code is.
fn address(part: &Value) -> String {
    if part["source"].is_null() {
        format!("{}, from the copy in https://github.com/storytold/craft-libs", text(&part["repository"]))
    } else {
        format!("https://crates.io/crates/{}/{}", text(&part["name"]), text(&part["version"]))
    }
}

/// The files with a part's licences: in its folder, beside its fonts and what else it carries, or, for a part of a
/// larger project that is `beside` this one, at the top of that project.
fn files(folder: &Path, beside: bool) -> Vec<PathBuf> {
    let within = |dir: &Path, any_text: bool| -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.path())
            .filter(|f| {
                let name = f.file_name().unwrap_or_default().to_string_lossy().to_uppercase();
                f.is_file() && (NAMES.iter().any(|n| name.starts_with(n)) || (any_text && name.ends_with(".TXT")))
            })
            .collect();
        found.sort();
        found
    };
    let mut found = within(folder, false);
    found.extend(within(&folder.join("fonts"), true));
    let carried: Vec<PathBuf> = ["assets", "icc"].iter().flat_map(|dir| within(&folder.join(dir), true)).collect();
    let above = folder.ancestors().skip(1).take(2).map(|dir| within(dir, false)).find(|f| !f.is_empty());
    let mut found = if found.is_empty() && beside { above.unwrap_or_default() } else { found };
    found.extend(carried.into_iter().filter(|f| f.to_string_lossy().to_uppercase().contains("LICEN")));
    found
}
