//! The D7 refusals decided outside `Admission::decide` (#3810): a consent
//! ticket's state and an effect that exceeds its row's capability. The
//! golden table and the monotonicity test cover `decide` only. Person-only
//! commands are refused by the socket allowlist before admission runs
//! (`agent::tests::refusals`, `undo` and `redo`). The CLI policy has no
//! person-only refusal: its default policy admits `undo`
//! (`signex-cli` `policy::tests`, `an_edit_passes_the_default_policy_*`).

use std::path::PathBuf;

use signex_commands::admission::{RuleId, Subject};
use signex_commands::capability::Capability;
use signex_io::ActorId;

use super::consent::Consents;
use super::{ConsentRequest, FootprintRevision, effect_refusal};

const TICKET: u64 = 3;

/// Where the ticket stands when the step runs.
#[derive(Debug, Clone, Copy)]
enum State {
    /// No ticket was opened.
    Unknown,
    /// Asked, no answer recorded.
    Open,
    /// The person of the requester's acting user allowed it.
    Answered,
    /// Answered and used once.
    Used,
    /// Answered, then met a request whose hash moved.
    UsedStale,
    /// The person denied it.
    Denied,
}

/// What is tried on the ticket.
#[derive(Debug, Clone, Copy)]
enum Step {
    /// An `answer` call allowing it, from the requester's own person.
    AnswerByPerson,
    /// An `answer` call from the requester's agent.
    AnswerByAgent,
    /// An `answer` call from another acting user's person.
    AnswerByOtherPerson,
    /// The request, unchanged.
    Take,
    /// The request, its footprint revision moved.
    TakeChanged,
}

fn actor(name: &str) -> ActorId {
    ActorId::opaque(name).expect("an id")
}

fn operands() -> Vec<(String, String)> {
    vec![("document".to_string(), "/p/a.snxsch".to_string())]
}

fn request(operands: &[(String, String)]) -> ConsentRequest<'_> {
    ConsentRequest {
        command: "color_net",
        operands,
    }
}

fn footprint(revision: u64) -> Vec<FootprintRevision> {
    vec![(PathBuf::from("/p/a.snxsch"), revision)]
}

fn take(consents: &mut Consents, revision: u64) -> Result<(), RuleId> {
    let operands = operands();
    let footprint = footprint(revision);
    consents
        .take(TICKET, &request(&operands), &footprint)
        .map(|_| ())
}

fn answer(consents: &mut Consents, by: &Subject, allow: bool) -> Result<(), RuleId> {
    consents.record_answer(TICKET, by, allow)
}

fn consents_in(state: State) -> Consents {
    let mut consents = Consents::new();
    if matches!(state, State::Unknown) {
        return consents;
    }
    let operands = operands();
    let agent = Subject::agent(actor("a"));
    consents.open_ticket(TICKET, &request(&operands), &footprint(1), &agent);
    let person = Subject::person(actor("a"));
    match state {
        State::Unknown | State::Open => {}
        State::Answered => answer(&mut consents, &person, true).expect("answered"),
        State::Used => {
            answer(&mut consents, &person, true).expect("answered");
            take(&mut consents, 1).expect("used");
        }
        State::UsedStale => {
            answer(&mut consents, &person, true).expect("answered");
            assert_eq!(take(&mut consents, 2), Err(RuleId::ConsentStale));
        }
        State::Denied => answer(&mut consents, &person, false).expect("denied"),
    }
    consents
}

fn run(consents: &mut Consents, step: Step) -> Result<(), RuleId> {
    match step {
        Step::AnswerByPerson => answer(consents, &Subject::person(actor("a")), true),
        Step::AnswerByAgent => answer(consents, &Subject::agent(actor("a")), true),
        Step::AnswerByOtherPerson => answer(consents, &Subject::person(actor("b")), true),
        Step::Take => take(consents, 1),
        Step::TakeChanged => take(consents, 2),
    }
}

/// D7, "Consent": every ticket state against every step, with the rule
/// that refuses it. `default-deny` is a ticket with no recorded answer: no
/// rule allows its request yet.
#[test]
fn consent_ticket_states_refuse_by_their_rule() {
    use State::*;
    use Step::*;
    let used = Err(RuleId::ConsentUsed);
    let person_only = Err(RuleId::PersonOnly);
    let table: [(State, Step, Result<(), RuleId>); 30] = [
        (Unknown, AnswerByPerson, used),
        (Unknown, AnswerByAgent, person_only),
        (Unknown, AnswerByOtherPerson, used),
        (Unknown, Take, used),
        (Unknown, TakeChanged, used),
        (Open, AnswerByPerson, Ok(())),
        (Open, AnswerByAgent, person_only),
        (Open, AnswerByOtherPerson, Err(RuleId::NotTheRequester)),
        (Open, Take, Err(RuleId::DefaultDeny)),
        (Open, TakeChanged, Err(RuleId::DefaultDeny)),
        (Answered, AnswerByPerson, Ok(())),
        (Answered, AnswerByAgent, person_only),
        (Answered, AnswerByOtherPerson, Err(RuleId::NotTheRequester)),
        (Answered, Take, Ok(())),
        (Answered, TakeChanged, Err(RuleId::ConsentStale)),
        (Used, AnswerByPerson, used),
        (Used, AnswerByAgent, person_only),
        (Used, AnswerByOtherPerson, used),
        (Used, Take, used),
        (Used, TakeChanged, used),
        (UsedStale, AnswerByPerson, used),
        (UsedStale, AnswerByAgent, person_only),
        (UsedStale, AnswerByOtherPerson, used),
        (UsedStale, Take, used),
        (UsedStale, TakeChanged, used),
        (Denied, AnswerByPerson, used),
        (Denied, AnswerByAgent, person_only),
        (Denied, AnswerByOtherPerson, used),
        (Denied, Take, used),
        (Denied, TakeChanged, used),
    ];
    for (state, step, expected) in table {
        let mut consents = consents_in(state);
        assert_eq!(run(&mut consents, step), expected, "{state:?} {step:?}");
    }
}

/// D7: an effect whose kind needs `needs` from a row of capability `row`,
/// over every pair. A read is within every row; any other group only within
/// its own.
#[test]
fn effect_refusal_over_every_capability_pair() {
    for row in Capability::ALL {
        for needs in Capability::ALL {
            let within = needs == Capability::Read || needs == row;
            let expected = (!within).then_some(RuleId::EffectExceedsCapability);
            assert_eq!(effect_refusal(row, needs), expected, "{row:?} {needs:?}");
        }
    }
}
