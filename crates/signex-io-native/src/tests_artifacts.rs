//! `NativeArtifactSink` over `ScopedFs`: a write, a folder and a probe under
//! a bound root, and each refusal (IO grant series S3).

use std::sync::{Arc, Mutex};

use signex_io::{
    ArtifactSink, ArtifactWrite, EffectScope, Failure, Lost, PlaceKind, Placement, Reply, StoreKey,
};

use crate::tests::{key_in, root_key, scope_at, scope_for};
use crate::{NativeArtifactSink, ScopedFs};

fn answer<T: Send + 'static>(call: impl FnOnce(Reply<T>)) -> T {
    let slot = Arc::new(Mutex::new(None));
    let sink = Arc::clone(&slot);
    call(Reply::new(move |answer: Result<T, Lost>| {
        *sink.lock().expect("slot lock") = Some(answer);
    }));
    let answered = slot.lock().expect("slot lock").take();
    answered
        .expect("the port answered before it returned")
        .expect("not lost")
}

/// A sink over `dir`, bound by the configurator.
fn sink_over(dir: &std::path::Path) -> NativeArtifactSink {
    let fs = ScopedFs::open([root_key(dir)]).expect("the root opens");
    NativeArtifactSink::new(Arc::new(fs))
}

fn write(
    sink: &NativeArtifactSink,
    scope: &EffectScope,
    key: StoreKey,
    bytes: &[u8],
) -> Result<(), Failure> {
    let write = ArtifactWrite {
        key,
        bytes: bytes.to_vec(),
    };
    answer(|reply| sink.write(scope, write, reply))
}

#[test]
fn an_output_lands_in_a_folder_the_sink_made_under_the_bound_root() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let sink = sink_over(dir.path());
    let scope = scope_for(dir.path());

    let made = answer(|reply| sink.make_folder(&scope, key_in(dir.path(), &["out", "rel"]), reply));
    assert_eq!(made, Ok(()));
    let key = key_in(dir.path(), &["out", "rel", "a.gbr"]);
    assert_eq!(write(&sink, &scope, key.clone(), b"G04*"), Ok(()));
    assert_eq!(
        std::fs::read(dir.path().join("out/rel/a.gbr")).expect("written"),
        b"G04*"
    );
    assert_eq!(
        write(&sink, &scope, key, b"G05*"),
        Ok(()),
        "a file is replaced"
    );
    assert_eq!(
        std::fs::read(dir.path().join("out/rel/a.gbr")).expect("written"),
        b"G05*"
    );
}

#[test]
fn a_probe_names_the_bound_root_the_place_and_what_is_there() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::create_dir(dir.path().join("out")).expect("a folder");
    let sink = sink_over(dir.path());
    let scope = scope_for(dir.path());

    let probe =
        |names: &[&str]| answer(|reply| sink.probe(&scope, key_in(dir.path(), names), reply));
    assert_eq!(
        probe(&["out"]),
        Ok(Placement {
            root: root_key(dir.path()),
            below: vec![b"out".to_vec()],
            kind: PlaceKind::Folder,
            link: false,
        })
    );
    assert_eq!(
        probe(&["out", "a.gbr"]).map(|placed| placed.kind),
        Ok(PlaceKind::Nothing)
    );
}

#[test]
fn a_write_under_a_root_never_bound_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("a temp folder");
    let sink = sink_over(other.path());
    let scope = scope_for(dir.path());

    let key = key_in(dir.path(), &["a.gbr"]);
    assert_eq!(
        write(&sink, &scope, key.clone(), b"x"),
        Err(Failure::NotBound)
    );
    let probed = answer(|reply| sink.probe(&scope, key, reply));
    assert_eq!(probed, Err(Failure::NotBound));
    assert!(!dir.path().join("a.gbr").exists());
}

#[cfg(unix)]
#[test]
fn a_folder_linked_out_of_the_root_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let away = tempfile::tempdir().expect("a temp folder");
    std::os::unix::fs::symlink(away.path(), dir.path().join("out")).expect("a link");
    let sink = sink_over(dir.path());
    let scope = scope_for(dir.path());

    let key = key_in(dir.path(), &["out", "a.gbr"]);
    assert_eq!(
        write(&sink, &scope, key.clone(), b"x"),
        Err(Failure::RefusedReference)
    );
    let probed = answer(|reply| sink.probe(&scope, key, reply));
    assert_eq!(probed, Err(Failure::RefusedReference));
    assert!(!away.path().join("a.gbr").exists());
}

/// A link at an output's name is refused, so an output never writes
/// through it into the design file it leads to.
#[cfg(unix)]
#[test]
fn a_link_at_an_output_name_is_refused_and_its_target_is_untouched() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::write(dir.path().join("board.snxpcb"), b"design").expect("a design");
    std::os::unix::fs::symlink(dir.path().join("board.snxpcb"), dir.path().join("a.gbr"))
        .expect("a link");
    let sink = sink_over(dir.path());
    let scope = scope_for(dir.path());

    let key = key_in(dir.path(), &["a.gbr"]);
    let probed = answer(|reply| sink.probe(&scope, key.clone(), reply));
    assert_eq!(
        probed.map(|placed| (placed.link, placed.kind)),
        Ok((true, PlaceKind::File)),
        "the probe says a link sits at the name before anything is written"
    );
    assert_eq!(write(&sink, &scope, key, b"x"), Err(Failure::LinkAtName));
    assert_eq!(
        std::fs::read(dir.path().join("board.snxpcb")).expect("kept"),
        b"design"
    );
    let link = std::fs::symlink_metadata(dir.path().join("a.gbr")).expect("still there");
    assert!(link.file_type().is_symlink(), "the link is kept");
}

/// What each of the sink's three operations answers for `key` under
/// `scope`: a write, a folder, a probe.
fn each_operation(
    sink: &NativeArtifactSink,
    scope: &EffectScope,
    key: &StoreKey,
) -> [Result<(), Failure>; 3] {
    [
        write(sink, scope, key.clone(), b"x"),
        answer(|reply| sink.make_folder(scope, key.clone(), reply)),
        answer(|reply| sink.probe(scope, key.clone(), reply)).map(|_| ()),
    ]
}

/// A key under a root the scope is granted, which no bind holds: every
/// operation says `NotBound` (Hakan 2026-12-20).
#[test]
fn every_operation_on_a_granted_root_no_bind_holds_says_not_bound() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let sink = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    let key = key_in(dir.path(), &["out"]);

    let answers = each_operation(&sink, &scope_for(dir.path()), &key);

    assert_eq!(answers, [const { Err(Failure::NotBound) }; 3]);
    assert!(!dir.path().join("out").exists(), "nothing made");
}

/// A key outside the scope's confine is a refused reference for every
/// operation, whether a root is bound there or not, so the answer says
/// nothing of roots the caller is not granted.
#[test]
fn every_operation_outside_the_confine_is_refused_whether_bound_or_not() {
    let granted = tempfile::tempdir().expect("a temp folder");
    let elsewhere = tempfile::tempdir().expect("a temp folder");
    let key = key_in(elsewhere.path(), &["out"]);
    let scope = scope_for(granted.path());
    let unbound_there = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    let bound_there = sink_over(elsewhere.path());

    let while_unbound = each_operation(&unbound_there, &scope, &key);
    let while_bound = each_operation(&bound_there, &scope, &key);

    assert_eq!(while_unbound, [const { Err(Failure::RefusedReference) }; 3]);
    assert_eq!(while_bound, [const { Err(Failure::RefusedReference) }; 3]);
    assert!(!elsewhere.path().join("out").exists(), "nothing made");
}

/// A scope stamped before its granted root's current bind is a stale grant:
/// every operation is a refused reference, not `NotBound`.
#[test]
fn every_operation_under_a_stale_grant_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let fs = Arc::new(ScopedFs::default());
    let first = fs.bind(root_key(dir.path())).expect("the root binds");
    assert!(fs.release(&root_key(dir.path()), first));
    fs.bind(root_key(dir.path())).expect("the root binds again");
    let sink = NativeArtifactSink::new(fs);
    let key = key_in(dir.path(), &["out"]);

    let answers = each_operation(&sink, &scope_at(dir.path(), first), &key);

    assert_eq!(answers, [const { Err(Failure::RefusedReference) }; 3]);
    assert!(!dir.path().join("out").exists(), "nothing made");
}
