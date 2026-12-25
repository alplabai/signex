//! The native ports over `ScopedFs`: binding epochs, `NativeRoots` and
//! `NativeDocumentStore`.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use signex_io::{
    BindEpoch, BindOutcome, BindRefusal, ChangeOutcome, DocumentStore, DocumentWrite, EffectScope,
    Expect, Failure, Listed, ListedKind, Lost, Made, ReadOutcome, Reply, StoreKey, StoreRoots,
    WriteOutcome,
};
use signex_io_platform_fs::ConfineKind;

use crate::tests::{key_in, root_key, scope_at, scope_for};
use crate::{NativeDocumentStore, NativeRoots, RootRefused, ScopedFs, token_of};

/// What a reply was answered with.
pub(crate) fn answer<T: Send + 'static>(call: impl FnOnce(Reply<T>)) -> Result<T, Lost> {
    let slot = Arc::new(Mutex::new(None));
    let sink = Arc::clone(&slot);
    call(Reply::new(move |answer| {
        *sink.lock().expect("slot lock") = Some(answer);
    }));
    let answered = slot.lock().expect("slot lock").take();
    answered.expect("the port answered before it returned")
}

fn bound(outcome: BindOutcome) -> BindEpoch {
    match outcome {
        BindOutcome::Bound { epoch } => epoch,
        other => panic!("the root binds: {other:?}"),
    }
}

fn bind(roots: &NativeRoots, scope: &EffectScope, root: StoreKey) -> Result<BindOutcome, Lost> {
    answer(|reply| roots.bind(scope, root, reply))
}

/// Each bind hands out a newer epoch, and a scope stamped before a root was
/// bound again does not reach the new binding: a stale job from a closed
/// session cannot use a reopened project.
#[test]
fn a_scope_from_before_a_root_was_bound_again_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let fs = ScopedFs::default();
    let first = fs.bind(root_key(dir.path())).expect("the root binds");
    let stale = scope_at(dir.path(), first);
    let key = key_in(dir.path(), &["a.snxsch"]);
    assert!(fs.for_write(&stale, &key).is_ok(), "the first binding");

    assert!(fs.release(&root_key(dir.path()), first));
    let again = fs.bind(root_key(dir.path())).expect("the root binds again");

    assert!(again > first);
    assert_eq!(
        fs.for_write(&stale, &key).map(drop),
        Err(Failure::RefusedReference)
    );
    assert!(fs.for_write(&scope_at(dir.path(), again), &key).is_ok());
}

/// A scope stamped before any bind reaches nothing.
#[test]
fn a_scope_at_no_epoch_reaches_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let fs = ScopedFs::default();
    fs.bind(root_key(dir.path())).expect("the root binds");
    let none = scope_at(dir.path(), BindEpoch::NONE);
    let key = key_in(dir.path(), &["a.snxsch"]);
    assert_eq!(
        fs.for_read(&none, &key).map(drop),
        Err(Failure::RefusedReference)
    );
}

/// A rename the person authorised rebinds at a newer epoch; the scopes
/// stamped before it do not follow the folder.
#[test]
fn a_rebind_hands_out_a_newer_epoch() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (old, new) = (base.path().join("old"), base.path().join("new"));
    std::fs::create_dir(&old).expect("the folder is made");
    let fs = ScopedFs::default();
    let first = fs.bind(root_key(&old)).expect("the root binds");
    std::fs::rename(&old, &new).expect("the rename succeeds");

    let moved = fs
        .rebind(&root_key(&old), first, root_key(&new))
        .expect("rebinds");

    assert!(moved > first);
    let key = key_in(&new, &["a.snxsch"]);
    assert_eq!(
        fs.for_write(&scope_at(&new, first), &key).map(drop),
        Err(Failure::RefusedReference)
    );
    assert!(fs.for_write(&scope_at(&new, moved), &key).is_ok());
}

#[test]
fn the_root_port_binds_only_a_root_of_its_scope() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");
    let fs = Arc::new(ScopedFs::default());
    let roots = NativeRoots::new(Arc::clone(&fs));

    let refused = bind(&roots, &scope_for(dir.path()), root_key(other.path()));
    assert_eq!(
        refused,
        Ok(BindOutcome::Refused(BindRefusal::RefusedReference))
    );

    let epoch =
        bound(bind(&roots, &scope_for(dir.path()), root_key(dir.path())).expect("answered"));
    assert!(epoch > BindEpoch::NONE);
    let outside =
        answer(|reply| roots.release(&scope_at(other.path(), epoch), root_key(dir.path()), reply));
    assert_eq!(outside, Ok(false), "a root outside the scope stays held");
    let released =
        answer(|reply| roots.release(&scope_at(dir.path(), epoch), root_key(dir.path()), reply));
    assert_eq!(released, Ok(true));
}

/// Two projects in one folder each hold its root: closing one leaves the
/// other's writes working, and the root goes with the last holder.
#[test]
fn a_root_two_binds_hold_stays_until_both_release() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let fs = ScopedFs::default();
    let first = fs.bind(root_key(dir.path())).expect("binds");
    let second = fs.bind(root_key(dir.path())).expect("binds again");
    let key = key_in(dir.path(), &["a.snxsch"]);

    assert!(fs.release(&root_key(dir.path()), first));

    assert!(
        fs.for_write(&scope_at(dir.path(), second), &key).is_ok(),
        "the second holder still writes"
    );
    assert!(fs.release(&root_key(dir.path()), second));
    assert_eq!(
        fs.for_write(&scope_at(dir.path(), second), &key).map(drop),
        Err(Failure::RefusedReference)
    );
}

/// A release stamped for a bind that no longer holds the root (a stale
/// completion after a reopen, an old stamp kept around) releases nothing,
/// and the newer bind keeps working.
#[test]
fn a_stale_release_leaves_a_newer_bind_held() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let fs = Arc::new(ScopedFs::default());
    let roots = NativeRoots::new(Arc::clone(&fs));
    let first = bound(bind(&roots, &scope_for(dir.path()), root_key(dir.path())).expect("ok"));
    let released =
        answer(|reply| roots.release(&scope_at(dir.path(), first), root_key(dir.path()), reply));
    assert_eq!(released, Ok(true));
    let second = bound(bind(&roots, &scope_for(dir.path()), root_key(dir.path())).expect("ok"));

    let stale =
        answer(|reply| roots.release(&scope_at(dir.path(), first), root_key(dir.path()), reply));
    let unknown =
        answer(|reply| roots.release(&scope_for(dir.path()), root_key(dir.path()), reply));

    assert_eq!(stale, Ok(false));
    assert_eq!(
        unknown,
        Ok(false),
        "an epoch that bound nothing releases nothing"
    );
    let key = key_in(dir.path(), &["a.snxsch"]);
    assert!(fs.for_write(&scope_at(dir.path(), second), &key).is_ok());
}

/// A bind that lands late for a closed project, after the reopened project
/// bound the same folder, is released alone: the reopened project's scopes,
/// stamped at its own bind, still reach the folder.
#[test]
fn a_late_bind_released_leaves_the_earlier_holders_scopes_working() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let fs = ScopedFs::default();
    let reopened = fs.bind(root_key(dir.path())).expect("binds");
    let late = fs.bind(root_key(dir.path())).expect("binds again");

    assert!(fs.release(&root_key(dir.path()), late));

    let key = key_in(dir.path(), &["a.snxsch"]);
    assert!(fs.for_write(&scope_at(dir.path(), reopened), &key).is_ok());
}

/// Another folder moved in at a held key never joins it: the bind is
/// refused and the holders keep the folder they hold.
#[test]
fn a_bind_of_another_folder_at_a_held_key_is_refused() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (project, aside) = (base.path().join("project"), base.path().join("aside"));
    std::fs::create_dir(&project).expect("the folder is made");
    let fs = Arc::new(ScopedFs::default());
    let first = fs.bind(root_key(&project)).expect("binds");
    std::fs::rename(&project, &aside).expect("moved aside");
    std::fs::create_dir(&project).expect("another folder in its place");

    let refused = fs.bind(root_key(&project)).map(drop);

    assert!(
        matches!(refused, Err(ref e) if e.another_folder),
        "{refused:?}"
    );
    let roots = NativeRoots::new(Arc::clone(&fs));
    let answered = bind(&roots, &scope_for(&project), root_key(&project));
    assert_eq!(
        answered,
        Ok(BindOutcome::Refused(BindRefusal::AnotherFolder)),
        "the port names it as another folder, not as out of reach"
    );
    // The held root is still the moved folder: a write by its path lands in
    // neither folder.
    let key = key_in(&project, &["a.snxsch"]);
    let scoped = fs
        .for_write(&scope_at(&project, first), &key)
        .expect("held");
    let written = scoped.root().write(
        scoped.path(),
        b"x",
        signex_io_platform_fs::Landing::Replace,
        signex_io_platform_fs::Links::Refuse,
    );
    assert!(written.is_err());
    assert!(!project.join("a.snxsch").exists());
    assert!(!aside.join("a.snxsch").exists());
}

/// A rebind whose `from` is outside its scope moves nothing.
#[test]
fn a_rebind_from_outside_the_scope_is_refused() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (old, new) = (base.path().join("old"), base.path().join("new"));
    std::fs::create_dir(&old).expect("the folder is made");
    let fs = Arc::new(ScopedFs::default());
    let roots = NativeRoots::new(Arc::clone(&fs));
    let epoch = bound(bind(&roots, &scope_for(&old), root_key(&old)).expect("ok"));
    std::fs::rename(&old, &new).expect("the rename succeeds");

    let refused = answer(|reply| {
        roots.rebind(
            &scope_at(&new, epoch),
            root_key(&old),
            root_key(&new),
            reply,
        );
    });

    assert_eq!(
        refused,
        Ok(BindOutcome::Refused(BindRefusal::RefusedReference))
    );
}

#[test]
fn the_root_port_names_a_missing_folder() {
    let base = tempfile::tempdir().expect("a temp folder");
    let gone = base.path().join("gone");
    let roots = NativeRoots::new(Arc::new(ScopedFs::default()));
    let refused = bind(&roots, &scope_for(&gone), root_key(&gone));
    assert_eq!(refused, Ok(BindOutcome::Refused(BindRefusal::NotFound)));
}

/// A volume without a stable identity is refused by the block's own kind,
/// whatever its platform failure reads.
#[test]
fn a_root_without_stable_identity_is_refused_as_one() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let refused = RootRefused {
        key: root_key(dir.path()),
        failure: Failure::Io("the volume keeps no file ids".into()),
        cause: Some(ConfineKind::NoStableIdentity),
        another_folder: false,
    };
    assert_eq!(
        crate::roots::refusal(&refused),
        BindRefusal::NoStableIdentity
    );
}

pub(crate) fn store_for(dir: &std::path::Path) -> NativeDocumentStore {
    let fs = Arc::new(ScopedFs::default());
    fs.bind(root_key(dir)).expect("the root binds");
    NativeDocumentStore::new(fs)
}

fn write(
    store: &NativeDocumentStore,
    scope: &EffectScope,
    key: StoreKey,
    bytes: &[u8],
    expect: Expect,
) -> WriteOutcome {
    let write = DocumentWrite {
        key,
        bytes: bytes.to_vec(),
        expect,
        deadline: Instant::now(),
    };
    answer(|reply| store.write(scope, write, reply)).expect("the store answers")
}

#[test]
fn a_folder_is_listed_within_the_read_confine_only() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");
    std::fs::create_dir(dir.path().join("symbols")).expect("a folder");
    let store = store_for(dir.path());
    let list = |folder| {
        answer(|reply| store.list(&scope_for(dir.path()), folder, reply)).expect("answered")
    };

    let symbols = Listed {
        name: "symbols".into(),
        kind: ListedKind::Folder,
    };
    assert_eq!(list(root_key(dir.path())), Ok(vec![symbols]));
    let gone = list(key_in(dir.path(), &["gone"]));
    assert_eq!(gone, Err(Failure::NotFound));
    assert!(list(root_key(other.path())).is_err());
}

#[test]
fn a_document_write_lands_when_its_expectation_holds() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let store = store_for(dir.path());
    let key = key_in(dir.path(), &["a.snxsch"]);
    let scope = scope_for(dir.path());

    let first = write(
        &store,
        &scope,
        key.clone(),
        b"one",
        Expect::VersionOrAbsent(token_of(b"x")),
    );
    assert_eq!(
        first,
        WriteOutcome::Written {
            version: token_of(b"one")
        }
    );

    let second = write(
        &store,
        &scope,
        key,
        b"two",
        Expect::Version(token_of(b"one")),
    );
    assert_eq!(
        second,
        WriteOutcome::Written {
            version: token_of(b"two")
        }
    );
    let on_disk = std::fs::read(dir.path().join("a.snxsch")).expect("the file reads");
    assert_eq!(on_disk, b"two");
}

/// The first save of a notebook makes `notebook/`; made again it is kept
/// with what it holds.
#[test]
fn a_documents_folder_is_made_once_and_kept() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let store = store_for(dir.path());
    let scope = scope_for(dir.path());
    let make = |names: &[&str]| make_folder(&store, &scope, key_in(dir.path(), names));

    assert_eq!(make(&["notebook"]), Ok(true));
    std::fs::write(dir.path().join("notebook/a.typ"), b"kept").expect("a file");
    assert_eq!(make(&["notebook"]), Ok(false));
    let kept = std::fs::read(dir.path().join("notebook/a.typ")).expect("the file reads");
    assert_eq!(kept, b"kept");
    assert_eq!(make(&["notebook", "generated"]), Ok(true));
    assert!(dir.path().join("notebook/generated").is_dir());
}

/// A `notebook/` linked to another folder of the project is that folder,
/// already there.
#[cfg(unix)]
#[test]
fn a_documents_folder_linked_inside_the_project_is_already_there() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let store = store_for(dir.path());
    let scope = scope_for(dir.path());
    std::fs::create_dir(dir.path().join("docs")).expect("the folder is made");
    std::os::unix::fs::symlink("docs", dir.path().join("notebook")).expect("the link is made");

    let made = make_folder(&store, &scope, key_in(dir.path(), &["notebook"]));
    assert_eq!(made, Ok(false));
}

/// Only the one folder is made: a missing folder above it, the project's
/// own included, is said, not made again.
#[test]
fn a_documents_folder_is_not_made_when_the_folder_above_is_missing() {
    let base = tempfile::tempdir().expect("a temp folder");
    let project = base.path().join("project");
    std::fs::create_dir(&project).expect("the folder is made");
    let store = store_for(&project);
    let scope = scope_for(&project);
    let make = |names: &[&str]| make_folder(&store, &scope, key_in(&project, names));

    assert_eq!(
        make(&["notebook", "generated"]),
        Err(Failure::MissingParentDir)
    );
    assert!(!project.join("notebook").exists());
    std::fs::remove_dir(&project).expect("the project folder goes");
    assert_eq!(make(&["notebook"]), Err(Failure::MissingParentDir));
    assert!(!project.exists());
}

/// `Absent` writes a new document, and never replaces one already there:
/// that answers as a failed expectation with what is there.
#[test]
fn an_absent_write_lands_only_where_nothing_is() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let store = store_for(dir.path());
    let scope = scope_for(dir.path());
    let key = key_in(dir.path(), &["new.snxsch"]);

    let first = write(&store, &scope, key.clone(), b"mine", Expect::Absent);
    assert_eq!(
        first,
        WriteOutcome::Written {
            version: token_of(b"mine")
        }
    );

    let second = write(&store, &scope, key, b"again", Expect::Absent);
    assert_eq!(
        second,
        WriteOutcome::ExpectationFailed {
            observed: Some(token_of(b"mine"))
        }
    );
    let on_disk = std::fs::read(dir.path().join("new.snxsch")).expect("the file reads");
    assert_eq!(on_disk, b"mine");
}

fn make_folder(store: &NativeDocumentStore, scope: &EffectScope, key: StoreKey) -> ChangeOutcome {
    answer(|reply| store.make_folder(scope, key, reply)).expect("the store answers")
}

fn take_back(store: &NativeDocumentStore, scope: &EffectScope, made: Made) -> ChangeOutcome {
    answer(|reply| store.take_back(scope, made, reply)).expect("the store answers")
}

/// A folder is made one level at a time, and the store says whether it made
/// it: a creation that fails later takes back only its own.
#[test]
fn a_folder_is_made_once_and_only_in_a_parent_that_is_there() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let store = store_for(dir.path());
    let scope = scope_for(dir.path());
    let sub = key_in(dir.path(), &["sub"]);
    let deep = key_in(dir.path(), &["sub", "deep"]);

    let orphan = make_folder(&store, &scope, deep.clone());
    assert_eq!(orphan, Err(Failure::MissingParentDir));
    assert_eq!(make_folder(&store, &scope, sub.clone()), Ok(true));
    assert_eq!(make_folder(&store, &scope, sub), Ok(false));
    assert_eq!(make_folder(&store, &scope, deep), Ok(true));
    assert!(dir.path().join("sub").join("deep").is_dir());
}

/// A document made is taken back while it is as it was made, and kept once
/// someone changed it.
#[test]
fn a_document_is_taken_back_only_while_it_is_as_made() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let store = store_for(dir.path());
    let scope = scope_for(dir.path());
    let file = dir.path().join("new.snxsch");
    let key = key_in(dir.path(), &["new.snxsch"]);
    let made = Made::Document {
        key: key.clone(),
        version: token_of(b"mine"),
    };

    write(&store, &scope, key.clone(), b"mine", Expect::Absent);
    assert_eq!(take_back(&store, &scope, made.clone()), Ok(true));
    assert!(!file.exists());
    assert_eq!(take_back(&store, &scope, made.clone()), Ok(false));

    std::fs::write(&file, b"theirs").expect("another program's file");
    assert_eq!(take_back(&store, &scope, made), Ok(false));
    assert_eq!(std::fs::read(&file).expect("the file reads"), b"theirs");
}

/// A folder made is taken back only while it is empty, and never outside
/// the bound root.
#[test]
fn a_folder_is_taken_back_only_while_it_is_empty() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");
    let store = store_for(dir.path());
    let scope = scope_for(dir.path());
    let sub = dir.path().join("sub");
    let made = Made::Folder(key_in(dir.path(), &["sub"]));

    make_folder(&store, &scope, key_in(dir.path(), &["sub"])).expect("made");
    std::fs::write(sub.join("notes.txt"), b"theirs").expect("the user's file");
    assert_eq!(take_back(&store, &scope, made.clone()), Ok(false));
    assert!(sub.join("notes.txt").exists());
    std::fs::remove_file(sub.join("notes.txt")).expect("removed");
    assert_eq!(take_back(&store, &scope, made), Ok(true));
    assert!(!sub.exists());

    std::fs::create_dir(other.path().join("sub")).expect("a folder elsewhere");
    let elsewhere = Made::Folder(key_in(other.path(), &["sub"]));
    assert_eq!(
        take_back(&store, &scope, elsewhere),
        Err(Failure::RefusedReference)
    );
    assert!(other.path().join("sub").is_dir());
}

#[test]
fn a_document_changed_on_disk_fails_the_expectation_and_is_kept() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::write(dir.path().join("a.snxsch"), b"theirs").expect("written");
    let store = store_for(dir.path());
    let key = key_in(dir.path(), &["a.snxsch"]);

    let outcome = write(
        &store,
        &scope_for(dir.path()),
        key,
        b"mine",
        Expect::Version(token_of(b"base")),
    );

    assert_eq!(
        outcome,
        WriteOutcome::ExpectationFailed {
            observed: Some(token_of(b"theirs"))
        }
    );
    let on_disk = std::fs::read(dir.path().join("a.snxsch")).expect("the file reads");
    assert_eq!(on_disk, b"theirs");
}

#[test]
fn a_document_write_outside_the_confine_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");
    let store = store_for(dir.path());
    let key = key_in(other.path(), &["a.snxsch"]);

    let outcome = write(
        &store,
        &scope_for(dir.path()),
        key,
        b"x",
        Expect::VersionOrAbsent(token_of(b"x")),
    );

    assert_eq!(outcome, WriteOutcome::Failed(Failure::RefusedReference));
    assert!(!other.path().join("a.snxsch").exists());
}

fn read(store: &NativeDocumentStore, scope: &EffectScope, key: StoreKey) -> ReadOutcome {
    answer(|reply| store.read(scope, key, reply)).expect("the store answers")
}

/// A read under a bound root of its scope answers the file's bytes; a file
/// that is not there answers `NotFound`.
#[test]
fn a_document_read_under_a_bound_root_answers_its_bytes() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::write(dir.path().join("a.snxsym"), b"symbol").expect("written");
    let store = store_for(dir.path());
    let scope = scope_for(dir.path());

    let found = read(&store, &scope, key_in(dir.path(), &["a.snxsym"]));
    let missing = read(&store, &scope, key_in(dir.path(), &["b.snxsym"]));

    assert_eq!(found, Ok(b"symbol".to_vec()));
    assert_eq!(missing, Err(Failure::NotFound));
}

/// A read outside the scope's roots, under a root not bound, or through a
/// scope stamped before its root was bound again is refused, never read.
#[test]
fn a_document_read_outside_the_bound_confine_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");
    std::fs::write(other.path().join("a.snxsym"), b"theirs").expect("written");
    std::fs::write(dir.path().join("a.snxsym"), b"mine").expect("written");
    let fs = Arc::new(ScopedFs::default());
    let first = fs.bind(root_key(dir.path())).expect("the root binds");
    let store = NativeDocumentStore::new(Arc::clone(&fs));
    let key = key_in(dir.path(), &["a.snxsym"]);

    let outside = read(
        &store,
        &scope_for(dir.path()),
        key_in(other.path(), &["a.snxsym"]),
    );
    let unbound = read(
        &store,
        &scope_for(other.path()),
        key_in(other.path(), &["a.snxsym"]),
    );
    assert!(fs.release(&root_key(dir.path()), first));
    fs.bind(root_key(dir.path())).expect("the root binds again");
    let stale = read(&store, &scope_at(dir.path(), first), key);

    assert_eq!(outside, Err(Failure::RefusedReference));
    assert_eq!(unbound, Err(Failure::RefusedReference));
    assert_eq!(stale, Err(Failure::RefusedReference));
}

/// A link inside the root that leads out of it is not followed by a read.
#[cfg(unix)]
#[test]
fn a_document_read_through_a_link_out_of_the_root_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");
    std::fs::write(other.path().join("a.snxsym"), b"theirs").expect("written");
    std::os::unix::fs::symlink(other.path().join("a.snxsym"), dir.path().join("a.snxsym"))
        .expect("the link is made");
    let store = store_for(dir.path());

    let outcome = read(
        &store,
        &scope_for(dir.path()),
        key_in(dir.path(), &["a.snxsym"]),
    );

    assert_eq!(outcome, Err(Failure::RefusedReference));
}

/// Windows: a file link and a junction inside the root that lead out of it
/// are not followed by a read; the bytes outside are never returned. Real
/// links as in `signex-io-platform-fs`'s `windows_link_tests.rs`; runs in
/// the Windows CI shard.
#[cfg(windows)]
#[test]
fn a_document_read_through_a_windows_link_out_of_the_root_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");
    std::fs::create_dir(other.path().join("sub")).expect("the folder is made");
    std::fs::write(other.path().join("a.snxsym"), b"theirs").expect("written");
    std::fs::write(other.path().join("sub").join("b.snxsym"), b"theirs").expect("written");
    std::os::windows::fs::symlink_file(other.path().join("a.snxsym"), dir.path().join("a.snxsym"))
        .expect("the file link is made");
    junction(&dir.path().join("sub"), &other.path().join("sub"));
    std::fs::write(dir.path().join("own.snxsym"), b"ours").expect("written");
    let store = store_for(dir.path());
    let scope = scope_for(dir.path());

    let plain = read(&store, &scope, key_in(dir.path(), &["own.snxsym"]));
    let through_file_link = read(&store, &scope, key_in(dir.path(), &["a.snxsym"]));
    let through_junction = read(&store, &scope, key_in(dir.path(), &["sub", "b.snxsym"]));

    assert_eq!(plain, Ok(b"ours".to_vec()));
    assert_eq!(through_file_link, Err(Failure::RefusedReference));
    assert_eq!(through_junction, Err(Failure::RefusedReference));
}

/// `mklink /J link target`: a junction at `link` to the folder `target`.
#[cfg(windows)]
#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a junction with mklink"
)]
fn junction(link: &std::path::Path, target: &std::path::Path) {
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .expect("cmd runs");
    assert!(made.status.success(), "mklink /J {}", link.display());
}
