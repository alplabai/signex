//! Which grants issue the folder write by path: a command's folder and a
//! picked folder, each under its own folder only. The listing by path has
//! stamps of its own, made for the same subjects.

use signex_commands::admission::{RuleId, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_io::{
    ActorId, ArtifactWrite, FileByPathWrite, OriginClass, PickedFileWrite, PickedFolderWrite,
    StoreKey,
};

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

fn picked_output(key: StoreKey) -> PickedFileWrite {
    PickedFileWrite {
        file: output(key),
        makes_folder: true,
    }
}

fn by_path_output(key: StoreKey) -> FileByPathWrite {
    FileByPathWrite {
        file: output(key),
        replaces_link: false,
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
    let one = Effect::WriteFileByPath(by_path_output(out.join("a.svg").expect("a key")));
    assert!(one.issue(&stamp).is_ok());
    assert_eq!(
        Effect::WriteFileByPath(by_path_output(key("a.svg")))
            .issue(&stamp)
            .err(),
        Some(IssueRefused::OutsideTarget(key("a.svg")))
    );
    for other in [
        Effect::WritePickedFolder(export_into(&out)),
        Effect::WritePickedFile(picked_output(out.clone())),
        Effect::WriteArtifact(output(out.clone())),
        Effect::MakeArtifactFolder(out.clone()),
        Effect::ListFolderByPath(out.clone()),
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

/// An agent's listing of `out`, kept in `project`.
fn agents_listing(admission: &Admission) -> Admitted {
    let agent = Subject::agent(unrestricted().1);
    admission
        .admit_command_folder_listing(&agent, &EXPORT, key("out"), Some(key("project")))
        .expect("admitted")
}

/// The folder an export goes into is listed under the listing's own stamp,
/// a picked folder's or a command's, that one folder only, and that stamp
/// writes nothing. Neither write stamp of that folder lists it.
#[test]
fn only_a_listing_stamp_issues_the_listing_by_path_of_its_one_folder() {
    let admission = Admission::desktop(unrestricted().0).0;
    let person = Subject::person(unrestricted().1);
    let out = key("out");
    let picked = admission
        .admit_picked_folder(&person, out.clone())
        .expect("admitted");
    let picked_listing = admission
        .admit_picked_folder_listing(&person, out.clone())
        .expect("admitted");
    let command = Admitted::for_effect_tests(
        picked.scope().clone(),
        Capability::Export,
        EffectTarget::Under(out.clone()),
    );
    let list = |folder: &StoreKey, stamp: &Admitted| {
        Effect::ListFolderByPath(folder.clone()).issue(stamp).err()
    };
    let exceeds = Some(IssueRefused::Rule(RuleId::EffectExceedsCapability));

    for stamp in [&picked_listing, &agents_listing(&admission)] {
        assert_eq!(list(&out, stamp), None);
        for other in [key("beside"), out.join("sub").expect("a key")] {
            let outside = Some(IssueRefused::OutsideTarget(other.clone()));
            assert_eq!(list(&other, stamp), outside);
        }
        for other in [
            Effect::WriteFolderByPath(export_into(&out)),
            Effect::WritePickedFolder(export_into(&out)),
            Effect::ListFolder(out.clone()),
            Effect::ReadPickedFile(out.clone()),
        ] {
            assert_eq!(other.issue(stamp).err(), exceeds);
        }
        let writes = stamp.scope().confine().write();
        assert!(!writes.contains(&out) && !writes.contains(&key("project")));
    }
    for stamp in [&picked, &agents_stamp(&admission), &command] {
        assert_eq!(list(&out, stamp), exceeds);
    }
}

/// The store is handed the agent's own folder to check a listing against,
/// as for its write.
#[test]
fn an_agents_listing_is_confined_to_its_folder() {
    let admission = Admission::desktop(unrestricted().0).0;
    let stamp = agents_listing(&admission);

    assert_eq!(stamp.scope().origin(), &OriginClass::Agent);
    let reads: Vec<&StoreKey> = stamp.scope().confine().read().iter().collect();
    assert_eq!(reads, [&key("project")]);
}

/// Whoever is refused the write is refused the listing, with the same words.
#[test]
fn a_subject_refused_the_write_is_refused_the_listing_alike() {
    let admission = Admission::desktop(unrestricted().0).0;
    let agent = Subject::agent(unrestricted().1);
    let stranger = Subject::person(ActorId::opaque("stranger").expect("an id"));
    let out = key("out");

    for subject in [&agent, &stranger] {
        let write = admission.admit_picked_folder(subject, out.clone()).err();
        assert!(write.is_some());
        let listing = admission.admit_picked_folder_listing(subject, out.clone());
        assert_eq!(listing.err(), write);
    }
    let write = admission.admit_command_folder(&stranger, &EXPORT, out.clone(), None);
    let listing = admission.admit_command_folder_listing(&stranger, &EXPORT, out, None);
    let refused = write.err();
    assert!(refused.is_some());
    assert_eq!(listing.err(), refused);
}
