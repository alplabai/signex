//! Consent tickets as the core holds them (ADR-0008 D7): the ticket
//! operations the agent channel calls. The core computes every hash itself
//! from the request and the revisions of its footprint, which in SS-0b is
//! its whole project (D10, `state/revisions.rs`); the tickets are the
//! core's one store (`core/ports/admission/tickets.rs`), and these are the
//! only calls on it.

use std::path::Path;

use signex_commands::admission::{RuleId, Subject};

use super::DocumentState;
use crate::app::core::ports::admission::{ConsentProof, ConsentRequest, FootprintRevision};

impl DocumentState {
    /// The footprint revisions of the project whose file is `project`, with
    /// every change made so far noted.
    fn consent_footprint(&mut self, project: Option<&Path>) -> Vec<FootprintRevision> {
        self.track_document_revisions();
        self.footprint_revisions(project)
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
        let footprint = self.consent_footprint(project);
        (self.consents).open(ticket, request, &footprint, requester);
    }

    /// The `answer` call on `ticket` by `by` (D7): admitted by the subject
    /// step like any call, then recorded only from a `Person` of the
    /// request's own acting user; or the rule that refuses it.
    pub(crate) fn record_answer(
        &mut self,
        ticket: u64,
        by: &Subject,
        allow: bool,
    ) -> Result<(), RuleId> {
        (self.consents).record(&self.admission, ticket, by, allow)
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
        let footprint = self.consent_footprint(project);
        self.consents.take(ticket, request, &footprint)
    }

    /// The Ask on `ticket` ended without an answer.
    pub(crate) fn withdraw_consent(&mut self, ticket: u64) {
        self.consents.close(ticket);
    }
}
