//! The history view grant (approved by Hakan 2026-12-25): the person in the
//! window alone gets it, bound folder or not; it issues the history
//! questions about its one document and nothing else, and who is refused
//! hears nothing about binds. The checks over every kind of effect take the
//! time from `app/effect_clock_tests.rs`.

use std::time::Instant;

use signex_commands::admission::{ConfineRule, Decision, RuleId, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_io::{BindEpoch, OriginClass, StoreKey};
use signex_vcs::view::{HistoryQuery, HistoryRead};

use super::bound_roots::Recorded;
use super::journal_read_grant_tests::one_of_each;
use super::stamp::NotAdmitted;
use super::{Admission, Admitted, EffectTarget, Purpose};
use crate::app::core::ports::effect::{Effect, IssueRefused};
use crate::app::core::project_id::ProjectId;

const P: ProjectId = ProjectId::test_id(1);

/// The folder [`one_of_each`] names in every effect.
fn folder() -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join("p"))
        .expect("a key")
}

fn sheet() -> StoreKey {
    folder().join("a.snxsch").expect("a key")
}

fn unbound() -> Admission {
    Admission::desktop(unrestricted().0).0
}

fn bound() -> Admission {
    let mut admission = unbound();
    let recorded = (admission.roots).project_bound(P, folder(), BindEpoch::new(7), true);
    assert_eq!(recorded, Recorded::Bound);
    admission
}

fn person() -> Subject {
    Subject::person(unrestricted().1)
}

fn stamp_for(document: StoreKey) -> Admitted {
    (unbound().admit_history_view(&person(), document)).expect("admitted")
}

fn exceeds() -> Option<IssueRefused> {
    Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
}

#[test]
fn the_person_in_the_window_looks_at_one_document_bound_or_not() {
    for admission in [bound(), unbound()] {
        let stamp = admission
            .admit_history_view(&person(), sheet())
            .expect("admitted");

        assert_eq!(stamp.purpose(), Purpose::HistoryView);
        assert_eq!(stamp.capability(), Capability::Read);
        assert_eq!(*stamp.scope().origin(), OriginClass::Person);
        let confine = stamp.scope().confine();
        assert_eq!(confine.read().iter().collect::<Vec<_>>(), [&sheet()]);
        assert!(
            !confine.write().contains(&folder()) && !confine.write().contains(&sheet()),
            "the second layer: no key a bind holds"
        );
    }
}

/// An agent, and any subject of a headless run, its person included, is
/// refused with the one same rule, whether the folder is bound or not.
#[test]
fn an_agent_and_a_headless_run_are_refused_alike_bound_or_not() {
    let person_only = Some(NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly)));
    let agent = Subject::agent(unrestricted().1);
    for mut admission in [bound(), unbound()] {
        let refused = |admission: &Admission, subject: &Subject| {
            admission.admit_history_view(subject, sheet()).err()
        };
        assert_eq!(refused(&admission, &agent), person_only);

        admission.narrow_confine(&ConfineRule::project_only());
        assert_eq!(refused(&admission, &agent), person_only);
        assert_eq!(refused(&admission, &person()), person_only);
    }
}

#[test]
fn a_look_at_another_document_is_outside_the_stamp() {
    let stamp = stamp_for(sheet());
    let ask = |document: StoreKey| {
        Effect::ViewHistory(HistoryRead {
            document,
            query: HistoryQuery::Graph,
        })
    };

    assert!(ask(sheet()).issue(&stamp).is_ok());
    for other in [folder(), folder().join("b.snxsch").expect("a key")] {
        assert_eq!(
            ask(other.clone()).issue(&stamp).err(),
            Some(IssueRefused::OutsideTarget(other))
        );
    }
}

fn is_a_look(effect: &Effect) -> bool {
    matches!(effect, Effect::ViewHistory(_))
}

/// No write, no document read, no bind: every other kind of effect is
/// refused at the stamp's own key.
pub(crate) fn the_stamp_issues_no_other_effect(now: Instant) {
    let stamp = stamp_for(folder());
    for effect in one_of_each(now) {
        if is_a_look(&effect) {
            assert!(effect.issue(&stamp).is_ok());
        } else {
            assert_eq!(effect.issue(&stamp).err(), exceeds());
        }
    }
}

/// No command, root-lifecycle, commit or journal stamp looks at a history,
/// so an agent's own stamps do not either.
pub(crate) fn no_other_stamp_looks_at_a_history(now: Instant) {
    let admission = bound();
    let agent = Subject::agent(unrestricted().1);
    let commit = admission.admit_version_record(&agent, P).expect("admitted");
    let journal = admission.admit_journal(&agent, P).expect("admitted");
    let scope = commit.scope().clone();
    let read = EffectTarget::Under(folder());
    let stamps = [
        Admitted::for_effect_tests(scope.clone(), Capability::Read, read),
        Admitted::root_lifecycle_for_tests(scope),
        commit,
        journal,
    ];

    for stamp in &stamps {
        for look in one_of_each(now).into_iter().filter(is_a_look) {
            assert_eq!(look.issue(stamp).err(), exceeds(), "{:?}", stamp.purpose());
        }
    }
}
