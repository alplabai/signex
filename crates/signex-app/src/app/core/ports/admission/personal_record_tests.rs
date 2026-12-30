//! The grant of a project's result record (ADR-0006 N11, #4205): anyone who
//! may read or save in the project gets it, bound folder or not; it names
//! one kind and one project, a read stamp writes nothing, and no other
//! stamp reaches a personal record. The checks over every kind of effect
//! take the time from `app/effect_clock_tests.rs`.

use std::time::Instant;

use signex_commands::admission::{Decision, RuleId, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_io::{ActorId, BindEpoch, Expect, PersonalItem, PersonalKind, PersonalWrite, StoreKey};

use super::bound_roots::Recorded;
use super::journal_read_grant_tests::one_of_each;
use super::stamp::NotAdmitted;
use super::{Admission, Admitted, EffectTarget, Purpose};
use crate::app::core::ports::effect::{Effect, IssueRefused};
use crate::app::core::project_id::ProjectId;

const P: ProjectId = ProjectId::test_id(1);

fn key(name: &str) -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join(name))
        .expect("a key")
}

/// The folder [`one_of_each`] names in every effect.
fn project() -> StoreKey {
    key("p")
}

fn unbound() -> Admission {
    Admission::desktop(unrestricted().0).0
}

fn bound() -> Admission {
    let mut admission = unbound();
    let recorded = (admission.roots).project_bound(P, project(), BindEpoch::new(7), true);
    assert_eq!(recorded, Recorded::Bound);
    admission
}

fn person() -> Subject {
    Subject::person(unrestricted().1)
}

fn agent() -> Subject {
    Subject::agent(unrestricted().1)
}

fn read_stamp() -> Admitted {
    (unbound().admit_result_record_read(&person(), project())).expect("admitted")
}

fn save_stamp() -> Admitted {
    (unbound().admit_result_record_save(&person(), project())).expect("admitted")
}

fn read_of(item: StoreKey) -> Effect {
    Effect::ReadPersonal(PersonalItem {
        kind: PersonalKind::NOTEBOOK_RESULTS,
        item,
    })
}

fn write_of(item: StoreKey) -> Effect {
    Effect::WritePersonal(PersonalWrite {
        at: PersonalItem {
            kind: PersonalKind::NOTEBOOK_RESULTS,
            item,
        },
        bytes: b"{}".to_vec(),
        expect: Expect::Absent,
    })
}

fn exceeds() -> Option<IssueRefused> {
    Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
}

#[test]
fn a_person_and_an_agent_get_it_bound_or_not() {
    for admission in [bound(), unbound()] {
        for subject in [person(), agent()] {
            let read = (admission.admit_result_record_read(&subject, project())).expect("a read");
            let save = (admission.admit_result_record_save(&subject, project())).expect("a save");

            assert_eq!(read.purpose(), Purpose::PersonalRecord);
            assert_eq!(read.capability(), Capability::Read);
            assert_eq!(save.purpose(), Purpose::PersonalRecord);
            assert_eq!(save.capability(), Capability::Save);
            for stamp in [&read, &save] {
                assert_eq!(*stamp.scope().origin(), subject.origin(), "who asked");
            }
            let reads = read.scope().confine();
            assert_eq!(reads.read().iter().collect::<Vec<_>>(), [&project()]);
            assert!(!reads.write().contains(&project()), "a read writes nothing");
        }
    }
}

#[test]
fn someone_who_is_no_member_gets_neither() {
    let stranger = Subject::person(ActorId::opaque("stranger").expect("an id"));
    let refused = Some(NotAdmitted::Decided(Decision::deny(RuleId::NotAMember)));
    for admission in [bound(), unbound()] {
        let read = admission.admit_result_record_read(&stranger, project());
        let save = admission.admit_result_record_save(&stranger, project());

        assert_eq!(read.err(), refused);
        assert_eq!(save.err(), refused);
    }
}

#[test]
fn the_record_of_another_project_is_outside_the_stamp() {
    let outside = |item| Some(IssueRefused::OutsideTarget(item));
    for other in [key("q"), project().join("inner").expect("a key")] {
        let read = read_of(other.clone()).issue(&read_stamp());
        assert_eq!(read.err(), outside(other.clone()));
        let write = write_of(other.clone()).issue(&save_stamp());
        assert_eq!(write.err(), outside(other));
    }
}

fn is_personal(effect: &Effect) -> bool {
    matches!(effect, Effect::ReadPersonal(_) | Effect::WritePersonal(_))
}

/// A read stamp issues the read, a save stamp the read and the write; every
/// other kind of effect is refused at the stamp's own key.
pub(crate) fn a_stamp_issues_its_own_effects_and_no_other(now: Instant) {
    for effect in one_of_each(now) {
        let allowed = matches!(effect, Effect::ReadPersonal(_));
        assert_eq!(effect.issue(&read_stamp()).is_ok(), allowed);
    }
    for effect in one_of_each(now) {
        let allowed = is_personal(&effect);
        let refused = effect.issue(&save_stamp()).err();
        assert_eq!(refused, if allowed { None } else { exceeds() });
    }
}

/// No command, root-lifecycle or journal stamp reaches a personal record,
/// whatever its scope covers.
pub(crate) fn no_other_stamp_reaches_a_personal_record(now: Instant) {
    let admission = bound();
    let journal = admission.admit_journal(&person(), P).expect("admitted");
    let scope = journal.scope().clone();
    let under = || EffectTarget::Under(project());
    let stamps = [
        Admitted::for_effect_tests(scope.clone(), Capability::Read, under()),
        Admitted::for_effect_tests(scope.clone(), Capability::Save, under()),
        Admitted::root_lifecycle_for_tests(scope),
        journal,
    ];

    for stamp in &stamps {
        for effect in one_of_each(now).into_iter().filter(is_personal) {
            assert_eq!(
                effect.issue(stamp).err(),
                exceeds(),
                "{:?}",
                stamp.purpose()
            );
        }
    }
}
