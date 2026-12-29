//! A picture a paste brought into another project (#4367), waiting for its
//! read: plain state, UI-free (ADR-0006). The reads run in
//! `app::images::paste_pictures`.

use std::path::{Path, PathBuf};

/// A picture a paste brought onto `sheet`, whose file the project at `root`
/// may lack: read off the UI thread before anything is owed.
#[derive(Debug, Clone)]
pub struct PastedPicture {
    pub sheet: PathBuf,
    pub root: PathBuf,
    pub file: String,
    pub hash: String,
    /// Where the picture is still to be read from, as `(project folder,
    /// sheet)`, in order: the target's own folder first, then the open
    /// sheets of other projects whose bodies hold it.
    pub sources: Vec<(PathBuf, PathBuf)>,
    /// Its read is running.
    pub started: bool,
}

impl PastedPicture {
    /// Whether this is the read of `file` with `hash` owed to `root`.
    pub(crate) fn owes(&self, root: &Path, file: &str, hash: &str) -> bool {
        self.root == root && self.file == file && self.hash == hash
    }
}
