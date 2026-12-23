//! The picked file and picked folder grants (maintainer decisions of
//! 2026-12-19 and 2026-12-23): the person in the window alone gets them, and
//! each issues the write of its own place and nothing else.

use signex_commands::admission::{ConfineRule, Decision, RuleId, Subject, unrestricted};
use signex_io::{ArtifactWrite, PickedFolderWrite, StoreKey};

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
        replace: true,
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

fn into_folder(folder: &str, file: StoreKey) -> Effect {
    Effect::WritePickedFolder(PickedFolderWrite {
        folder: key(folder),
        files: vec![ArtifactWrite {
            key: file,
            bytes: Vec::new(),
            replace: true,
        }],
    })
}

#[test]
fn a_picked_folder_stamp_issues_an_export_under_that_folder_and_nothing_else() {
    let admission = Admission::desktop(unrestricted().0).0;
    let stamp = admission
        .admit_picked_folder(&person(), key("out"))
        .expect("admitted");
    let inside = key("out").join("a.gbr").expect("a key");

    assert!(into_folder("out", inside.clone()).issue(&stamp).is_ok());
    assert_eq!(
        into_folder("out", key("a.gbr")).issue(&stamp).err(),
        Some(IssueRefused::OutsideTarget(key("a.gbr")))
    );
    for other in [
        Effect::WriteArtifact(output("out")),
        Effect::WritePickedFile(output("out")),
        Effect::MakeArtifactFolder(inside.clone()),
        Effect::ReadDocument(inside),
    ] {
        assert_eq!(
            other.issue(&stamp).err(),
            Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
        );
    }
}

/// Neither an agent nor a headless run, whose person is confined to the
/// project, gets either grant.
#[test]
fn only_the_person_in_the_window_is_granted_a_picked_place() {
    let person_only = NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly));
    let mut admission = Admission::desktop(unrestricted().0).0;
    let both = |admission: &Admission, subject: &Subject| {
        [
            admission.admit_picked_file(subject, key("a.pdf")).err(),
            admission.admit_picked_folder(subject, key("out")).err(),
        ]
    };
    let refused = [Some(person_only.clone()), Some(person_only)];

    let agent = Subject::agent(unrestricted().1);
    assert_eq!(both(&admission, &agent), refused);

    admission.narrow_confine(&ConfineRule::project_only());
    assert_eq!(both(&admission, &person()), refused);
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
