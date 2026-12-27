//! The folder write by path: it reaches only what the scope's confine holds
//! on the disk, and checks every place before the first file lands. The grant
//! that lets a caller ask for it is the core's, tested there.

use std::path::Path;
use std::sync::Arc;

use signex_io::{
    ActorId, ArtifactSink, ArtifactWrite, BindEpoch, Confine, EffectScope, Failure,
    FolderListOutcome, ListOutcome, ListedKind, OriginClass, PickedFolderOutcome,
    PickedFolderWrite, StoreKey,
};

use crate::tests::key_in;
use crate::tests_artifacts::answer;
use crate::{NativeArtifactSink, ScopedFs};

/// The scope of an agent whose writes stay in `project`, over no bind.
fn agent_in(project: &Path) -> EffectScope {
    let project = key_in(project, &[]);
    let confine = Confine::new([project.clone()], [project]).expect("a confine");
    EffectScope::new(
        OriginClass::Agent,
        ActorId::default_local(),
        confine,
        BindEpoch::NONE,
    )
}

fn write(scope: &EffectScope, folder: &StoreKey, names: &[&str]) -> PickedFolderOutcome {
    let files = names
        .iter()
        .map(|name| ArtifactWrite {
            key: folder.join(*name).expect("a name"),
            bytes: b"new".to_vec(),
            replace: true,
        })
        .collect();
    let write = PickedFolderWrite {
        folder: folder.clone(),
        files,
    };
    let sink = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    answer(|reply| sink.write_folder_by_path(scope, write, reply))
}

#[test]
fn an_agent_writes_below_its_folder_and_nowhere_beside_it() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let project = dir.path().join("p");
    std::fs::create_dir(&project).expect("the project");
    let scope = agent_in(&project);

    let inside = key_in(&project, &["fab", "out"]);
    assert_eq!(write(&scope, &inside, &["a.gbr"]), Ok(()));
    assert!(project.join("fab/out/a.gbr").is_file());

    let beside = key_in(dir.path(), &["pp"]);
    let refused = write(&scope, &beside, &["a.gbr"]).expect_err("outside");
    assert_eq!(refused.failure, Failure::RefusedReference);
    assert_eq!((refused.at, refused.landed), (beside, 0));
    assert!(!dir.path().join("pp").exists(), "nothing made");
}

/// The confine is decided on the disk: a link in the project does not lead
/// an agent out, and the project named through another link is still inside.
#[cfg(unix)]
#[test]
fn an_agents_folder_is_judged_where_it_really_lies() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let project = dir.path().join("p");
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir(&project).expect("the project");
    std::fs::create_dir(&elsewhere).expect("a folder");
    std::os::unix::fs::symlink(&elsewhere, project.join("out")).expect("a link");
    std::os::unix::fs::symlink(&project, dir.path().join("alias")).expect("a link");
    let scope = agent_in(&project);

    let through = key_in(&project, &["out", "fab"]);
    let refused = write(&scope, &through, &["a.gbr"]).expect_err("leads out");
    assert_eq!(refused.failure, Failure::RefusedReference);
    let there = std::fs::read_dir(&elsewhere).expect("read").count();
    assert_eq!(there, 0, "nothing through the link");

    let alias = key_in(dir.path(), &["alias", "fab"]);
    assert_eq!(write(&scope, &alias, &["a.gbr"]), Ok(()));
    assert!(project.join("fab/a.gbr").is_file());
}

/// Data loss: a link at a file's name leaves the design it leads to, and the
/// files before it in the list, as they were.
#[cfg(unix)]
#[test]
fn a_link_at_a_name_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let design = dir.path().join("board.snxpcb");
    std::fs::write(&design, b"design").expect("a design");
    std::os::unix::fs::symlink(&design, dir.path().join("b.svg")).expect("a link");
    let folder = key_in(dir.path(), &[]);

    let refused = write(&agent_in(dir.path()), &folder, &["a.svg", "b.svg"]).expect_err("refused");

    assert_eq!(refused.failure, Failure::LinkAtName);
    assert_eq!(
        (refused.at, refused.landed),
        (key_in(dir.path(), &["b.svg"]), 0)
    );
    assert!(!dir.path().join("a.svg").exists());
    assert_eq!(std::fs::read(&design).expect("kept"), b"design");
}

fn listing(scope: &EffectScope, folder: &StoreKey) -> FolderListOutcome {
    let sink = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    answer(|reply| sink.list_folder(scope, folder.clone(), reply))
}

fn list(scope: &EffectScope, folder: &StoreKey) -> ListOutcome {
    listing(scope, folder).map(|listed| listed.entries)
}

/// #4344: the listing says where the folder really lies. One named through
/// a link and `..` (`p/ln/..`, `ln` a link to `libs/Y/symbols`) is
/// `libs/Y`, the folder the write reaches, and that is the folder listed.
#[cfg(unix)]
#[test]
fn a_folder_named_through_a_link_and_dot_dot_resolves_where_it_lies() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let real = std::fs::canonicalize(dir.path()).expect("resolved");
    std::fs::create_dir_all(real.join("libs/Y/symbols")).expect("a kind folder");
    std::fs::write(real.join("libs/Y/Y.snxlib"), b"library").expect("a library");
    std::fs::create_dir(real.join("p")).expect("a folder");
    std::os::unix::fs::symlink(real.join("libs/Y/symbols"), real.join("p/ln")).expect("a link");
    let named = StoreKey::root(real.join("p/ln/..").as_os_str().as_encoded_bytes().to_vec())
        .expect("a key");

    let listed = listing(&agent_in(&real), &named).expect("listed");

    let resolved = crate::scoped_fs::path_of(&listed.resolved);
    assert_eq!(resolved, Some(real.join("libs/Y")));
    let names: Vec<&str> = listed.entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"Y.snxlib"), "{names:?}");
}

/// The Windows verbatim prefix `canonicalize` gives is taken off, for a
/// drive and for a share; a path with no prefix is kept; any other
/// verbatim or device form has no plain spelling and is refused.
#[test]
fn a_resolved_path_is_spelled_without_the_verbatim_prefix() {
    use std::path::PathBuf;

    use crate::granted_listing::plain_spelling;
    let plain = |text: &str| plain_spelling(PathBuf::from(text));
    let some = |text: &str| Some(PathBuf::from(text));
    assert_eq!(plain(r"\\?\C:\libs\Y"), some(r"C:\libs\Y"));
    assert_eq!(plain(r"\\?\UNC\server\share\Y"), some(r"\\server\share\Y"));
    assert_eq!(plain(r"\\server\share\Y"), some(r"\\server\share\Y"));
    assert_eq!(plain("/libs/Y"), some("/libs/Y"));
    assert_eq!(plain(r"\\?\GLOBALROOT\Device\HarddiskVolume3\Y"), None);
    assert_eq!(
        plain(r"\\?\Volume{0f1e2d3c-0000-0000-0000-000000000000}\Y"),
        None
    );
    assert_eq!(plain(r"\\.\PhysicalDrive0"), None);
}

/// #4306: the native sink lists a real folder no root is bound for, one
/// level, names and kinds, and nothing a file holds.
#[test]
fn a_granted_folder_is_listed_one_level_by_name() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::write(dir.path().join("X.snxlib"), b"library").expect("a file");
    std::fs::create_dir_all(dir.path().join("symbols/deep")).expect("folders");
    let folder = key_in(dir.path(), &[]);

    let mut listed = list(&agent_in(dir.path()), &folder).expect("listed");
    listed.sort_by(|a, b| a.name.cmp(&b.name));

    let names: Vec<(&str, ListedKind)> = (listed.iter())
        .map(|entry| (entry.name.as_str(), entry.kind))
        .collect();
    assert_eq!(
        names,
        [
            ("X.snxlib", ListedKind::File),
            ("symbols", ListedKind::Folder)
        ]
    );
}

/// A link in the folder is listed as `Other`, whatever it leads to, so a
/// link named like a library's file is still seen by name.
#[cfg(unix)]
#[test]
fn a_link_is_listed_as_other() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let elsewhere = tempfile::tempdir().expect("a temp folder");
    std::fs::write(elsewhere.path().join("A.snxlib"), b"library").expect("a file");
    std::os::unix::fs::symlink(
        elsewhere.path().join("A.snxlib"),
        dir.path().join("A.snxlib"),
    )
    .expect("a link to a file");
    std::os::unix::fs::symlink(elsewhere.path(), dir.path().join("lib")).expect("a link");

    let mut listed = list(&agent_in(dir.path()), &key_in(dir.path(), &[])).expect("listed");
    listed.sort_by(|a, b| a.name.cmp(&b.name));

    let names: Vec<(&str, ListedKind)> = (listed.iter())
        .map(|entry| (entry.name.as_str(), entry.kind))
        .collect();
    assert_eq!(
        names,
        [("A.snxlib", ListedKind::Other), ("lib", ListedKind::Other)]
    );
}

/// A folder that is not there is `NotFound`; one beside the confine is
/// refused, whether it is there or not.
#[test]
fn a_missing_or_unreached_folder_is_not_listed() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let project = dir.path().join("p");
    std::fs::create_dir(&project).expect("the project");
    std::fs::create_dir(dir.path().join("beside")).expect("a folder");
    let scope = agent_in(&project);

    let missing = key_in(&project, &["out"]);
    assert_eq!(list(&scope, &missing), Err(Failure::NotFound));
    let beside = key_in(dir.path(), &["beside"]);
    assert_eq!(list(&scope, &beside), Err(Failure::RefusedReference));
}
