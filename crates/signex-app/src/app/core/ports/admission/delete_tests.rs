//! The delete grant (write-ledger.md, Stage G): the person in the window
//! alone gets it, for one bound project, and it issues a removal below that
//! project's root and nothing else. The checks that build a removal take the
//! time from `app/effect_clock_tests.rs`, since the core reads no clock.

use std::time::Instant;

use signex_commands::admission::{
    ConfineRule, Decision, RootRole, RuleId, ScopeRefusal, Subject, unrestricted,
};
use signex_commands::capability::Capability;
use signex_io::{BindEpoch, RemoveEntry, StoreKey, ToBin, VersionToken};

use super::bound_roots::Recorded;
use super::stamp::NotAdmitted;
use super::{Admission, Admitted, EffectTarget};
use crate::app::core::ports::effect::{Effect, IssueRefused};
use crate::app::core::project_id::ProjectId;

const P: ProjectId = ProjectId::test_id(1);

fn root() -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join("p"))
        .expect("a key")
}

fn file(name: &str) -> StoreKey {
    root().join(name).expect("a key")
}

fn bound() -> Admission {
    let mut admission = Admission::desktop(unrestricted().0).0;
    let recorded = (admission.roots).project_bound(P, root(), BindEpoch::new(1), true);
    assert_eq!(recorded, Recorded::Bound);
    admission
}

fn person() -> Subject {
    Subject::person(unrestricted().1)
}

fn removal(key: StoreKey, now: Instant) -> Effect {
    Effect::RemoveEntry(RemoveEntry {
        entry: None,
        to_bin: vec![ToBin::Document {
            key,
            version: VersionToken::new(*b"v1"),
        }],
        folders: Vec::new(),
        deadline: now,
    })
}

pub(crate) fn a_delete_stamp_issues_a_removal_below_the_root_and_nothing_else(now: Instant) {
    let stamp = bound().admit_delete(&person(), P).expect("admitted");

    assert!(removal(file("a.snxsch"), now).issue(&stamp).is_ok());
    let outside = StoreKey::root("/").and_then(|root| root.join("q"));
    for key in [root(), outside.expect("a key")] {
        let refused = removal(key.clone(), now).issue(&stamp).err();
        assert_eq!(refused, Some(IssueRefused::OutsideTarget(key)));
    }
    for other in [
        Effect::ReadDocument(file("a.snxsch")),
        Effect::MakeDocumentFolder(file("a.snxsch")),
        Effect::ReleaseRoot(root()),
    ] {
        assert_eq!(
            other.issue(&stamp).err(),
            Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
        );
    }
}

/// No command's stamp removes anything, not even one whose row deletes.
pub(crate) fn no_command_stamp_issues_a_removal(now: Instant) {
    let scope = bound()
        .admit_delete(&person(), P)
        .expect("admitted")
        .scope()
        .clone();
    for capability in [Capability::Save, Capability::Delete] {
        let on = EffectTarget::Under(root());
        let command = Admitted::for_effect_tests(scope.clone(), capability, on);
        assert_eq!(
            removal(file("a.snxsch"), now).issue(&command).err(),
            Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
        );
    }
}

/// Neither an agent nor a headless run, whose person is confined to the
/// project, deletes.
#[test]
fn only_the_person_in_the_window_is_granted_a_delete() {
    let person_only = Some(NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly)));
    let mut admission = bound();

    let agent = Subject::agent(unrestricted().1);
    assert_eq!(admission.admit_delete(&agent, P).err(), person_only);

    admission.narrow_confine(&ConfineRule::project_only());
    assert_eq!(admission.admit_delete(&person(), P).err(), person_only);
}

#[test]
fn a_project_whose_folder_is_not_bound_is_granted_no_delete() {
    assert_eq!(
        bound().admit_delete(&person(), ProjectId::test_id(2)).err(),
        Some(NotAdmitted::Scope(ScopeRefusal::RootNotBound(
            RootRole::Project
        )))
    );
}
