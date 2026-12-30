//! Open and save dialogs. On the desktop they are the system's (rfd); in a browser, where the
//! web player runs, there are none yet, so asking returns nothing.

use std::path::PathBuf;

/// A file the person picks to open, or `None`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn pick(title: &str, filter: &str, extensions: &[&str]) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).add_filter(filter, extensions).pick_file()
}

/// Where the person chooses to save, or `None`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save(title: &str, filter: &str, extensions: &[&str], name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).add_filter(filter, extensions).set_file_name(name).save_file()
}

/// A folder the person picks, or `None`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn folder(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn folder(_title: &str) -> Option<PathBuf> {
    None
}

/// Media files to import (sounds, pictures, archives, anything), or none.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn pick_many(title: &str) -> Option<Vec<PathBuf>> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Sounds", &["wav", "ogg", "oga", "flac", "mp3"])
        .add_filter("Pictures", &["png", "jpg", "jpeg", "gif", "bmp", "webp", "svg"])
        .add_filter("Archives", &["zip"])
        .add_filter("Any file", &["*"])
        .pick_files()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn pick_many(_title: &str) -> Option<Vec<PathBuf>> {
    None
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn pick(_title: &str, _filter: &str, _extensions: &[&str]) -> Option<PathBuf> {
    None
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn save(_title: &str, _filter: &str, _extensions: &[&str], _name: &str) -> Option<PathBuf> {
    None
}
