//! Which programs a person has allowed a stack to start, kept on their computer.
//!
//! It is said once for each stack, and holds as long as nobody else changes its file: what is kept goes with the
//! very contents the file had when the person last opened or saved it. So a stack somebody sends again, or one a
//! program has written to, asks anew. No command gives or keeps one, so neither a script nor an agent can.

use std::collections::BTreeSet;
use std::path::Path;

/// A place where what was allowed is kept. What is allowed is told by [`hs_doc::Connection::agreed`].
pub trait Grants {
    /// What the stack in the file `path`, as it is now, was allowed.
    fn read(&mut self, path: &Path) -> BTreeSet<String>;
    /// Keeps `allowed` for the file `path` as it is now, in place of what was kept for it. Errors are words for
    /// the person.
    fn keep(&mut self, path: &Path, allowed: &BTreeSet<String>) -> Result<(), String>;
}

/// Nothing is kept: what is allowed lasts as long as the stack is open.
#[derive(Clone, Copy, Debug, Default)]
pub struct Forgetful;

impl Grants for Forgetful {
    fn read(&mut self, _: &Path) -> BTreeSet<String> {
        BTreeSet::new()
    }

    fn keep(&mut self, _: &Path, _: &BTreeSet<String>) -> Result<(), String> {
        Ok(())
    }
}
