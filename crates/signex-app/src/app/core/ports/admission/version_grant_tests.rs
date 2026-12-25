//! The commit grant: given to whoever may save in a bound project, it holds
//! the files below that project's root alone and issues no write, no delete,
//! no journal effect and no root effect.

use signex_commands::admission::{Ceiling, Decision, Membership, RuleId, ScopeRefusal, Subject};
use signex_commands::admission::{RootRole, unrestricted};
use signex_commands::capability::Capability;
use signex_commands::permission::AgentPermissionMode;
use signex_io::{ActorId, BindEpoch, JournalAppend, JournalKind, JournalRead, Made, StoreKey};

use super::bound_roots::Recorded;
use super::stamp::NotAdmitted;
use super::{Admission, Purpose};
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

#[test]
fn the_stamp_issues_no_write_no_delete_no_journal_and_no_root_effect() {
    let stamp = bound().admit_version_record(&agent(), P).expect("admitted");

    for other in [
        Effect::ReadDocument(sheet()),
        Effect::MakeDocumentFolder(sheet()),
        Effect::TakeBack(Made::Folder(sheet())),
        Effect::MakeArtifactFolder(sheet()),
        Effect::AppendJournal(JournalAppend {
            project: root(),
            kind: JournalKind::Edits,
            line: "{}".into(),
            max_lines: 100,
            cutoff: signex_io::AppendCutoff::default(),
        }),
        Effect::ReadJournal(JournalRead {
            project: root(),
            kind: JournalKind::Edits,
        }),
        Effect::ReleaseRoot(root()),
    ] {
        assert_eq!(
            other.issue(&stamp).err(),
            Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
        );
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
