//! A kept version of a stack: a `.stack` file like any other, with one entry more.
//!
//! `version.json`, stored second, right after `mimetype`, says which version it is: its number,
//! name and note, and when it was kept. Reading the stack ignores it, so a version opens in any
//! HyperSpace, and a copy saved from one is an ordinary stack again. Because it comes first and is
//! not compressed, a list of versions reads only the start of each file, however much media it has.

use std::io::{Cursor, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{FormatError, StackFile};

/// What a version says of itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    /// 1 for the first version kept of a stack.
    pub number: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// When it was kept, in seconds since 1970.
    pub at: f64,
    /// How many cards it has, for a list.
    #[serde(default)]
    pub cards: usize,
}

/// The entry it is in.
pub(crate) const ENTRY: &str = "version.json";
/// As much of a file as can hold the first two entries.
const START: u64 = 64 << 10;

/// The bytes of `file` as the version `info`.
pub fn write_version(file: &StackFile, info: &VersionInfo) -> Result<Vec<u8>, FormatError> {
    crate::write_with(file, Some(&serde_json::to_vec(info)?))
}

/// What the file at `path` says of itself, when it is a kept version.
pub fn version_info(path: &Path) -> Option<VersionInfo> {
    let mut start = Vec::new();
    std::fs::File::open(path).ok()?.take(START).read_to_end(&mut start).ok()?;
    info_in(&start)
}

fn info_in(start: &[u8]) -> Option<VersionInfo> {
    let mut reader = Cursor::new(start);
    for name in ["mimetype", ENTRY] {
        let mut entry = zip::read::read_zipfile_from_stream(&mut reader).ok()??;
        if entry.name().ok()? != name || entry.size() > START {
            return None;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).ok()?;
        if name == ENTRY {
            return serde_json::from_slice(&bytes).ok();
        }
        if bytes != crate::MIMETYPE.as_bytes() {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use hs_doc::Stack;

    use super::{VersionInfo, info_in, write_version};
    use crate::{StackFile, read, write};

    #[test]
    fn a_version_is_a_stack_that_says_which_version_it_is() {
        let mut file = StackFile::new(Stack::new("Weather"));
        file.media.insert("a.png".into(), vec![7; 200_000]);
        let info = VersionInfo { number: 3, name: "Før \"redesign\"".into(), note: "two\nlines".into(), at: 1_766_000_000.5, cards: 1 };
        let bytes = write_version(&file, &info).unwrap();
        // Its start is enough to know it, and it opens as the stack it is.
        assert_eq!(info_in(&bytes[..4096]).as_ref(), Some(&info));
        assert_eq!(read(&bytes).unwrap(), file);
        // Saved again it is an ordinary stack, as any other file is.
        let plain = write(&read(&bytes).unwrap()).unwrap();
        assert_eq!(info_in(&plain), None);
        assert_eq!(info_in(b"PK\x03\x04 nonsense"), None);
        assert_eq!(info_in(b""), None);
    }
}
