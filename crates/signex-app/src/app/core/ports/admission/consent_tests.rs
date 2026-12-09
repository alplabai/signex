//! Consent tickets (ADR-0008 D7, "Consent"; exit check 5 of SS-0b, #3720).

use std::path::PathBuf;

use signex_commands::admission::{Ceiling, Membership, RuleId, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_commands::permission::AgentPermissionMode;
use signex_io::ActorId;

use super::{Admission, FootprintRevision, request_hash};

const TICKET: u64 = 7;

fn operands(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, text)| (name.to_string(), text.to_string()))
        .collect()
}

fn footprint(revision: u64, changes: u64) -> Vec<FootprintRevision> {
    vec![
        (PathBuf::from("/p/a.snxsch"), Some(revision), changes),
        (PathBuf::from("/p/P.snxprj"), None, 0),
    ]
}

fn hash_of(revision: u64) -> signex_io::ContentHash {
    let ops = operands(&[("document", "/p/a.snxsch"), ("color", "#336699")]);
    request_hash("color_net", &ops, &footprint(revision, 0))
}

/// The desktop's core with one open ticket the agent of its person asked.
fn asked() -> (Admission, ActorId) {
    let (membership, person) = unrestricted();
    let (mut admission, _) = Admission::new(membership);
    admission.ask_consent(TICKET, hash_of(1), &Subject::agent(person.clone()));
    (admission, person)
}

/// D7: the hash covers the command id, the arguments (in any order) and
/// every footprint revision, so any of them changing changes it.
#[test]
fn the_request_hash_covers_command_arguments_and_footprint_revisions() {
    let ops = operands(&[("document", "/p/a.snxsch"), ("color", "#336699")]);
    let swapped = operands(&[("color", "#336699"), ("document", "/p/a.snxsch")]);
    let base = request_hash("color_net", &ops, &footprint(1, 0));
    assert_eq!(base, request_hash("color_net", &swapped, &footprint(1, 0)));
    let edited = operands(&[("document", "/p/a.snxsch"), ("color", "#000000")]);
    for other in [
        request_hash("clear_net_color", &ops, &footprint(1, 0)),
        request_hash("color_net", &edited, &footprint(1, 0)),
        request_hash("color_net", &ops, &footprint(2, 0)),
        request_hash("color_net", &ops, &footprint(1, 1)),
        request_hash("color_net", &ops, &footprint(1, 0)[..1]),
    ] {
        assert_ne!(base, other);
    }
}

/// D7: a ticket the person of the same acting user answered is used once.
#[test]
fn an_answered_ticket_is_used_once() {
    let (mut admission, person) = asked();
    assert_eq!(
        admission.record_answer(TICKET, &Subject::person(person), true),
        Ok(())
    );
    assert_eq!(admission.take_consent(TICKET, hash_of(1)), Ok(()));
    assert_eq!(
        admission.take_consent(TICKET, hash_of(1)),
        Err(RuleId::ConsentUsed),
        "a replayed ticket"
    );
}

/// D7: a ticket for a request that changed since it was asked is refused
/// and used up.
#[test]
fn a_ticket_for_a_changed_request_is_stale() {
    let (mut admission, person) = asked();
    admission
        .record_answer(TICKET, &Subject::person(person), true)
        .expect("answered");
    assert_eq!(
        admission.take_consent(TICKET, hash_of(2)),
        Err(RuleId::ConsentStale)
    );
    assert_eq!(
        admission.take_consent(TICKET, hash_of(1)),
        Err(RuleId::ConsentUsed)
    );
}

/// D7: an answer is recorded only from a `Person`-stamped `answer` call.
#[test]
fn only_a_person_answers() {
    let (mut admission, person) = asked();
    assert_eq!(
        admission.record_answer(TICKET, &Subject::agent(person.clone()), true),
        Err(RuleId::PersonOnly)
    );
    assert_eq!(
        admission.take_consent(TICKET, hash_of(1)),
        Err(RuleId::DefaultDeny),
        "nothing was recorded"
    );
    assert_eq!(
        admission.record_answer(TICKET, &Subject::person(person), true),
        Ok(())
    );
}

/// D7: the answer counts only from the request's own acting user.
#[test]
fn an_answer_from_another_acting_user_does_not_count() {
    let a = ActorId::opaque("a").expect("an id");
    let ceiling = Ceiling {
        project_read: true,
        capabilities: Capability::ALL.into(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide: false,
    };
    let membership = Membership::new([(a.clone(), ceiling)]).expect("one member");
    let (mut admission, _) = Admission::new(membership);
    let b = ActorId::opaque("b").expect("an id");
    admission.ask_consent(TICKET, hash_of(1), &Subject::agent(b));
    assert_eq!(
        admission.record_answer(TICKET, &Subject::person(a), true),
        Err(RuleId::NotTheRequester)
    );
    assert_eq!(
        admission.take_consent(TICKET, hash_of(1)),
        Err(RuleId::DefaultDeny)
    );
}

/// D6: with no ceiling an answer is denied like any call, and nothing is
/// recorded.
#[test]
fn no_ceiling_denies_the_answer() {
    let (mut admission, person) = asked();
    admission.forget_membership();
    assert_eq!(
        admission.record_answer(TICKET, &Subject::person(person), true),
        Err(RuleId::NoCeiling)
    );
}

/// A denied answer closes the ticket; an unknown ticket is no open one.
#[test]
fn a_denial_closes_the_ticket() {
    let (mut admission, person) = asked();
    let answer = |admission: &mut Admission| {
        admission.record_answer(TICKET, &Subject::person(person.clone()), false)
    };
    assert_eq!(answer(&mut admission), Ok(()));
    assert_eq!(
        admission.take_consent(TICKET, hash_of(1)),
        Err(RuleId::ConsentUsed)
    );
    assert_eq!(answer(&mut admission), Err(RuleId::ConsentUsed));
}
