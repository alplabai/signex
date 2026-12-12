//! Admission's decision over the subject, the action and the agent's mode
//! (ADR-0008 D7, D8, D13; SS-0b part 2, #3720): a table of the cases these
//! rules cover. The full golden table and the monotonicity test are part 5.

use std::collections::BTreeSet;

use signex_commands::admission::{
    Ceiling, Decision, Membership, RuleId, ServiceRow, Subject, unrestricted,
};
use signex_commands::capability::Capability;
use signex_commands::permission::{AgentPermissionMode as Mode, verdict};
use signex_io::ActorId;

use super::{Action, Admission, ModeFacts, OwedMark, effect_refusal};

fn member(name: &str) -> ActorId {
    ActorId::opaque(name).expect("an opaque id")
}

fn row(capability: Capability) -> Action {
    Action::Row {
        capability: Some(capability),
        session_wide: false,
    }
}

fn mode(mode: Mode) -> ModeFacts {
    ModeFacts {
        mode,
        allowance: false,
        answered: None,
        owed: None,
    }
}

/// The desktop's core: the default id with the full ceiling.
fn desktop() -> (Admission, ActorId) {
    let (membership, person) = unrestricted();
    (
        Admission::new(
            membership,
            signex_commands::admission::ConfineRule::desktop(),
        )
        .0,
        person,
    )
}

/// A core whose one member `a` holds `ceiling`.
fn holding(ceiling: Ceiling) -> Admission {
    Admission::new(
        Membership::new([(member("a"), ceiling)]).unwrap(),
        signex_commands::admission::ConfineRule::desktop(),
    )
    .0
}

fn ceiling(capabilities: &[Capability], most_trusting: Mode, session_wide: bool) -> Ceiling {
    Ceiling {
        project_read: true,
        capabilities: capabilities.iter().copied().collect::<BTreeSet<_>>(),
        most_trusting_mode: most_trusting,
        session_wide,
    }
}

/// The person, and an agent on a transport that narrowed it itself (a
/// headless run) or already passed its mode (the socket after its gate),
/// meet no mode: the ceiling holding the row's group allows them.
#[test]
fn without_a_mode_the_ceiling_holding_the_group_allows() {
    let (admission, person) = desktop();
    for capability in Capability::ALL {
        for subject in [
            Subject::person(person.clone()),
            Subject::agent(person.clone()),
        ] {
            assert_eq!(
                admission.decide(&subject, &row(capability), None),
                Decision::allow(RuleId::CeilingHolds),
                "{subject:?} {capability}"
            );
        }
    }
}

/// D7: a command with no catalog row, or a row with no capability, is
/// denied, whatever the mode.
#[test]
fn no_row_and_an_unclassified_row_are_denied() {
    let (admission, person) = desktop();
    let agent = Subject::agent(person.clone());
    let unclassified = Action::Row {
        capability: None,
        session_wide: false,
    };
    for facts in [None, Some(mode(Mode::FullAuto))] {
        let decide = |action| admission.decide(&agent, action, facts.as_ref());
        assert_eq!(decide(&Action::NoRow), Decision::deny(RuleId::NoCatalogRow));
        assert_eq!(
            decide(&unclassified),
            Decision::deny(RuleId::UnclassifiedRow)
        );
    }
    let person = Subject::person(person);
    assert_eq!(
        admission.decide(&person, &unclassified, None),
        Decision::deny(RuleId::UnclassifiedRow)
    );
}

/// D7: only the ceiling's groups are granted.
#[test]
fn a_group_outside_the_ceiling_is_denied() {
    let admission = holding(ceiling(
        &[Capability::Read, Capability::Edit],
        Mode::FullAuto,
        true,
    ));
    let person = Subject::person(member("a"));
    assert_eq!(
        admission.decide(&person, &row(Capability::Edit), None),
        Decision::allow(RuleId::CeilingHolds)
    );
    assert_eq!(
        admission.decide(&person, &row(Capability::Save), None),
        Decision::deny(RuleId::OutsideCeiling)
    );
}

/// D13: a session-wide command needs the ceiling's session-wide flag.
#[test]
fn a_session_wide_command_needs_the_flag() {
    let all = Capability::ALL;
    let session_wide = Action::Row {
        capability: Some(Capability::Save),
        session_wide: true,
    };
    let person = Subject::person(member("a"));
    let without = holding(ceiling(&all, Mode::FullAuto, false));
    assert_eq!(
        without.decide(&person, &session_wide, None),
        Decision::deny(RuleId::SessionWide)
    );
    let with = holding(ceiling(&all, Mode::FullAuto, true));
    assert_eq!(
        with.decide(&person, &session_wide, None),
        Decision::allow(RuleId::CeilingHolds)
    );
}

/// D8: an agent's mode decides Allow, Ask or Deny for the row's permission
/// class, as the table of #2274 says; a session allowance turns Ask into
/// Allow, and so do a recorded answer (D7) and owed work let in before whose
/// change is still to be made (#3684); none of them turns Deny. Owed work
/// whose change is made turns Ask into Deny (#3731) and leaves the rest.
#[test]
fn the_agents_mode_decides_by_the_rows_permission_class() {
    let (admission, person) = desktop();
    let agent = Subject::agent(person);
    for agent_mode in Mode::ALL {
        for capability in [Capability::Read, Capability::Edit, Capability::Save] {
            let want = match verdict(agent_mode, capability.permission_class()) {
                signex_commands::permission::PermissionVerdict::Allow => {
                    Decision::allow(RuleId::ModeAllows)
                }
                signex_commands::permission::PermissionVerdict::Ask => {
                    Decision::ask(RuleId::ModeAsks)
                }
                signex_commands::permission::PermissionVerdict::Refuse => {
                    Decision::deny(RuleId::ModeRefuses)
                }
            };
            let case = format!("{agent_mode} {capability}");
            let facts = mode(agent_mode);
            let got = admission.decide(&agent, &row(capability), Some(&facts));
            assert_eq!(got, want, "{case}");

            let allowed = ModeFacts {
                allowance: true,
                ..facts
            };
            let owed = ModeFacts {
                owed: Some(OwedMark::NotStarted),
                ..facts
            };
            let answered = ModeFacts {
                answered: Some(super::ConsentProof::for_tests(1)),
                ..facts
            };
            for (facts, rule) in [
                (allowed, RuleId::SessionAllowance),
                (owed, RuleId::OwedWork),
                (answered, RuleId::RecordedAnswer),
            ] {
                let got = admission.decide(&agent, &row(capability), Some(&facts));
                let want = if want == Decision::ask(RuleId::ModeAsks) {
                    Decision::allow(rule)
                } else {
                    want
                };
                assert_eq!(got, want, "{case} {rule}");
            }

            let applied = ModeFacts {
                owed: Some(OwedMark::Applied),
                ..facts
            };
            let got = admission.decide(&agent, &row(capability), Some(&applied));
            let want = if want == Decision::ask(RuleId::ModeAsks) {
                Decision::deny(RuleId::OwedWork)
            } else {
                want
            };
            assert_eq!(got, want, "{case} applied");
        }
    }
}

/// D8: the mode is clamped to the ceiling's most trusting mode.
#[test]
fn the_mode_is_clamped_to_the_ceilings_most_trusting_mode() {
    let admission = holding(ceiling(&Capability::ALL, Mode::Manual, true));
    let agent = Subject::agent(member("a"));
    assert_eq!(
        admission.decide(&agent, &row(Capability::Edit), Some(&mode(Mode::FullAuto))),
        Decision::ask(RuleId::ModeAsks)
    );
}

/// D7: deny overrides. A subject the subject step denies is denied before
/// its mode is read, so no Ask comes first.
#[test]
fn a_subject_deny_comes_before_any_ask() {
    let (mut admission, person) = desktop();
    admission.forget_membership();
    let agent = Subject::agent(person);
    assert_eq!(
        admission.decide(&agent, &row(Capability::Edit), Some(&mode(Mode::Manual))),
        Decision::deny(RuleId::NoCeiling)
    );
    let blind = holding(Ceiling {
        project_read: false,
        ..ceiling(&Capability::ALL, Mode::FullAuto, true)
    });
    let a = Subject::agent(member("a"));
    assert_eq!(
        blind.decide(&a, &row(Capability::Read), Some(&mode(Mode::FullAuto))),
        Decision::deny(RuleId::NoProjectRead)
    );
}

/// D21, #3811: with no ceiling the core's own service may still apply its
/// first policy snapshot.
#[test]
fn with_no_ceiling_the_cores_service_may_apply_a_policy_snapshot() {
    let (mut admission, own) = Admission::new(
        unrestricted().0,
        signex_commands::admission::ConfineRule::desktop(),
    );
    admission.forget_membership();
    let snapshot = Action::Service(ServiceRow::ApplyPolicySnapshot);
    assert_eq!(
        admission.decide(&Subject::service(&own), &snapshot, None),
        Decision::allow(RuleId::ServiceRow)
    );
}

/// D6, #3811: with no ceiling every other `Service` row is refused.
#[test]
fn with_no_ceiling_every_other_service_row_is_refused() {
    let (mut admission, own) = Admission::new(
        unrestricted().0,
        signex_commands::admission::ConfineRule::desktop(),
    );
    admission.forget_membership();
    let others = ServiceRow::ALL.into_iter();
    for row in others.filter(|row| *row != ServiceRow::ApplyPolicySnapshot) {
        assert_eq!(
            admission.decide(&Subject::service(&own), &Action::Service(row), None),
            Decision::deny(RuleId::NoCeiling),
            "{row:?}"
        );
    }
}

/// D6, #3811: with no ceiling a person, an agent and another core's service
/// are refused whatever they ask, the policy snapshot row included.
#[test]
fn with_no_ceiling_persons_agents_and_another_cores_service_are_refused() {
    let (mut admission, person) = desktop();
    admission.forget_membership();
    let (_other, foreign) = Admission::new(
        unrestricted().0,
        signex_commands::admission::ConfineRule::desktop(),
    );
    let subjects = [
        Subject::person(person.clone()),
        Subject::agent(person),
        Subject::service(&foreign),
    ];
    let services = ServiceRow::ALL.map(Action::Service);
    let rows = Capability::ALL.map(row);
    for subject in &subjects {
        for action in services.iter().chain(&rows) {
            for facts in [None, Some(mode(Mode::FullAuto))] {
                assert_eq!(
                    admission.decide(subject, action, facts.as_ref()),
                    Decision::deny(RuleId::NoCeiling),
                    "{subject:?} {action:?} {facts:?}"
                );
            }
        }
    }
}

/// D7, exit check (6): an effect whose kind needs more than its row's
/// capability is refused when issued; a write from a `read` row above all.
#[test]
fn an_effect_that_exceeds_its_rows_capability_is_refused() {
    let exceeds = Some(RuleId::EffectExceedsCapability);
    assert_eq!(effect_refusal(Capability::Read, Capability::Save), exceeds);
    assert_eq!(
        effect_refusal(Capability::Read, Capability::Export),
        exceeds
    );
    assert_eq!(
        effect_refusal(Capability::Read, Capability::LibraryWrite),
        exceeds
    );
    assert_eq!(effect_refusal(Capability::Edit, Capability::Save), exceeds);
    assert_eq!(effect_refusal(Capability::Save, Capability::Save), None);
    assert_eq!(effect_refusal(Capability::Save, Capability::Read), None);
    assert_eq!(effect_refusal(Capability::Read, Capability::Read), None);
}
