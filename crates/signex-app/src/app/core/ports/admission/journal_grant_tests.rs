//! The journal append grant (IO grant series S4, round 13): admission alone
//! makes it, for a member's subject on a bound project; it reaches that
//! project's root alone, tied to the project's own bind, and issues only an
//! append there. No command stamp issues an append, and the core's own
//! service is not given one.

use signex_commands::admission::{RuleId, ScopeRefusal, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_io::{BindEpoch, JournalAppend, JournalKind, StoreKey};

use super::bound_roots::Recorded;
use super::stamp::NotAdmitted;
use super::{Admission, Admitted, EffectTarget};
use crate::app::core::ports::effect::{Effect, IssueRefused};
use crate::app::core::project_id::ProjectId;

const P: ProjectId = ProjectId::test_id(1);
const EPOCH: BindEpoch = BindEpoch::new(7);

fn root() -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join("p"))
        .expect("a key")
}

fn bound() -> Admission {
    let mut admission = Admission::desktop(unrestricted().0).0;
    let recorded = admission.roots.project_bound(P, root(), EPOCH, true);
    assert_eq!(recorded, Recorded::Bound);
    admission
}

fn agent() -> Subject {
    Subject::agent(unrestricted().1)
}

fn append_to(project: StoreKey) -> Effect {
    Effect::AppendJournal(JournalAppend {
        project,
        kind: JournalKind::Edits,
        line: "{}".into(),
        max_lines: 100,
        cutoff: signex_io::AppendCutoff::default(),
    })
}

#[test]
fn a_journal_stamp_reaches_its_projects_root_tied_to_its_bind() {
    let stamp = bound().admit_journal(&agent(), P).expect("admitted");

    assert_eq!(stamp.scope().holder(), Some((&root(), EPOCH)));
    assert_eq!(
        stamp.scope().confine().write().iter().collect::<Vec<_>>(),
        [&root()]
    );
    assert!(append_to(root()).issue(&stamp).is_ok());
}

#[test]
fn a_journal_stamp_issues_nothing_but_an_append_at_its_root() {
    let stamp = bound().admit_journal(&agent(), P).expect("admitted");
    let elsewhere = StoreKey::root("/")
        .and_then(|r| r.join("q"))
        .expect("a key");
    let inside = root().join("a.snxsch").expect("a key");
    let write = Effect::MakeArtifactFolder(inside.clone());

    assert_eq!(
        append_to(elsewhere.clone()).issue(&stamp).err(),
        Some(IssueRefused::OutsideTarget(elsewhere))
    );
    for other in [
        write,
        Effect::ReadDocument(inside),
        Effect::ReleaseRoot(root()),
    ] {
        assert_eq!(
            other.issue(&stamp).err(),
            Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
        );
    }
}

#[test]
fn no_command_stamp_issues_an_append() {
    let scope = bound()
        .admit_journal(&agent(), P)
        .expect("admitted")
        .scope()
        .clone();
    let command = Admitted::for_effect_tests(scope, Capability::Save, EffectTarget::Under(root()));

    assert_eq!(
        append_to(root()).issue(&command).err(),
        Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
    );
}

#[test]
fn no_journal_stamp_without_a_bind_or_for_the_service() {
    let (admission, service) = Admission::desktop(unrestricted().0);
    let mut admission = admission;
    let recorded = admission.roots.project_bound(P, root(), EPOCH, true);
    assert_eq!(recorded, Recorded::Bound);

    assert!(matches!(
        admission.admit_journal(&agent(), ProjectId::test_id(2)),
        Err(NotAdmitted::Scope(ScopeRefusal::RootNotBound(_)))
    ));
    assert!(matches!(
        admission.admit_journal(&Subject::service(&service), P),
        Err(NotAdmitted::Scope(ScopeRefusal::ServiceRowsNotBound))
    ));
}

/// A refusal is journaled for a subject admission refused: the stamp is
/// the line's, so a non-member's refusal still reaches its journal.
#[test]
fn a_refused_subjects_line_is_stamped_and_reaches_only_the_append() {
    let stranger = Subject::agent(signex_io::ActorId::opaque("stranger").expect("an id"));
    let stamp = bound().admit_journal(&stranger, P).expect("stamped");

    assert!(append_to(root()).issue(&stamp).is_ok());
    assert!(Effect::ReadDocument(root()).issue(&stamp).is_err());
}
