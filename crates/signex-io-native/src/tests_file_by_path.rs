//! The write of one file by path: nothing at the name is replaced that the
//! caller may not replace, and an agent's file lands in its folder only.

use std::path::Path;
use std::sync::Arc;

#[cfg(unix)]
use signex_io::Failure;
use signex_io::{
    ArtifactSink, ArtifactWrite, BindEpoch, FileByPathOutcome, FileByPathWrite, FileNotWritten,
    StoreKey,
};

use crate::tests::{key_in, scope_at};
use crate::tests_artifacts::answer;
use crate::{NativeArtifactSink, ScopedFs};

/// Write `new` at `key` for a caller whose confine is `within`.
fn write(within: &Path, key: StoreKey, replace: bool) -> FileByPathOutcome {
    let write = FileByPathWrite {
        file: ArtifactWrite {
            key,
            bytes: b"new".to_vec(),
            replace,
        },
        replaces_link: false,
    };
    ask(within, write)
}

/// Write `new` at `key`, a file the person picked, over a link there too.
#[cfg(unix)]
fn write_over_link(within: &Path, key: StoreKey) -> FileByPathOutcome {
    let write = FileByPathWrite {
        file: ArtifactWrite {
            key,
            bytes: b"new".to_vec(),
            replace: true,
        },
        replaces_link: true,
    };
    ask(within, write)
}

fn ask(within: &Path, write: FileByPathWrite) -> FileByPathOutcome {
    let sink = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    let scope = scope_at(within, BindEpoch::NONE);
    answer(|reply| sink.write_file_by_path(&scope, write, reply))
}

/// In the folder the confine names and in one below it: the missing folders
/// are made, and a file is replaced only when the caller may.
#[test]
fn a_file_there_is_kept_unless_the_caller_may_replace_it() {
    for names in [&["bom.csv"][..], &["fab", "out", "bom.csv"][..]] {
        let dir = tempfile::tempdir().expect("a temp folder");
        let key = key_in(dir.path(), names);
        let file = dir.path().join(names.join("/"));
        assert_eq!(write(dir.path(), key.clone(), false), Ok(()));
        std::fs::write(&file, b"mine").expect("the person's file");

        let kept = write(dir.path(), key.clone(), false);

        assert_eq!(kept, Err(FileNotWritten::AlreadyThere));
        assert_eq!(std::fs::read(&file).expect("read"), b"mine");
        assert_eq!(write(dir.path(), key, true), Ok(()));
        assert_eq!(std::fs::read(&file).expect("read"), b"new");
    }
}

#[test]
fn a_folder_at_the_name_and_a_file_in_the_way_are_told_apart() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::create_dir(dir.path().join("out")).expect("a folder");
    std::fs::write(dir.path().join("a"), b"x").expect("a file");

    let at_folder = write(dir.path(), key_in(dir.path(), &["out"]), true);
    assert_eq!(at_folder, Err(FileNotWritten::NotAFile));
    let below_file = write(dir.path(), key_in(dir.path(), &["a", "b.csv"]), true);
    assert!(below_file.is_err(), "{below_file:?}");
    assert_eq!(std::fs::read(dir.path().join("a")).expect("read"), b"x");
}

/// Maintainer decision of 2026-12-23: a write that says so replaces the link
/// itself, and the design behind it is kept. A link to a folder is refused,
/// and so is every link when the confine names a folder further up.
#[cfg(unix)]
#[test]
fn a_write_that_replaces_a_link_keeps_the_file_behind_it() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let design = dir.path().join("board.snxpcb");
    std::fs::write(&design, b"design").expect("a design");
    let folder = dir.path().join("fab");
    std::fs::create_dir(&folder).expect("a folder");
    let to_design = folder.join("board.pdf");
    std::os::unix::fs::symlink(&design, &to_design).expect("a link");
    let to_folder = dir.path().join("out.pdf");
    std::os::unix::fs::symlink(&folder, &to_folder).expect("a link");

    let further_up = write_over_link(dir.path(), key_in(dir.path(), &["fab", "board.pdf"]));
    let refused = Err(FileNotWritten::Failed(Failure::RefusedReference));
    assert_eq!(further_up, refused);
    assert_eq!(std::fs::read_link(&to_design).expect("a link"), design);

    let picked = key_in(&folder, &["board.pdf"]);
    assert_eq!(write_over_link(&folder, picked), Ok(()));
    assert!(!to_design.is_symlink(), "the link itself was replaced");
    assert_eq!(std::fs::read(&to_design).expect("read"), b"new");
    assert_eq!(std::fs::read(&design).expect("read"), b"design");

    let at_folder = write_over_link(dir.path(), key_in(dir.path(), &["out.pdf"]));
    assert_eq!(at_folder, Err(FileNotWritten::NotAFile));
    assert_eq!(std::fs::read_link(&to_folder).expect("a link"), folder);
}

/// Data loss: a link at the name is kept, with the design behind it, unless
/// the write says that it replaces one.
#[cfg(unix)]
#[test]
fn a_link_at_the_name_is_kept_unless_the_write_replaces_it() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let design = dir.path().join("board.snxpcb");
    std::fs::write(&design, b"design").expect("a design");
    let link = dir.path().join("board.pdf");
    std::os::unix::fs::symlink(&design, &link).expect("a link");

    let refused = write(dir.path(), key_in(dir.path(), &["board.pdf"]), true);

    assert_eq!(refused, Err(FileNotWritten::Failed(Failure::LinkAtName)));
    assert_eq!(std::fs::read_link(&link).expect("a link"), design);
    assert_eq!(std::fs::read(&design).expect("read"), b"design");
}

/// An agent's file is judged where it really lies: a link in its folder does
/// not lead it out, and its folder named through another link is still its
/// own.
#[cfg(unix)]
#[test]
fn an_agents_file_lands_in_its_folder_only() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let project = dir.path().join("p");
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir(&project).expect("the project");
    std::fs::create_dir(&elsewhere).expect("a folder");
    std::os::unix::fs::symlink(&elsewhere, project.join("out")).expect("a link");
    std::os::unix::fs::symlink(&project, dir.path().join("alias")).expect("a link");
    let refused = Err(FileNotWritten::Failed(Failure::RefusedReference));

    let beside = key_in(dir.path(), &["elsewhere", "a.csv"]);
    assert_eq!(write(&project, beside, true), refused);
    let through = key_in(&project, &["out", "a.csv"]);
    assert_eq!(write(&project, through, true), refused);
    let there = std::fs::read_dir(&elsewhere).expect("read").count();
    assert_eq!(there, 0, "nothing outside");

    let alias = key_in(dir.path(), &["alias", "fab", "a.csv"]);
    assert_eq!(write(&project, alias, true), Ok(()));
    assert!(project.join("fab/a.csv").is_file());
}
