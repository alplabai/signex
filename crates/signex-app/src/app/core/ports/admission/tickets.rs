//! The open consent tickets of the app (ADR-0008 D7): the one consent store
//! it holds, in `DocumentState::consents`. Only `admission` drives a store
//! (`consent.rs`), so these operations are the way in. Rust cannot narrow
//! them to `app::state` from here: they are visible in `crate::app`. Two
//! modules call them: `bootstrap/new.rs` makes the empty store, and the
//! `DocumentState` operations in `state/consent.rs` drive every ticket.
//! The answer takes the subject step here, so no caller records an answer
//! admission would refuse.

use signex_commands::admission::{RuleId, Subject};

use super::Admission;
use super::consent::{ConsentProof, ConsentRequest, Consents, FootprintRevision};

#[derive(Debug)]
pub(crate) struct ConsentTickets(Consents);

impl ConsentTickets {
    /// The configurator's store, with no ticket open.
    pub(in crate::app) fn new() -> Self {
        Self(Consents::new())
    }

    pub(in crate::app) fn open(
        &mut self,
        ticket: u64,
        request: &ConsentRequest<'_>,
        footprint: &[FootprintRevision],
        requester: &Subject,
    ) {
        self.0.open_ticket(ticket, request, footprint, requester);
    }

    /// `by`'s answer on `ticket`, admitted by `admission`'s subject step
    /// like any call, then recorded only from a `Person` of the request's
    /// own acting user; or the rule that refuses it.
    pub(in crate::app) fn record(
        &mut self,
        admission: &Admission,
        ticket: u64,
        by: &Subject,
        allow: bool,
    ) -> Result<(), RuleId> {
        admission.subject_step(by)?;
        self.0.record_answer(ticket, by, allow)
    }

    pub(in crate::app) fn take(
        &mut self,
        ticket: u64,
        request: &ConsentRequest<'_>,
        footprint: &[FootprintRevision],
    ) -> Result<ConsentProof, RuleId> {
        self.0.take(ticket, request, footprint)
    }

    pub(in crate::app) fn close(&mut self, ticket: u64) {
        self.0.close_ticket(ticket);
    }
}
