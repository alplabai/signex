//! `NativeArtifactSink` over `ScopedFs`: a write, a folder and a probe under
//! a bound root, and each refusal (IO grant series S3).

use std::sync::{Arc, Mutex};

use signex_io::{
    ArtifactSink, ArtifactWrite, EffectScope, Failure, Lost, PlaceKind, Placement, Reply, StoreKey,
};

use crate::tests::{key_in, root_key, scope_for};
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
