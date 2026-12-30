//! L3: PDFs, out and in. [`write`] makes one of cards; [`read`] finds the tables in one.
//!
//! Both stand on Krilla and Hayro as the Craft libraries keep them (`craft-pdf`), the same that PdfCraft is made of. A
//! finished app does neither, so this is linked into the editor and `stack-cli`, not into the players
//! (`hs_engine::Session::binder`, `Session::reader`).

pub mod read;
pub mod tables;
pub mod write;
