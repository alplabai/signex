//! What a headless run's command client may read of the open libraries:
//! each library's file is judged against the run's folders off the UI
//! thread, once for every open or preparing library when the folders are
//! set and by the worker that prepares a later mount, and a request reads
//! the verdict without touching the disk. A library with no verdict (opened
//! by a synchronous path, or renamed since) counts as outside. Rules:
//! `docs/CLI.md`, "Only this run's folders are shown".

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::LibraryState;
use crate::app::agent::RunFolders;

/// A headless run's folders and the open libraries judged inside them.
#[derive(Debug, Default)]
pub(crate) struct RunScope {
    folders: Option<RunFolders>,
    /// The `.snxlib` files judged inside the folders.
    held: HashSet<PathBuf>,
}

impl RunScope {
    /// The run's folders; `None` in the window and in an attached run.
    pub(crate) fn folders(&self) -> Option<&RunFolders> {
        self.folders.as_ref()
    }
}

impl LibraryState {
    /// Keep a headless run's command client to `folders`: every open
    /// library, and every one still being prepared, is judged now, as the
    /// run starts; one mounted later gets its preparing worker's verdict.
    pub(crate) fn limit_to_run_folders(&mut self, folders: RunFolders) {
        let open = self.open_libraries.iter().map(|library| &library.root);
        let held = (open.chain(self.pending_mounts.keys()))
            .filter(|root| folders.holds(root))
            .cloned()
            .collect();
        self.run_scope = RunScope {
            folders: Some(folders),
            held,
        };
    }

    /// Keep the verdict the preparing worker reached on the library just
    /// mounted at `root` (`Some(inside)`). `None`, a mount prepared before
    /// the run's folders were set, keeps the verdict the run's start gave
    /// it; a library never judged counts as outside. Reads no disk.
    pub(crate) fn record_run_root(&mut self, root: &Path, inside: Option<bool>) {
        match inside {
            Some(true) if self.run_scope.folders.is_some() => {
                self.run_scope.held.insert(root.to_path_buf());
            }
            Some(_) => {
                self.run_scope.held.remove(root);
            }
            None => {}
        }
    }

    /// Drop the verdict on `root`: a library renamed or moved away from it,
    /// or opened there by a synchronous path, stays unjudged, so outside,
    /// until it is mounted afresh. Reads no disk.
    pub(crate) fn forget_run_root(&mut self, root: &Path) {
        self.run_scope.held.remove(root);
    }

    /// Whether the command client may read the library at `root`: always
    /// without run folders; with them the bundled stock library, or one
    /// judged inside them.
    pub(crate) fn run_reads_root(&self, root: &Path) -> bool {
        self.run_scope.folders.is_none()
            || self.is_stock_mount(root)
            || self.run_scope.held.contains(root)
    }
}
