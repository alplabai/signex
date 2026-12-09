//! Consent tickets as the core holds them (ADR-0008 D7): the revisions a
//! ticket hashes, every document of a request's footprint, which in SS-0b is
//! its whole project (D10); and the ticket operations the agent channel
//! calls.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use signex_commands::admission::{RuleId, Subject};
use signex_io::ContentHash;

use super::DocumentState;
use crate::app::core::ports::admission::FootprintRevision;

impl DocumentState {
    /// Every open document of the project whose file is `project` (`None`:
    /// the documents of no project), the project file included: each with
    /// its held revision (a sheet's or a board's) and the count of changes
    /// marked on it. A document never changed since boot and not held is
    /// absent, and stays so until it changes.
    pub(crate) fn footprint_revisions(&self, project: Option<&Path>) -> Vec<FootprintRevision> {
        let paths: BTreeSet<&PathBuf> = (self.engines.keys())
            .chain(self.pcb_revisions.keys())
            .chain(self.dirty_docs.changes.keys())
            .chain(self.dirty_docs.paths.iter())
            .collect();
        paths
            .into_iter()
            .filter(|path| {
                let owner = self
                    .document_project(path)
                    .map(|owner| owner.path.as_path());
                owner == project || Some(path.as_path()) == project
            })
            .map(|path| {
                let held = (self.engines.get(path).map(signex_engine::Engine::revision))
                    .or_else(|| self.pcb_revisions.get(path).copied());
                let changes = self.dirty_docs.changes.get(path).copied().unwrap_or(0);
                (path.clone(), held, changes)
            })
            .collect()
    }

    /// An Ask opens consent ticket `ticket` for the request hashing to
    /// `hash`, asked for `requester`.
    pub(crate) fn ask_consent(&mut self, ticket: u64, hash: ContentHash, requester: &Subject) {
        self.admission.ask_consent(ticket, hash, requester);
    }

    /// The `answer` call on `ticket` by `by`: recorded, or the rule that
    /// refuses it.
    pub(crate) fn record_answer(
        &mut self,
        ticket: u64,
        by: &Subject,
        allow: bool,
    ) -> Result<(), RuleId> {
        self.admission.record_answer(ticket, by, allow)
    }

    /// The request on `ticket` uses its recorded answer, once.
    pub(crate) fn take_consent(&mut self, ticket: u64, hash: ContentHash) -> Result<(), RuleId> {
        self.admission.take_consent(ticket, hash)
    }

    /// The Ask on `ticket` ended without an answer.
    pub(crate) fn withdraw_consent(&mut self, ticket: u64) {
        self.admission.withdraw_consent(ticket);
    }
}
