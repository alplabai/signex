//! Off-thread, per-file-ordered document writes (#859).
//!
//! "Per file" means per *ledger key* ([`order_key`]), not per `PathBuf`, so
//! two spellings of one file share one ordering slot (#1112, #3651). The
//! ledger, the in-flight set and the follow-ups are keyed by it; the
//! `PathBuf` stays the write target.
//!
//! The key over-folds, which is the data-loss-safe direction (ADR-0003 D6
//! exception) only for ordering: two distinct files can share one slot, and
//! [`DocumentSaveJob::run`] then asks the sink on the worker thread whether a
//! skipped older snapshot names the same file as the newer write. Only true
//! (or unknowable) aliases are `Superseded`; distinct files are both written.
//!
//! The UI thread serialises the document (a consistent snapshot) and asks
//! [`DocumentSaves::begin`] for a [`DocumentSaveJob`]; the job performs the
//! blocking write elsewhere. Nothing here touches the model: whether the
//! document is still clean afterwards is decided by the caller, from the
//! engine revision recorded with the snapshot.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError};

use signex_types::path_key::order_key;

// The integration tests reach `until_waiting` through `__internal_tests`.
#[cfg(any(test, feature = "__internal_tests"))]
mod barrier_observer;
mod claim;
mod port;

pub use claim::{SaveClaim, hold_claimed};
pub use port::{AskedSave, QueuedAfter, SeenVersion, run_for_a_person};

/// Whether two paths name one file on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SameFile {
    Same,
    Different,
    /// The answer could not be read. Treated as a match when deciding to
    /// skip an older snapshot (nothing wrong can reach disk), but never as
    /// grounds to overwrite another file's ledger record.
    Unknown,
}

/// Where document bytes go. Production is [`AtomicFileSink`]; tests
/// substitute a recorder.
pub trait DocumentSink: Send + Sync {
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;

    /// Write `bytes` as a new file at `path`: anything there, a dangling
    /// link included, is left as it is and the write fails with
    /// [`io::ErrorKind::AlreadyExists`] (#3750). The folder must exist. A
    /// sink that cannot promise that refuses every new file.
    fn write_new(&self, path: &Path, _bytes: &[u8]) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("this sink writes no new files: {}", path.display()),
        ))
    }

    /// Whether `a` and `b` name one file on disk (same device and inode, or
    /// the platform's file index). The ledger asks only when two different
    /// spellings share a key: aliases of one file must be ordered, distinct
    /// files must both land. A path that does not exist is a different file.
    fn same_file(&self, a: &Path, b: &Path) -> SameFile {
        if !a.exists() || !b.exists() {
            return SameFile::Different;
        }
        match same_file::is_same_file(a, b) {
            Ok(true) => SameFile::Same,
            Ok(false) => SameFile::Different,
            Err(_) => SameFile::Unknown,
        }
    }
}

/// Crash-safe write: temp file, fsync, rename.
pub struct AtomicFileSink;

impl DocumentSink for AtomicFileSink {
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        // A document lives in a folder the project already has; a missing one
        // means it moved, and re-creating it would scatter the sheets (#1828).
        signex_types::atomic_io::atomic_write_existing_dir(path, bytes)
    }

    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        crate::io_ports::write_new(path, bytes, false)
    }
}

/// What a write that did not fail actually did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    /// This snapshot's bytes are on disk.
    Written,
    /// A newer snapshot of the same path was already written; this one was
    /// skipped, so its bytes are NOT on disk.
    Superseded,
    /// The file no longer holds what the document was loaded from or last
    /// saved as, so nothing was written (#1826). The caller asks the user.
    DiskChanged(super::DiskDrift),
}

/// A snapshot shared between the write job, its completion message and the
/// commit that records it. One allocation, moved in from the serializer; a
/// clone is a reference count, never a copy of the document.
pub type SharedBytes = Arc<Vec<u8>>;

/// Outcome of one write, carried back to `update`. `revision` is the engine
/// revision the snapshot was taken at. `save_as_from` is the document's old
/// path when this was a Save As (the re-key happens only on success).
#[derive(Debug, Clone)]
pub struct DocumentSaveDone {
    pub path: PathBuf,
    pub revision: u64,
    pub save_as_from: Option<PathBuf>,
    /// The bytes of the snapshot this write was handed. When `result` is
    /// [`SaveOutcome::Written`] these are what reached disk, so the project
    /// git commit records them rather than whatever the file holds by the
    /// time the commit worker runs.
    pub bytes: SharedBytes,
    /// The write's position in the save ledger, so completions that arrive
    /// out of order can be told apart (a commit of an older write must not
    /// replace a newer one's).
    pub sequence: u64,
    pub result: Result<SaveOutcome, String>,
    /// Keeps quit's autosave wait open from the moment the save starts until
    /// this completion is handled (the copy removal it owes is registered
    /// then). It lives in the message, so a completion that is dropped
    /// unhandled releases it instead of hanging the quit. `None` for a
    /// completion not made by a save task.
    pub recovery_hold: Option<crate::autosave::SaveHold>,
}

/// The newest snapshot written to one file under a ledger key, and the exact
/// path it went to. A key holds one entry per distinct file: a different
/// spelling may name a different file, and an older write to that file must
/// not hide a newer write to this one.
struct Newest {
    sequence: u64,
    path: PathBuf,
    /// What that write put on disk, so a later job's disk check accepts it.
    /// `None` once a read of the file made that write's bytes stale.
    hash: Option<super::ContentHash>,
}

/// The fingerprints a save of one file accepts: the baseline, and what this
/// process's own earlier writes to the file put there.
fn known_hashes<'a>(
    baseline: super::ContentHash,
    own_writes: impl Iterator<Item = &'a Newest>,
) -> Vec<super::ContentHash> {
    std::iter::once(baseline)
        .chain(own_writes.filter_map(|newest| newest.hash))
        .collect()
}

#[derive(Default)]
struct Ledger {
    /// Per ledger key: the newest snapshot written to each distinct file.
    /// The inner mutex is held for the whole write, so writes to one file
    /// are serialised and "is a newer snapshot already on disk?" is atomic
    /// with the write itself.
    newest_written: Mutex<HashMap<String, Arc<Mutex<Vec<Newest>>>>>,
    /// Jobs handed out and not yet finished (or dropped unrun).
    in_flight: Mutex<usize>,
    idle: Condvar,
    #[cfg(any(test, feature = "__internal_tests"))]
    observer: barrier_observer::WaitObserver,
    /// Per ledger key: paths whose own-write hashes a read (or a close) made
    /// stale while a job held the slot. The next holder of the slot applies
    /// them, so the update thread never waits on a write.
    stale_hashes: Mutex<HashMap<String, Vec<PathBuf>>>,
    /// Library writes of open projects still running, per ledger key
    /// (`claim.rs`).
    claims: Mutex<HashMap<String, usize>>,
}

/// Apply the stale-hash requests queued under `key` to the slot's records.
fn apply_stale_hashes(ledger: &Ledger, key: &str, files: &mut [Newest]) {
    let Some(paths) = relock(&ledger.stale_hashes).remove(key) else {
        return;
    };
    for newest in files.iter_mut().filter(|n| paths.contains(&n.path)) {
        newest.hash = None;
    }
}

/// The order slot of the files under `key`: whoever writes one holds it for
/// the whole write.
fn order_slot(ledger: &Ledger, key: &str) -> Arc<Mutex<Vec<Newest>>> {
    let mut slots = relock(&ledger.newest_written);
    Arc::clone(slots.entry(key.to_owned()).or_default())
}

fn relock<G>(mutex: &Mutex<G>) -> MutexGuard<'_, G> {
    // The guarded values are plain counters and maps; a panicked writer
    // cannot leave them half-updated.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Blocks until every job handed out so far has finished its write.
#[derive(Clone)]
pub struct SaveBarrier(Arc<Ledger>);

impl SaveBarrier {
    pub fn wait(&self) {
        let mut in_flight = relock(&self.0.in_flight);
        #[cfg(any(test, feature = "__internal_tests"))]
        let counted = self.0.observer.arrive(*in_flight);
        while *in_flight > 0 {
            in_flight = self
                .0
                .idle
                .wait(in_flight)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        #[cfg(any(test, feature = "__internal_tests"))]
        self.0.observer.leave(counted);
    }
}

#[cfg(any(test, feature = "__internal_tests"))]
impl SaveBarrier {
    /// Block until `n` callers are blocked in [`Self::wait`]; panics after a
    /// hang bound instead of deciding a pass.
    pub fn until_waiting(&self, n: usize) {
        self.0.observer.until_waiting(&self.0.in_flight, n);
    }
}

/// Holds [`SaveBarrier::wait`] open while alive: one write that was handed
/// out and has not finished (or was dropped unrun).
pub struct InFlight(Arc<Ledger>);

impl Drop for InFlight {
    fn drop(&mut self) {
        let mut in_flight = relock(&self.0.in_flight);
        *in_flight -= 1;
        if *in_flight == 0 {
            self.0.idle.notify_all();
        }
    }
}

/// What a store's physical write of a job's bytes came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Landing {
    /// The bytes are in the file.
    Written,
    /// The file did not hold the version the job expected; nothing landed.
    Changed(super::DiskDrift),
    /// Nothing landed, or it is not known whether it did: why, as Messages
    /// says it.
    Failed(String),
}

/// How a job's bytes reach its file once it holds the file's slot.
enum PhysicalWrite<'a> {
    /// Through the sink, after the job compared the file itself; `new_file`
    /// lands it only where nothing is.
    Sink { new_file: bool },
    /// Through a store that compares the file itself with the version it is
    /// handed.
    Store(Box<dyn FnOnce(Option<super::ContentHash>) -> Landing + 'a>),
}

/// One blocking write. Run it off the UI thread.
pub struct DocumentSaveJob {
    sink: Arc<dyn DocumentSink>,
    path: PathBuf,
    key: String,
    bytes: SharedBytes,
    sequence: u64,
    ledger: Arc<Ledger>,
    /// What the file held when the document was loaded or last saved. `None`
    /// writes without comparing (Save As, an explicit overwrite).
    expected: Option<super::ContentHash>,
    /// The sequence the path's baseline was recorded at when the job began:
    /// an own write begun before it no longer describes the file.
    baseline_since: u64,
    /// A compared file that is gone is written instead of refused.
    writes_a_missing_file: bool,
    /// The sheet's own file when this is a Save As onto another spelling of
    /// it ([`Self::onto_a_spelling_of`]).
    own_file: Option<PathBuf>,
    _in_flight: InFlight,
}

impl DocumentSaveJob {
    /// Refuse to write (see [`SaveOutcome::DiskChanged`]) unless the file
    /// still holds `expected` or an earlier write of this process.
    pub fn expecting(mut self, expected: Option<super::ContentHash>) -> Self {
        self.expected = expected;
        self
    }

    /// With [`Self::expecting`]: a file that was deleted or moved away is
    /// written, a changed one is still refused (File ▸ Save As onto a sheet's
    /// own file).
    pub fn writing_a_missing_file(mut self) -> Self {
        self.writes_a_missing_file = true;
        self
    }

    /// With [`Self::expecting`]: this path is another spelling of `own_file`,
    /// the sheet's own file (File ▸ Save As, #2677). When the spelling names
    /// a separate file that holds other content, the card names the sheet
    /// only if its own file changed; else the write is refused (#3301).
    pub fn onto_a_spelling_of(mut self, own_file: PathBuf) -> Self {
        self.own_file = Some(own_file);
        self
    }

    /// The snapshot this job writes, shared so the completion message can
    /// carry it back without a copy.
    pub fn bytes(&self) -> SharedBytes {
        Arc::clone(&self.bytes)
    }

    /// Replace the bytes this job writes. For a write whose content only
    /// exists once its worker has prepared it (a project file that lists
    /// libraries created first); the sequence was taken when it began.
    pub fn with_bytes(mut self, bytes: Vec<u8>) -> Self {
        self.bytes = Arc::new(bytes);
        self
    }

    /// This write's place in the ledger's order; pass it back to
    /// [`DocumentSaves::is_newest_begun`] when the completion arrives.
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    /// Write the snapshot unless a newer one for the same file already
    /// reached the sink: that one holds more recent content, so this one
    /// reports [`SaveOutcome::Superseded`] and can never clobber it.
    pub fn run(self) -> Result<SaveOutcome, String> {
        let path = self.path.clone();
        self.run_landing(PhysicalWrite::Sink { new_file: false })?
            .ok_or_else(|| format!("write {}: something is there already", path.display()))
    }

    /// [`Self::run`] with the physical write done by `write`, a store that
    /// compares the file with the version it is handed (write-ledger.md,
    /// Stage C): chosen under the file's slot, so a write of this process
    /// that landed first is no change. This job holds its barrier token and
    /// its file's order slot until `write` returns.
    pub fn run_through(
        self,
        write: impl FnOnce(Option<super::ContentHash>) -> Landing,
    ) -> Result<SaveOutcome, String> {
        let path = self.path.clone();
        self.run_landing(PhysicalWrite::Store(Box::new(write)))?
            .ok_or_else(|| format!("write {}: something is there already", path.display()))
    }

    /// [`Self::run`] for a document that has no file yet: the snapshot lands
    /// only where nothing is, a dangling link included, through
    /// [`DocumentSink::write_new`] (#3750). `Ok(None)` when something is
    /// at the path; it is left as it is.
    pub fn run_as_new_file(self) -> Result<Option<SaveOutcome>, String> {
        self.run_landing(PhysicalWrite::Sink { new_file: true })
    }

    /// The write of [`Self::run`], done by `write` once the job holds its
    /// file's slot; `Ok(None)` says a new file found something there.
    fn run_landing(self, write: PhysicalWrite<'_>) -> Result<Option<SaveOutcome>, String> {
        let slot = order_slot(&self.ledger, &self.key);
        let mut files = relock(&slot);
        apply_stale_hashes(&self.ledger, &self.key, &mut files);
        let matches: Vec<SameFile> = files
            .iter()
            .map(|newest| self.relation_to(&newest.path))
            .collect();
        // Unknown counts as a match here: skipping is the side that cannot
        // overwrite anything.
        let newest_match = files
            .iter()
            .zip(&matches)
            .filter(|(_, relation)| **relation != SameFile::Different)
            .map(|(newest, _)| newest.sequence)
            .max();
        if newest_match.is_some_and(|newest| self.sequence <= newest) {
            return Ok(Some(SaveOutcome::Superseded));
        }
        let new_file = match write {
            PhysicalWrite::Sink { new_file } => new_file,
            PhysicalWrite::Store(write) => {
                match write(self.version_on_file(&files, &matches)) {
                    Landing::Written => {}
                    Landing::Changed(drift) => {
                        if drift == super::DiskDrift::Changed
                            && let Some(expected) = self.expected
                            && let Some(own) = self.separate_own_file()
                        {
                            return self.own_file_drift(own, expected, &files).map(Some);
                        }
                        return Ok(Some(SaveOutcome::DiskChanged(drift)));
                    }
                    Landing::Failed(why) => return Err(why),
                }
                self.record_landed(&mut files, &matches);
                return Ok(Some(SaveOutcome::Written));
            }
        };
        if let Some(expected) = self.expected {
            // A sibling write of this process that already landed is not drift.
            let known = known_hashes(
                expected,
                files
                    .iter()
                    .zip(&matches)
                    .filter(|(_, relation)| **relation == SameFile::Same)
                    .map(|(newest, _)| newest),
            );
            let drift = super::drift_from(&self.path, &known)
                .map_err(|error| format!("read {} before saving: {error}", self.path.display()))?;
            if drift == Some(super::DiskDrift::Changed)
                && let Some(own) = self.separate_own_file()
            {
                return self.own_file_drift(own, expected, &files).map(Some);
            }
            let written_anyway =
                self.writes_a_missing_file && drift == Some(super::DiskDrift::Missing);
            if let Some(drift) = drift.filter(|_| !written_anyway) {
                return Ok(Some(SaveOutcome::DiskChanged(drift)));
            }
        }
        let landed = if new_file {
            self.sink.write_new(&self.path, &self.bytes)
        } else {
            self.sink.write(&self.path, &self.bytes)
        };
        match landed {
            Ok(()) => {}
            Err(error) if new_file && error.kind() == io::ErrorKind::AlreadyExists => {
                return Ok(None);
            }
            Err(error) => return Err(format!("write {}: {error}", self.path.display())),
        }
        self.record_landed(&mut files, &matches);
        Ok(Some(SaveOutcome::Written))
    }

    /// What the file holds as far as this process knows: the newest of its
    /// own writes to this very file still trusted and begun after the
    /// baseline was recorded, else the baseline (what the document was
    /// loaded, read back or last saved as). An outside change is none of
    /// these.
    fn version_on_file(
        &self,
        files: &[Newest],
        matches: &[SameFile],
    ) -> Option<super::ContentHash> {
        let own = files
            .iter()
            .zip(matches)
            .filter(|(newest, relation)| {
                **relation == SameFile::Same && newest.sequence > self.baseline_since
            })
            .filter_map(|(newest, _)| newest.hash.map(|hash| (newest.sequence, hash)))
            .max_by_key(|(sequence, _)| *sequence);
        own.map(|(_, hash)| hash).or(self.expected)
    }

    /// The slot's record of the snapshot that just landed.
    fn record_landed(&self, files: &mut Vec<Newest>, matches: &[SameFile]) {
        let hash = super::ContentHash::of(&self.bytes);
        // Only a confirmed match is this file's record; an Unknown one may
        // belong to another file and must keep its sequence.
        match matches
            .iter()
            .position(|relation| *relation == SameFile::Same)
        {
            Some(index) => {
                files[index].sequence = self.sequence;
                files[index].path = self.path.clone();
                files[index].hash = Some(hash);
            }
            None => files.push(Newest {
                sequence: self.sequence,
                path: self.path.clone(),
                hash: Some(hash),
            }),
        }
    }

    /// The sheet's own file, when this path is another spelling of it that
    /// names a separate file on disk (a case or NFD twin a volume keeps).
    fn separate_own_file(&self) -> Option<&Path> {
        let own = self.own_file.as_deref().filter(|own| *own != self.path)?;
        (self.sink.same_file(&self.path, own) == SameFile::Different).then_some(own)
    }

    /// A Save As onto a separate twin of the sheet's own file found the twin
    /// holding other content: that is no change to the sheet, so the sheet's
    /// own file is compared instead. Changed, the card names the sheet as
    /// for Ctrl+S; unchanged, nothing is written and the reason is returned
    /// for Messages, so no card offers to reload a sheet nobody changed.
    fn own_file_drift(
        &self,
        own: &Path,
        expected: super::ContentHash,
        files: &[Newest],
    ) -> Result<SaveOutcome, String> {
        let own_writes = files.iter().filter(|newest| newest.path == own);
        let known = known_hashes(expected, own_writes);
        let drift = super::drift_from(own, &known)
            .map_err(|error| format!("read {} before saving: {error}", own.display()))?;
        if drift == Some(super::DiskDrift::Changed) {
            return Ok(SaveOutcome::DiskChanged(super::DiskDrift::Changed));
        }
        Err(format!(
            "{} is a separate file from {} on this volume and holds other content; nothing \
             was written. Pick another name, or save the sheet under its own name",
            self.path.display(),
            own.display()
        ))
    }

    /// How this job's path relates to `other`, a spelling an earlier snapshot
    /// went to. The same spelling is always the same file; otherwise ask the
    /// sink (case-twins on a case-sensitive volume are two files, on a
    /// case-insensitive one they are one).
    fn relation_to(&self, other: &Path) -> SameFile {
        if other == self.path {
            SameFile::Same
        } else {
            self.sink.same_file(&self.path, other)
        }
    }
}

/// A save asked for while its file's write was running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowUp {
    /// The spelling that asked.
    pub path: PathBuf,
    /// The save generation of the editor that asked.
    pub generation: u64,
    /// Whether an agent asked (#3835): the follow-up runs after the agent's
    /// request returned, so the ask carries it. Sticky once set.
    pub agent_asked: bool,
}

/// UI-thread bookkeeping for document writes.
pub struct DocumentSaves {
    sink: Arc<dyn DocumentSink>,
    ledger: Arc<Ledger>,
    next_sequence: u64,
    /// Sequence of the newest write begun, per ledger key.
    newest_begun: HashMap<String, u64>,
    /// Writes begun whose completion message has not been handled yet.
    saving: HashMap<String, usize>,
    /// Why the last write to a path failed, until a later one succeeds.
    /// Save All reads it to name the reason per file.
    failures: HashMap<PathBuf, String>,
    /// Saves asked for while their file's write was running, per ledger
    /// key: one follow-up per asking spelling (a sibling spelling may be a
    /// different file with its own editor), run when the write completes.
    /// Each is (spelling, generation, who asked): the bool is `true` when an
    /// agent asked, `false` for the person. A [`FollowUp`] once taken.
    follow_ups: HashMap<String, Vec<(PathBuf, u64, bool)>>,
    /// Spellings whose snapshot was skipped as superseded, per ledger key,
    /// until the last write under the key reports back.
    superseded: HashMap<String, Vec<PathBuf>>,
    /// Last generation handed out by [`Self::mint_generation`].
    generation: u64,
    /// What each open document's file held when it was loaded or last saved
    /// (#1826). Absent for a document no read recorded; its saves are not
    /// compared. Each with the sequence it was recorded at, so an own write
    /// begun before it no longer says what the file holds.
    baselines: HashMap<PathBuf, (super::ContentHash, u64)>,
    /// The file each document resolved to when it was read, symlinks
    /// followed (#1827): two paths with one answer are one document.
    real_paths: HashMap<PathBuf, PathBuf>,
    /// The saves that write through the document store (write-ledger.md,
    /// Stage C).
    port: port::PortSaves,
}

impl DocumentSaves {
    pub fn new(sink: Arc<dyn DocumentSink>) -> Self {
        Self {
            sink,
            ledger: Arc::default(),
            next_sequence: 0,
            newest_begun: HashMap::new(),
            saving: HashMap::new(),
            failures: HashMap::new(),
            follow_ups: HashMap::new(),
            superseded: HashMap::new(),
            generation: 0,
            baselines: HashMap::new(),
            real_paths: HashMap::new(),
            port: port::PortSaves::default(),
        }
    }

    /// What `path` held on disk when its document was loaded or last saved.
    pub fn baseline(&self, path: &Path) -> Option<super::ContentHash> {
        self.baselines.get(path).map(|(hash, _)| *hash)
    }

    /// A write of this process landed: `hash` is what the file holds now.
    pub fn set_baseline(&mut self, path: PathBuf, hash: super::ContentHash) {
        // Its own sequence orders it after every write begun so far.
        self.next_sequence += 1;
        self.baselines.insert(path, (hash, self.next_sequence));
    }

    /// A read of the file (open, reload, restore) took `hash`. Earlier writes
    /// of this process no longer describe the file, so a save stops accepting
    /// their bytes: a file put back to one of them by another program is drift.
    pub fn set_baseline_from_read(&mut self, path: PathBuf, hash: super::ContentHash) {
        self.forget_own_write_hashes(&path);
        self.set_baseline(path, hash);
    }

    /// Stop accepting what this process's earlier writes put in `path`. Never
    /// waits for a running job: when one holds the file's slot the request is
    /// queued and the next holder applies it (see [`Ledger::stale_hashes`]).
    pub fn forget_own_write_hashes(&mut self, path: &Path) {
        let key = order_key(path);
        let slot = relock(&self.ledger.newest_written).get(&key).cloned();
        let Some(slot) = slot else {
            return;
        };
        let mut files = match slot.try_lock() {
            Ok(files) => files,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => {
                relock(&self.ledger.stale_hashes)
                    .entry(key)
                    .or_default()
                    .push(path.to_path_buf());
                return;
            }
        };
        apply_stale_hashes(&self.ledger, &key, &mut files);
        for newest in files.iter_mut().filter(|n| n.path == path) {
            newest.hash = None;
        }
    }

    /// Whether `hash` is a state of `path` this document knew: its baseline,
    /// or what an earlier write of this process put there. Never waits for a
    /// running write (update-thread callers): while one holds the file's slot
    /// an own-write hash cannot be vouched for, so the answer is `false`, the
    /// side that never adopts a foreign change as the baseline.
    pub fn knows(&self, path: &Path, hash: super::ContentHash) -> bool {
        let Some(baseline) = self.baseline(path) else {
            return false;
        };
        if baseline == hash {
            return true;
        }
        let key = order_key(path);
        let Some(slot) = relock(&self.ledger.newest_written).get(&key).cloned() else {
            return false;
        };
        let mut files = match slot.try_lock() {
            Ok(files) => files,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return false,
        };
        apply_stale_hashes(&self.ledger, &key, &mut files);
        known_hashes(baseline, files.iter().filter(|n| n.path == path)).contains(&hash)
    }

    /// Whether `path` still holds what its document was loaded from or last
    /// saved as, or what an earlier write of this process put there. A
    /// blocking read, for the one caller that cannot go through a job.
    pub fn drift_of(&self, path: &Path) -> io::Result<Option<super::DiskDrift>> {
        let Some(baseline) = self.baseline(path) else {
            return Ok(None);
        };
        let slot = relock(&self.ledger.newest_written)
            .get(&order_key(path))
            .cloned();
        let known = match slot {
            Some(slot) => {
                let mut files = relock(&slot);
                apply_stale_hashes(&self.ledger, &order_key(path), &mut files);
                known_hashes(baseline, files.iter().filter(|n| n.path == path))
            }
            None => vec![baseline],
        };
        super::drift_from(path, &known)
    }

    pub fn set_real_path(&mut self, path: PathBuf, real: PathBuf) {
        self.real_paths.insert(path, real);
    }

    /// Another path, still `is_open`, whose document is the file `real`.
    pub fn alias_of(
        &self,
        path: &Path,
        real: &Path,
        is_open: impl Fn(&Path) -> bool,
    ) -> Option<PathBuf> {
        self.real_paths
            .iter()
            .find(|(held, held_real)| {
                held.as_path() != path && held_real.as_path() == real && is_open(held)
            })
            .map(|(held, _)| held.clone())
    }

    /// A document's file was renamed: its content, hence its baseline, is the
    /// same. `new_real` is the renamed file's real path, read by the caller
    /// (a symlink to it must still find the open tab, #1865).
    pub fn rekey_disk_records(&mut self, old: &Path, new: &Path, new_real: Option<PathBuf>) {
        if let Some(hash) = self.baselines.remove(old) {
            self.baselines.insert(new.to_path_buf(), hash);
        }
        self.real_paths.remove(old);
        if let Some(real) = new_real {
            self.real_paths.insert(new.to_path_buf(), real);
        }
    }

    /// Every path a record here names: a recorded failure, a queued
    /// follow-up and the disk records. A folder rename rekeys each one that
    /// lies under the folder (#2970).
    pub fn record_paths(&self) -> impl Iterator<Item = &Path> {
        self.failures
            .keys()
            .chain(self.follow_ups.values().flatten().map(|(path, ..)| path))
            .chain(self.baselines.keys())
            .chain(self.real_paths.keys())
            .map(PathBuf::as_path)
    }

    /// The document at `path` is gone (its tab closed with nothing parked):
    /// a later engine for the file must not compare with its old records.
    pub fn forget_disk_records(&mut self, path: &Path) {
        self.baselines.remove(path);
        self.real_paths.remove(path);
        self.forget_own_write_hashes(path);
    }

    /// Stop comparing saves of `path` with disk, keeping its other records.
    pub fn forget_baseline(&mut self, path: &Path) {
        self.baselines.remove(path);
    }

    /// Hand out a write of `bytes` to `path`. Later snapshots of one path
    /// always win over earlier ones, whatever order the jobs get scheduled.
    pub fn begin(&mut self, path: PathBuf, bytes: Vec<u8>) -> DocumentSaveJob {
        self.next_sequence += 1;
        self.newest_begun
            .insert(order_key(&path), self.next_sequence);
        let in_flight = self.begin_work(path.clone());
        let baseline_since = self.baselines.get(&path).map_or(0, |(_, since)| *since);
        DocumentSaveJob {
            sink: Arc::clone(&self.sink),
            key: order_key(&path),
            path,
            bytes: Arc::new(bytes),
            sequence: self.next_sequence,
            ledger: Arc::clone(&self.ledger),
            expected: None,
            baseline_since,
            writes_a_missing_file: false,
            own_file: None,
            _in_flight: in_flight,
        }
    }

    /// Whether `sequence` is the newest write begun for `path`'s file. Only
    /// that write may declare the in-memory document saved: an older one
    /// finishing says nothing about edits made after the newer began.
    pub fn is_newest_begun(&self, path: &Path, sequence: u64) -> bool {
        self.newest_begun.get(&order_key(path)) == Some(&sequence)
    }

    /// Register a write the caller performs itself (a library container
    /// save): the quit barrier waits for the returned guard to drop, and
    /// [`Self::is_saving`] holds until [`Self::finish`].
    pub fn begin_work(&mut self, path: PathBuf) -> InFlight {
        *self.saving.entry(order_key(&path)).or_default() += 1;
        *relock(&self.ledger.in_flight) += 1;
        InFlight(Arc::clone(&self.ledger))
    }

    /// Remember why the write to `path` failed.
    pub fn record_failure(&mut self, path: PathBuf, reason: String) {
        self.failures.insert(path, reason);
    }

    /// The write to `path` landed: forget an earlier failure.
    pub fn clear_failure(&mut self, path: &Path) {
        self.failures.remove(path);
    }

    pub fn failure(&self, path: &Path) -> Option<&str> {
        self.failures.get(path).map(String::as_str)
    }

    /// A fresh, never-repeated stamp. A container save stamps the editor
    /// with one; its completion only touches an editor still wearing it.
    pub fn mint_generation(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    /// Ask for one more save of `path` once its running write completes.
    /// `generation` is the save generation of the editor that asked, so the
    /// follow-up is dropped if another editor has replaced it by then.
    /// Repeats by the same editor coalesce; `false` when one was already
    /// queued for that editor.
    pub fn queue_follow_up(&mut self, path: PathBuf, generation: u64) -> bool {
        self.queue_follow_up_asked(path, generation, false)
    }

    /// [`Self::queue_follow_up`], noting whether an agent asked. An agent's
    /// ask stays on the queued follow-up when a later ask coalesces into it,
    /// so the follow-up never runs as the person's.
    pub fn queue_follow_up_asked(
        &mut self,
        path: PathBuf,
        generation: u64,
        agent_asked: bool,
    ) -> bool {
        let asked = self.follow_ups.entry(order_key(&path)).or_default();
        match asked.iter_mut().find(|(asking, ..)| *asking == path) {
            Some((_, queued, by_agent)) => {
                let was_agent = *by_agent;
                *by_agent |= agent_asked;
                let changed = *queued != generation || was_agent != *by_agent;
                *queued = generation;
                changed
            }
            None => {
                asked.push((path, generation, agent_asked));
                true
            }
        }
    }

    /// Take every follow-up queued under `path`'s key: each asking spelling
    /// with the generation of the editor that asked, oldest ask first.
    pub fn take_follow_ups(&mut self, path: &Path) -> Vec<(PathBuf, u64)> {
        (self.take_asked_follow_ups(path).into_iter())
            .map(|ask| (ask.path, ask.generation))
            .collect()
    }

    /// [`Self::take_follow_ups`] with whether an agent asked each one.
    pub fn take_asked_follow_ups(&mut self, path: &Path) -> Vec<FollowUp> {
        let asked = self.follow_ups.remove(&order_key(path)).unwrap_or_default();
        (asked.into_iter())
            .map(|(path, generation, agent_asked)| FollowUp {
                path,
                generation,
                agent_asked,
            })
            .collect()
    }

    /// Drop the follow-up queued by exactly `path` (a synchronous save
    /// covers it); a sibling spelling's follow-up stays queued.
    pub fn discard_follow_up(&mut self, path: &Path) {
        let key = order_key(path);
        if let Some(asked) = self.follow_ups.get_mut(&key) {
            asked.retain(|(asking, ..)| asking != path);
            if asked.is_empty() {
                self.follow_ups.remove(&key);
            }
        }
    }

    /// Drop the failure and the queued follow-up of every path `gone`
    /// matches: its document was discarded, closed or renamed.
    pub fn forget_where(&mut self, gone: impl Fn(&Path) -> bool) {
        self.forget_port_saves_where(&gone);
        self.failures.retain(|path, _| !gone(path));
        for asked in self.follow_ups.values_mut() {
            asked.retain(|(path, ..)| !gone(path));
        }
        self.follow_ups.retain(|_, asked| !asked.is_empty());
    }

    /// The completion message for a write to `path` was handled.
    pub fn finish(&mut self, path: &Path) {
        let key = order_key(path);
        if let Some(count) = self.saving.get_mut(&key) {
            *count -= 1;
            if *count == 0 {
                self.saving.remove(&key);
            }
        }
    }

    /// Whether any document write, to any path, has not been reported back
    /// yet. A folder rename refuses to start while one runs.
    pub fn is_any_saving(&self) -> bool {
        !self.saving.is_empty() || !relock(&self.ledger.claims).is_empty()
    }

    /// Whether a write to `path`, under any spelling of it, has not been
    /// reported back yet.
    pub fn is_saving(&self, path: &Path) -> bool {
        let key = order_key(path);
        self.saving.contains_key(&key) || relock(&self.ledger.claims).contains_key(&key)
    }

    /// Remember that `path`'s snapshot was skipped because a newer write to
    /// the same file landed first.
    pub fn defer_superseded(&mut self, path: PathBuf) {
        self.superseded
            .entry(order_key(&path))
            .or_default()
            .push(path);
    }

    /// The spellings recorded by [`Self::defer_superseded`] under `path`'s
    /// key, once no write under it is still owed; empty before that.
    pub fn take_superseded(&mut self, path: &Path) -> Vec<PathBuf> {
        let key = order_key(path);
        if self.saving.contains_key(&key) {
            return Vec::new();
        }
        self.superseded.remove(&key).unwrap_or_default()
    }

    pub fn barrier(&self) -> SaveBarrier {
        SaveBarrier(Arc::clone(&self.ledger))
    }
}

impl Default for DocumentSaves {
    fn default() -> Self {
        Self::new(Arc::new(AtomicFileSink))
    }
}

impl std::fmt::Debug for DocumentSaves {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DocumentSaves")
            .field("saving", &self.saving.len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Case-twin spellings are one file (a case-insensitive volume).
    #[derive(Default)]
    struct Recorder(Mutex<Vec<Vec<u8>>>);

    impl DocumentSink for Recorder {
        fn write(&self, _path: &Path, bytes: &[u8]) -> io::Result<()> {
            relock(&self.0).push(bytes.to_vec());
            Ok(())
        }

        fn same_file(&self, _a: &Path, _b: &Path) -> SameFile {
            SameFile::Same
        }
    }

    /// Records (path, bytes); `relation` answers `same_file` for two paths
    /// that are not spelled identically.
    struct PathRecorder {
        writes: Mutex<Vec<(PathBuf, Vec<u8>)>>,
        relation: Mutex<SameFile>,
    }

    impl PathRecorder {
        fn new(relation: SameFile) -> Arc<Self> {
            Arc::new(Self {
                writes: Mutex::default(),
                relation: Mutex::new(relation),
            })
        }

        fn answer(&self, relation: SameFile) {
            *relock(&self.relation) = relation;
        }

        fn last_bytes_of(&self, path: &Path) -> Option<Vec<u8>> {
            let writes = relock(&self.writes);
            let last = writes.iter().rev().find(|(written, _)| written == path);
            last.map(|(_, bytes)| bytes.clone())
        }
    }

    impl DocumentSink for PathRecorder {
        fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
            relock(&self.writes).push((path.to_path_buf(), bytes.to_vec()));
            Ok(())
        }

        fn same_file(&self, _a: &Path, _b: &Path) -> SameFile {
            *relock(&self.relation)
        }
    }

    #[test]
    fn two_spellings_under_one_key_are_one_file_to_the_ledger() {
        let recorder = Arc::new(Recorder::default());
        let mut saves = DocumentSaves::new(recorder.clone());
        let older = saves.begin("Lib.snxsch".into(), b"old".to_vec());
        let newer = saves.begin("lib.snxsch".into(), b"new".to_vec());
        assert!(saves.is_saving(Path::new("LIB.snxsch")));
        assert_eq!(newer.run().unwrap(), SaveOutcome::Written);
        assert_eq!(older.run().unwrap(), SaveOutcome::Superseded);
        assert_eq!(*relock(&recorder.0), vec![b"new".to_vec()]);
        saves.finish(Path::new("Lib.snxsch"));
        assert!(saves.is_saving(Path::new("lib.snxsch")));
        saves.finish(Path::new("lib.snxsch"));
        assert!(!saves.is_saving(Path::new("lib.snxsch")));
    }

    #[test]
    fn distinct_case_twin_files_under_one_key_are_both_written() {
        let recorder = PathRecorder::new(SameFile::Different);
        let mut saves = DocumentSaves::new(recorder.clone());
        let upper = saves.begin("/w/Lib.snxsch".into(), b"upper".to_vec());
        let lower = saves.begin("/w/lib.snxsch".into(), b"lower".to_vec());
        assert_eq!(lower.run().unwrap(), SaveOutcome::Written);
        assert_eq!(upper.run().unwrap(), SaveOutcome::Written);
        assert_eq!(relock(&recorder.writes).len(), 2);
    }

    #[test]
    fn an_older_write_to_another_file_does_not_hide_a_newer_write_to_this_one() {
        let recorder = PathRecorder::new(SameFile::Different);
        let mut saves = DocumentSaves::new(recorder.clone());
        let x = PathBuf::from("/w/Lib.snxsch");
        let x1 = saves.begin(x.clone(), b"x1".to_vec());
        let x2 = saves.begin(x.clone(), b"x2".to_vec());
        let y3 = saves.begin("/w/lib.snxsch".into(), b"y3".to_vec());
        assert_eq!(y3.run().unwrap(), SaveOutcome::Written);
        assert_eq!(x2.run().unwrap(), SaveOutcome::Written);
        assert_eq!(x1.run().unwrap(), SaveOutcome::Superseded);
        assert_eq!(recorder.last_bytes_of(&x), Some(b"x2".to_vec()));
    }

    #[test]
    fn an_unknown_relation_never_overwrites_another_files_record() {
        let recorder = PathRecorder::new(SameFile::Different);
        let mut saves = DocumentSaves::new(recorder.clone());
        let y2 = saves.begin("/w/lib.snxsch".into(), b"y2".to_vec());
        let y3 = saves.begin("/w/lib.snxsch".into(), b"y3".to_vec());
        let x4 = saves.begin("/w/Lib.snxsch".into(), b"x4".to_vec());
        assert_eq!(y3.run().unwrap(), SaveOutcome::Written);
        // X and Y cannot be compared: X is newer, so it is written, but it
        // must not take over Y's record.
        recorder.answer(SameFile::Unknown);
        assert_eq!(x4.run().unwrap(), SaveOutcome::Written);
        // The comparison now works and says they differ; Y's own record
        // (sequence 3) must still stand.
        recorder.answer(SameFile::Different);
        assert_eq!(y2.run().unwrap(), SaveOutcome::Superseded);
    }

    #[test]
    fn the_newest_of_several_matching_records_decides() {
        let recorder = PathRecorder::new(SameFile::Different);
        let mut saves = DocumentSaves::new(recorder.clone());
        let x1 = saves.begin("/w/Lib.snxsch".into(), b"x1".to_vec());
        let c2 = saves.begin("/w/LIB.snxsch".into(), b"c2".to_vec());
        let y3 = saves.begin("/w/lib.snxsch".into(), b"y3".to_vec());
        x1.run().unwrap();
        y3.run().unwrap();
        // Both records now match C as Unknown; the first is older (1), the
        // second newer (3): C (2) is behind the newest and must be skipped.
        recorder.answer(SameFile::Unknown);
        assert_eq!(c2.run().unwrap(), SaveOutcome::Superseded);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn real_case_twin_files_on_a_case_sensitive_volume_both_land() {
        let dir = tempfile::tempdir().unwrap();
        let (upper, lower) = (dir.path().join("Lib.snxsch"), dir.path().join("lib.snxsch"));
        std::fs::write(&upper, b"x").unwrap();
        std::fs::write(&lower, b"x").unwrap();
        let mut saves = DocumentSaves::default();
        let older = saves.begin(upper.clone(), b"upper".to_vec());
        let newer = saves.begin(lower.clone(), b"lower".to_vec());
        assert_eq!(newer.run().unwrap(), SaveOutcome::Written);
        assert_eq!(older.run().unwrap(), SaveOutcome::Written);
        assert_eq!(std::fs::read(&upper).unwrap(), b"upper");
        assert_eq!(std::fs::read(&lower).unwrap(), b"lower");
    }

    #[test]
    fn an_older_snapshot_scheduled_last_never_overwrites_a_newer_one() {
        let recorder = Arc::new(Recorder::default());
        let mut saves = DocumentSaves::new(recorder.clone());
        let older = saves.begin("a.snxsch".into(), b"old".to_vec());
        let newer = saves.begin("a.snxsch".into(), b"new".to_vec());
        assert_eq!(newer.run().unwrap(), SaveOutcome::Written);
        assert_eq!(older.run().unwrap(), SaveOutcome::Superseded);
        assert_eq!(*relock(&recorder.0), vec![b"new".to_vec()]);
    }

    #[test]
    fn snapshots_in_order_both_land_and_other_paths_are_independent() {
        let recorder = Arc::new(Recorder::default());
        let mut saves = DocumentSaves::new(recorder.clone());
        let first = saves.begin("a.snxsch".into(), b"1".to_vec());
        let other = saves.begin("b.snxsch".into(), b"x".to_vec());
        let second = saves.begin("a.snxsch".into(), b"2".to_vec());
        other.run().unwrap();
        first.run().unwrap();
        second.run().unwrap();
        assert_eq!(
            *relock(&recorder.0),
            vec![b"x".to_vec(), b"1".to_vec(), b"2".to_vec()]
        );
    }

    #[test]
    fn is_saving_holds_until_the_completion_is_handled() {
        let mut saves = DocumentSaves::new(Arc::new(Recorder::default()));
        let job = saves.begin("a.snxsch".into(), Vec::new());
        job.run().unwrap();
        assert!(saves.is_saving(Path::new("a.snxsch")));
        saves.finish(Path::new("a.snxsch"));
        assert!(!saves.is_saving(Path::new("a.snxsch")));
    }

    #[test]
    fn forgetting_a_path_drops_its_failure_and_follow_up_only() {
        let mut saves = DocumentSaves::new(Arc::new(Recorder::default()));
        saves.record_failure("a.snxsym".into(), "disk full".into());
        saves.record_failure("b.snxsym".into(), "disk full".into());
        assert!(saves.queue_follow_up("a.snxsym".into(), 1));
        assert!(
            !saves.queue_follow_up("a.snxsym".into(), 1),
            "repeats coalesce"
        );
        saves.forget_where(|p| p == Path::new("a.snxsym"));
        assert!(saves.failure(Path::new("a.snxsym")).is_none());
        assert!(saves.take_follow_ups(Path::new("a.snxsym")).is_empty());
        assert_eq!(saves.failure(Path::new("b.snxsym")), Some("disk full"));
    }

    /// #3835: an agent's ask stays on the follow-up a later ask of the same
    /// editor coalesces into, and only a new fact counts as a change.
    #[test]
    fn an_agents_follow_up_stays_the_agents_when_the_person_asks_again() {
        let mut saves = DocumentSaves::new(Arc::new(Recorder::default()));
        let path = PathBuf::from("a.snxfpt");
        assert!(saves.queue_follow_up_asked(path.clone(), 1, false));
        assert!(
            saves.queue_follow_up_asked(path.clone(), 1, true),
            "the agent's ask is new: a change"
        );
        assert!(
            !saves.queue_follow_up_asked(path.clone(), 1, false),
            "the person's repeat changes nothing"
        );
        assert_eq!(
            saves.take_asked_follow_ups(&path),
            vec![FollowUp {
                path,
                generation: 1,
                agent_asked: true,
            }]
        );
    }

    #[test]
    fn the_barrier_waits_for_an_unfinished_job() {
        let mut saves = DocumentSaves::new(Arc::new(Recorder::default()));
        let job = saves.begin("a.snxsch".into(), Vec::new());
        let barrier = saves.barrier();
        let (tx, rx) = std::sync::mpsc::channel();
        let observer = barrier.clone();
        let waiter = std::thread::spawn(move || {
            barrier.wait();
            tx.send(()).unwrap();
        });
        observer.until_waiting(1);
        assert!(rx.try_recv().is_err(), "the wait ended with a job unrun");
        job.run().unwrap();
        // Fails a barrier that never opens; never decides a pass.
        const OPENS: std::time::Duration = std::time::Duration::from_secs(5);
        rx.recv_timeout(OPENS)
            .expect("the barrier opens once the job ran");
        waiter.join().unwrap();
    }

    #[test]
    fn a_job_sees_an_earlier_write_of_this_process_as_no_drift() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.snxsch");
        std::fs::write(&path, b"disk").unwrap();
        let baseline = Some(super::super::ContentHash::of(b"disk"));
        let mut saves = DocumentSaves::default();
        let first = saves
            .begin(path.clone(), b"one".to_vec())
            .expecting(baseline);
        let second = saves
            .begin(path.clone(), b"two".to_vec())
            .expecting(baseline);
        assert_eq!(first.run().unwrap(), SaveOutcome::Written);
        assert_eq!(second.run().unwrap(), SaveOutcome::Written);
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
    }

    #[test]
    fn a_job_refuses_a_file_changed_by_another_program() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.snxsch");
        std::fs::write(&path, b"theirs").unwrap();
        let baseline = Some(super::super::ContentHash::of(b"disk"));
        let mut saves = DocumentSaves::default();
        let job = saves
            .begin(path.clone(), b"mine".to_vec())
            .expecting(baseline);
        assert_eq!(
            job.run().unwrap(),
            SaveOutcome::DiskChanged(super::super::DiskDrift::Changed)
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"theirs");
    }

    /// A job told to write a missing file writes one that is gone and still
    /// refuses one that changed or whose folder is gone; without it a gone
    /// file is refused.
    #[test]
    fn writing_a_missing_file_writes_a_gone_file_and_refuses_a_changed_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.snxsch");
        let baseline = Some(super::super::ContentHash::of(b"disk"));
        let mut saves = DocumentSaves::default();
        let plain = saves
            .begin(path.clone(), b"mine".to_vec())
            .expecting(baseline);
        assert_eq!(
            plain.run().unwrap(),
            SaveOutcome::DiskChanged(super::super::DiskDrift::Missing)
        );
        assert!(!path.exists());

        let gone = saves
            .begin(path.clone(), b"mine".to_vec())
            .expecting(baseline)
            .writing_a_missing_file();
        assert_eq!(gone.run().unwrap(), SaveOutcome::Written);
        assert_eq!(std::fs::read(&path).unwrap(), b"mine");

        std::fs::write(&path, b"theirs").unwrap();
        let changed = saves
            .begin(path.clone(), b"again".to_vec())
            .expecting(baseline)
            .writing_a_missing_file();
        assert_eq!(
            changed.run().unwrap(),
            SaveOutcome::DiskChanged(super::super::DiskDrift::Changed)
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"theirs");

        // Only a gone file is written; a gone folder is still refused.
        let in_gone_folder = dir.path().join("gone").join("a.snxsch");
        let folder = saves
            .begin(in_gone_folder, b"mine".to_vec())
            .expecting(baseline)
            .writing_a_missing_file();
        assert_eq!(
            folder.run().unwrap(),
            SaveOutcome::DiskChanged(super::super::DiskDrift::FolderMissing)
        );
        assert!(!dir.path().join("gone").exists());
    }

    /// #3301: a Save As onto a spelling of the sheet's own file that names a
    /// separate file holding other content compares the sheet's own file:
    /// unchanged, the write is refused with a reason and no drift; changed,
    /// it is the sheet's drift. One file, or a gone twin, keeps the old rule.
    #[test]
    fn a_separate_twin_of_the_own_file_compares_the_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("own.snxsch");
        let twin = dir.path().join("twin.snxsch");
        std::fs::write(&own, b"disk").unwrap();
        std::fs::write(&twin, b"theirs").unwrap();
        let baseline = Some(super::super::ContentHash::of(b"disk"));
        let sink = PathRecorder::new(SameFile::Different);
        let mut saves = DocumentSaves::new(sink.clone());
        let mut onto_twin = || {
            saves
                .begin(twin.clone(), b"mine".to_vec())
                .expecting(baseline)
                .writing_a_missing_file()
                .onto_a_spelling_of(own.clone())
                .run()
        };
        let refused = onto_twin().expect_err("refused");
        assert!(refused.contains("is a separate file from"), "{refused}");
        std::fs::write(&own, b"changed").unwrap();
        let changed = super::super::DiskDrift::Changed;
        assert_eq!(onto_twin(), Ok(SaveOutcome::DiskChanged(changed)));
        sink.answer(SameFile::Same);
        std::fs::write(&own, b"disk").unwrap();
        assert_eq!(onto_twin(), Ok(SaveOutcome::DiskChanged(changed)));
        assert_eq!(sink.last_bytes_of(&twin), None, "nothing was written");
        std::fs::remove_file(&twin).unwrap();
        sink.answer(SameFile::Different);
        assert_eq!(onto_twin(), Ok(SaveOutcome::Written));
        assert_eq!(sink.last_bytes_of(&twin), Some(b"mine".to_vec()));
    }

    /// A sink whose write stays open until the test releases it.
    struct GatedSink {
        entered: Mutex<std::sync::mpsc::Sender<()>>,
        release: Mutex<std::sync::mpsc::Receiver<()>>,
    }

    impl DocumentSink for GatedSink {
        fn write(&self, _path: &Path, _bytes: &[u8]) -> io::Result<()> {
            relock(&self.entered).send(()).unwrap();
            relock(&self.release).recv().unwrap();
            Ok(())
        }
    }

    #[test]
    fn a_read_does_not_wait_for_a_running_write_and_its_update_still_lands() {
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let mut saves = DocumentSaves::new(Arc::new(GatedSink {
            entered: Mutex::new(entered_tx),
            release: Mutex::new(release_rx),
        }));
        let path = PathBuf::from("a.snxsch");
        let job = saves.begin(path.clone(), b"mine".to_vec());
        let running = std::thread::spawn(move || job.run());
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the write started");
        let read = super::super::ContentHash::of(b"read from disk");

        let (done_tx, done_rx) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                saves.set_baseline_from_read(path.clone(), read);
                done_tx.send(()).unwrap();
            });
            let returned = done_rx
                .recv_timeout(std::time::Duration::from_secs(2))
                .is_ok();
            release_tx.send(()).unwrap();
            assert!(returned, "set_baseline_from_read waited for the write");
        });
        assert_eq!(running.join().unwrap().unwrap(), SaveOutcome::Written);

        // The deferred update landed: the write that ran meanwhile is no
        // longer a fingerprint a later save accepts.
        assert_eq!(saves.baseline(&path), Some(read));
        assert!(!saves.knows(&path, super::super::ContentHash::of(b"mine")));
        assert!(saves.knows(&path, read));
    }

    #[test]
    fn knows_does_not_wait_for_a_running_write_and_refuses_an_unvouched_hash() {
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let mut saves = DocumentSaves::new(Arc::new(GatedSink {
            entered: Mutex::new(entered_tx),
            release: Mutex::new(release_rx),
        }));
        let path = PathBuf::from("a.snxsch");
        let base = super::super::ContentHash::of(b"base");
        saves.set_baseline(path.clone(), base);
        let job = saves.begin(path.clone(), b"mine".to_vec());
        let running = std::thread::spawn(move || job.run());
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the write started");

        let (done_tx, done_rx) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let other = super::super::ContentHash::of(b"foreign");
                done_tx
                    .send((saves.knows(&path, base), saves.knows(&path, other)))
                    .unwrap();
            });
            let answer = done_rx.recv_timeout(std::time::Duration::from_secs(2));
            release_tx.send(()).unwrap();
            assert_eq!(
                answer,
                Ok((true, false)),
                "knows waited or adopted a foreign hash"
            );
        });
        running.join().unwrap().unwrap();
    }

    #[test]
    fn forgetting_a_documents_records_drops_baseline_real_path_and_own_writes() {
        let mut saves = DocumentSaves::new(Arc::new(Recorder::default()));
        let path = PathBuf::from("a.snxsch");
        saves.begin(path.clone(), b"mine".to_vec()).run().unwrap();
        let base = super::super::ContentHash::of(b"base");
        saves.set_baseline(path.clone(), base);
        saves.set_real_path(path.clone(), PathBuf::from("/real/a.snxsch"));
        assert!(saves.knows(&path, super::super::ContentHash::of(b"mine")));

        saves.forget_disk_records(&path);

        assert_eq!(saves.baseline(&path), None);
        assert_eq!(
            saves.alias_of(Path::new("b"), Path::new("/real/a.snxsch"), |_| true),
            None
        );
        saves.set_baseline(path.clone(), base);
        assert!(
            !saves.knows(&path, super::super::ContentHash::of(b"mine")),
            "an earlier write of a closed document is not accepted by a later one"
        );
    }

    #[test]
    fn a_rename_re_derives_the_real_path() {
        let mut saves = DocumentSaves::new(Arc::new(Recorder::default()));
        saves.set_real_path("old.snxsch".into(), "/real/old.snxsch".into());
        saves.rekey_disk_records(
            Path::new("old.snxsch"),
            Path::new("new.snxsch"),
            Some("/real/new.snxsch".into()),
        );
        let alias = saves.alias_of(Path::new("link"), Path::new("/real/new.snxsch"), |_| true);
        assert_eq!(alias, Some(PathBuf::from("new.snxsch")));
        let stale = saves.alias_of(Path::new("link"), Path::new("/real/old.snxsch"), |_| true);
        assert_eq!(stale, None);
    }

    /// Decision 1 Stage A: a rename moves the baseline, but the own-write
    /// record stays in the ledger under the old order key.
    #[test]
    fn a_rename_moves_the_baseline_but_leaves_the_own_write_record_on_the_old_path() {
        let mut saves = DocumentSaves::new(Arc::new(Recorder::default()));
        let (old, new) = (PathBuf::from("old.snxsch"), PathBuf::from("new.snxsch"));
        let mine = super::super::ContentHash::of(b"mine");
        let other = super::super::ContentHash::of(b"other");
        saves.begin(old.clone(), b"mine".to_vec()).run().unwrap();
        saves.set_baseline(old.clone(), mine);

        saves.rekey_disk_records(&old, &new, None);

        assert_eq!(saves.baseline(&new), Some(mine));
        assert_eq!(saves.baseline(&old), None);
        saves.set_baseline(new.clone(), other);
        assert!(
            !saves.knows(&new, mine),
            "the record did not move to the new path"
        );
        saves.set_baseline(old.clone(), other);
        assert!(
            saves.knows(&old, mine),
            "the record is still kept for the old path"
        );
    }

    #[test]
    #[ignore = "decision 1 Stage A: suspected bug, rekey_disk_records leaves the own-write record under the old key; see ADR-0006 port design decision 1 (Stage A)"]
    fn after_a_rename_a_later_file_at_the_old_name_is_not_accepted_as_an_own_write() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old.snxsch"), dir.path().join("new.snxsch"));
        let mut saves = DocumentSaves::default();
        saves.begin(old.clone(), b"mine".to_vec()).run().unwrap();
        std::fs::rename(&old, &new).unwrap();
        saves.rekey_disk_records(&old, &new, None);
        // Another file appears at the old name holding the same bytes, and a
        // document there knows a different state of it.
        std::fs::write(&old, b"mine").unwrap();
        let base = Some(super::super::ContentHash::of(b"base"));

        let job = saves.begin(old.clone(), b"later".to_vec()).expecting(base);

        assert_eq!(
            job.run().unwrap(),
            SaveOutcome::DiskChanged(super::super::DiskDrift::Changed),
            "the renamed file's own write was accepted for the file now at the old name"
        );
    }

    #[test]
    fn final_sigma_long_s_and_nfd_spellings_share_one_order_slot() {
        // Each pair is one file to the identity fold (#3651).
        let pairs = [
            ("/w/\u{3c3}.snxsch", "/w/\u{3c2}.snxsch"),
            ("/w/\u{17f}heet.snxsch", "/w/sheet.snxsch"),
            ("/w/caf\u{e9}.snxsch", "/w/cafe\u{301}.snxsch"),
        ];
        for (older_spelling, newer_spelling) in pairs {
            let recorder = Arc::new(Recorder::default());
            let mut saves = DocumentSaves::new(recorder.clone());
            let older = saves.begin(older_spelling.into(), b"old".to_vec());
            let newer = saves.begin(newer_spelling.into(), b"new".to_vec());
            assert_eq!(newer.run().unwrap(), SaveOutcome::Written);
            assert_eq!(
                older.run().unwrap(),
                SaveOutcome::Superseded,
                "the older write to {older_spelling:?} landed over {newer_spelling:?}"
            );
            assert_eq!(*relock(&recorder.0), vec![b"new".to_vec()]);
        }
    }

    #[test]
    fn the_order_key_merges_every_pair_any_case_fold_identifies() {
        use signex_types::path_key::{CaseFold, fold_key};

        // Letters whose case or normal form the identity fold merges, the
        // Kelvin and Angstrom look-alikes, U+0345 (a combining mark whose
        // fold is a letter), a separator and a dot; every name up to three.
        let alphabet: Vec<char> = "aAsS\u{17f}\u{3c3}\u{3c2}\u{3a3}\u{3b9}\u{399}\u{345}\u{1fbe}\
             \u{1fb3}\u{1fb4}\u{3b1}e\u{e9}\u{c9}\u{301}\u{e5}\u{c5}\u{212b}kK\u{212a}\u{df}\
             \u{1e9e}iI\u{130}\u{307}\u{1c4}\u{1c5}\u{1c6}\\."
            .chars()
            .collect();
        let mut level = vec![String::new()];
        let mut names = Vec::new();
        for _ in 0..3 {
            level = level
                .iter()
                .flat_map(|name| alphabet.iter().map(move |c| format!("{name}{c}")))
                .collect();
            names.extend(level.iter().cloned());
        }
        let folds = (0..8u8).map(|bits| CaseFold {
            fold_case: bits & 1 != 0,
            backslash_is_separator: bits & 2 != 0,
            normalize_unicode: bits & 4 != 0,
        });
        let folds: Vec<CaseFold> = folds.collect();
        for name in names.iter().filter(|name| *name != "." && *name != "..") {
            let path = format!("/w/{name}");
            let key = order_key(Path::new(&path));
            for &fold in &folds {
                // Two paths with one identity key under `fold` share the
                // order key of that identity key.
                let identity = fold_key(Path::new(&path), fold);
                assert_eq!(
                    order_key(Path::new(&identity)),
                    key,
                    "{path:?} and {identity:?} are one file under {fold:?}"
                );
            }
        }
    }
}
