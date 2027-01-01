//! The watch on the files of the open sheets and boards (#1877), as core
//! operations of [`DocumentState`]: which files a poll reads, and which of
//! the changes it found the user is told about. The app side, which reads
//! the files and shows the card, is `handlers/document_files/disk_poll.rs`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::DocumentState;
use crate::app::TabKind;
use crate::persist::{ContentHash, DiskDrift};

/// What one read of a document's file found: its fingerprint, or why there is none.
pub type DiskObservation = Result<ContentHash, DiskDrift>;

/// Length and modification time of a file when it was last read in full.
pub type PollStamp = (u64, SystemTime);

/// One file to poll, with its stamp and hash at its last full read.
pub type DiskCheck = (PathBuf, Option<(PollStamp, ContentHash)>);

/// One polled file: what it held, and its stamp when that read can be reused.
pub type DiskRead = (PathBuf, DiskObservation, Option<PollStamp>);

/// Poll bookkeeping, owned by `DocumentState`.
#[derive(Default)]
pub struct DiskPoll {
    in_flight: bool,
    /// Baselines as the running pass started; an observation whose baseline
    /// moved since (a save landed meanwhile) is stale and dropped.
    started_with: HashMap<PathBuf, ContentHash>,
    /// The change already reported per path; a poll that sees the same file
    /// again stays quiet.
    reported: HashMap<PathBuf, DiskObservation>,
    /// Stamp and hash at each path's last full read: a file that still looks
    /// the same is not read again.
    stamps: HashMap<PathBuf, (PollStamp, ContentHash)>,
    /// Paths whose Reload read is running; the file differs from the baseline
    /// until it lands, which is not a new change.
    reloading: HashSet<PathBuf>,
    /// Branch switches started so far, landed or refused: a refused one may
    /// have moved files and put them back, which `documents_epoch` does not
    /// count.
    branch_switches: u64,
    /// Reload reads started so far.
    reloads: u64,
    /// The number of the last one of each path.
    reloaded: HashMap<PathBuf, u64>,
    /// `DocumentState::sheet_content_epoch` when a branch switch last changed
    /// files: what was read from a sheet's file before it no longer holds.
    sheet_files_changed_at: u64,
}

impl DiskPoll {
    /// Fold one observation in; true when it is a change not yet reported.
    /// `known` is whether the document knew that state of the file.
    fn observe(&mut self, path: PathBuf, seen: DiskObservation, known: bool) -> bool {
        if known {
            self.reported.remove(&path);
            return false;
        }
        self.reported.insert(path, seen) != Some(seen)
    }

    /// A Reload read of `path` began.
    pub(super) fn begin_reload(&mut self, path: PathBuf) {
        self.reloads += 1;
        self.reloaded.insert(path.clone(), self.reloads);
        self.reloading.insert(path);
    }

    /// The Reload read of `path` finished, whatever its outcome.
    pub(super) fn end_reload(&mut self, path: &Path) {
        self.reloading.remove(path);
    }

    /// The documents whose Reload read is running.
    pub(super) fn reloading(&self) -> impl Iterator<Item = &Path> {
        self.reloading.iter().map(PathBuf::as_path)
    }

    /// A branch switch starts and may change any file of its repository.
    pub(super) fn note_branch_switch(&mut self) {
        self.branch_switches += 1;
    }

    pub(super) fn branch_switches(&self) -> u64 {
        self.branch_switches
    }

    /// `DocumentState::sheet_content_epoch` when a branch switch last changed
    /// files.
    pub(super) fn sheet_files_changed_at(&self) -> u64 {
        self.sheet_files_changed_at
    }

    pub(super) fn reloads(&self) -> u64 {
        self.reloads
    }

    /// The documents whose Reload read began after `reloads` counted
    /// `earlier`.
    pub(super) fn reloaded_since(&self, earlier: u64) -> impl Iterator<Item = &Path> {
        (self.reloaded.iter())
            .filter(move |(_, number)| **number > earlier)
            .map(|(path, _)| path.as_path())
    }
}

impl DocumentState {
    /// A branch switch changed files: a sheet that is not open changed with
    /// them, which no edit counts.
    pub(crate) fn note_sheet_files_changed(&mut self) {
        self.note_sheet_edit();
        self.disk_poll.sheet_files_changed_at = self.sheet_content_epoch;
    }

    /// Whether the sheets' files are still those a read started at the sheet
    /// content count `epoch` found.
    pub(crate) fn has_sheet_files_of(&self, epoch: u64) -> bool {
        epoch >= self.disk_poll.sheet_files_changed_at
    }

    /// Start a poll: the files to read, each with what its last full read
    /// found. Empty, and nothing started, while the last poll still runs or
    /// when there is no file to read.
    pub(crate) fn begin_disk_poll(&mut self) -> Vec<DiskCheck> {
        // A running branch switch is not an outside change.
        if self.disk_poll.in_flight || self.branch_switch.is_some() {
            return Vec::new();
        }
        let paths = self.files_to_poll();
        if paths.is_empty() {
            return Vec::new();
        }
        self.disk_poll.started_with = paths
            .iter()
            .filter_map(|path| Some((path.clone(), self.document_saves.baseline(path)?)))
            .collect();
        self.disk_poll.in_flight = true;
        paths
            .into_iter()
            .map(|path| {
                let last = self.disk_poll.stamps.get(&path).copied();
                (path, last)
            })
            .collect()
    }

    fn files_to_poll(&self) -> Vec<PathBuf> {
        // A parked sheet has no tab but is an open document all the same.
        let mut paths: Vec<PathBuf> = self
            .tabs
            .iter()
            .filter(|tab| matches!(tab.kind, TabKind::Schematic | TabKind::Pcb))
            .map(|tab| &tab.path)
            .chain(self.engines.keys())
            .filter(|path| self.document_saves.baseline(path).is_some())
            .filter(|path| !self.document_saves.is_saving(path))
            .filter(|path| !self.disk_poll.reloading.contains(*path))
            .filter(|path| !self.pending_restores.contains(path))
            // Its file goes, or gets a new name, by the app's own hand.
            .filter(|path| self.pending_path_ops.blocking_save(path).is_none())
            .cloned()
            .collect();
        paths.sort();
        paths.dedup();
        paths
    }

    /// The poll [`Self::begin_disk_poll`] started ended. Returns the change to
    /// tell the user about: one at most, and none while a card is up
    /// (`is_card_up`). A change held back is told by a later poll.
    pub(crate) fn disk_poll_ended(
        &mut self,
        seen: Vec<DiskRead>,
        is_card_up: bool,
    ) -> Option<(PathBuf, DiskDrift)> {
        self.disk_poll.in_flight = false;
        let started_with = std::mem::take(&mut self.disk_poll.started_with);
        let mut told = None;
        for (path, observed, stamp) in seen {
            match (stamp, observed) {
                (Some(stamp), Ok(hash)) => {
                    self.disk_poll.stamps.insert(path.clone(), (stamp, hash))
                }
                _ => self.disk_poll.stamps.remove(&path),
            };
            let open =
                self.engines.contains_key(&path) || self.tabs.iter().any(|tab| tab.path == path);
            // A write, rename or delete begun since the read owns the file's
            // state now; a later tick reads it again.
            let in_switch = self
                .branch_switch
                .as_ref()
                .is_some_and(|root| path.starts_with(root));
            if !open
                || in_switch
                || self.document_saves.is_saving(&path)
                || self.disk_poll.reloading.contains(&path)
                || self.pending_restores.contains(&path)
                || self.pending_path_ops.blocking_save(&path).is_some()
                || started_with.get(&path).copied() != self.document_saves.baseline(&path)
            {
                continue;
            }
            let known = observed.is_ok_and(|hash| self.document_saves.knows(&path, hash));
            // A card already up keeps the slot; leave the change unreported so
            // a later tick raises it once the slot is free.
            if !known && (is_card_up || told.is_some()) {
                continue;
            }
            if !self.disk_poll.observe(path.clone(), observed, known) {
                continue;
            }
            // What the card shows is what its Overwrite may replace.
            self.document_saves.note_seen_version(&path, observed.ok());
            told = Some((path, observed.err().unwrap_or(DiskDrift::Changed)));
        }
        self.forget_closed_files();
        told
    }

    /// A closed document's poll bookkeeping goes with it.
    fn forget_closed_files(&mut self) {
        let open: HashSet<&PathBuf> = (self.tabs.iter().map(|tab| &tab.path))
            .chain(self.engines.keys())
            .collect();
        self.disk_poll.stamps.retain(|p, _| open.contains(p));
        self.disk_poll.reported.retain(|p, _| open.contains(p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_reported_once_and_again_only_when_the_file_changes_again() {
        let mut poll = DiskPoll::default();
        let path = PathBuf::from("a.snxsch");
        let one = Ok(ContentHash::of(b"one"));
        let two = Ok(ContentHash::of(b"two"));
        assert!(poll.observe(path.clone(), one, false));
        assert!(!poll.observe(path.clone(), one, false));
        assert!(poll.observe(path.clone(), two, false));
        // Back to a state the document knows (reload / save): re-armed.
        assert!(!poll.observe(path.clone(), one, true));
        assert!(poll.observe(path, one, false));
    }
}
