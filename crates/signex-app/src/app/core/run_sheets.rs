//! A headless run's folders and the open sheets judged inside them: the
//! verdicts `DocumentState` keeps (its writers are in
//! `app/state/run_sheets.rs`). Rules: `docs/CLI.md`, "Only this run's
//! folders are shown".

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::run_folders::RunFolders;

/// A headless run's folders and the open sheets judged inside them.
#[derive(Debug, Default)]
pub(crate) struct RunSheets {
    folders: Option<RunFolders>,
    /// The open sheets judged inside the folders.
    inside: HashSet<PathBuf>,
}

impl RunSheets {
    /// The run's `folders` with the open sheets already judged `inside`.
    pub(crate) fn new(folders: RunFolders, inside: HashSet<PathBuf>) -> Self {
        Self {
            folders: Some(folders),
            inside,
        }
    }

    /// Whether the command client may take the open sheet at `path` from
    /// memory: always without run folders; with them only a sheet judged
    /// inside them.
    pub(crate) fn reads(&self, path: &Path) -> bool {
        self.folders.is_none() || self.inside.contains(path)
    }

    /// Keep a worker's verdict on the sheet at `path`: inside only when the
    /// run has folders and the verdict says so; otherwise unjudged.
    pub(crate) fn record(&mut self, path: &Path, inside: Option<bool>) {
        if inside == Some(true) && self.folders.is_some() {
            self.inside.insert(path.to_path_buf());
        } else {
            self.inside.remove(path);
        }
    }

    /// The sheet at `path` was closed or moved away: its verdict goes.
    pub(crate) fn forget(&mut self, path: &Path) {
        self.inside.remove(path);
    }
}
