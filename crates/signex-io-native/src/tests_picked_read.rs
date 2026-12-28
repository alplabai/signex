//! `NativePickedFiles`: the read of the one file a scope names, in a folder
//! nothing bound. The grant that lets a caller ask for it is the core's,
//! tested there.

use std::path::Path;
use std::sync::Arc;

use signex_io::{
    ActorId, BindEpoch, Confine, DocumentStore, EffectScope, Failure, OriginClass,
    PickedFileReader, ReadOutcome, StoreKey,
};

use crate::tests::key_in;
use crate::tests_artifacts::answer;
use crate::{NativeDocumentStore, NativePickedFiles, ScopedFs};

/// The scope of a person's pick of `file` alone, over no bind.
fn picked(file: &StoreKey) -> EffectScope {
    let confine = Confine::new([file.clone()], [file.clone()]).expect("a confine");
    EffectScope::new(
        OriginClass::Person,
        ActorId::default_local(),
        confine,
        BindEpoch::NONE,
    )
}

fn read(scope: &EffectScope, file: StoreKey) -> ReadOutcome {
    answer(|reply| NativePickedFiles.read_picked(scope, file, reply))
}

/// `name` in `dir`, read as the person's pick.
fn read_pick(dir: &Path, name: &str) -> ReadOutcome {
    let file = key_in(dir, &[name]);
    read(&picked(&file), file)
}

/// The picked file is read where no root is bound, the file beside it is
/// not, and the document store still reaches neither.
#[test]
fn a_picked_file_is_read_and_gives_no_right_on_its_folder() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::write(dir.path().join("a.snxsch"), b"sheet").expect("a file");
    std::fs::write(dir.path().join("b.snxsch"), b"other").expect("a file");
    let file = key_in(dir.path(), &["a.snxsch"]);
    let scope = picked(&file);

    assert_eq!(read(&scope, file.clone()), Ok(b"sheet".to_vec()));

    let beside = read(&scope, key_in(dir.path(), &["b.snxsch"]));
    assert_eq!(beside, Err(Failure::RefusedReference));
    let store = NativeDocumentStore::new(Arc::new(ScopedFs::default()));
    let unbound = answer(|reply| store.read(&scope, file, reply));
    assert_eq!(unbound, Err(Failure::RefusedReference));
}

#[test]
fn a_missing_file_a_missing_folder_and_a_folder_are_told_apart() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::create_dir(dir.path().join("sub")).expect("a folder");

    let missing = read_pick(dir.path(), "gone.snxsch");
    assert_eq!(missing, Err(Failure::NotFound));
    let no_folder = read_pick(&dir.path().join("gone"), "a.snxsch");
    assert_eq!(no_folder, Err(Failure::MissingParentDir));
    let folder = read_pick(dir.path(), "sub");
    assert!(matches!(folder, Err(Failure::Io(_))), "{folder:?}");
}

/// A link beside its target is followed; one that leads out of the picked
/// file's folder is refused.
#[cfg(unix)]
#[test]
fn a_picked_link_is_followed_only_within_its_own_folder() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let away = tempfile::tempdir().expect("a temp folder");
    std::fs::write(dir.path().join("a.snxsch"), b"sheet").expect("a file");
    std::fs::write(away.path().join("b.snxsch"), b"away").expect("a file");
    let link = |to: &Path, name: &str| {
        std::os::unix::fs::symlink(to, dir.path().join(name)).expect("a link");
    };
    link(&dir.path().join("a.snxsch"), "near.snxsch");
    link(&away.path().join("b.snxsch"), "far.snxsch");

    assert_eq!(read_pick(dir.path(), "near.snxsch"), Ok(b"sheet".to_vec()));
    let far = read_pick(dir.path(), "far.snxsch");
    assert_eq!(far, Err(Failure::RefusedReference));
}
