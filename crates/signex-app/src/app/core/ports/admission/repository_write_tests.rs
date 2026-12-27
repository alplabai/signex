//! The grant of a git write a person starts: the person in the window alone
//! gets it, bound folder or not; it reaches its one repository, issues the
//! repository's changes, the switch and what a switch reads, and nothing
//! else; and who is refused hears nothing about binds. The checks over every
//! kind of effect take the time from `app/effect_clock_tests.rs`.

use std::time::Instant;

use signex_commands::admission::{ConfineRule, Decision, RuleId, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_io::{BindEpoch, OriginClass, StoreKey};
use signex_vcs::change::{BranchSwitch, BranchTarget, Change, RepositoryChange};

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

fn stamp() -> Admitted {
    (unbound().admit_repository_write(&person(), folder())).expect("admitted")
}

fn exceeds() -> Option<IssueRefused> {
    Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
}

#[test]
fn the_person_in_the_window_writes_to_one_repository_bound_or_not() {
    for admission in [bound(), unbound()] {
        let stamp = admission
            .admit_repository_write(&person(), folder())
            .expect("admitted");

        assert_eq!(stamp.purpose(), Purpose::RepositoryWrite);
        assert_eq!(stamp.capability(), Capability::Save);
        assert_eq!(*stamp.scope().origin(), OriginClass::Person);
        let confine = stamp.scope().confine();
        assert_eq!(confine.read().iter().collect::<Vec<_>>(), [&folder()]);
        assert_eq!(confine.write().iter().collect::<Vec<_>>(), [&folder()]);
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
            admission.admit_repository_write(subject, folder()).err()
        };
        assert_eq!(refused(&admission, &agent), person_only);

        admission.narrow_confine(&ConfineRule::project_only());
        assert_eq!(refused(&admission, &agent), person_only);
        assert_eq!(refused(&admission, &person()), person_only);
    }
}

#[test]
fn a_write_to_another_repository_is_outside_the_stamp() {
    let above = StoreKey::root("/").expect("a key");
    let below = folder().join("lib").expect("a key");
    for other in [above, below] {
        let author = Effect::ChangeRepository(RepositoryChange {
            folder: other.clone(),
            change: Change::SetAuthor(None),
        });
        let switch = Effect::SwitchBranch(BranchSwitch {
            repository: other.clone(),
            target: BranchTarget::Local("side".into()),
            held: Vec::new(),
        });
        for effect in [author, switch] {
            assert_eq!(
                effect.issue(&stamp()).err(),
                Some(IssueRefused::OutsideTarget(other.clone()))
            );
        }
    }
}

fn is_a_repository_write(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::ChangeRepository(_) | Effect::SwitchBranch(_) | Effect::ReadBranch(_)
    )
}

/// No document write or read, no commit, no bind: every other kind of
/// effect is refused at the stamp's own key.
pub(crate) fn the_stamp_issues_no_other_effect(now: Instant) {
    let stamp = stamp();
    for effect in one_of_each(now) {
        if is_a_repository_write(&effect) {
            assert!(effect.issue(&stamp).is_ok());
        } else {
            assert_eq!(effect.issue(&stamp).err(), exceeds());
        }
    }
}

/// No command, root-lifecycle, commit, journal or history look stamp writes
/// to a repository, so an agent's own stamps do not either.
pub(crate) fn no_other_stamp_writes_to_a_repository(now: Instant) {
    let admission = bound();
    let agent = Subject::agent(unrestricted().1);
    let commit = admission.admit_version_record(&agent, P).expect("admitted");
    let journal = admission.admit_journal(&agent, P).expect("admitted");
    let look = admission
        .admit_history_view(&person(), folder())
        .expect("admitted");
    let scope = commit.scope().clone();
    let anywhere = EffectTarget::Under(folder());
    let stamps = [
        Admitted::for_effect_tests(scope.clone(), Capability::Save, anywhere),
        Admitted::root_lifecycle_for_tests(scope),
        commit,
        journal,
        look,
    ];

    for stamp in &stamps {
        for write in one_of_each(now).into_iter().filter(is_a_repository_write) {
            assert_eq!(write.issue(stamp).err(), exceeds(), "{:?}", stamp.purpose());
        }
    }
}
