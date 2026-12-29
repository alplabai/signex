//! The watch on the files of the open sheets and boards (#1877), as core
//! operations of [`DocumentState`]: which files a poll reads, and which of
//! the changes it found the user is told about. The app side, which reads
//! the files and shows the card, is `handlers/document_files/disk_poll.rs`.

use std::collections::HashSet;
use std::path::PathBuf;

use super::DocumentState;
use crate::app::TabKind;
use crate::app::handlers::document_files::{DiskCheck, DiskRead};
use crate::persist::DiskDrift;

impl DocumentState {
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
