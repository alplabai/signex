//! The write of one file by path: nothing at the name is replaced that the
//! caller may not replace, and an agent's file lands in its folder only.

use std::path::Path;
use std::sync::Arc;

use signex_io::{
    ArtifactSink, ArtifactWrite, BindEpoch, Failure, FileByPathOutcome, FileNotWritten, StoreKey,
};

use crate::tests::{key_in, scope_at};
use crate::tests_artifacts::answer;
use crate::{NativeArtifactSink, ScopedFs};

/// Write `new` at `key` for a caller whose confine is `within`.
fn write(within: &Path, key: StoreKey, replace: bool) -> FileByPathOutcome {
    let write = ArtifactWrite {
        key,
        bytes: b"new".to_vec(),
        replace,
    };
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

/// Data loss: a link at the name is kept, with the design behind it.
#[cfg(unix)]
#[test]
fn a_link_at_the_name_is_never_replaced() {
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
