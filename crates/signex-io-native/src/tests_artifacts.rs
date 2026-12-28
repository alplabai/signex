//! `NativeArtifactSink` over `ScopedFs`: a write, a folder and a probe under
//! a bound root, and each refusal (IO grant series S3).

use std::sync::{Arc, Mutex};

use signex_io::{
    ActorId, ArtifactSink, ArtifactWrite, BindEpoch, Confine, EffectScope, Failure, Lost,
    OriginClass, PickedFileWrite, PickedFolderOutcome, PickedFolderWrite, PlaceKind, Placement,
    Reply, StoreKey,
};

use signex_io_platform_fs::Landing;

use crate::artifact_sink::LANDED_AS;
use crate::tests::{key_in, root_key, scope_at, scope_for};
use crate::{NativeArtifactSink, ScopedFs};

pub(crate) fn answer<T: Send + 'static>(call: impl FnOnce(Reply<T>)) -> T {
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
        replace: true,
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

/// Data loss: a write that may not replace leaves the file there as it is.
#[test]
fn a_write_that_may_not_replace_lands_only_where_nothing_is() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let sink = sink_over(dir.path());
    let scope = scope_for(dir.path());
    let new = |bytes: &[u8]| {
        let write = ArtifactWrite {
            key: key_in(dir.path(), &["a.csv"]),
            bytes: bytes.to_vec(),
            replace: false,
        };
        answer(|reply| sink.write(&scope, write, reply))
    };

    assert_eq!(new(b"first"), Ok(()));
    assert!(new(b"second").is_err(), "a file is there");

    let kept = std::fs::read(dir.path().join("a.csv")).expect("written");
    assert_eq!(kept, b"first");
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

/// The scope of a person's pick of `key` alone, over no bind.
fn picked_scope(key: &StoreKey) -> EffectScope {
    let confine = Confine::new([key.clone()], [key.clone()]).expect("a confine");
    EffectScope::new(
        OriginClass::Person,
        ActorId::default_local(),
        confine,
        BindEpoch::NONE,
    )
}

fn write_picked(
    sink: &NativeArtifactSink,
    scope: &EffectScope,
    key: &StoreKey,
) -> Result<(), Failure> {
    write_picked_as(sink, scope, key, false)
}

fn write_picked_as(
    sink: &NativeArtifactSink,
    scope: &EffectScope,
    key: &StoreKey,
    makes_folder: bool,
) -> Result<(), Failure> {
    let file = ArtifactWrite {
        key: key.clone(),
        bytes: b"new".to_vec(),
        replace: true,
    };
    let write = PickedFileWrite { file, makes_folder };
    answer(|reply| sink.write_picked(scope, write, reply))
}

/// A picked file's missing folders are made only when the write says so, and
/// the made folder is not held after; a file out of reach makes none.
#[test]
fn a_picked_file_makes_its_missing_folder_only_when_the_write_says_so() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let sink = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    let picked = key_in(dir.path(), &["a", "b", "nb.pdf"]);
    let beside = key_in(dir.path(), &["c", "nb.pdf"]);
    let scope = picked_scope(&picked);

    let plain = write_picked_as(&sink, &scope, &picked, false);
    let outside = write_picked_as(&sink, &scope, &beside, true);
    assert_eq!(plain, Err(Failure::MissingParentDir));
    assert_eq!(outside, Err(Failure::RefusedReference));
    let made = std::fs::read_dir(dir.path()).expect("listed").count();
    assert_eq!(made, 0, "nothing made");

    assert_eq!(write_picked_as(&sink, &scope, &picked, true), Ok(()));
    let landed = std::fs::read(dir.path().join("a/b/nb.pdf")).expect("written");
    assert_eq!(landed, b"new");
    let later = write(&sink, &scope, picked, b"x");
    assert_eq!(later, Err(Failure::NotBound), "nothing is held");
}

/// A picked file lands in a folder nothing bound, over a file that is
/// there, and leaves no hold behind; the file beside it stays out of reach.
#[test]
fn a_picked_file_lands_and_gives_no_right_on_its_folder() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let sink = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    let picked = key_in(dir.path(), &["report.csv"]);
    let beside = key_in(dir.path(), &["other.csv"]);
    std::fs::write(dir.path().join("report.csv"), b"old").expect("an old report");
    let scope = picked_scope(&picked);

    assert_eq!(write_picked(&sink, &scope, &picked), Ok(()));

    let landed = std::fs::read(dir.path().join("report.csv")).expect("written");
    assert_eq!(landed, b"new");
    let refused = Err(Failure::RefusedReference);
    assert_eq!(write_picked(&sink, &scope, &beside), refused);
    assert!(!dir.path().join("other.csv").exists());
    // Nothing is held after the write.
    let later = write(&sink, &scope, picked, b"x");
    assert_eq!(later, Err(Failure::NotBound));
}

/// A link at the picked name is refused, and the file it leads to is kept.
#[cfg(unix)]
#[test]
fn a_link_at_a_picked_name_is_refused_and_its_target_is_untouched() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let design = dir.path().join("board.snxpcb");
    std::fs::write(&design, b"design").expect("a design");
    std::os::unix::fs::symlink(&design, dir.path().join("a.pdf")).expect("a link");
    let sink = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    let picked = key_in(dir.path(), &["a.pdf"]);

    let written = write_picked(&sink, &picked_scope(&picked), &picked);

    assert_eq!(written, Err(Failure::LinkAtName));
    assert_eq!(std::fs::read(&design).expect("kept"), b"design");
}

fn write_folder(
    sink: &NativeArtifactSink,
    folder: &StoreKey,
    files: &[&StoreKey],
) -> PickedFolderOutcome {
    let write = PickedFolderWrite {
        folder: folder.clone(),
        files: files
            .iter()
            .map(|&key| ArtifactWrite {
                key: key.clone(),
                bytes: b"new".to_vec(),
                replace: true,
            })
            .collect(),
    };
    answer(|reply| sink.write_picked_folder(&picked_scope(folder), write, reply))
}

/// A folder picked where nothing is bound is made and takes the files, and
/// leaves no hold behind; a key beside it writes nothing.
#[test]
fn a_picked_folder_takes_its_files_and_nothing_beside_it() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let sink = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    let folder = key_in(dir.path(), &["fab", "out"]);
    let inside = key_in(dir.path(), &["fab", "out", "odb", "info"]);
    let beside = key_in(dir.path(), &["fab", "a.gbr"]);

    let refused = write_folder(&sink, &folder, &[&inside, &beside]).expect_err("refused");
    assert_eq!(refused.failure, Failure::RefusedReference);
    assert_eq!(refused.at, beside);
    assert!(!dir.path().join("fab").exists(), "nothing made");

    assert_eq!(write_folder(&sink, &folder, &[&inside]), Ok(()));
    let landed = std::fs::read(dir.path().join("fab/out/odb/info")).expect("written");
    assert_eq!(landed, b"new");
    let later = write(&sink, &picked_scope(&folder), inside, b"x");
    assert_eq!(later, Err(Failure::NotBound), "nothing is held");
}

/// Both picks land the way a volume that sets no modes takes (maintainer
/// decision, 2026-12-23); a write under a bound root keeps the plain replace.
#[test]
fn only_a_picked_place_lands_where_modes_are_fixed() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let unbound = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    let folder = key_in(dir.path(), &[]);
    let file = key_in(dir.path(), &["a.csv"]);
    let landed_as = |write: &dyn Fn() -> bool| {
        assert!(write(), "it lands");
        LANDED_AS.take()
    };

    let picked = landed_as(&|| write_picked(&unbound, &picked_scope(&file), &file).is_ok());
    let below = landed_as(&|| write_folder(&unbound, &folder, &[&file]).is_ok());
    let bound = landed_as(&|| {
        let scope = scope_for(dir.path());
        write(&sink_over(dir.path()), &scope, file.clone(), b"x").is_ok()
    });

    let fixed = Some(Landing::ReplaceWhereModesAreFixed);
    assert_eq!(
        [picked, below, bound],
        [fixed, fixed, Some(Landing::Replace)]
    );
}

/// Data loss: a link at a file's name leaves the design it leads to, and
/// the files before it in the list, as they were.
#[cfg(unix)]
#[test]
fn a_link_at_a_name_in_a_picked_folder_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::write(dir.path().join("board.snxpcb"), b"design").expect("a design");
    std::os::unix::fs::symlink(dir.path().join("board.snxpcb"), dir.path().join("b.svg"))
        .expect("a link");
    let sink = NativeArtifactSink::new(Arc::new(ScopedFs::default()));
    let folder = key_in(dir.path(), &[]);
    let first = key_in(dir.path(), &["a.svg"]);
    let linked = key_in(dir.path(), &["b.svg"]);

    let refused = write_folder(&sink, &folder, &[&first, &linked]).expect_err("refused");

    assert_eq!(refused.failure, Failure::LinkAtName);
    assert_eq!((refused.at, refused.landed), (linked, 0));
    assert!(!dir.path().join("a.svg").exists());
    let kept = std::fs::read(dir.path().join("board.snxpcb")).expect("kept");
    assert_eq!(kept, b"design");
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
