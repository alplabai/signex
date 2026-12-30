//! The grants of the recovery copies: whoever may save gets one, bound folder
//! or not, and the person in the window alone one over the whole store. It
//! reaches the documents it names and issues recovery effects only, and no
//! other stamp issues one. The checks over every kind of effect take the time
//! from `app/effect_clock_tests.rs`.

use std::collections::BTreeSet;
use std::time::Instant;

use signex_commands::admission::{ConfineRule, Decision, RuleId, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_io::{ActorId, BindEpoch, CompareWith, CopyReach, StoreKey};

use super::bound_roots::Recorded;
use super::journal_read_grant_tests::{one_of_each, recovery_names};
use super::stamp::NotAdmitted;
use super::{Admission, Admitted, EffectTarget, Purpose};
use crate::app::core::ports::effect::{Effect, IssueRefused, RecoveryRequest};
use crate::app::core::project_id::ProjectId;

const P: ProjectId = ProjectId::test_id(1);

fn key(name: &str) -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join(name))
        .expect("a key")
}

/// The document [`one_of_each`] names in every effect.
fn document() -> StoreKey {
    key("p")
}

fn unbound() -> Admission {
    Admission::desktop(unrestricted().0).0
}

fn person() -> Subject {
    Subject::person(unrestricted().1)
}

fn check_stamp() -> Admitted {
    (unbound().admit_recovery_check(&person(), document())).expect("admitted")
}

fn copies_stamp() -> Admitted {
    let documents = BTreeSet::from([document()]);
    (unbound().admit_recovery_copies(&person(), documents)).expect("admitted")
}

fn store_stamp() -> Admitted {
    (unbound().admit_recovery_store(&person(), document())).expect("admitted")
}

fn check_of(document: StoreKey) -> Effect {
    Effect::KeepRecovery(RecoveryRequest::Check {
        names: recovery_names(document),
        with: CompareWith::Document,
    })
}

fn exceeds() -> Option<IssueRefused> {
    Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
}

#[test]
fn a_check_writes_no_document_and_a_job_names_its_documents_alone() {
    let (check, copies) = (check_stamp(), copies_stamp());
    for stamp in [&check, &copies] {
        assert_eq!(stamp.purpose(), Purpose::RecoveryCopy);
        assert_eq!(stamp.capability(), Capability::Save);
        let reads = stamp.scope().confine().read();
        assert_eq!(reads.iter().collect::<Vec<_>>(), [&document()]);
    }
    let writes = |stamp: &Admitted| stamp.scope().confine().write().contains(&document());
    assert!(!writes(&check));
    assert!(writes(&copies));
}

/// A check tidies the copy of a document it may not write, a job reaches
/// what it names, and only the start's stamp reaches the whole store.
#[test]
fn each_stamp_says_which_copies_its_scope_reaches() {
    let (check, copies, store) = (check_stamp(), copies_stamp(), store_stamp());
    let reach = |stamp: &Admitted| stamp.scope().copy_reach();
    assert_eq!(reach(&check), CopyReach::TidiesRead);
    assert_eq!(reach(&copies), CopyReach::AsConfined);
    assert_eq!(reach(&store), CopyReach::WholeStore);

    let check = check.scope();
    assert_eq!(check.tidies_copy_of(&document()), Ok(()));
    assert!(check.writes_copy_of(&document()).is_err());
    assert!(check.tidies_copy_of(&key("q")).is_err());
}

#[test]
fn only_the_person_in_the_window_reaches_the_whole_store() {
    let person_only = Some(NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly)));
    let agent = Subject::agent(unrestricted().1);
    let mut admission = unbound();
    assert_eq!(
        admission.admit_recovery_store(&agent, document()).err(),
        person_only
    );

    // A headless run keeps its subjects inside the project.
    admission.narrow_confine(&ConfineRule::project_only());
    assert_eq!(
        admission.admit_recovery_store(&person(), document()).err(),
        person_only
    );
}

#[test]
fn someone_who_is_no_member_gets_none() {
    let stranger = Subject::person(ActorId::opaque("stranger").expect("an id"));
    let refused = Some(NotAdmitted::Decided(Decision::deny(RuleId::NotAMember)));
    let documents = BTreeSet::from([document()]);

    let check = unbound().admit_recovery_check(&stranger, document());
    let copies = unbound().admit_recovery_copies(&stranger, documents);
    let store = unbound().admit_recovery_store(&stranger, document());

    assert_eq!(check.err(), refused);
    assert_eq!(copies.err(), refused);
    assert_eq!(store.err(), refused);
}

#[test]
fn the_copy_of_another_document_is_outside_the_stamp() {
    for other in [key("q"), document().join("inner").expect("a key")] {
        let outside = Some(IssueRefused::OutsideTarget(other.clone()));
        assert_eq!(
            check_of(other.clone()).issue(&check_stamp()).err(),
            outside.clone()
        );
        let moved = Effect::KeepRecovery(RecoveryRequest::Move {
            from: recovery_names(document()),
            to: recovery_names(other),
        });
        assert_eq!(moved.issue(&copies_stamp()).err(), outside);
    }
}

fn is_recovery(effect: &Effect) -> bool {
    matches!(effect, Effect::KeepRecovery(_))
}

/// Every other kind of effect is refused at the stamp's own key.
pub(crate) fn a_stamp_issues_its_own_effects_and_no_other(now: Instant) {
    for stamp in [check_stamp(), copies_stamp(), store_stamp()] {
        for effect in one_of_each(now) {
            let allowed = is_recovery(&effect);
            let refused = effect.issue(&stamp).err();
            assert_eq!(refused, if allowed { None } else { exceeds() });
        }
    }
}

/// No command, root-lifecycle or journal stamp reaches a recovery copy,
/// whatever its scope covers.
pub(crate) fn no_other_stamp_reaches_a_recovery_copy(now: Instant) {
    let mut admission = unbound();
    let recorded = (admission.roots).project_bound(P, document(), BindEpoch::new(7), true);
    assert_eq!(recorded, Recorded::Bound);
    let journal = admission.admit_journal(&person(), P).expect("admitted");
    let scope = journal.scope().clone();
    let under = || EffectTarget::Under(document());
    let stamps = [
        Admitted::for_effect_tests(scope.clone(), Capability::Read, under()),
        Admitted::for_effect_tests(scope.clone(), Capability::Save, under()),
        Admitted::root_lifecycle_for_tests(scope),
        journal,
    ];

    for stamp in &stamps {
        for effect in one_of_each(now).into_iter().filter(is_recovery) {
            assert_eq!(
                effect.issue(stamp).err(),
                exceeds(),
                "{:?}",
                stamp.purpose()
            );
        }
    }
}
