//! Off-thread `.snxlib` mount — issue #99 part 2c.
//!
//! `update()` must never block on disk IO (MVU rule 3). Mounting a
//! `.snxlib` was the last synchronous file open of any size left in the
//! dispatcher: the store parses the library file, then the first
//! `LibrarySnapshot` reads every table and walks `symbols/` /
//! `footprints/` / `sims/`. A six-medium-library project open still cost
//! **826.229 ms** after #528 dropped the duplicate scan — roughly 50
//! dropped frames at 60 Hz, and a single mount already crosses one frame
//! at ~58 symbols + 58 footprints. The work is CPU-parse-bound, so
//! several libraries prepare in parallel.
//!
//! Shape mirrors the two conversions already in the repo
//! (`open_schematic_file` / `open_pcb_file` in
//! `app/handlers/document_files/open.rs`): `Task::perform` +
//! `tokio::task::spawn_blocking`, an in-flight marker taken before the
//! spawn, and a completion message carrying what the handler needs.
//! Two things differ, both deliberate:
//!
//! 1. The in-flight marker is a **map to an intent**, not a path set.
//!    The same `.snxlib` can be requested by a project auto-mount (no
//!    tab) and by the user double-clicking it (tab follows), and those
//!    two requests race. See [`MountIntent`].
//! 2. The payload is not `Clone`. `Message: Clone` but
//!    [`LibraryAccess`] and `OpenLibrary` are not, so it travels in a
//!    [`PreparedMountCell`] the handler `.take()`s.
//!
//! The library itself is open in the store from the preparation on, once
//! per file: two preparations of one file hold the same one. So the store
//! is told to close it only when no library is open there and no other
//! preparation of it is on its way (`LibraryMounts::release_unused`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use signex_io::StoreKey;
use signex_library::LibraryError;
use signex_library::ports::{MountAccess, MountedLibrary};

#[cfg(any(test, feature = "__internal_tests"))]
use super::access::lone_access;
use super::access::{CommitState, LibraryAccess, LibraryAsker, library_parts};
use super::state::{
    LibraryDisplaySettings, LibrarySnapshot, LibraryState, OPENING, OpenLibrary, RowDrafts,
};
use crate::app::{Message, Signex};
#[cfg(any(test, feature = "__internal_tests"))]
use crate::test_adapter::library::{StubLibrary, as_person, opening};

/// Why a mount was requested — decides what the completion handler does
/// once the library is on [`LibraryState`].
///
/// A mount already in flight for a path can be re-requested with a
/// *different* intent, and the stronger one has to win. Double-clicking
/// a `.snxlib` while a project auto-mount for the same path is still
/// preparing must still open the browser tab, so `Silent` upgrades to
/// `OpenBrowserTab` — never the reverse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountIntent {
    /// Project auto-mount. The library has to become resolvable so
    /// `PrimitiveRef`s and the Components Panel find it; no tab opens.
    Silent,
    /// The user opened a `.snxlib`. A `TabKind::LibraryBrowser` tab
    /// follows the mount.
    OpenBrowserTab,
}

impl MountIntent {
    /// Intents only ever escalate. `OpenBrowserTab` absorbs `Silent`;
    /// `Silent` never downgrades an `OpenBrowserTab` already recorded.
    pub fn upgrade(self, other: Self) -> Self {
        match (self, other) {
            (Self::OpenBrowserTab, _) | (_, Self::OpenBrowserTab) => Self::OpenBrowserTab,
            (Self::Silent, Self::Silent) => Self::Silent,
        }
    }
}

/// Everything the UI thread needs to finish a mount, built entirely off
/// the UI thread.
///
/// `entry`'s five caches are already primed here: `tables` +
/// `cached_components` and the three primitive listings. That is the
/// same priming the synchronous open does, so the cold-path invariant #528
/// pinned still holds: nothing downstream needs a chaser refresh.
pub struct PreparedMount {
    access: LibraryAccess,
    pub(crate) library: MountedLibrary,
    commits: CommitState,
    pub(crate) entry: OpenLibrary,
    /// Opened without its Git history (Skip for now on Git Repository
    /// Missing): mounted read-only until the history is restored.
    pub(crate) history_missing: bool,
}

impl PreparedMount {
    /// The `.snxlib` file path this mount was prepared for.
    pub fn path(&self) -> &Path {
        &self.entry.root
    }
}

/// One-shot carrier for a [`PreparedMount`] across the `Task::perform`
/// boundary.
///
/// `LibraryMessage` derives `Debug + Clone`; `PreparedMount` has
/// neither. The `Arc` makes the *message* cloneable without making the
/// payload cloneable, and [`take`](Self::take) enforces the one-shot
/// contract: whichever clone is dispatched first gets the payload and every
/// later clone sees `None`. iced does not clone a `Task::perform` result
/// today, so the second read should never happen — it degrades to `None`
/// rather than a panic because a dropped mount is a stale cache, not a
/// corrupt one.
#[derive(Clone)]
pub struct PreparedMountCell {
    result: Arc<Mutex<Option<Result<PreparedMount, LibraryError>>>>,
    /// The key the store was asked for, counted by
    /// [`LibraryState::begin_preparation`] until the mount lands. `None`
    /// when it was never asked.
    key: Option<StoreKey>,
}

impl PreparedMountCell {
    /// The cell of a mount a test prepared, which nothing counts.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub(crate) fn new(result: Result<PreparedMount, LibraryError>) -> Self {
        Self::of(result, None)
    }

    fn of(result: Result<PreparedMount, LibraryError>, key: Option<StoreKey>) -> Self {
        Self {
            result: Arc::new(Mutex::new(Some(result))),
            key,
        }
    }

    /// Whether the payload still in the cell is a mount (`Ok`) or why there
    /// is none, without taking it; `None` once taken.
    pub fn outcome(&self) -> Option<Result<(), String>> {
        let held = self
            .result
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        held.as_ref()
            .map(|result| result.as_ref().map(|_| ()).map_err(ToString::to_string))
    }

    /// Take the payload. `None` on a second read — see the type docs.
    ///
    /// A poisoned lock is recovered rather than propagated: the only
    /// writer is this type's own `take`, so poisoning means a panic
    /// happened elsewhere while the guard was held and the `Option` is
    /// still structurally sound.
    pub fn take(&self) -> Option<Result<PreparedMount, LibraryError>> {
        self.result
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }
}

impl std::fmt::Debug for PreparedMountCell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never reaches for the lock: `Debug` is called from tracing on
        // arbitrary threads and blocking there would be a deadlock risk
        // for zero diagnostic value.
        f.write_str("PreparedMountCell(..)")
    }
}

/// Open the library at `path` through `access` and prime every cache — the
/// `spawn_blocking` body.
///
/// `path` is the `.snxlib` **file** path, not the library root
/// directory. `OpenLibrary::root` holds the file path despite its name
/// (`root_dir()` is the parent), and the store agrees; passing a directory
/// fails at runtime with a `Backend` error, not at compile time.
///
/// The typed [`LibraryError`] crosses the `Task::perform` boundary inside
/// [`PreparedMountCell`] (an `Arc`, so `Message` stays `Clone`); the
/// completion handler needs the variant to route a missing file to the
/// recovery dialog.
///
/// Prepared writable unless `history_missing`; [`LibraryState`] keeps the
/// bundled stock library read-only whatever prepared it.
///
/// A Database-mode file mounts from its library server instead, with the token
/// from the OS keychain and only for a confirmed server origin
/// ([`database_mounts`](super::database_mounts)); it never falls back to a
/// local copy.
fn prepare(
    mut access: LibraryAccess,
    path: &Path,
    history_missing: bool,
) -> Result<PreparedMount, LibraryError> {
    let library = access.mount(if history_missing {
        MountAccess::ReadOnlyWithoutHistory
    } else {
        MountAccess::ReadWrite
    })?;
    let mut entry = new_entry(path, &library);
    // One unreadable table must not sink the mount. The library opens with
    // an empty cache and the warn carries the path.
    let commits = fill_opened(&mut entry, &access).unwrap_or_else(|e| {
        tracing::warn!(
            target: "signex::library",
            path = %path.display(),
            error = %e,
            "prepare_mount: reload_tables failed; library will mount with an empty cache"
        );
        CommitState::default()
    });
    Ok(PreparedMount {
        access,
        library,
        commits,
        entry,
        history_missing,
    })
}

/// Prime the caches of `entry`, just opened through `access`, and hand back
/// what no commit of it holds yet.
pub(super) fn fill_opened(
    entry: &mut OpenLibrary,
    access: &LibraryAccess,
) -> Result<CommitState, LibraryError> {
    match LibrarySnapshot::read_open(access, &entry.root, &OPENING) {
        Ok(snapshot) => {
            let commits = snapshot.commits.clone().unwrap_or_default();
            entry.fill(snapshot);
            Ok(commits)
        }
        Err(e) => {
            entry.dangling.tables_not_listed = true;
            Err(e)
        }
    }
}

/// Prepare the library at `path` in a store of its own, for a test that
/// mounts it on a state by hand.
#[cfg(any(test, feature = "__internal_tests"))]
pub fn prepare_mount(path: &Path) -> Result<PreparedMount, LibraryError> {
    prepare(lone_access(path)?, path, false)
}

/// [`prepare_mount`] of a library server's, opened with `env`.
#[cfg(any(test, feature = "__internal_tests"))]
pub(crate) fn prepare_database_mount(
    path: &Path,
    manifest: signex_library::SnxlibManifest,
    env: &super::database_mounts::DatabaseOpenEnv<'_>,
) -> Result<PreparedMount, LibraryError> {
    let server = super::database_mounts::open_database(path, manifest, env)?;
    opening(StubLibrary::Server(server), || prepare_mount(path))
}

/// [`prepare_mount`] of a library whose Git history does not open.
#[cfg(any(test, feature = "__internal_tests"))]
pub fn prepare_mount_without_history(path: &Path) -> Result<PreparedMount, LibraryError> {
    prepare(lone_access(path)?, path, true)
}

/// An empty [`OpenLibrary`] for the `library` opened at `path`.
pub(super) fn new_entry(path: &Path, library: &MountedLibrary) -> OpenLibrary {
    let manifest = &library.manifest;
    OpenLibrary {
        root: path.to_path_buf(),
        display_name: manifest.library.name.clone(),
        library_id: manifest.library.library_id,
        tables: HashMap::new(),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: library.provenance.clone(),
    }
}

/// What [`LibraryState::request_mount`] decided.
///
/// Three outcomes, not two: "already mounted" and "a preparation is in
/// flight" both mean *do not spawn*, but they need opposite follow-ups.
/// An already-mounted path must act **now** (the library is there, so a
/// browser tab can open immediately), while an in-flight path must
/// **not** act now — the completion handler will, once the preparation
/// lands. Collapsing them into one `false` either loses the tab or opens
/// it twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountRequest {
    /// The library is already mounted. Nothing was recorded; the caller
    /// should do whatever it wanted to do after the mount, right now.
    AlreadyMounted,
    /// A preparation for this path is already in flight — this call may
    /// have upgraded its intent. The caller must do nothing; the
    /// completion handler acts on the upgraded intent.
    InFlight,
    /// Nothing was in flight. The caller must spawn the preparation.
    Spawn,
}

impl LibraryState {
    /// Record a mount request and report what the caller should do.
    ///
    /// The recorded intent is upgraded in place when a preparation is
    /// already in flight, which is the whole point of the map: the
    /// in-flight preparation finishes and the completion handler reads
    /// the *upgraded* intent rather than one captured at spawn time.
    ///
    /// Already-mounted paths record nothing but cancel a pending close
    /// (#1728: any re-mount does) — `library_at` is the same
    /// idempotence guard `open_library` applies at
    /// `state/methods.rs:83-85`.
    pub fn request_mount(&mut self, path: &Path, intent: MountIntent) -> MountRequest {
        if self.library_at(path).is_some() {
            self.note_reopened(path);
            return MountRequest::AlreadyMounted;
        }
        match self.pending_mounts.get_mut(path) {
            Some(existing) => {
                *existing = existing.upgrade(intent);
                MountRequest::InFlight
            }
            None => {
                self.pending_mounts.insert(path.to_path_buf(), intent);
                MountRequest::Spawn
            }
        }
    }

    /// Take the recorded intent for a finished mount.
    ///
    /// `None` means the request was cancelled while the preparation was
    /// in flight — `close_library` removes the entry, so the map doubles
    /// as the cancellation tombstone and a completion whose path is gone
    /// discards its payload instead of resurrecting a closed library.
    ///
    /// The intent is read **from the map**, never from a value captured
    /// at spawn time. Capturing it would lose the `Silent` →
    /// `OpenBrowserTab` upgrade, which is the subtle half of this design.
    pub fn take_mount_intent(&mut self, path: &Path) -> Option<MountIntent> {
        self.pending_mounts.remove(path)
    }

    /// Prepare the library at `path` off the UI thread as `asker`, without
    /// its Git history when `history_missing`. It lands as
    /// [`LibraryMessage::MountFinished`](super::LibraryMessage::MountFinished)
    /// and is counted until [`Self::end_preparation`].
    ///
    /// The one way in for the browser open, the project auto-mount fan-out
    /// and the open without history, so they cannot drift.
    pub(crate) fn mount_off_thread(
        &mut self,
        path: PathBuf,
        history_missing: bool,
        asker: &LibraryAsker<'_>,
    ) -> iced::Task<Message> {
        let access = self.begin_preparation(&path, asker);
        let landed = path.clone();
        iced::Task::perform(
            prepare_off_thread(access, path, history_missing),
            move |prepared| {
                Message::Library(super::LibraryMessage::MountFinished {
                    path: landed.clone(),
                    prepared,
                })
            },
        )
    }

    fn begin_preparation(
        &mut self,
        path: &Path,
        asker: &LibraryAsker<'_>,
    ) -> Result<LibraryAccess, LibraryError> {
        let access = self.mounts.access_to_open(path, asker)?;
        self.mounts.preparing(access.key());
        Ok(access)
    }

    /// The preparation in `landed` is on its way no more. Before the mount.
    pub(crate) fn end_preparation(&mut self, landed: &PreparedMountCell) {
        if let Some(key) = &landed.key {
            self.mounts.prepared(key);
        }
    }

    /// Close in the store what the preparation of `path` in `landed` opened,
    /// unless it was mounted, or something else holds it. After the mount.
    pub(crate) fn release_unmounted(
        &self,
        path: &Path,
        landed: &PreparedMountCell,
        asker: &LibraryAsker<'_>,
    ) {
        if let Some(key) = landed.key.clone() {
            self.mounts
                .release_unused(&self.mounts.access_at(key, path, asker));
        }
    }

    /// Finish a mount prepared off-thread. Cheap: two pushes, no disk IO.
    ///
    /// For a test with no open rows in a core map; production uses
    /// [`Self::mount_prepared_among_with_drafts`].
    ///
    /// Idempotent in the same way [`LibraryState::open_library_with_drafts`]
    /// is — a path already present wins and the prepared caches are dropped.
    /// That is reachable: a synchronous open call site can mount the same
    /// path while this preparation was in flight.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn mount_prepared(&mut self, prepared: PreparedMount) -> Result<(), LibraryError> {
        self.mount_prepared_among(prepared, &[])
    }

    /// [`Self::mount_prepared_among_with_drafts`] for a test with no open
    /// rows in a core map.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn mount_prepared_among(
        &mut self,
        prepared: PreparedMount,
        project_paths: &[PathBuf],
    ) -> Result<(), LibraryError> {
        as_person(|person| {
            let drafts = &mut RowDrafts::new();
            self.mount_prepared_among_with_drafts(prepared, project_paths, drafts, person)
        })
    }

    /// Open `adapter` in the store as the library at `path`, in place of the
    /// one open under its id. Its caches are the test's to fill.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn mount_stub(
        &mut self,
        path: &Path,
        adapter: Box<dyn signex_library::LibraryAdapter>,
    ) -> Result<(), LibraryError> {
        as_person(|person| {
            self.mounts
                .close(adapter.manifest().library.library_id, person);
            let mut access = self.mounts.access_to_open(path, person)?;
            let library = opening(StubLibrary::Local(adapter), || {
                access.mount(MountAccess::ReadWrite)
            })?;
            let read_only = self.is_locked_stock_root(path);
            self.mounts
                .insert(&access, library, read_only, CommitState::default());
            Ok(())
        })
    }

    /// Finish a mount prepared off-thread, knowing which paths the open
    /// projects list, so a shared `library_id` is settled by source (#1908).
    /// `drafts` is the core map of open rows (`DocumentState::row_drafts`):
    /// a library this one replaces is closed only when none of its rows
    /// holds unsaved work, and its rows close with it.
    pub fn mount_prepared_among_with_drafts(
        &mut self,
        prepared: PreparedMount,
        project_paths: &[PathBuf],
        drafts: &mut RowDrafts,
        asker: &LibraryAsker<'_>,
    ) -> Result<(), LibraryError> {
        if self.library_at(&prepared.entry.root).is_some() {
            return Ok(());
        }
        self.refuse_stock_copy(&prepared.entry.root, prepared.entry.library_id)?;
        self.resolve_id_clash(
            &prepared.entry.root,
            prepared.entry.library_id,
            project_paths,
            drafts,
            asker,
        )?;
        // The bundled stock library is read-only, whichever request
        // (global entry, project library, Add Library) mounts it first;
        // only the maintainer mode of #1892 mounts it writable.
        // A library opened without its Git history is read-only too.
        let stock = self.is_stock_root(&prepared.entry.root);
        let history_missing = prepared.history_missing;
        self.mounts.insert(
            &prepared.access,
            prepared.library,
            history_missing || self.is_locked_stock_root(&prepared.entry.root),
            prepared.commits,
        );
        let mut entry = prepared.entry;
        if stock {
            self.stock_library = Some(entry.root.clone());
        }
        if history_missing {
            self.history_missing.insert(entry.root.clone());
        } else {
            self.history_missing.remove(&entry.root);
        }
        // Prepared off-thread, possibly before a Save Preferences landed on
        // disk: take the model's values, not the worker's placeholder.
        entry.display = LibraryDisplaySettings::seeded(&self.new_library_defaults);
        self.open_libraries.push(entry);
        self.touch_data();
        self.sweep_dangling_refs();
        Ok(())
    }
}

/// [`prepare`] on a worker, wrapped for `Task::perform`.
async fn prepare_off_thread(
    access: Result<LibraryAccess, LibraryError>,
    path: PathBuf,
    history_missing: bool,
) -> PreparedMountCell {
    let access = match access {
        Ok(access) => access,
        Err(error) => return PreparedMountCell::of(Err(error), None),
    };
    let key = access.key().clone();
    let result = crate::io_ports::worker::run_job(move || prepare(access, &path, history_missing))
        .await
        .unwrap_or_else(|e| Err(LibraryError::Backend(e)));
    PreparedMountCell::of(result, Some(key))
}

/// [`prepare_mount`] on a worker, as a [`PreparedMountCell`].
#[cfg(any(test, feature = "__internal_tests"))]
pub async fn prepare_mount_off_thread(path: PathBuf) -> PreparedMountCell {
    prepare_off_thread(lone_access(&path), path, false).await
}

/// One off-thread prepare per path, all in flight at once, each completing as
/// [`LibraryMessage::MountFinished`](super::LibraryMessage::MountFinished).
///
/// The caller has already recorded every path as pending through
/// `request_mount`, so no path spawns twice. Shared by the project-open
/// fan-out and Add Existing so the two cannot drift.
pub fn spawn_pending_mounts(app: &mut Signex, paths: Vec<PathBuf>) -> iced::Task<Message> {
    let (library, _, asker) = library_parts(app);
    iced::Task::batch(
        paths
            .into_iter()
            .map(|path| library.mount_off_thread(path, false, &asker))
            .collect::<Vec<_>>(),
    )
}
