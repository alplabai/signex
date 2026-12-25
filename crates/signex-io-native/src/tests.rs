//! `ScopedFs`: the roots the configurator binds, releases and moves, and the
//! confine a key is checked against (write-ledger.md, B7).

use std::path::Path;

use signex_io::{ActorId, BindEpoch, Confine, EffectScope, Failure, OriginClass, StoreKey};
use signex_io_platform_fs::{ConfineKind, Landing, Links};

use crate::scoped_fs::failure_of;
use crate::{RootRefused, ScopedFs};

/// A scope stamped after every bind these tests make.
pub(crate) const LATEST: BindEpoch = BindEpoch::new(u64::MAX);

/// Nothing is at `path`, a link there counted as something: one
/// `symlink_metadata`, which neither follows a link nor hides an error
/// other than not-found.
fn absent(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(_) => false,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(error) => panic!("{} could not be checked: {error}", path.display()),
    }
}

pub(crate) fn root_key(dir: &Path) -> StoreKey {
    StoreKey::root(dir.to_str().expect("a UTF-8 temp folder")).expect("a root key")
}

pub(crate) fn key_in(dir: &Path, names: &[&str]) -> StoreKey {
    names.iter().fold(root_key(dir), |key, name| {
        key.join(name.as_bytes()).expect("a key")
    })
}

/// An agent's scope that may read and write only under `dir`, stamped at
/// `epoch`.
pub(crate) fn scope_at(dir: &Path, epoch: BindEpoch) -> EffectScope {
    let root = root_key(dir);
    let confine = Confine::new([root.clone()], [root]).expect("a confine");
    EffectScope::new(OriginClass::Agent, ActorId::default_local(), confine, epoch)
}

/// [`scope_at`] after every bind.
pub(crate) fn scope_for(dir: &Path) -> EffectScope {
    scope_at(dir, LATEST)
}

/// The epoch of the one bind [`granted`] makes.
const GRANTED: BindEpoch = BindEpoch::new(1);

/// The configurator's grant of `dir`: the root opened and held.
fn granted(dir: &Path) -> ScopedFs {
    ScopedFs::open([root_key(dir)]).expect("the root opens")
}

/// Write `bytes` at `names` under `dir` through `fs`, confined to `dir`.
fn write(fs: &ScopedFs, dir: &Path, names: &[&str], bytes: &[u8]) -> Result<(), Failure> {
    let scoped = fs.for_write(&scope_for(dir), &key_in(dir, names))?;
    scoped
        .root()
        .write(scoped.path(), bytes, Landing::Replace, Links::FollowInside)
        .map(drop)
        .map_err(|unwritten| failure_of(unwritten.cause))
}

/// A scope whose write root the configurator never opened is refused, even
/// when the key lies under it: the roots are the held ones.
#[test]
fn a_root_the_configurator_never_opened_is_a_refused_reference() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");

    let refused = granted(other.path())
        .for_write(&scope_for(dir.path()), &key_in(dir.path(), &["a.snxsch"]))
        .map(drop);

    assert_eq!(refused, Err(Failure::RefusedReference));
}

#[test]
fn a_key_outside_the_write_roots_is_a_refused_reference() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");

    let refused = granted(dir.path())
        .for_write(&scope_for(dir.path()), &key_in(other.path(), &["a.snxsch"]))
        .map(drop);

    assert_eq!(refused, Err(Failure::RefusedReference));
}

/// A key under two bound roots is confined to the deeper one.
#[test]
fn the_deepest_bound_root_holds_a_key() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let sheets = dir.path().join("sheets");
    std::fs::create_dir(&sheets).expect("the folder is made");
    let (top, deeper) = (root_key(dir.path()), key_in(dir.path(), &["sheets"]));
    let fs = ScopedFs::open([top.clone(), deeper.clone()]).expect("the roots open");
    let confine = Confine::new([top.clone(), deeper], [top]).expect("a confine");
    let scope = EffectScope::new(
        OriginClass::Agent,
        ActorId::default_local(),
        confine,
        LATEST,
    );

    let scoped = fs
        .for_read(&scope, &key_in(dir.path(), &["sheets", "a.snxsch"]))
        .expect("held");

    let deep = signex_io_platform_fs::Root::open(&sheets).expect("the root opens");
    assert!(scoped.root().is_same_folder(&deep));
}

#[test]
fn a_released_root_is_refused_and_a_root_handed_out_before_still_works() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let fs = granted(dir.path());
    let key = key_in(dir.path(), &["a.snxsch"]);
    let handed = fs.for_write(&scope_for(dir.path()), &key).expect("held");

    assert!(fs.release(&root_key(dir.path()), GRANTED));
    assert!(!fs.release(&root_key(dir.path()), GRANTED), "released once");

    let refused = fs.for_write(&scope_for(dir.path()), &key).map(drop);
    assert_eq!(refused, Err(Failure::RefusedReference));
    handed
        .root()
        .write(handed.path(), b"x", Landing::Replace, Links::Refuse)
        .expect("the root handed out before the release writes");
}

/// The configurator binds through a shared reference while a port reads.
#[test]
fn roots_are_bound_through_a_shared_reference() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");
    let fs = std::sync::Arc::new(granted(dir.path()));
    let binder = std::sync::Arc::clone(&fs);
    let key = root_key(other.path());

    std::thread::spawn(move || binder.bind(key))
        .join()
        .expect("the thread finishes")
        .expect("the root binds");

    assert_eq!(write(&fs, other.path(), &["a.snxsch"], b"x"), Ok(()));
    assert_eq!(write(&fs, dir.path(), &["a.snxsch"], b"x"), Ok(()));
}

/// A write root swapped for a link after the grant does not move the
/// confine: the write goes nowhere.
#[cfg(unix)]
#[test]
fn a_write_root_swapped_for_a_link_after_the_grant_moves_nothing() {
    let base = tempfile::tempdir().expect("a temp folder");
    let project = base.path().join("project");
    let victim = base.path().join("victim");
    std::fs::create_dir(&project).expect("the folder is made");
    std::fs::create_dir(&victim).expect("the folder is made");
    let fs = granted(&project);

    std::fs::remove_dir(&project).expect("the folder is removed");
    std::os::unix::fs::symlink(&victim, &project).expect("the link is made");
    let written = write(&fs, &project, &["a.snxsch"], b"x");

    assert!(absent(&victim.join("a.snxsch")), "landed in victim");
    assert_eq!(written, Err(Failure::RefusedReference));
}

/// A bound root removed from its path is refused as a missing folder, and
/// one put back at that path is a different folder, refused until it is
/// bound again.
#[test]
fn a_bound_root_that_is_removed_is_refused() {
    let base = tempfile::tempdir().expect("a temp folder");
    let project = base.path().join("project");
    std::fs::create_dir(&project).expect("the folder is made");
    let fs = granted(&project);

    std::fs::remove_dir(&project).expect("the folder is removed");
    let removed = write(&fs, &project, &["a.snxsch"], b"x");
    std::fs::create_dir(&project).expect("the folder is made");
    let recreated = write(&fs, &project, &["a.snxsch"], b"x");

    assert_eq!(removed, Err(Failure::MissingParentDir));
    assert_eq!(recreated, Err(Failure::RefusedReference));
    assert!(absent(&project.join("a.snxsch")));
}

/// After a rename the configurator authorized, the root moves to its new
/// path: writes there land, and the old key is released.
#[test]
fn a_rebind_after_an_authorized_rename_takes_the_same_folder() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (old, new) = (base.path().join("old"), base.path().join("new"));
    std::fs::create_dir(&old).expect("the folder is made");
    let fs = granted(&old);

    std::fs::rename(&old, &new).expect("the rename succeeds");
    let before = write(&fs, &new, &["a.snxsch"], b"x");
    fs.rebind(&root_key(&old), GRANTED, root_key(&new))
        .expect("the renamed root rebinds");
    let after = write(&fs, &new, &["a.snxsch"], b"x");

    assert_eq!(before, Err(Failure::RefusedReference));
    assert_eq!(after, Ok(()));
    assert_eq!(
        std::fs::read(new.join("a.snxsch")).expect("the file reads"),
        b"x"
    );
    assert!(
        !fs.release(&root_key(&old), GRANTED),
        "the old key was released"
    );
}

/// A rebind to a path where another folder stands is refused, and the old
/// binding stays as it was.
#[test]
fn a_rebind_to_another_folder_is_refused() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (old, new) = (base.path().join("old"), base.path().join("new"));
    std::fs::create_dir(&old).expect("the folder is made");
    std::fs::create_dir(&new).expect("the folder is made");
    let fs = granted(&old);

    let refused = fs.rebind(&root_key(&old), GRANTED, root_key(&new));

    assert_eq!(
        refused,
        Err(RootRefused {
            key: root_key(&new),
            failure: Failure::RefusedReference,
            cause: None,
            another_folder: false,
        })
    );
    assert_eq!(
        write(&fs, &new, &["a.snxsch"], b"x"),
        Err(Failure::RefusedReference)
    );
    assert_eq!(write(&fs, &old, &["a.snxsch"], b"x"), Ok(()));
}

/// A rebind from a key that holds no root is refused.
#[test]
fn a_rebind_from_an_unbound_key_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let fs = ScopedFs::default();

    let refused = fs.rebind(&root_key(dir.path()), GRANTED, root_key(dir.path()));

    assert!(
        matches!(refused, Err(ref e) if e.failure == Failure::RefusedReference),
        "{refused:?}"
    );
}

/// A refusal the port's `Failure` has no variant for keeps the block's typed
/// kind: a file where a root folder is asked for is `NotAFile`, not just an
/// IO error text.
#[test]
fn a_refused_root_keeps_the_typed_kind() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let file = dir.path().join("a.snxsch");
    std::fs::write(&file, b"x").expect("the file is written");

    let refused = ScopedFs::open([root_key(&file)]).map(drop);

    assert!(
        matches!(refused, Err(ref e) if e.cause == Some(ConfineKind::NotAFile)),
        "{refused:?}"
    );
}
