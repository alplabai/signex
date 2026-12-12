//! The subject step of admission (ADR-0008 D3, D6, D7; SS-0b part 1, #3720).

use signex_commands::admission::{Ceiling, Decision, Membership, RuleId, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_commands::permission::AgentPermissionMode;
use signex_io::ActorId;

use super::{Admission, is_journaled};

fn member(name: &str) -> ActorId {
    ActorId::opaque(name).expect("an opaque id")
}

fn ceiling(project_read: bool) -> Ceiling {
    Ceiling {
        project_read,
        capabilities: Capability::ALL.into(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide: false,
    }
}

/// A core whose policy source handed in `membership`.
fn admitting(membership: Membership) -> Admission {
    Admission::new(
        membership,
        signex_commands::admission::ConfineRule::desktop(),
    )
    .0
}

#[test]
fn the_unrestricted_person_and_their_agents_pass_the_subject_step() {
    let (membership, person) = unrestricted();
    let admission = admitting(membership);
    assert_eq!(
        admission.subject_refusal(&Subject::person(person.clone())),
        None
    );
    assert_eq!(admission.subject_refusal(&Subject::agent(person)), None);
}

/// D6: no ceiling means deny everything. The one exception, the service's
/// "apply a policy snapshot" row (D21, #3811), is pinned in `decide_tests`.
#[test]
fn no_ceiling_denies_every_member_subject() {
    let (membership, person) = unrestricted();
    let mut admission = admitting(membership);
    admission.forget_membership();
    for subject in [Subject::person(person.clone()), Subject::agent(person)] {
        assert_eq!(
            admission.subject_refusal(&subject),
            Some(RuleId::NoCeiling),
            "{subject:?}"
        );
    }
}

#[test]
fn a_subject_whose_acting_user_is_not_a_member_is_denied() {
    let admission = admitting(Membership::new([(member("a"), ceiling(true))]).unwrap());
    assert_eq!(
        admission.subject_refusal(&Subject::person(member("a"))),
        None
    );
    assert_eq!(
        admission.subject_refusal(&Subject::agent(member("a"))),
        None
    );
    for subject in [
        Subject::agent(member("b")),
        Subject::person(ActorId::default_local()),
    ] {
        assert_eq!(
            admission.subject_refusal(&subject),
            Some(RuleId::NotAMember),
            "{subject:?}"
        );
    }
    let nobody = admitting(Membership::new([]).unwrap());
    assert_eq!(
        nobody.subject_refusal(&Subject::person(member("a"))),
        Some(RuleId::NotAMember)
    );
}

#[test]
fn a_member_without_project_read_is_denied() {
    let admission = admitting(Membership::new([(member("a"), ceiling(false))]).unwrap());
    for subject in [Subject::person(member("a")), Subject::agent(member("a"))] {
        assert_eq!(
            admission.subject_refusal(&subject),
            Some(RuleId::NoProjectRead),
            "{subject:?}"
        );
    }
}

/// D7: every decision that is not Allow is journaled, and every decision
/// for a subject that is not a person; a person's Allow is not.
#[test]
fn only_a_persons_allow_goes_unjournaled() {
    let (_admission, own) = Admission::new(
        unrestricted().0,
        signex_commands::admission::ConfineRule::desktop(),
    );
    let person = Subject::person(unrestricted().1);
    let agent = Subject::agent(unrestricted().1);
    let service = Subject::service(&own);
    let allow = Decision::allow(RuleId::CeilingHolds);
    let ask = Decision::ask(RuleId::ModeAsks);
    let deny = Decision::deny(RuleId::OutsideCeiling);
    assert!(!is_journaled(&person, &allow), "the person's Allow");
    for decision in [ask, deny] {
        assert!(is_journaled(&person, &decision), "{decision:?}");
    }
    for subject in [agent, service] {
        for decision in [allow, ask, deny] {
            assert!(
                is_journaled(&subject, &decision),
                "{subject:?} {decision:?}"
            );
        }
    }
}

/// D3, D7: `Service` is no member, and no catalog command is one of its
/// rows; another core's handle does not make this core's service.
#[test]
fn the_cores_own_service_gets_no_catalog_command_and_another_cores_is_no_member() {
    let (admission, own) = Admission::new(
        unrestricted().0,
        signex_commands::admission::ConfineRule::desktop(),
    );
    assert_eq!(
        admission.subject_refusal(&Subject::service(&own)),
        Some(RuleId::DefaultDeny)
    );
    let (_other, foreign) = Admission::new(
        unrestricted().0,
        signex_commands::admission::ConfineRule::desktop(),
    );
    assert_eq!(
        admission.subject_refusal(&Subject::service(&foreign)),
        Some(RuleId::NotAMember)
    );
}
