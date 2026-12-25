//! The commit grant: given to whoever may save in a bound project, it holds
//! the files below that project's root alone and issues the commit and the
//! read of a file's last one, nothing else. The checks over every kind of
//! effect take the time from `app/effect_clock_tests.rs`.

use std::sync::Arc;
use std::time::Instant;

use signex_commands::admission::{Ceiling, Decision, Membership, RuleId, ScopeRefusal, Subject};
use signex_commands::admission::{RootRole, unrestricted};
use signex_commands::capability::Capability;
use signex_commands::permission::AgentPermissionMode;
use signex_io::{ActorId, BindEpoch, StoreKey};
use signex_vcs::{RecordedContent, VersionRecord};

use super::bound_roots::Recorded;
use super::journal_read_grant_tests::one_of_each;
use super::stamp::NotAdmitted;
use super::{Admission, Admitted, EffectTarget, Purpose};
use crate::app::core::ports::effect::{Effect, IssueRefused};
use crate::app::core::project_id::ProjectId;

const P: ProjectId = ProjectId::test_id(1);
const EPOCH: BindEpoch = BindEpoch::new(7);

fn root() -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join("p"))
        .expect("a key")
}

fn sheet() -> StoreKey {
    root().join("a.snxsch").expect("a key")
}

fn bound_for(membership: Membership) -> Admission {
    let mut admission = Admission::desktop(membership).0;
    let recorded = (admission.roots).project_bound(P, root(), EPOCH, true);
    assert_eq!(recorded, Recorded::Bound);
    admission
}

fn bound() -> Admission {
    bound_for(unrestricted().0)
}

fn agent() -> Subject {
    Subject::agent(unrestricted().1)
}

#[test]
fn the_stamp_holds_the_files_below_its_projects_root_under_its_bind() {
    let person = Subject::person(unrestricted().1);
    for subject in [person, agent()] {
        let stamp = bound().admit_version_record(&subject, P).expect("admitted");

        assert_eq!(stamp.purpose(), Purpose::VersionRecord);
        assert_eq!(stamp.scope().holder(), Some((&root(), EPOCH)));
        assert_eq!(*stamp.scope().origin(), subject.origin());
        assert!(stamp.holds(&sheet()));
        let elsewhere = StoreKey::root("/").and_then(|root| root.join("pp"));
        assert!(!stamp.holds(&elsewhere.expect("a key")), "a sibling folder");
        assert!(!stamp.holds(&root()), "the root is no document");
    }
}

fn record(document: StoreKey, content: RecordedContent) -> Effect {
    Effect::RecordVersion(VersionRecord {
        document,
        content,
        message: "Save".into(),
    })
}

fn is_a_version_effect(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::RecordVersion(_) | Effect::ReadLastRecorded(_)
    )
}

fn exceeds() -> Option<IssueRefused> {
    Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
}

#[test]
fn the_stamp_issues_the_commit_of_a_file_and_the_read_of_its_last_one() {
    let stamp = bound().admit_version_record(&agent(), P).expect("admitted");
    let old = root().join("old.snxsch").expect("a key");

    for granted in [
        Effect::ReadLastRecorded(sheet()),
        record(sheet(), RecordedContent::WorkingFile),
        record(sheet(), RecordedContent::Bytes(Arc::default())),
        record(sheet(), RecordedContent::MovedFrom(old)),
    ] {
        assert!(granted.issue(&stamp).is_ok());
    }
}

#[test]
fn a_file_of_another_project_is_outside_the_stamp_as_the_document_and_as_the_old_place() {
    let stamp = bound().admit_version_record(&agent(), P).expect("admitted");
    let foreign = StoreKey::root("/")
        .and_then(|root| root.join("q"))
        .and_then(|root| root.join("a.snxsch"))
        .expect("a key");

    for outside in [
        Effect::ReadLastRecorded(foreign.clone()),
        record(foreign.clone(), RecordedContent::WorkingFile),
        record(sheet(), RecordedContent::MovedFrom(foreign.clone())),
    ] {
        assert_eq!(
            outside.issue(&stamp).err(),
            Some(IssueRefused::OutsideTarget(foreign.clone()))
        );
    }
}

/// Every kind of effect but the two of a commit is refused.
pub(crate) fn the_stamp_issues_no_other_effect(now: Instant) {
    let stamp = bound().admit_version_record(&agent(), P).expect("admitted");

    for other in one_of_each(now) {
        if !is_a_version_effect(&other) {
            assert_eq!(other.issue(&stamp).err(), exceeds());
        }
    }
}

/// No command, root-lifecycle or journal stamp issues a commit.
pub(crate) fn no_other_stamp_issues_a_commit(now: Instant) {
    let admission = bound();
    let journal = admission.admit_journal(&agent(), P).expect("admitted");
    let scope = journal.scope().clone();
    let mut stamps: Vec<Admitted> = [Capability::Read, Capability::Save, Capability::Delete]
        .into_iter()
        .map(|capability| {
            Admitted::for_effect_tests(scope.clone(), capability, EffectTarget::Under(root()))
        })
        .collect();
    stamps.push(Admitted::root_lifecycle_for_tests(scope));
    stamps.push(journal);

    for stamp in &stamps {
        for effect in one_of_each(now).into_iter().filter(is_a_version_effect) {
            assert_eq!(
                effect.issue(stamp).err(),
                exceeds(),
                "{:?}",
                stamp.purpose()
            );
        }
    }
}

#[test]
fn a_subject_that_may_not_save_any_more_gets_no_stamp() {
    let member = ActorId::opaque("member").expect("an id");
    let ceiling = Ceiling {
        project_read: true,
        capabilities: (Capability::ALL.into_iter())
            .filter(|capability| *capability != Capability::Save)
            .collect(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide: true,
    };
    let membership = Membership::new([(member.clone(), ceiling)]).expect("a membership");

    let refused = bound_for(membership).admit_version_record(&Subject::agent(member), P);

    assert_eq!(
        refused.err(),
        Some(NotAdmitted::Decided(Decision::deny(RuleId::OutsideCeiling)))
    );
}

#[test]
fn a_project_whose_folder_is_not_bound_gets_no_stamp() {
    let refused = bound().admit_version_record(&agent(), ProjectId::test_id(2));
    assert_eq!(
        refused.err(),
        Some(NotAdmitted::Scope(ScopeRefusal::RootNotBound(
            RootRole::Project
        )))
    );
}
