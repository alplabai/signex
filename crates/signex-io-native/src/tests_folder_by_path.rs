//! The folder write by path: it reaches only what the scope's confine holds
//! on the disk, and checks every place before the first file lands. The grant
//! that lets a caller ask for it is the core's, tested there.

use std::path::Path;
use std::sync::Arc;

use signex_io::{
    ActorId, ArtifactSink, ArtifactWrite, BindEpoch, Confine, EffectScope, Failure, ListOutcome,
    Listed, ListedKind, OriginClass, PickedFolderOutcome, PickedFolderWrite, StoreKey,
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

/// What `folder` holds, by name, with nothing bound.
fn list(scope: &EffectScope, folder: StoreKey) -> ListOutcome {
    let sink = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    let mut listed = answer(|reply| sink.list_folder_by_path(scope, folder, reply))?;
    listed.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(listed)
}

#[test]
fn a_folder_no_root_is_bound_for_is_listed_and_the_one_beside_it_is_not() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let out = dir.path().join("out");
    std::fs::create_dir_all(out.join("sub")).expect("folders");
    std::fs::write(out.join("a.gbr"), b"x").expect("a file");
    std::fs::write(out.join("sub").join("b.gbr"), b"x").expect("a file");
    let scope = agent_in(&out);

    let entry = |name: &str, kind| Listed {
        name: name.into(),
        kind,
    };
    let there = vec![
        entry("a.gbr", ListedKind::File),
        entry("sub", ListedKind::Folder),
    ];
    assert_eq!(list(&scope, key_in(&out, &[])), Ok(there));
    let below = list(&scope, key_in(&out, &["sub"]));
    assert_eq!(below, Ok(vec![entry("b.gbr", ListedKind::File)]));
    let beside = list(&scope, key_in(dir.path(), &[]));
    assert_eq!(beside, Err(Failure::RefusedReference));
    let gone = dir.path().join("gone");
    let missing = list(&agent_in(&gone), key_in(&gone, &[]));
    assert_eq!(missing, Err(Failure::NotFound));
}

/// A link is listed as neither a file nor a folder, and one that leads out
/// of the confine is not listed through.
#[cfg(unix)]
#[test]
fn a_listing_names_a_link_as_itself_and_follows_none_out() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (project, elsewhere) = (dir.path().join("p"), dir.path().join("elsewhere"));
    std::fs::create_dir(&project).expect("the project");
    std::fs::create_dir(&elsewhere).expect("a folder");
    std::os::unix::fs::symlink(&elsewhere, project.join("out")).expect("a link");
    let scope = agent_in(&project);

    let link = Listed {
        name: "out".into(),
        kind: ListedKind::Other,
    };
    assert_eq!(list(&scope, key_in(&project, &[])), Ok(vec![link]));
    let through = list(&scope, key_in(&project, &["out"]));
    assert_eq!(through, Err(Failure::RefusedReference));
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
