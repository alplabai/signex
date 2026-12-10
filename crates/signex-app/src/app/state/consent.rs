//! Consent tickets as the core holds them (ADR-0008 D7): the revisions a
//! ticket hashes, every document of a request's footprint, which in SS-0b is
//! its whole project (D10); and the ticket operations the agent channel
//! calls. The core looks a ticket up and checks it against the hash it
//! computes itself; the adapter passes only the request and its project.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use signex_commands::admission::{RuleId, Subject};
use signex_io::ContentHash;

use super::DocumentState;
use crate::app::core::ports::admission::{
    ConsentProof, ConsentRequest, FootprintRevision, request_hash,
};

impl DocumentState {
    /// Every document of the project whose file is `project` (`None`: the
    /// documents of no project), by [`Self::project_of`], the project file
    /// included: each with the revision it holds itself (a sheet's, a
    /// board's or a library draft's) and the one the dirty funnel moved it
    /// to (`state/dirty.rs`). A document held nowhere and never changed since
    /// boot is absent, and stays so until it changes.
    pub(crate) fn footprint_revisions(&self, project: Option<&Path>) -> Vec<FootprintRevision> {
        let notebooks = self.notebooks.values().map(|notebook| &notebook.path);
        let paths: BTreeSet<&PathBuf> = (self.engines.keys())
            .chain(self.pcb_revisions.keys())
            .chain(self.parked_pcb_boards.keys())
            .chain(self.footprint_editors.keys())
            .chain(self.symbol_editors.keys())
            .chain(self.block_diagrams.editors.keys())
            .chain(notebooks)
            .chain(self.projects.iter().map(|p| &p.path))
            .chain(self.output_jobs.keys())
            .chain(self.dirty_docs.revisions.keys())
            .chain(self.dirty_docs.paths.iter())
            .collect();
        paths
            .into_iter()
            .filter(|path| self.project_of(path).map(|owner| owner.path.as_path()) == project)
            .map(|path| {
                let moved = self.dirty_docs.revisions.get(path).copied().unwrap_or(0);
                (path.clone(), self.held_revision(path), moved)
            })
            .collect()
    }

    /// The revision the document at `path` holds itself, if it has one.
    fn held_revision(&self, path: &Path) -> Option<u64> {
        let sheet = self.engines.get(path).map(signex_engine::Engine::revision);
        let board = || {
            (self
                .board_engine(path)
                .map(signex_engine::pcb::BoardEngine::revision))
            .or_else(|| self.pcb_revisions.get(path).copied())
        };
        let footprint = || (self.footprint_editors.get(path)).map(|e| e.draft.revision());
        let symbol = || (self.symbol_editors.get(path)).map(|e| e.draft.revision());
        sheet.or_else(board).or_else(footprint).or_else(symbol)
    }

    /// The hash a consent ticket binds `request` to: its command id, its
    /// arguments, and the revision of every document of the project whose
    /// file is `project` (D7, D10).
    fn consent_hash(&self, request: &ConsentRequest<'_>, project: Option<&Path>) -> ContentHash {
        let footprint = self.footprint_revisions(project);
        request_hash(request.command, request.operands, &footprint)
    }

    /// An Ask opens consent ticket `ticket` for `request` on `project`,
    /// asked for `requester`.
    pub(crate) fn ask_consent(
        &mut self,
        ticket: u64,
        request: &ConsentRequest<'_>,
        project: Option<&Path>,
        requester: &Subject,
    ) {
        let hash = self.consent_hash(request, project);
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

    /// `request` on `project` uses the recorded answer on `ticket`, once,
    /// and only while it still hashes to what was asked: the core looks the
    /// ticket up and checks the hash it computes now, and its proof is what
    /// admission grants `recorded-answer` on (D7).
    pub(crate) fn take_consent(
        &mut self,
        ticket: u64,
        request: &ConsentRequest<'_>,
        project: Option<&Path>,
    ) -> Result<ConsentProof, RuleId> {
        let hash = self.consent_hash(request, project);
        self.admission.take_consent(ticket, hash)
    }

    /// The Ask on `ticket` ended without an answer.
    pub(crate) fn withdraw_consent(&mut self, ticket: u64) {
        self.admission.withdraw_consent(ticket);
    }
}
