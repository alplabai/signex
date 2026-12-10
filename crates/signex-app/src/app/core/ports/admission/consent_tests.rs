//! Consent tickets (ADR-0008 D7, "Consent"; exit check 5 of SS-0b, #3720).

use std::path::PathBuf;

use signex_commands::admission::{RuleId, Subject};
use signex_io::ActorId;

use super::consent::request_hash;
use super::{ConsentProof, ConsentRequest, Consents, FootprintRevision};

const TICKET: u64 = 7;

fn operands(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, text)| (name.to_string(), text.to_string()))
        .collect()
}

fn footprint(revision: u64) -> Vec<FootprintRevision> {
    vec![
        (PathBuf::from("/p/a.snxsch"), revision),
        (PathBuf::from("/p/P.snxprj"), 3),
    ]
}

fn color(color: &str) -> Vec<(String, String)> {
    operands(&[("document", "/p/a.snxsch"), ("color", color)])
}

fn request(operands: &[(String, String)]) -> ConsentRequest<'_> {
    ConsentRequest {
        command: "color_net",
        operands,
    }
}

fn person() -> ActorId {
    ActorId::opaque("a").expect("an id")
}

/// One open ticket the agent of `person()` asked, for `color_net` at
/// revision 1.
fn asked() -> Consents {
    let mut consents = Consents::default();
    let ops = color("#336699");
    let agent = Subject::agent(person());
    consents.open_ticket(TICKET, &request(&ops), &footprint(1), &agent);
    consents
}

fn take(consents: &mut Consents, color_text: &str, revision: u64) -> Result<ConsentProof, RuleId> {
    let ops = color(color_text);
    consents.take(TICKET, &request(&ops), &footprint(revision))
}

/// D7: the hash covers the command id, the arguments (in any order) and
/// every footprint revision, so any of them changing changes it.
#[test]
fn the_request_hash_covers_command_arguments_and_footprint_revisions() {
    let ops = color("#336699");
    let swapped = operands(&[("color", "#336699"), ("document", "/p/a.snxsch")]);
    let base = request_hash(&request(&ops), &footprint(1));
    assert_eq!(base, request_hash(&request(&swapped), &footprint(1)));
    let edited = color("#000000");
    let other_command = ConsentRequest {
        command: "clear_net_color",
        operands: &ops,
    };
    for other in [
        request_hash(&other_command, &footprint(1)),
        request_hash(&request(&edited), &footprint(1)),
        request_hash(&request(&ops), &footprint(2)),
        request_hash(&request(&ops), &footprint(1)[..1]),
    ] {
        assert_ne!(base, other);
    }
}

/// D7: a ticket the person of the same acting user answered is used once,
/// and its proof holds for that ticket only.
#[test]
fn an_answered_ticket_is_used_once() {
    let mut consents = asked();
    let answered = consents.record_answer(TICKET, &Subject::person(person()), true);
    assert_eq!(answered, Ok(()));
    let proof = take(&mut consents, "#336699", 1).expect("taken");
    assert!(proof.is_for(TICKET) && !proof.is_for(TICKET + 1));
    assert_eq!(
        take(&mut consents, "#336699", 1),
        Err(RuleId::ConsentUsed),
        "a replayed ticket"
    );
}

/// D7: a ticket for a request that changed since it was asked, or whose
/// footprint did, is refused and used up.
#[test]
fn a_ticket_for_a_changed_request_is_stale() {
    for (color_text, revision) in [("#000000", 1), ("#336699", 2)] {
        let mut consents = asked();
        let by = Subject::person(person());
        consents.record_answer(TICKET, &by, true).expect("answered");
        assert_eq!(
            take(&mut consents, color_text, revision),
            Err(RuleId::ConsentStale)
        );
        assert_eq!(take(&mut consents, "#336699", 1), Err(RuleId::ConsentUsed));
    }
}

/// D7: an answer is recorded only from a `Person`-stamped `answer` call.
#[test]
fn only_a_person_answers() {
    let mut consents = asked();
    assert_eq!(
        consents.record_answer(TICKET, &Subject::agent(person()), true),
        Err(RuleId::PersonOnly)
    );
    assert_eq!(
        take(&mut consents, "#336699", 1),
        Err(RuleId::DefaultDeny),
        "nothing was recorded"
    );
    assert_eq!(
        consents.record_answer(TICKET, &Subject::person(person()), true),
        Ok(())
    );
}

/// D7: the answer counts only from the request's own acting user.
#[test]
fn an_answer_from_another_acting_user_does_not_count() {
    let mut consents = asked();
    let other = ActorId::opaque("b").expect("an id");
    assert_eq!(
        consents.record_answer(TICKET, &Subject::person(other), true),
        Err(RuleId::NotTheRequester)
    );
    assert_eq!(take(&mut consents, "#336699", 1), Err(RuleId::DefaultDeny));
}

/// A denied answer closes the ticket; an unknown ticket is no open one.
#[test]
fn a_denial_closes_the_ticket() {
    let mut consents = asked();
    let answer =
        |consents: &mut Consents| consents.record_answer(TICKET, &Subject::person(person()), false);
    assert_eq!(answer(&mut consents), Ok(()));
    assert_eq!(take(&mut consents, "#336699", 1), Err(RuleId::ConsentUsed));
    assert_eq!(answer(&mut consents), Err(RuleId::ConsentUsed));
}
