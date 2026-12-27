//! Which grants issue the folder write by path: a command's folder and a
//! picked folder, each under its own folder only.

use signex_commands::admission::{RuleId, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_io::{ArtifactWrite, OriginClass, PickedFolderWrite, StoreKey};

use super::{Action, Admission, Admitted, EffectTarget};
use crate::app::core::ports::effect::{Effect, IssueRefused};

const EXPORT: Action = Action::Row {
    capability: Some(Capability::Export),
    session_wide: false,
};

fn key(name: &str) -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join(name))
        .expect("a key")
}

fn output(key: StoreKey) -> ArtifactWrite {
    ArtifactWrite {
        key,
        bytes: Vec::new(),
        replace: true,
    }
}

/// An export of one file under `folder`.
fn export_into(folder: &StoreKey) -> PickedFolderWrite {
    PickedFolderWrite {
        folder: folder.clone(),
        files: vec![output(folder.join("a.gbr").expect("a key"))],
    }
}

/// An agent's export into `out`, kept in `project`.
fn agents_stamp(admission: &Admission) -> Admitted {
    let agent = Subject::agent(unrestricted().1);
    admission
        .admit_command_folder(&agent, &EXPORT, key("out"), Some(key("project")))
        .expect("admitted")
}

#[test]
fn a_command_folder_stamp_issues_the_write_by_path_there_and_nothing_else() {
    let admission = Admission::desktop(unrestricted().0).0;
    let stamp = agents_stamp(&admission);
    let out = key("out");

    let there = Effect::WriteFolderByPath(export_into(&out));
    assert!(there.issue(&stamp).is_ok());
    let beside = Effect::WriteFolderByPath(export_into(&key("beside")));
    assert_eq!(
        beside.issue(&stamp).err(),
        Some(IssueRefused::OutsideTarget(key("beside")))
    );
    for other in [
        Effect::WritePickedFolder(export_into(&out)),
        Effect::WritePickedFile(output(out.clone())),
        Effect::WriteArtifact(output(out.clone())),
        Effect::MakeArtifactFolder(out.clone()),
        Effect::ReadDocument(out),
    ] {
        assert_eq!(
            other.issue(&stamp).err(),
            Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
        );
    }
}

/// #4306: a command folder stamp lists the folder the command named, and
/// no folder below it, nor the agent's own folder it is kept in.
#[test]
fn a_command_folder_stamp_lists_only_the_named_folder() {
    let admission = Admission::desktop(unrestricted().0).0;
    let stamp = agents_stamp(&admission);

    assert!(Effect::ListGrantedFolder(key("out")).issue(&stamp).is_ok());
    let below = key("out").join("sub").expect("a key");
    for other in [below, key("project")] {
        assert_eq!(
            Effect::ListGrantedFolder(other.clone()).issue(&stamp).err(),
            Some(IssueRefused::OutsideTarget(other))
        );
    }
}

/// The store is handed the agent's own folder to check, never the folder
/// the command named.
#[test]
fn an_agents_stamp_is_confined_to_its_folder() {
    let admission = Admission::desktop(unrestricted().0).0;
    let stamp = agents_stamp(&admission);

    assert_eq!(stamp.scope().origin(), &OriginClass::Agent);
    let writes: Vec<&StoreKey> = stamp.scope().confine().write().iter().collect();
    assert_eq!(writes, [&key("project")]);
}

#[test]
fn only_a_folder_grant_issues_the_write_by_path() {
    let admission = Admission::desktop(unrestricted().0).0;
    let person = Subject::person(unrestricted().1);
    let out = key("out");
    let picked = admission
        .admit_picked_folder(&person, out.clone())
        .expect("admitted");
    let file = admission
        .admit_picked_file(&person, out.clone())
        .expect("admitted");
    let command = Admitted::for_effect_tests(
        picked.scope().clone(),
        Capability::Export,
        EffectTarget::Under(out.clone()),
    );
    let by_path = |stamp: &Admitted| {
        Effect::WriteFolderByPath(export_into(&out))
            .issue(stamp)
            .err()
    };

    assert_eq!(by_path(&picked), None);
    let exceeds = Some(IssueRefused::Rule(RuleId::EffectExceedsCapability));
    assert_eq!(
        [by_path(&file), by_path(&command)],
        [exceeds.clone(), exceeds]
    );
}
