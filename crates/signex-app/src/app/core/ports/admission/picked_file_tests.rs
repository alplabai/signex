//! The picked file grant (maintainer decision A of 2026-12-19): the person
//! in the window alone gets it, and it issues the write of that one file and
//! nothing else.

use signex_commands::admission::{ConfineRule, Decision, RuleId, Subject, unrestricted};
use signex_io::{ArtifactWrite, StoreKey};

use super::stamp::NotAdmitted;
use super::{Admission, EffectTarget};
use crate::app::core::ports::effect::{Effect, IssueRefused};

fn key(name: &str) -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join("p"))
        .and_then(|folder| folder.join(name))
        .expect("a key")
}

fn output(name: &str) -> ArtifactWrite {
    ArtifactWrite {
        key: key(name),
        bytes: Vec::new(),
    }
}

fn person() -> Subject {
    Subject::person(unrestricted().1)
}

#[test]
fn a_picked_file_stamp_issues_the_write_of_that_file_and_nothing_else() {
    let admission = Admission::desktop(unrestricted().0).0;
    let stamp = admission
        .admit_picked_file(&person(), key("a.pdf"))
        .expect("admitted");

    let picked = Effect::WritePickedFile(output("a.pdf")).issue(&stamp);
    assert!(picked.is_ok());
    let beside = Effect::WritePickedFile(output("b.pdf")).issue(&stamp);
    assert_eq!(
        beside.err(),
        Some(IssueRefused::OutsideTarget(key("b.pdf")))
    );
    for other in [
        Effect::WriteArtifact(output("a.pdf")),
        Effect::MakeArtifactFolder(key("a.pdf")),
        Effect::ReadDocument(key("a.pdf")),
        Effect::ReleaseRoot(key("a.pdf")),
    ] {
        assert_eq!(
            other.issue(&stamp).err(),
            Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
        );
    }
}

/// Neither an agent nor a headless run, whose person is confined to the
/// project, gets the grant.
#[test]
fn only_the_person_in_the_window_is_granted_a_picked_file() {
    let person_only = NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly));
    let mut admission = Admission::desktop(unrestricted().0).0;
    let agent = Subject::agent(unrestricted().1);

    let to_agent = admission.admit_picked_file(&agent, key("a.pdf"));
    assert_eq!(to_agent.err(), Some(person_only.clone()));

    admission.narrow_confine(&ConfineRule::project_only());
    let headless = admission.admit_picked_file(&person(), key("a.pdf"));
    assert_eq!(headless.err(), Some(person_only));
}

/// No command stamp writes a picked file, an export on that very key
/// included.
#[test]
fn no_command_stamp_writes_a_picked_file() {
    let admission = Admission::desktop(unrestricted().0).0;
    let scope = admission
        .admit_picked_file(&person(), key("a.pdf"))
        .expect("admitted")
        .scope()
        .clone();
    let command = super::Admitted::for_effect_tests(
        scope,
        signex_commands::capability::Capability::Export,
        EffectTarget::Exact(key("a.pdf")),
    );

    assert_eq!(
        Effect::WritePickedFile(output("a.pdf"))
            .issue(&command)
            .err(),
        Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
    );
}
