//! Where a library's file is, as a stack writes it down: from the stack's own folder when that
//! leads there, so the two can be moved or given away together; from the person's folder (`~/`)
//! otherwise, so a stack that goes to somebody else does not tell them its maker's name.

use std::path::{Component, Path, PathBuf};

/// The person's own folder.
pub fn home() -> Option<PathBuf> {
    let of = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    of("USERPROFILE").or_else(|| of("HOME"))
}

fn same(a: Component, b: Component) -> bool {
    if cfg!(windows) { a.as_os_str().eq_ignore_ascii_case(b.as_os_str()) } else { a == b }
}

/// How many parts `path` and `dir` begin with in common.
fn shared(path: &Path, dir: &Path) -> usize {
    path.components().zip(dir.components()).take_while(|(a, b)| same(*a, *b)).count()
}

fn inside(path: &Path, dir: &Path) -> bool {
    shared(path, dir) == dir.components().count()
}

/// The parts of `path` after the first `n`, with `/` between them.
fn rest(path: &Path, n: usize) -> Vec<String> {
    path.components().skip(n).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect()
}

/// The file `library` as a stack in the folder `dir` (`None` before it is saved) writes it down.
pub fn written(library: &Path, dir: Option<&Path>, home: Option<&Path>) -> String {
    let full = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let library = full(library);
    let at_home = |p: &Path| home.is_some_and(|h| inside(p, h));
    if let Some(dir) = dir.map(full) {
        let n = shared(&library, &dir);
        // On the same drive, and not down into the person's folder from outside it.
        let root = dir.components().take_while(|c| !matches!(c, Component::Normal(_))).count();
        if n >= root.max(1) && (at_home(&dir) || !at_home(&library)) {
            let up = dir.components().count() - n;
            return std::iter::repeat_n("..".to_string(), up).chain(rest(&library, n)).collect::<Vec<_>>().join("/");
        }
    }
    match home.filter(|_| at_home(&library)) {
        Some(home) => format!("~/{}", rest(&library, home.components().count()).join("/")),
        None => library.display().to_string().replace('\\', "/"),
    }
}

/// The file a stack in the folder `dir` means by `file`, whether or not it is there; `None` when
/// that depends on a folder nobody knows.
pub fn found(file: &str, dir: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    if file.is_empty() {
        return None;
    }
    if let Some(rest) = file.strip_prefix("~/") {
        return std::path::absolute(home?.join(rest)).ok();
    }
    let path = Path::new(file);
    if path.is_absolute() {
        return std::path::absolute(path).ok();
    }
    let mut full = std::path::absolute(dir?).ok()?;
    for part in path.components() {
        match part {
            Component::ParentDir => {
                full.pop();
            }
            Component::Normal(name) => full.push(name),
            _ => {}
        }
    }
    Some(full)
}

#[cfg(all(test, windows))]
mod tests {
    use std::path::Path;

    use super::{found, written};

    #[test]
    fn a_library_is_found_again_without_naming_its_owner() {
        let home = Some(Path::new(r"C:\Users\Ada"));
        // Each row: the library, the stack's folder, how it is written.
        let rows = [
            (r"C:\Users\Ada\Stacks\kit.stack", Some(r"C:\Users\Ada\Stacks"), "kit.stack"),
            (r"C:\Users\Ada\Kits\kit.stack", Some(r"c:\users\ada\Stacks\weather"), "../../Kits/kit.stack"),
            (r"E:\Kits\my kit.stack", Some(r"E:\Work\app"), "../../Kits/my kit.stack"),
            (r"E:\Kits\kit.stack", Some(r"C:\Users\Ada\Stacks"), "E:/Kits/kit.stack"),
            (r"C:\Users\Ada\Kits\kit.stack", Some(r"E:\Work"), "~/Kits/kit.stack"),
            (r"C:\Users\Ada\Kits\kit.stack", Some(r"C:\Work"), "~/Kits/kit.stack"),
            (r"C:\Kits\kit.stack", Some(r"C:\Users\Ada"), "../../Kits/kit.stack"),
            (r"C:\Users\Ada\kit.stack", None, "~/kit.stack"),
            (r"E:\kit.stack", None, "E:/kit.stack"),
        ];
        for (library, dir, expected) in rows {
            let dir = dir.map(Path::new);
            let file = written(Path::new(library), dir, home);
            assert_eq!(file, expected, "{library} from {dir:?}");
            let back = found(&file, dir, home).unwrap();
            assert!(back.as_os_str().eq_ignore_ascii_case(library), "{} is not {library}", back.display());
        }
        assert_eq!(found("kit.stack", None, home), None);
        assert_eq!(found("~/kit.stack", None, None), None);
        assert_eq!(found("", Some(Path::new(r"E:\")), home), None);
    }
}
