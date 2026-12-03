//! Off-thread library refresh (#1374).
//!
//! `LibraryState::refresh_components` re-reads a library's tables, prices
//! and primitive listings through its adapter — disk IO that must not run
//! inside `update`. [`refresh_task`] runs the same read on the blocking
//! pool and reports back as
//! [`LibraryMessage::RefreshFinished`](super::LibraryMessage::RefreshFinished);
//! `LibraryState::finish_refresh` drops the result when a newer refresh
//! superseded it or the library was closed.
//!
//! The payload is not `Clone` (`LibraryError` is not), so it travels in a
//! one-shot [`RefreshSnapshotCell`], the same shape as
//! [`PreparedMountCell`](super::mount::PreparedMountCell).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use signex_library::{DiskStamp, LibraryError, RowId};

use super::state::{LibrarySnapshot, LibraryState};

/// What the completion handler does besides applying the snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshFollowUp {
    /// Nothing more.
    Nothing,
    /// Reload the clean Component Preview editors of these rows from the
    /// library, now that the caches hold the saved revision.
    CleanEditors(Vec<RowId>),
    /// The refresh answers an external edit seen by the poll.
    ExternalEdit {
        /// The file stamp the poll saw.
        stamp: DiskStamp,
        /// The change is the app's own class write, so reloading is quiet.
        own_edit: bool,
    },
    /// A Refresh All Pricing walk finished writing prices.
    PricingSaved,
    /// Scroll the browser to its selected row, which the refresh just
    /// brought into the cache (a freshly added row).
    RevealSelected,
    /// A History restore rewrote the library's files; the read went through
    /// a freshly opened adapter, so the mounted one's git caches are not
    /// consulted.
    HistoryRestored,
}

/// Prefix of the error a [`RefreshSource::Reopened`] refresh reports when the
/// library could not be reopened, as opposed to read; the completion handler
/// words the two differently.
pub(crate) const REOPEN_FAILED: &str = "could not reopen the library: ";

/// Which adapter a refresh reads through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshSource {
    /// The adapter mounted for the library: what a synchronous refresh sees.
    Mounted,
    /// A new adapter opened on the worker: a `LocalGitAdapter`, or the
    /// library server's through `open_for_read`. After a History restore the
    /// mounted adapter's git2 caches describe the old files.
    Reopened,
}

/// One-shot carrier for a read snapshot across the `Task::perform`
/// boundary. `take` yields the payload once; a later clone sees `None`.
#[derive(Clone)]
pub struct RefreshSnapshotCell(Arc<Mutex<Option<Result<LibrarySnapshot, LibraryError>>>>);

impl RefreshSnapshotCell {
    pub(crate) fn new(result: Result<LibrarySnapshot, LibraryError>) -> Self {
        Self(Arc::new(Mutex::new(Some(result))))
    }

    /// Take the payload; `None` on a second read.
    pub fn take(&self) -> Option<Result<LibrarySnapshot, LibraryError>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }
}

impl std::fmt::Debug for RefreshSnapshotCell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RefreshSnapshotCell(..)")
    }
}

/// Read the library at `path` through a freshly opened adapter: a library
/// server's through `open_for_read`, a local library's through a new
/// `LocalGitAdapter`. Blocking.
fn reopen_snapshot(path: &Path) -> Result<LibrarySnapshot, LibraryError> {
    let reopen_failed = |e: LibraryError| LibraryError::Backend(format!("{REOPEN_FAILED}{e}"));
    let database = super::database_mounts::with_production_env(|env| {
        super::database_mounts::reopen_database_for_read(path, env)
    });
    match database {
        Some(opened) => opened
            .map_err(reopen_failed)
            .and_then(|adapter| LibrarySnapshot::read(adapter.as_ref(), path)),
        None => signex_library::LocalGitAdapter::open(path)
            .map_err(reopen_failed)
            .and_then(|adapter| LibrarySnapshot::read(&adapter, path)),
    }
}

/// Refresh the library at `root` off the UI thread. A library that is not
/// mounted logs a warning and yields no task.
pub fn refresh_task(
    state: &mut LibraryState,
    root: &Path,
    follow_up: RefreshFollowUp,
) -> iced::Task<crate::app::Message> {
    refresh_task_from(state, root, follow_up, RefreshSource::Mounted)
}

/// [`refresh_task`] reading through `source`.
pub fn refresh_task_from(
    state: &mut LibraryState,
    root: &Path,
    follow_up: RefreshFollowUp,
    source: RefreshSource,
) -> iced::Task<crate::app::Message> {
    let start = match state.begin_refresh(root, follow_up) {
        Ok(start) => start,
        Err(error) => {
            crate::diagnostics::log_warning(format!(
                "[library] refresh of {} not started ({error}); its cache may be stale",
                root.display()
            ));
            return iced::Task::none();
        }
    };
    let path: PathBuf = root.to_path_buf();
    let read_path = path.clone();
    let generation = start.generation;
    // Behind every write of this library started so far, so the read sees
    // them all and never a file half-way through a rewrite (#893).
    let turn = state.writes.read_turn(root);
    iced::Task::perform(
        async move {
            let result = tokio::task::spawn_blocking(move || {
                turn.wait();
                match source {
                    RefreshSource::Mounted => {
                        LibrarySnapshot::read(start.adapter.as_ref(), &read_path)
                    }
                    RefreshSource::Reopened => reopen_snapshot(&read_path),
                }
            })
            .await
            .unwrap_or_else(|e| Err(LibraryError::Backend(format!("spawn_blocking: {e}"))));
            RefreshSnapshotCell::new(result)
        },
        move |snapshot| {
            crate::app::Message::Library(super::LibraryMessage::RefreshFinished {
                path: path.clone(),
                generation,
                snapshot,
            })
        },
    )
}
