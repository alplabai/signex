//! Opt-in autosave of unsaved documents to a recovery sidecar (#104, #1185).
//! The kinds that have one are those whose `recovery_copies` says so
//! (`app/state/document_kinds`).
//!
//! Off by default (Preferences > System › General). When on, a timer
//! subscription asks every `CoreSettings::autosave_interval` (60 s, #4202)
//! for a recovery copy of each document of these kinds with unsaved
//! edits. The copy goes to a sidecar file, through the recovery store
//! ([`signex_io::RecoveryStore`]); the user's real file is never touched. Writing needs the preference; removing a sidecar does
//! not, so a copy written earlier is still cleaned up after the
//! preference goes off.
//!
//! ADR-0003 checklist for this deferred work:
//!
//! 1. Owed/in-flight state is [`AutosaveState`] in `DocumentState`: per
//!    path, the [`DocStamp`] last written and whether a write is in flight.
//! 2. No boundary needs a flush: a normal save supersedes any in-flight
//!    write and removes the sidecar (see `handlers/autosave.rs`). Quit is
//!    the one boundary that waits, see 7.
//! 3. A sidecar is a serialised snapshot taken in `update`, never an undo
//!    snapshot.
//! 4. A completion removes its own sidecar when the document was saved or
//!    closed meanwhile, so a late write cannot resurrect stale content.
//! 5. A panic or dropped task maps to `Err` in [`AutosaveDone`], is
//!    reported once to the Messages panel, and frees the in-flight slot.
//! 6. Every disk write is the recovery store's, which replaces a copy whole
//!    or leaves the older one.
//! 7. Quit waits for every write and removal still running
//!    ([`AutosaveBarrier`]), and a write that a save, a close or a
//!    discarding quit superseded removes its own result inside the task, so
//!    no completion message has to be processed after the app stops.
//! 8. A sidecar the previous run left behind is reconciled against its
//!    document when the document is opened (see [`recovery`]): one
//!    byte-identical to the file is removed, a differing one is offered
//!    through [`RecoveryOffer`] whatever its mtime, with a warning when the
//!    copy is older than the file. From open until that check resolves, and
//!    while its offer is unanswered, no write may replace the copy.

mod filing;
#[cfg(any(test, feature = "__internal_tests"))]
mod keys;
mod moves;
#[cfg(any(test, feature = "__internal_tests"))]
pub mod pending_move;
pub mod recovery;
#[cfg(any(test, feature = "__internal_tests"))]
pub mod sidecar;
pub(crate) mod wording;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

pub use filing::AutosaveRefiled;
pub use moves::{FAILED_MOVES_BEFORE_FRESH_COPY, SidecarMove};

use iced::Subscription;
use serde::Serialize;

use crate::app::core::recovery_filing::{Filed, Refile};
use crate::app::core::recovery_names::CopyKey;

/// How long quit waits for autosave work before exiting anyway.
pub const QUIT_WAIT_LIMIT: Duration = Duration::from_secs(10);

/// The revision of a document a sidecar was taken at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DocStamp {
    pub revision: u64,
}

/// The bit that marks a byte-hash stamp. Revision counters count up from 1
/// and never reach it, so a hash never equals a revision of the same path.
const BYTES_STAMP_BIT: u64 = 1 << 63;

impl DocStamp {
    /// The stamp of a document with no revision counter (a symbol or
    /// footprint editor): a hash of the bytes the sidecar would hold, so an
    /// unchanged draft is not rewritten.
    pub fn of_bytes(bytes: &[u8]) -> Self {
        Self {
            revision: crate::app::core::recovery_names::bytes_hash(bytes) | BYTES_STAMP_BIT,
        }
    }
}

/// Autosave messages. Namespaced under `Message::Autosave`.
#[derive(Debug, Clone, Serialize)]
pub enum AutosaveMsg {
    /// The autosave timer fired.
    Ticked,
    /// A background sidecar write finished.
    Written(AutosaveDone),
    /// A background sidecar removal finished; the error text is what the
    /// Messages panel shows.
    Discarded(AutosaveRemoved),
    /// The off-thread check of a just-opened document's sidecar finished.
    RecoveryChecked(RecoveryChecked),
    /// The user answered the recovery prompt.
    Recovery(RecoveryChoice),
    /// The sidecar chosen for Restore was read and parsed off-thread.
    RestoreLoaded(RestoreLoaded),
    /// The startup sweep of stranded temp files finished.
    StartupSwept(Result<recovery::SweepReport, String>),
    /// A recovery copy followed its document to a new path (rename or
    /// project folder move), or failed to.
    Moved(AutosaveMoved),
    /// The copy of a document moved to another key of it, or failed to.
    Refiled(AutosaveRefiled),
    /// A dropped owed move's journal entry was cleared off-thread.
    JournalCleared,
}

/// The user's answer to the recovery prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RecoveryChoice {
    /// Load the recovery copy as unsaved edits.
    Restore,
    /// Delete the recovery copy.
    Discard,
    /// Close the prompt and keep the copy for the next open. What Esc does.
    Later,
}

/// Result of checking one document's sidecar.
#[derive(Debug, Clone, Serialize)]
pub struct RecoveryChecked {
    pub path: PathBuf,
    /// The key of the document when the check started.
    pub(crate) looked_under: CopyKey,
    pub result: Result<Option<recovery::Recoverable>, String>,
}

/// A recovery copy parsed for a Restore, by kind of document.
#[derive(Debug, Clone)]
pub enum RestoredDocument {
    Schematic(Box<signex_types::schematic::SchematicSheet>),
    Symbol(Box<signex_library::SymbolFile>),
    Footprint(Box<signex_library::FootprintFile>),
    Pcb(Box<signex_types::pcb::PcbBoard>),
    /// A `.snxprj` as it would have been saved.
    Project(Box<signex_types::project::ProjectData>),
    /// A Component Preview row, from its JSON snapshot.
    Row(Box<signex_library::ComponentRow>),
    BlockDiagram(Box<signex_types::block_diagram::ReadBlockDiagram>),
    /// An Export Job's draft, with the fault it may have.
    OutputJob(Box<signex_types::output_job::OutputJob>),
    /// The text of a Design Notebook's file, header and body.
    Notebook(String),
}

/// Result of reading the sidecar a Restore chose.
#[derive(Debug, Clone)]
pub struct RestoreLoaded {
    pub path: PathBuf,
    /// The offer the user accepted, so a refused Restore can put it back.
    pub offer: RecoveryOffer,
    /// The key of the document when the read started.
    pub(crate) looked_under: CopyKey,
    pub result: Result<RestoredDocument, recovery::LoadError>,
}

impl Serialize for RestoreLoaded {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // The parsed sheet is not part of a message trace.
        let outcome: Result<(), &recovery::LoadError> = self.result.as_ref().map(|_| ());
        (&self.path, &self.offer, outcome).serialize(serializer)
    }
}

/// One document with a recovery copy that differs from its file, waiting for an
/// answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecoveryOffer {
    pub path: PathBuf,
    /// How long before the check the copy was last written, in seconds.
    pub age_secs: u64,
    /// The copy is older than the saved file (see
    /// [`recovery::Recoverable::older_than_file`]).
    pub older_than_file: bool,
    /// How long before the check the saved file was last written, in
    /// seconds; `None` for a Component Preview row, which has no file.
    pub saved_age_secs: Option<u64>,
    /// When the check ran: the prompt shows `checked_at` minus each age, so
    /// the view never reads the clock.
    pub checked_at: std::time::SystemTime,
}

impl RecoveryOffer {
    /// The offer of `copy`, the recovery copy of the document at `path`.
    pub fn new(path: PathBuf, copy: &recovery::Recoverable) -> Self {
        Self {
            path,
            age_secs: copy.age_secs,
            older_than_file: copy.older_than_file,
            saved_age_secs: copy.saved_age_secs,
            checked_at: copy.checked_at,
        }
    }
}

/// "5 minutes ago" for the recovery prompt.
pub fn describe_age(age_secs: u64) -> String {
    let (count, unit) = match age_secs {
        0..=59 => return "less than a minute ago".to_string(),
        60..=3599 => (age_secs / 60, "minute"),
        3600..=86_399 => (age_secs / 3600, "hour"),
        _ => (age_secs / 86_400, "day"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} ago")
}

/// Completion of one sidecar removal.
#[derive(Debug, Clone, Serialize)]
pub struct AutosaveRemoved {
    pub path: PathBuf,
    pub result: Result<(), String>,
}

/// Completion of one sidecar move.
#[derive(Debug, Clone, Serialize)]
pub struct AutosaveMoved {
    pub sidecar: SidecarMove,
    /// The key of the new path the copy was moved to.
    pub(crate) filed_as: CopyKey,
    pub result: Result<(), String>,
}

/// Completion of one sidecar write.
#[derive(Debug, Clone, Serialize)]
pub struct AutosaveDone {
    pub path: PathBuf,
    /// The key the copy was written under.
    pub filed_as: CopyKey,
    pub stamp: DocStamp,
    pub result: Result<(), String>,
}

#[derive(Debug, Default)]
struct Ledger {
    running: Mutex<usize>,
    idle: Condvar,
}

fn relock<G>(mutex: &Mutex<G>) -> MutexGuard<'_, G> {
    // The guarded value is a plain counter; a panicked task cannot leave
    // it half-updated.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Blocks until every write and removal handed out so far has finished.
#[derive(Debug, Clone)]
pub struct AutosaveBarrier(Arc<Ledger>);

impl AutosaveBarrier {
    /// Wait for every job, at most `limit`. False when jobs were still
    /// running at the limit.
    pub fn wait_timeout(&self, limit: Duration) -> bool {
        let running = relock(&self.0.running);
        let (running, _) = self
            .0
            .idle
            .wait_timeout_while(running, limit, |running| *running > 0)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *running == 0
    }

    pub fn wait(&self) {
        let mut running = relock(&self.0.running);
        while *running > 0 {
            running = self
                .0
                .idle
                .wait(running)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }
}

/// Holds [`AutosaveBarrier::wait`] open while alive. Moved into the
/// blocking task, so a task that is dropped unrun also releases it.
#[derive(Debug)]
pub struct InFlight(Arc<Ledger>);

impl Drop for InFlight {
    fn drop(&mut self) {
        let mut running = relock(&self.0.running);
        *running -= 1;
        if *running == 0 {
            self.0.idle.notify_all();
        }
    }
}

/// A save's claim on the quit barrier; see
/// [`AutosaveState::hold_for_save`]. Clones share one claim.
#[derive(Debug, Clone)]
pub struct SaveHold(#[expect(dead_code, reason = "held only for its Drop")] Arc<InFlight>);

/// What autosave owes and has done, per document path.
#[derive(Debug, Clone, Default, Serialize)]
pub struct AutosaveState {
    dir: Option<PathBuf>,
    /// Documents with a sidecar on disk, and the stamp it holds (`None`
    /// for a copy found on disk, whose stamp is unknown).
    written: HashMap<PathBuf, Option<DocStamp>>,
    /// Documents with a write running; the flag is "a save, a close or a
    /// discarding quit landed meanwhile, so the result must not be kept".
    /// Shared with the write task, which removes its own result when set.
    #[serde(skip)]
    in_flight: HashMap<PathBuf, Arc<AtomicBool>>,
    /// Writes still running for a document renamed meanwhile, old path to
    /// new. The write lands under the old key and is recorded under the new
    /// one; its move waits for it.
    forwarded: HashMap<PathBuf, PathBuf>,
    /// Sidecar renames running now.
    running_moves: Vec<SidecarMove>,
    #[serde(skip)]
    ledger: Arc<Ledger>,
    /// Documents whose recovery copy with edits the file lacks awaits Restore / Discard; the
    /// first is the one the prompt shows.
    offers: VecDeque<RecoveryOffer>,
    /// Documents with a removal running (how many). A new write for the
    /// same path waits for them, so a slow removal can never delete a
    /// sidecar that `written` already records.
    removing: HashMap<PathBuf, u32>,
    /// Documents whose earlier-run recovery copy the user chose to keep
    /// ("Decide later"). Autosave writes nothing for them while they stay
    /// open, because the one sidecar per document is that copy.
    deferred: HashSet<PathBuf>,
    /// Documents just opened whose recovery check has not resolved (how
    /// many). Until it does an earlier run's copy may exist unseen, so no
    /// write may replace it.
    #[serde(skip)]
    checking: HashMap<PathBuf, u32>,
    /// The last failure shown, so a failing disk is reported once rather
    /// than every tick.
    last_error: Option<String>,
    /// Sidecar renames not started yet: queued by a document move, or
    /// failed and retried on the next tick.
    moves: Vec<SidecarMove>,
    /// Sources whose owed move was dropped (the document came back): their
    /// journal entries are cleared by the next flush.
    #[serde(skip)]
    journal_clears: Vec<(PathBuf, Vec<PathBuf>)>,
    /// Documents whose recovery copy a Restore is reading right now: the
    /// path the read was issued for, and where the document lives now.
    restoring: HashMap<PathBuf, PathBuf>,
    /// Documents due a fresh copy even if unchanged since their last write:
    /// a released move may still hold that copy under an older key, or the
    /// document changed without moving its stamp (a new document id).
    due_write: HashSet<PathBuf>,
    /// Documents whose running write took the content from before such a
    /// change: the write landing does not settle the fresh copy they owe.
    #[serde(skip)]
    outdated_in_flight: HashSet<PathBuf>,
    /// What the copies of documents never saved are filed under (#4512); any
    /// other path's copy is filed by its path. The entry of a renamed
    /// document's old path stays until its copy moved.
    filed: HashMap<PathBuf, Filed>,
    /// Copies whose document's key changed, with the key they are still
    /// under.
    refiles_due: Vec<(PathBuf, CopyKey)>,
    /// Copies moving from one key of their document to another now.
    refiling: Vec<Refile>,
}

/// The recovery directory under the per-user config root, if the platform
/// has one.
pub fn default_recovery_dir() -> Option<PathBuf> {
    crate::config_root::config_root().map(|root| root.join("recovery"))
}

impl AutosaveState {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            ..Self::default()
        }
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Point autosave at another recovery directory.
    pub fn set_dir(&mut self, dir: Option<PathBuf>) {
        self.dir = dir;
    }

    /// A copy of `path` that this session wrote or restored is on disk.
    pub(crate) fn has_written(&self, path: &Path) -> bool {
        self.written.contains_key(path)
    }

    /// An earlier run's copy of `path` is on offer, kept for later or being
    /// read.
    pub(crate) fn has_unanswered_copy(&self, path: &Path) -> bool {
        self.deferred.contains(path) || self.offers.iter().any(|offer| offer.path == path)
    }

    /// Does `path` at `stamp` need a new sidecar?
    pub fn needs_write(&self, path: &Path, stamp: DocStamp) -> bool {
        !self.deferred.contains(path)
            && !self.checking.contains_key(path)
            && !self.offers.iter().any(|offer| offer.path == path)
            && !self.in_flight.contains_key(path)
            && !self.removing.contains_key(path)
            && (self.due_write.contains(path) || self.written.get(path) != Some(&Some(stamp)))
    }

    /// The document at `path` changed without its stamp moving (it was
    /// given a new document id, #3734): a copy written or being written
    /// holds the old content, so the next tick writes a fresh one.
    pub fn copy_outdated(&mut self, path: &Path) {
        if self.in_flight.contains_key(path) {
            self.outdated_in_flight.insert(path.to_path_buf());
            self.due_write.insert(path.to_path_buf());
        } else if self.written.contains_key(path) {
            self.due_write.insert(path.to_path_buf());
        }
    }

    /// A barrier over every write and removal handed out so far (quit
    /// waits on it).
    pub fn barrier(&self) -> AutosaveBarrier {
        AutosaveBarrier(Arc::clone(&self.ledger))
    }

    /// Count one more task the barrier must wait for. Call it on the UI
    /// thread when the task is created and move the guard into the task.
    pub fn track_job(&self) -> InFlight {
        *relock(&self.ledger.running) += 1;
        InFlight(Arc::clone(&self.ledger))
    }

    /// The sidecar of `path` is on disk and was not written by this run
    /// (a Restore keeps it): track it so the next save removes it.
    pub fn adopt_on_disk(&mut self, path: &Path) {
        self.written.entry(path.to_path_buf()).or_insert(None);
    }

    /// Queue a document with a recovery copy that differs from its file for the prompt.
    pub fn offer(&mut self, offer: RecoveryOffer) {
        self.deferred.remove(&offer.path);
        if !self.offers.iter().any(|o| o.path == offer.path) {
            self.offers.push_back(offer);
        }
    }

    /// A recovery check for `path` was started (the document just opened).
    pub fn begin_check(&mut self, path: &Path) {
        *self.checking.entry(path.to_path_buf()).or_insert(0) += 1;
    }

    /// A recovery check for `path` resolved, with an offer, without one, or
    /// with an error.
    pub fn finish_check(&mut self, path: &Path) {
        if let Some(count) = self.checking.get_mut(path) {
            *count -= 1;
            if *count == 0 {
                self.checking.remove(path);
            }
        }
    }

    /// The user kept `path`'s earlier-run copy: no write may replace it
    /// until the document closes or is offered again.
    pub fn defer(&mut self, path: &Path) {
        self.deferred.insert(path.to_path_buf());
    }

    /// The user kept `path`'s earlier-run copy, and nobody is asked about it
    /// now: it is neither on offer nor being read.
    pub(crate) fn is_kept_for_later(&self, path: &Path) -> bool {
        self.deferred.contains(path) && !self.restoring.values().any(|at| at == path)
    }

    /// `path`'s copy was loaded into the document: it is this session's
    /// own again, so autosave may write for it.
    pub fn allow_writes(&mut self, path: &Path) {
        self.deferred.remove(path);
    }

    /// Stop protecting the copies of documents for which `is_open` is false.
    pub fn retain_deferred(&mut self, is_open: impl Fn(&Path) -> bool) {
        self.deferred.retain(|p| is_open(p));
    }

    /// The offer the prompt shows now.
    pub fn current_offer(&self) -> Option<&RecoveryOffer> {
        self.offers.front()
    }

    /// The prompt was answered or dismissed: the next offer, if any, shows.
    pub fn pop_offer(&mut self) -> Option<RecoveryOffer> {
        self.offers.pop_front()
    }

    /// Keep only the offers whose document `is_open` (a closed document has
    /// nothing to restore into; its copy stays on disk for the next open).
    pub fn retain_offers(&mut self, is_open: impl Fn(&Path) -> bool) {
        self.offers.retain(|o| is_open(&o.path));
    }

    /// A document save is starting: the hold keeps the barrier closed until
    /// the hold is dropped, which the save's completion message does after
    /// its copy removal was registered.
    pub fn hold_for_save(&self) -> SaveHold {
        SaveHold(Arc::new(self.track_job()))
    }

    /// A removal for `path` was started.
    pub fn begin_remove(&mut self, path: &Path) {
        *self.removing.entry(path.to_path_buf()).or_insert(0) += 1;
    }

    /// A removal for `path` finished; its writes may run again once none
    /// is left.
    pub fn finish_remove(&mut self, path: &Path) {
        Self::release(&mut self.removing, path);
    }

    /// Every document with a sidecar on disk, no longer tracked. For the
    /// quit that discards all unsaved work.
    pub fn take_all_written(&mut self) -> Vec<PathBuf> {
        // A copy of this run whose move is still owed sits under its old
        // key. Any other copy's move stays owed: the quit runs it
        // ([`Self::take_moves`]), since it is not this quit's to discard.
        let (this_run, others): (Vec<_>, Vec<_>) = std::mem::take(&mut self.moves)
            .into_iter()
            .partition(|m| m.this_run);
        self.moves = others;
        let unmoved: Vec<PathBuf> = this_run
            .into_iter()
            .map(|m| {
                if m.held {
                    Self::release(&mut self.removing, &m.new);
                }
                m.old
            })
            .collect();
        self.written
            .drain()
            .map(|(path, _)| path)
            .chain(unmoved)
            .collect()
    }

    /// Mark every write now running as superseded, so its result is
    /// removed when it lands. For the quit that discards all unsaved work.
    pub fn supersede_all_in_flight(&mut self) {
        for superseded in self.in_flight.values() {
            superseded.store(true, Ordering::SeqCst);
        }
        // A copy of this run being renamed lands after the removals start;
        // its task removes it.
        for running in self.running_moves.iter().filter(|m| m.this_run) {
            running.discard.store(true, Ordering::SeqCst);
        }
    }

    /// A synchronous save of `path` landed: a write running now is stale.
    /// The sidecar already on disk stays tracked, so the next sweep (the
    /// document is no longer dirty) removes it.
    pub fn supersede_in_flight(&mut self, path: &Path) {
        if let Some(superseded) = self.in_flight.get(path) {
            superseded.store(true, Ordering::SeqCst);
        }
        // A write that started before a rename into `path` runs under its
        // old key; it is just as stale.
        let renamed = self
            .forwarded
            .iter()
            .filter(|(_, new)| new.as_path() == path);
        for (old, _) in renamed {
            if let Some(superseded) = self.in_flight.get(old) {
                superseded.store(true, Ordering::SeqCst);
            }
        }
    }

    /// A write for `path` starts. The returned flag is shared with the
    /// task: once set, the task removes the sidecar it just wrote.
    pub fn begin(&mut self, path: &Path) -> Arc<AtomicBool> {
        let superseded = Arc::new(AtomicBool::new(false));
        self.in_flight
            .insert(path.to_path_buf(), Arc::clone(&superseded));
        superseded
    }

    /// A write finished. Returns true when it was superseded by a save.
    pub fn finish(&mut self, path: &Path, stamp: DocStamp, ok: bool) -> bool {
        let forwarded = self.forwarded.remove(path);
        let key = forwarded.clone().unwrap_or_else(|| path.to_path_buf());
        let superseded = self
            .in_flight
            .remove(path)
            .is_some_and(|flag| flag.load(Ordering::SeqCst));
        if superseded && forwarded.is_some() {
            // The copy at `path` is this write's and stale: its owed move
            // removes it instead of carrying it to the saved document.
            for owed in self.moves.iter_mut().filter(|m| m.old == path) {
                owed.this_run = true;
            }
        }
        let outdated = self.outdated_in_flight.remove(path);
        if ok && !superseded {
            if outdated {
                self.due_write.insert(key.clone());
            } else {
                self.due_write.remove(&key);
            }
            self.written.insert(key, Some(stamp));
        }
        superseded
    }

    /// Whether the write running for `path` belongs to a document renamed
    /// since: its copy is owed a move and must not be removed under `path`.
    pub fn is_forwarded(&self, path: &Path) -> bool {
        self.forwarded.contains_key(path)
    }

    /// A normal save landed: any write running now is stale. Returns true
    /// when a sidecar is on disk and must be removed.
    pub fn saved(&mut self, path: &Path) -> bool {
        self.supersede_in_flight(path);
        // A rename of this run's copy into `path` that is running now would
        // land after the removal of `path`'s copy and bring back an outdated
        // one; its task removes what it moved.
        for running in self
            .running_moves
            .iter()
            .filter(|m| m.this_run && m.new == path)
        {
            running.discard.store(true, Ordering::SeqCst);
        }
        self.due_write.remove(path);
        self.written.remove(path).is_some()
    }

    /// Whether autosave still has anything for the document at `path`: a
    /// copy it wrote, one on offer, or one the user kept.
    fn tracks(&self, path: &Path) -> bool {
        self.written.contains_key(path)
            || self.deferred.contains(path)
            || self.offers.iter().any(|o| o.path == path)
    }

    /// A Restore started reading `path`'s copy.
    pub fn begin_restore(&mut self, path: &Path) {
        self.restoring
            .insert(path.to_path_buf(), path.to_path_buf());
    }

    /// The Restore issued for `path` reported back. Returns where the
    /// document lives now: a rename meanwhile moved it.
    pub fn finish_restore(&mut self, path: &Path) -> PathBuf {
        self.restoring
            .remove(path)
            .unwrap_or_else(|| path.to_path_buf())
    }

    /// Whether a Restore's read of a recovery copy is still running: a
    /// branch switch does not start then (#3076).
    pub fn is_restoring(&self) -> bool {
        !self.restoring.is_empty()
    }

    /// Paths whose recovery check has not reported yet.
    pub fn checking_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.checking.keys()
    }

    /// Stop tracking `path`'s sidecar. Returns true if one was on disk.
    pub fn forget(&mut self, path: &Path) -> bool {
        self.discard_refiles(path);
        self.due_write.remove(path);
        self.written.remove(path).is_some()
    }

    /// Paths with a sidecar for which `is_live` says there is nothing left
    /// to recover (saved, closed or discarded).
    pub fn stale(&self, is_live: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
        self.written
            .keys()
            .filter(|p| !is_live(p))
            .cloned()
            .collect()
    }

    /// Record a failure; true when it differs from the last one shown.
    pub fn should_report(&mut self, error: &str) -> bool {
        if self.last_error.as_deref() == Some(error) {
            return false;
        }
        self.last_error = Some(error.to_string());
        true
    }

    pub fn clear_error(&mut self) {
        self.last_error = None;
    }
}

/// The timer, at the core's wake (`app::core::timing::autosave_next_wake`,
/// #4202): every `CoreSettings::autosave_interval`; empty while autosave is
/// off and no sidecar move is owed (a rename's move is retried even then, so
/// the copy reaches its new key).
pub fn subscription(
    enabled: bool,
    moves_owed: bool,
    settings: &crate::app::core::settings::CoreSettings,
) -> Subscription<AutosaveMsg> {
    // The timer counts from when it starts, so its wake from zero is its period.
    let wake =
        crate::app::core::timing::autosave_next_wake(Duration::ZERO, enabled, moves_owed, settings);
    match wake {
        Some(period) => iced::time::every(period).map(|_| AutosaveMsg::Ticked),
        None => Subscription::none(),
    }
}

#[cfg(test)]
mod fold_tests;

#[cfg(test)]
mod key_golden_tests;

#[cfg(test)]
mod message_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_barrier_waits_for_a_running_job_and_a_dropped_job_releases_it() {
        let state = AutosaveState::default();
        let job = state.track_job();
        let barrier = state.barrier();
        let waiter = std::thread::spawn(move || barrier.wait());
        std::thread::sleep(Duration::from_millis(50));
        assert!(!waiter.is_finished(), "wait must block while a job runs");
        drop(job);
        waiter.join().unwrap();
    }

    #[test]
    fn a_bounded_wait_gives_up_while_a_job_runs_and_returns_once_it_ends() {
        let state = AutosaveState::default();
        let job = state.track_job();
        let barrier = state.barrier();
        assert!(!barrier.wait_timeout(Duration::from_millis(20)));
        drop(job);
        assert!(barrier.wait_timeout(Duration::from_millis(20)));
    }

    #[test]
    fn a_dropped_save_hold_releases_the_barrier() {
        let state = AutosaveState::default();
        let hold = state.hold_for_save();
        let barrier = state.barrier();
        assert!(!barrier.wait_timeout(Duration::ZERO));
        drop(hold);
        assert!(barrier.wait_timeout(Duration::ZERO));
    }

    #[test]
    fn a_stamp_unknown_copy_is_rewritten_on_the_next_tick_and_removed_on_save() {
        let mut state = AutosaveState::default();
        let path = Path::new("a.snxsch");
        let stamp = DocStamp { revision: 3 };
        state.adopt_on_disk(path);
        assert!(state.needs_write(path, stamp));
        assert!(state.saved(path), "an adopted copy is removed by a save");
    }

    #[test]
    fn ages_read_as_the_largest_whole_unit() {
        assert_eq!(describe_age(5), "less than a minute ago");
        assert_eq!(describe_age(60), "1 minute ago");
        assert_eq!(describe_age(125), "2 minutes ago");
        assert_eq!(describe_age(3600), "1 hour ago");
        assert_eq!(describe_age(7300), "2 hours ago");
        assert_eq!(describe_age(172_800), "2 days ago");
    }

    #[test]
    fn a_deferred_copy_blocks_writes_until_the_document_closes() {
        let mut state = AutosaveState::default();
        let path = Path::new("a.snxsch");
        let stamp = DocStamp { revision: 1 };
        assert!(state.needs_write(path, stamp));
        state.defer(path);
        assert!(!state.needs_write(path, stamp));
        state.retain_deferred(|_| true);
        assert!(!state.needs_write(path, stamp));
        state.retain_deferred(|_| false);
        assert!(state.needs_write(path, stamp));
    }

    fn tracked_at(path: &Path) -> AutosaveState {
        let mut state = AutosaveState::default();
        let stamp = DocStamp::of_bytes(b"x");
        state.begin(path);
        state.finish(path, stamp, true);
        state
    }

    fn started(state: &mut AutosaveState) -> Vec<(PathBuf, PathBuf)> {
        let (start, obsolete) = state.take_moves();
        assert!(obsolete.is_empty());
        start.into_iter().map(|m| (m.old, m.new)).collect()
    }

    fn failed_once_more(state: &mut AutosaveState) {
        let (mut start, obsolete) = state.take_moves();
        assert!(obsolete.is_empty());
        assert!(state.move_failed(start.remove(0)).is_none(), "kept owed");
    }

    #[test]
    fn a_failed_move_releases_the_new_key_after_repeated_failures() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let newer = DocStamp::of_bytes(b"newer");
        let mut state = tracked_at(a);
        state.rekey(a, b);
        failed_once_more(&mut state);
        assert!(!state.needs_write(b, newer), "held after one failure");
        failed_once_more(&mut state);
        assert!(state.needs_write(b, newer), "a fresh copy may go there now");
        assert!(state.has_owed_moves(), "the old copy is still owed");
    }

    #[test]
    fn the_old_copy_is_removed_only_after_the_fresh_copy_lands() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let mut state = tracked_at(a);
        state.rekey(a, b);
        failed_once_more(&mut state);
        failed_once_more(&mut state);
        // The move is running: its own outcome settles the old copy.
        let (start, _) = state.take_moves();
        assert_eq!(state.take_obsolete_released(b), None);
        state.move_failed(start[0].clone());
        // The fresh copy landed (the write's completion calls this).
        state.begin(b);
        state.finish(b, DocStamp::of_bytes(b"newer"), true);
        assert_eq!(state.take_obsolete_released(b), Some(a.into()));
        assert!(!state.has_owed_moves());
    }

    #[test]
    fn an_earlier_run_copy_is_kept_when_a_fresh_copy_lands() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let mut state = AutosaveState::default();
        state.defer(a);
        state.rekey(a, b);
        failed_once_more(&mut state);
        failed_once_more(&mut state);
        assert_eq!(state.take_obsolete_released(b), None);
        assert!(state.has_owed_moves());
    }

    #[test]
    fn a_landed_released_move_does_not_release_a_hold_it_never_had() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let mut state = tracked_at(a);
        state.rekey(a, b);
        failed_once_more(&mut state);
        failed_once_more(&mut state);
        state.begin_remove(b); // another removal of `b` is running
        let (start, _) = state.take_moves();
        state.move_landed(&start[0]);
        assert!(state.removing.contains_key(b), "the other hold stays");
    }

    #[test]
    fn saving_sets_a_running_move_of_this_run_to_discard_what_it_moved() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let mut state = tracked_at(a);
        state.rekey(a, b);
        let (start, _) = state.take_moves();
        assert!(!start[0].is_discarded());
        state.saved(b);
        assert!(start[0].is_discarded());
    }

    #[test]
    fn a_failed_move_retried_after_a_second_rename_goes_to_the_newest_path() {
        let (a, b, c) = (Path::new("a"), Path::new("b"), Path::new("c"));
        let mut state = tracked_at(a);
        state.rekey(a, b);
        let (mut start, _) = state.take_moves();
        let running = start.remove(0);
        assert!(state.move_failed(running).is_none(), "retried");
        state.rekey(b, c);
        assert_eq!(started(&mut state), [(a.into(), c.into())]);
        assert!(!state.removing.contains_key(b), "b is no longer held");
    }

    #[test]
    fn a_write_running_at_a_rename_lands_then_its_copy_moves() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let mut state = AutosaveState::default();
        let stamp = DocStamp::of_bytes(b"x");
        state.begin(a);
        state.rekey(a, b);
        assert!(state.is_forwarded(a));
        assert!(
            started(&mut state).is_empty(),
            "the move waits for the write"
        );
        assert!(!state.finish(a, stamp, true), "not superseded");
        assert!(
            matches!(state.written.get(b), Some(Some(_))),
            "recorded under b"
        );
        assert_eq!(started(&mut state), [(a.into(), b.into())]);
    }

    #[test]
    fn a_save_after_a_rename_supersedes_the_write_running_under_the_old_name() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let mut state = AutosaveState::default();
        let superseded = state.begin(a);
        state.rekey(a, b);
        state.saved(b);
        assert!(superseded.load(Ordering::SeqCst), "the write task drops it");
        assert!(state.finish(a, DocStamp::of_bytes(b"x"), true));
        let (start, obsolete) = state.take_moves();
        assert!(start.is_empty(), "the stale copy is not moved to b");
        assert_eq!(obsolete, [PathBuf::from(a)]);
    }

    #[test]
    fn a_waiting_move_starts_when_the_one_before_it_lands() {
        let (a, b, c) = (Path::new("a"), Path::new("b"), Path::new("c"));
        let mut state = tracked_at(a);
        state.rekey(a, b);
        let (mut start, _) = state.take_moves();
        let running = start.remove(0);
        state.rekey(b, c);
        assert!(state.has_owed_moves());
        assert!(started(&mut state).is_empty());
        state.move_landed(&running);
        assert_eq!(started(&mut state), [(b.into(), c.into())]);
    }

    #[test]
    fn renaming_back_while_a_move_is_owed_drops_it_and_its_hold() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let mut state = tracked_at(a);
        state.rekey(a, b);
        let (mut start, _) = state.take_moves();
        assert!(state.move_failed(start.remove(0)).is_none(), "retried");
        state.rekey(b, a);
        assert!(!state.has_owed_moves(), "nothing left to move");
        assert!(state.removing.is_empty(), "no hold left behind");
        assert!(!state.move_owed(a));
    }

    #[test]
    fn an_untracked_copy_is_moved_not_dropped() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let mut state = AutosaveState::default();
        state.rekey(a, b);
        let (start, obsolete) = state.take_moves();
        assert!(
            obsolete.is_empty(),
            "an earlier run's copy is never dropped"
        );
        assert_eq!(start.len(), 1);
    }

    #[test]
    fn a_second_rename_while_the_first_move_runs_waits_then_chains() {
        let (a, b, c) = (Path::new("a"), Path::new("b"), Path::new("c"));
        let mut state = tracked_at(a);
        state.rekey(a, b);
        let (mut start, _) = state.take_moves();
        let running = start.remove(0);
        state.rekey(b, c);
        assert!(started(&mut state).is_empty(), "b -> c waits for a -> b");
        assert!(
            !state.needs_write(c, DocStamp::of_bytes(b"fresh")),
            "c is held while its move waits, so no fresh copy is overwritten"
        );
        assert!(state.move_failed(running).is_none());
        assert_eq!(started(&mut state), [(a.into(), c.into())]);
    }

    #[test]
    fn a_failed_move_of_a_saved_document_removes_the_old_copy() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let mut state = tracked_at(a);
        state.rekey(a, b);
        let (mut start, _) = state.take_moves();
        state.saved(b);
        assert_eq!(state.move_failed(start.remove(0)), Some(a.into()));
        assert!(state.removing.is_empty(), "the hold on b is released");
    }

    #[test]
    fn a_copy_being_restored_is_kept_through_a_rename() {
        let (a, b) = (Path::new("a"), Path::new("b"));
        let mut state = AutosaveState::default();
        state.begin_restore(a);
        state.rekey(a, b);
        let (start, obsolete) = state.take_moves();
        assert!(obsolete.is_empty(), "not removed as obsolete");
        assert_eq!(start.len(), 1);
        assert_eq!(
            state.finish_restore(a),
            b,
            "the read reports where it lives now"
        );
        assert!(state.deferred.contains(b), "kept at the new path");
    }

    #[test]
    fn offers_queue_once_per_document_in_order() {
        let mut state = AutosaveState::default();
        let offer = |name: &str| RecoveryOffer {
            path: PathBuf::from(name),
            age_secs: 5,
            older_than_file: false,
            saved_age_secs: Some(60),
            checked_at: std::time::SystemTime::UNIX_EPOCH,
        };
        state.offer(offer("a"));
        state.offer(offer("a"));
        state.offer(offer("b"));
        assert_eq!(state.pop_offer(), Some(offer("a")));
        assert_eq!(state.current_offer(), Some(&offer("b")));
        state.retain_offers(|p| p != Path::new("b"));
        assert!(state.current_offer().is_none());
    }

    /// The identities of a subscription's timers.
    fn timer_ids(subscription: Subscription<AutosaveMsg>) -> Vec<u64> {
        use iced::advanced::subscription::{Hasher, into_recipes};
        into_recipes(subscription)
            .iter()
            .map(|recipe| {
                let mut hasher = Hasher::default();
                recipe.hash(&mut hasher);
                std::hash::Hasher::finish(&hasher)
            })
            .collect()
    }

    fn settings_every(interval: Duration) -> crate::app::core::settings::CoreSettings {
        crate::app::core::settings::CoreSettings {
            autosave_interval: interval,
            ..Default::default()
        }
    }

    /// #4202: the timer runs every 60 s by default, the same timer a 60 s
    /// interval makes and not the one of any other interval.
    #[test]
    fn the_timer_runs_every_60_seconds_by_default() {
        let default = timer_ids(subscription(true, false, &Default::default()));
        assert_eq!(default.len(), 1, "one timer while autosave is on");
        let sixty = timer_ids(subscription(
            true,
            false,
            &settings_every(Duration::from_secs(60)),
        ));
        let other = timer_ids(subscription(
            true,
            false,
            &settings_every(Duration::from_secs(61)),
        ));
        assert_eq!(default, sixty);
        assert_ne!(default, other, "the period is part of the timer");
    }

    /// #4202: autosave off with no move owed keeps no timer; an owed move
    /// keeps one.
    #[test]
    fn no_timer_while_off_and_no_move_is_owed() {
        let settings = Default::default();
        assert!(timer_ids(subscription(false, false, &settings)).is_empty());
        assert_eq!(timer_ids(subscription(false, true, &settings)).len(), 1);
    }

    /// #4202: every switch state with a wake (autosave on, a move owed, or
    /// both) runs one and the same timer, the one of the core's interval, so
    /// a switch changing while it runs does not restart it; a changed
    /// interval gives the timer of the new one. (That the timer exists
    /// exactly when the core names a wake holds by construction.)
    #[test]
    fn every_state_with_a_wake_runs_one_timer_at_the_cores_interval() {
        let start = Duration::from_secs(5);
        for interval in [Duration::from_secs(60), Duration::from_secs(30)] {
            let settings = settings_every(interval);
            for (enabled, moves_owed) in
                [(false, false), (false, true), (true, false), (true, true)]
            {
                let wake = crate::app::core::timing::autosave_next_wake(
                    start, enabled, moves_owed, &settings,
                );
                let timer = timer_ids(subscription(enabled, moves_owed, &settings));
                match wake {
                    None => assert!(timer.is_empty(), "{enabled} {moves_owed}"),
                    Some(wake) => {
                        let by_core = settings_every(wake - start);
                        assert_eq!(timer, timer_ids(subscription(true, false, &by_core)));
                    }
                }
            }
        }
    }
}
