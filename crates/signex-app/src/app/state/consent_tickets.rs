//! The open consent tickets of the app (ADR-0008 D7). Their operations are
//! visible to `app::state` only, so no adapter opens, answers or takes a
//! ticket, or hands the store a hash or a footprint of its own: the
//! `DocumentState` operations in `state/consent.rs` are the one way in.

use signex_commands::admission::{RuleId, Subject};

use crate::app::core::ports::admission::{
    ConsentProof, ConsentRequest, Consents, FootprintRevision,
};

#[derive(Debug, Default)]
pub(crate) struct ConsentTickets(Consents);

impl ConsentTickets {
    pub(in crate::app::state) fn open(
        &mut self,
        ticket: u64,
        request: &ConsentRequest<'_>,
        footprint: &[FootprintRevision],
        requester: &Subject,
    ) {
        self.0.open_ticket(ticket, request, footprint, requester);
    }

    pub(in crate::app::state) fn record(
        &mut self,
        ticket: u64,
        by: &Subject,
        allow: bool,
    ) -> Result<(), RuleId> {
        self.0.record_answer(ticket, by, allow)
    }

    pub(in crate::app::state) fn take(
        &mut self,
        ticket: u64,
        request: &ConsentRequest<'_>,
        footprint: &[FootprintRevision],
    ) -> Result<ConsentProof, RuleId> {
        self.0.take(ticket, request, footprint)
    }

    pub(in crate::app::state) fn close(&mut self, ticket: u64) {
        self.0.close_ticket(ticket);
    }
}
