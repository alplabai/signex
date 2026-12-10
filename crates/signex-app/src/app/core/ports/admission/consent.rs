//! Consent tickets (ADR-0008 D7, "Consent"): an Ask opens a ticket bound to
//! a hash of the request; only a `Person`-stamped `answer` call of the same
//! acting user records an answer on it; the request then uses it once, and
//! only while its hash still matches. The store computes every hash itself,
//! from the request and the footprint revisions it is given. Only
//! `admission` builds or drives a store: the one an app holds is its
//! `ConsentTickets` (`tickets.rs`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_commands::admission::{RuleId, Subject};
use signex_io::{ActorId, ContentHash, OriginClass};

/// One document of a request's footprint: its path and its revision, which
/// moves on every change of its content and on nothing else.
pub(crate) type FootprintRevision = (PathBuf, u64);

/// What a consent ticket binds besides the footprint: the command id and its
/// arguments as text (D7).
pub(crate) struct ConsentRequest<'a> {
    pub(crate) command: &'a str,
    pub(crate) operands: &'a [(String, String)],
}

/// Proof that the request on `ticket` used its consent ticket: the core
/// looked the ticket up and checked it against the request's hash (D7).
/// Only `Consents::take` makes one, and it holds only for its own ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConsentProof {
    ticket: u64,
}

impl ConsentProof {
    /// Is this the proof of the request on `ticket`?
    pub(crate) fn is_for(self, ticket: u64) -> bool {
        self.ticket == ticket
    }

    /// A proof for the decision table's tests.
    #[cfg(test)]
    pub(crate) fn for_tests(ticket: u64) -> Self {
        Self { ticket }
    }
}

/// The hash a consent ticket is bound to: the command id, the arguments
/// (canonical: sorted by name) and the revision of every document in the
/// command's footprint (sorted by path).
pub(super) fn request_hash(
    request: &ConsentRequest<'_>,
    footprint: &[FootprintRevision],
) -> ContentHash {
    let mut bytes = Vec::new();
    let mut part = |data: &[u8]| {
        bytes.extend_from_slice(&(data.len() as u64).to_le_bytes());
        bytes.extend_from_slice(data);
    };
    part(request.command.as_bytes());
    let mut operands: Vec<&(String, String)> = request.operands.iter().collect();
    operands.sort();
    for (name, text) in operands {
        part(name.as_bytes());
        part(text.as_bytes());
    }
    let mut footprint: Vec<&FootprintRevision> = footprint.iter().collect();
    footprint.sort();
    for (path, revision) in footprint {
        part(path.as_os_str().as_encoded_bytes());
        part(&revision.to_le_bytes());
    }
    ContentHash::of(&bytes)
}

/// The open consent tickets of one core instance.
#[derive(Debug)]
pub(super) struct Consents {
    open: BTreeMap<u64, Ticket>,
}

#[derive(Debug)]
struct Ticket {
    hash: ContentHash,
    requester: Option<ActorId>,
    answered: bool,
}

impl Consents {
    /// A store with no ticket open.
    pub(super) fn new() -> Self {
        Self {
            open: BTreeMap::new(),
        }
    }

    /// An Ask opens `ticket` for `request` on `footprint`, asked for
    /// `requester`.
    pub(super) fn open_ticket(
        &mut self,
        ticket: u64,
        request: &ConsentRequest<'_>,
        footprint: &[FootprintRevision],
        requester: &Subject,
    ) {
        let open = Ticket {
            hash: request_hash(request, footprint),
            requester: requester.actor().cloned(),
            answered: false,
        };
        self.open.insert(ticket, open);
    }

    /// Record `by`'s answer on `ticket`: an allowance marks it answered, a
    /// denial closes it. `by` already passed the subject step.
    pub(super) fn record_answer(
        &mut self,
        ticket: u64,
        by: &Subject,
        allow: bool,
    ) -> Result<(), RuleId> {
        if by.origin() != OriginClass::Person {
            return Err(RuleId::PersonOnly);
        }
        let Some(open) = self.open.get_mut(&ticket) else {
            return Err(RuleId::ConsentUsed);
        };
        if open.requester.as_ref() != by.actor() {
            return Err(RuleId::NotTheRequester);
        }
        if allow {
            open.answered = true;
        } else {
            self.open.remove(&ticket);
        }
        Ok(())
    }

    /// Use `ticket` for `request` on `footprint`, once, and only while it
    /// still hashes to what was asked. A ticket with no recorded answer stays
    /// open: no rule allows its request yet.
    pub(super) fn take(
        &mut self,
        ticket: u64,
        request: &ConsentRequest<'_>,
        footprint: &[FootprintRevision],
    ) -> Result<ConsentProof, RuleId> {
        let Some(open) = self.open.get(&ticket) else {
            return Err(RuleId::ConsentUsed);
        };
        if !open.answered {
            return Err(RuleId::DefaultDeny);
        }
        let matches = open.hash == request_hash(request, footprint);
        self.open.remove(&ticket);
        if matches {
            Ok(ConsentProof { ticket })
        } else {
            Err(RuleId::ConsentStale)
        }
    }

    /// The Ask on `ticket` ended without an answer.
    pub(super) fn close_ticket(&mut self, ticket: u64) {
        self.open.remove(&ticket);
    }
}
