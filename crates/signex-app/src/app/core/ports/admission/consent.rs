//! Consent tickets (ADR-0008 D7, "Consent"): an Ask opens a ticket bound to
//! a hash of the request; only a `Person`-stamped `answer` call of the same
//! acting user records an answer on it; the request then uses it once, and
//! only while its hash still matches.

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_commands::admission::{RuleId, Subject};
use signex_io::{ActorId, ContentHash, OriginClass};

/// One document of a request's footprint: its path, the revision it holds
/// itself (a sheet's, a board's or a library draft's, if it has one) and the
/// revision the dirty funnel moved it to (`0` before any change).
pub(crate) type FootprintRevision = (PathBuf, Option<u64>, u64);

/// What a consent ticket binds besides the footprint, which the core reads
/// itself: the command id and its arguments as text (D7).
pub(crate) struct ConsentRequest<'a> {
    pub(crate) command: &'a str,
    pub(crate) operands: &'a [(String, String)],
}

/// Proof that a request used its consent ticket: the core looked the ticket
/// up and checked it against the request's hash (D7). Only
/// [`Consents::take`] makes one, so `decide` grants `recorded-answer` on
/// this proof and on no flag an adapter sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConsentProof(());

impl ConsentProof {
    /// A proof for the decision table's tests, which take no ticket.
    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        Self(())
    }
}

/// The hash a consent ticket is bound to: the command id, the arguments
/// (canonical: sorted by name) and the revision of every document in the
/// command's footprint (sorted by path).
pub(crate) fn request_hash(
    command: &str,
    operands: &[(String, String)],
    footprint: &[FootprintRevision],
) -> ContentHash {
    let mut bytes = Vec::new();
    let mut part = |data: &[u8]| {
        bytes.extend_from_slice(&(data.len() as u64).to_le_bytes());
        bytes.extend_from_slice(data);
    };
    part(command.as_bytes());
    let mut operands: Vec<&(String, String)> = operands.iter().collect();
    operands.sort();
    for (name, text) in operands {
        part(name.as_bytes());
        part(text.as_bytes());
    }
    let mut footprint: Vec<&FootprintRevision> = footprint.iter().collect();
    footprint.sort();
    for (path, revision, moved) in footprint {
        part(path.as_os_str().as_encoded_bytes());
        part(&revision.map_or([0xff; 9], |r| {
            let mut held = [0; 9];
            held[1..].copy_from_slice(&r.to_le_bytes());
            held
        }));
        part(&moved.to_le_bytes());
    }
    ContentHash::of(&bytes)
}

/// The open consent tickets of one core instance.
#[derive(Debug, Default)]
pub(crate) struct Consents {
    open: BTreeMap<u64, Ticket>,
}

#[derive(Debug)]
struct Ticket {
    hash: ContentHash,
    requester: Option<ActorId>,
    answered: bool,
}

impl Consents {
    pub(super) fn open_ticket(&mut self, ticket: u64, hash: ContentHash, requester: &Subject) {
        let requester = requester.actor().cloned();
        let open = Ticket {
            hash,
            requester,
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

    /// Use `ticket` for the request hashing to `hash`, once. A ticket with no
    /// recorded answer stays open: no rule allows its request yet.
    pub(super) fn take(&mut self, ticket: u64, hash: ContentHash) -> Result<ConsentProof, RuleId> {
        let Some(open) = self.open.get(&ticket) else {
            return Err(RuleId::ConsentUsed);
        };
        if !open.answered {
            return Err(RuleId::DefaultDeny);
        }
        let matches = open.hash == hash;
        self.open.remove(&ticket);
        if matches {
            Ok(ConsentProof(()))
        } else {
            Err(RuleId::ConsentStale)
        }
    }

    pub(super) fn close_ticket(&mut self, ticket: u64) {
        self.open.remove(&ticket);
    }
}
