//! Off-thread `.snxlib` mount — issue #99 part 2c.
//!
//! `update()` must never block on disk IO (MVU rule 3). Mounting a
//! `.snxlib` was the last synchronous file open of any size left in the
//! dispatcher: `LocalGitAdapter::open` parses the library file, then
//! `OpenLibrary::reload_tables` reads every TSV and walks `symbols/` /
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
//!    `Box<dyn LibraryAdapter>` is not, so it travels in a
//!    [`PreparedMountCell`] the handler `.take()`s. Ugly, and the
//!    alternative is worse: re-running `LocalGitAdapter::open` on the UI
//!    thread at completion time reintroduces exactly the block this
//!    module exists to remove.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use signex_library::adapters::database::DatabaseAdapter;
use signex_library::{LibraryAdapter, LibraryError, LocalGitAdapter};

use super::database_mounts;
use super::state::{LibraryDisplaySettings, LibraryState, OpenLibrary, RowDrafts};
use crate::app::agent::RunFolders;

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
/// `entry`'s five caches are already primed here — `reload_tables`
/// populates `tables` + `cached_components` and then chains
/// `reload_primitives` for the three primitive listings. That is the
/// same priming the synchronous [`LibraryState::open_library`] does, so
/// the cold-path invariant #528 pinned still holds: nothing downstream
/// needs a chaser refresh.
pub struct PreparedMount {
    pub(crate) adapter: PreparedAdapter,
    pub(crate) entry: OpenLibrary,
    /// Opened without its Git history (Skip for now on Git Repository
    /// Missing): mounted read-only until the history is restored.
    pub(crate) history_missing: bool,
    /// In a headless run, whether the library's file is inside the run's
    /// folders, judged by the worker that prepared it; `None` otherwise.
    pub(crate) run_inside: Option<bool>,
}

/// The adapter a mount was prepared with.
pub(crate) enum PreparedAdapter {
    /// Files beside the `.snxlib`.
    Local(Box<dyn LibraryAdapter>),
    /// A library server; the typed handle is kept for lock sessions.
    Database(Arc<DatabaseAdapter>),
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
/// neither, because `Box<dyn LibraryAdapter>` has neither. The `Arc`
/// makes the *message* cloneable without making the payload cloneable,
/// and [`take`](Self::take) enforces the one-shot contract: whichever
/// clone is dispatched first gets the payload and every later clone sees
/// `None`. iced does not clone a `Task::perform` result today, so the
/// second read should never happen — it degrades to `None` rather than a
/// panic because a dropped mount is a stale cache, not a corrupt one.
#[derive(Clone)]
pub struct PreparedMountCell(Arc<Mutex<Option<Result<PreparedMount, LibraryError>>>>);

impl PreparedMountCell {
    pub(crate) fn new(result: Result<PreparedMount, LibraryError>) -> Self {
        Self(Arc::new(Mutex::new(Some(result))))
    }

    /// Whether the payload still in the cell is a mount (`Ok`) or why there
    /// is none, without taking it; `None` once taken.
    pub fn outcome(&self) -> Option<Result<(), String>> {
        let held = self
            .0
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
        self.0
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

/// Open the adapter and prime every cache — the `spawn_blocking` body.
///
/// `path` is the `.snxlib` **file** path, not the library root
/// directory. `OpenLibrary::root` holds the file path despite its name
/// (`root_dir()` is the parent), and `LocalGitAdapter::open` agrees;
/// passing a directory fails at runtime through `validate_file_path`
/// with a `Backend` error, not at compile time.
///
/// The typed [`LibraryError`] crosses the `Task::perform` boundary inside
/// [`PreparedMountCell`] (an `Arc`, so `Message` stays `Clone`); the
/// completion handler needs the variant to route a missing file to the
/// recovery dialog.
///
/// Always prepared writable; [`LibraryState::mount_prepared`] mounts the
/// bundled stock library read-only whatever prepared it.
///
/// A Database-mode file mounts from its library server instead, with the token
/// from the OS keychain and only for a confirmed server origin
/// ([`database_mounts`]); it never falls back to a local copy.
pub fn prepare_mount(path: &Path) -> Result<PreparedMount, LibraryError> {
    match database_mounts::database_manifest_at(path) {
        Some(manifest) => {
            database_mounts::with_production_env(|env| prepare_database_mount(path, manifest, env))
        }
        None => Ok(prepare_opened(path, LocalGitAdapter::open(path)?, false)),
    }
}

/// [`prepare_mount`] for a Database library: opens the server adapter and
/// primes the caches. The server must answer; a mount is never prepared from
/// an unreachable one.
pub(crate) fn prepare_database_mount(
    path: &Path,
    manifest: signex_library::SnxlibManifest,
    env: &database_mounts::DatabaseOpenEnv<'_>,
) -> Result<PreparedMount, LibraryError> {
    let adapter = database_mounts::open_database(path, manifest, env)?;
    // A server library records no file provenance (no repository or remote).
    let mut entry = new_entry(
        path,
        adapter.as_ref(),
        signex_library::LibraryProvenance::default(),
    );
    if let Err(e) = entry.reload_tables(adapter.as_ref()) {
        tracing::warn!(
            target: "signex::library",
            path = %path.display(),
            error = %e,
            "prepare_mount: reload_tables failed; library will mount with an empty cache"
        );
    }
    Ok(PreparedMount {
        adapter: PreparedAdapter::Database(adapter),
        entry,
        history_missing: false,
        run_inside: None,
    })
}

/// [`prepare_mount`] for a library whose Git history does not open: the
/// mount it prepares is read-only (Skip for now, mockup row 138).
pub fn prepare_mount_without_history(path: &Path) -> Result<PreparedMount, LibraryError> {
    Ok(prepare_opened(
        path,
        LocalGitAdapter::open_to_read(path)?,
        true,
    ))
}

/// Prime the caches of an opened adapter into a [`PreparedMount`].
fn prepare_opened(path: &Path, adapter: LocalGitAdapter, history_missing: bool) -> PreparedMount {
    let mut entry = new_entry(path, &adapter, adapter.provenance());
    // Same tolerance as the synchronous path: one unreadable table must
    // not sink the mount. The library opens with an empty cache and the
    // warn carries the path.
    if let Err(e) = entry.reload_tables(&adapter) {
        tracing::warn!(
            target: "signex::library",
            path = %path.display(),
            error = %e,
            "prepare_mount: reload_tables failed; library will mount with an empty cache"
        );
    }
    PreparedMount {
        adapter: PreparedAdapter::Local(Box::new(adapter)),
        entry,
        history_missing,
        run_inside: None,
    }
}

/// An empty [`OpenLibrary`] for the library `adapter` serves.
fn new_entry(
    path: &Path,
    adapter: &dyn LibraryAdapter,
    provenance: signex_library::LibraryProvenance,
) -> OpenLibrary {
    let manifest = adapter.manifest();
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
        provenance,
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

    /// Finish a mount prepared off-thread. Cheap: a `LibrarySet::mount`
    /// plus two pushes, no disk IO.
    ///
    /// For a test with no open rows in a core map; production uses
    /// [`Self::mount_prepared_among_with_drafts`].
    ///
    /// Idempotent in the same way [`LibraryState::open_library_with_drafts`]
    /// is — a path already present wins and the prepared adapter is dropped.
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
        self.mount_prepared_among_with_drafts(prepared, project_paths, &mut RowDrafts::new())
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
        )?;
        // A `Conflict` here means this path is already mounted.
        // The bundled stock library is read-only, whichever request
        // (global entry, project library, Add Library) mounts it first;
        // only the maintainer mode of #1892 mounts it writable.
        // A library opened without its Git history is read-only too.
        let stock = self.is_stock_root(&prepared.entry.root);
        let history_missing = prepared.history_missing;
        let run_inside = prepared.run_inside;
        match prepared.adapter {
            PreparedAdapter::Database(adapter) => {
                self.set.mount_shared(adapter.clone())?;
                self.database.record(prepared.entry.library_id, adapter);
            }
            PreparedAdapter::Local(adapter) => {
                if history_missing || self.is_locked_stock_root(&prepared.entry.root) {
                    self.set.mount_read_only(adapter)?;
                } else {
                    self.set.mount(adapter)?;
                }
            }
        }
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
        // The preparing worker's verdict, in a headless run.
        self.record_run_root(&entry.root, run_inside);
        self.open_libraries.push(entry);
        self.touch_data();
        self.sweep_dangling_refs();
        Ok(())
    }
}

/// Prepare a mount off the UI thread, wrapped for `Task::perform`.
///
/// Split out so both call sites — the browser open and the project
/// auto-mount fan-out — share one mechanism instead of growing two.
pub async fn prepare_mount_off_thread(path: PathBuf) -> PreparedMountCell {
    prepare_mount_off_thread_for(path, None).await
}

/// [`prepare_mount_off_thread`] in a headless run (`run`, its folders): the
/// worker also judges whether the library's file is inside them, and the
/// mount keeps that verdict.
pub(crate) async fn prepare_mount_off_thread_for(
    path: PathBuf,
    run: Option<RunFolders>,
) -> PreparedMountCell {
    let job = move || judged(prepare_mount(&path), run.as_ref());
    let result = crate::io_ports::worker::run_job(job)
        .await
        .unwrap_or_else(|e| Err(LibraryError::Backend(e)));
    PreparedMountCell::new(result)
}

/// [`prepare_mount_off_thread`] for a read-only mount of a library whose
/// Git history is missing.
pub(crate) async fn prepare_mount_without_history_off_thread(
    path: PathBuf,
    run: Option<RunFolders>,
) -> PreparedMountCell {
    let job = move || judged(prepare_mount_without_history(&path), run.as_ref());
    let result = crate::io_ports::worker::run_job(job)
        .await
        .unwrap_or_else(|e| Err(LibraryError::Backend(e)));
    PreparedMountCell::new(result)
}

/// `prepared` with its verdict against a headless run's folders (`run`).
/// Runs on the preparing worker, never in `update`.
fn judged(
    prepared: Result<PreparedMount, LibraryError>,
    run: Option<&RunFolders>,
) -> Result<PreparedMount, LibraryError> {
    let mut prepared = prepared?;
    prepared.run_inside = run.map(|run| run.holds(&prepared.entry.root));
    Ok(prepared)
}

/// One off-thread prepare per path, all in flight at once, each completing as
/// [`LibraryMessage::MountFinished`](super::LibraryMessage::MountFinished).
///
/// The caller has already recorded every path as pending through
/// `request_mount`, so no path spawns twice. Shared by the project-open
/// fan-out and Add Existing so the two cannot drift.
pub fn spawn_pending_mounts(paths: Vec<PathBuf>) -> iced::Task<crate::app::Message> {
    spawn_pending_mounts_for(paths, None)
}

/// [`spawn_pending_mounts`] in a headless run (`run`, its folders): each
/// worker also judges its library against them.
pub(crate) fn spawn_pending_mounts_for(
    paths: Vec<PathBuf>,
    run: Option<RunFolders>,
) -> iced::Task<crate::app::Message> {
    iced::Task::batch(paths.into_iter().map(|path| {
        let completion_path = path.clone();
        let prepare = prepare_mount_off_thread_for(path, run.clone());
        iced::Task::perform(prepare, move |prepared| {
            crate::app::Message::Library(super::LibraryMessage::MountFinished {
                path: completion_path.clone(),
                prepared,
            })
        })
    }))
}
