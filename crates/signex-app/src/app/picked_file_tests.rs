//! A file picked in a save dialog, written through the app's own route: it
//! lands anywhere for the window's person, and a link at its name is kept
//! except on a volume whose folders keep no stable identity.

use std::path::Path;
use std::sync::Arc;

use signex_io::{
    ArtifactOutcome, ArtifactSink, ArtifactWrite, EffectScope, Failure, FileByPathOutcome,
    FileByPathWrite, FolderListAsk, FolderListOutcome, NotLanded, PickedFileWrite,
    PickedFolderOutcome, PickedFolderWrite, ProbeOutcome, Reply, StoreKey,
};
use signex_io_native::NativeArtifactSink;

use crate::app::Signex;
use crate::io_ports::SavePick;

pub(super) fn window_app() -> Signex {
    let (app, _boot) = Signex::new();
    app
}

/// The sink on a volume whose folders keep no stable identity (FAT, exFAT,
/// some network shares on Windows): every call that holds a folder says so.
pub(super) struct NoIdentitySink;

impl ArtifactSink for NoIdentitySink {
    fn write(&self, _: &EffectScope, _: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        reply.send(Err(Failure::NoStableIdentity));
    }

    fn write_picked(&self, _: &EffectScope, _: PickedFileWrite, reply: Reply<ArtifactOutcome>) {
        reply.send(Err(Failure::NoStableIdentity));
    }

    fn write_picked_folder(
        &self,
        _: &EffectScope,
        write: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        reply.send(Err(NotLanded {
            at: write.folder,
            failure: Failure::NoStableIdentity,
            landed: 0,
        }));
    }

    /// The calls by path need no identity.
    fn write_file_by_path(
        &self,
        scope: &EffectScope,
        write: FileByPathWrite,
        reply: Reply<FileByPathOutcome>,
    ) {
        NativeArtifactSink::new(Arc::default()).write_file_by_path(scope, write, reply);
    }

    fn write_folder_by_path(
        &self,
        scope: &EffectScope,
        write: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        NativeArtifactSink::new(Arc::default()).write_folder_by_path(scope, write, reply);
    }

    fn make_folder(&self, _: &EffectScope, _: StoreKey, reply: Reply<ArtifactOutcome>) {
        reply.send(Err(Failure::NoStableIdentity));
    }

    fn probe(&self, _: &EffectScope, _: StoreKey, reply: Reply<ProbeOutcome>) {
        reply.send(Err(Failure::NoStableIdentity));
    }

    /// A listing by path needs no identity either (#4306).
    fn list_folder(
        &self,
        scope: &EffectScope,
        ask: FolderListAsk,
        reply: Reply<FolderListOutcome>,
    ) {
        NativeArtifactSink::new(Arc::default()).list_folder(scope, ask, reply);
    }
}

/// Write `bytes` to `picked` as the window's person's pick.
fn export(app: &Signex, picked: &Path, bytes: &[u8]) -> Result<(), String> {
    let file = app.admit_picked_file(&SavePick::for_test(picked));
    futures::executor::block_on(file.write(bytes.to_vec()))
}

fn app_without_identity() -> Signex {
    let mut app = window_app();
    let ports =
        crate::configure::native::native_ports().with_artifact_sink(Box::new(NoIdentitySink));
    app.configure_ports(ports).expect("every port is there");
    app
}

/// An export picked on a USB stick or such a share still lands, by the
/// maintainer decision of 2026-12-23.
#[test]
fn a_file_picked_on_a_volume_without_identity_still_lands() {
    let dir = tempfile::tempdir().expect("tempdir");
    let picked = dir.path().join("report.csv");
    std::fs::write(&picked, b"old").expect("an old report");

    let written = export(&app_without_identity(), &picked, b"new");

    assert_eq!(written, Ok(()));
    assert_eq!(std::fs::read(&picked).expect("read"), b"new");
}

/// On such a volume alone a picked export still replaces a link at the name;
/// the file behind it is kept (maintainer decision of 2026-12-23).
#[cfg(unix)]
#[test]
fn a_link_picked_on_a_volume_without_identity_is_replaced() {
    let dir = tempfile::tempdir().expect("tempdir");
    let design = dir.path().join("board.snxpcb");
    std::fs::write(&design, b"design").expect("a design");
    let picked = dir.path().join("board.pdf");
    std::os::unix::fs::symlink(&design, &picked).expect("a link");

    let written = export(&app_without_identity(), &picked, b"%PDF");

    assert_eq!(written, Ok(()));
    assert!(!picked.is_symlink(), "the link itself was replaced");
    assert_eq!(std::fs::read(&picked).expect("read"), b"%PDF");
    assert_eq!(std::fs::read(&design).expect("read"), b"design");
}

#[test]
fn a_file_picked_outside_any_project_lands_over_the_one_there() {
    let dir = tempfile::tempdir().expect("tempdir");
    let picked = dir.path().join("report.csv");
    std::fs::write(&picked, b"old").expect("an old report");

    let written = export(&window_app(), &picked, b"new");

    assert_eq!(written, Ok(()));
    assert_eq!(std::fs::read(&picked).expect("read"), b"new");
}

/// A save dialog names a file in a folder that is there: a missing one is
/// refused and not made.
#[test]
fn a_file_picked_in_a_missing_folder_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");

    let written = export(&window_app(), &dir.path().join("a/b/report.csv"), b"new");

    assert_eq!(written, Err("its folder is not there".into()));
    assert!(!dir.path().join("a").exists(), "nothing made");
}

#[test]
fn a_headless_run_gets_no_picked_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let picked = dir.path().join("report.csv");
    let mut app = window_app();
    app.configure_headless(Default::default());

    let written = export(&app, &picked, b"new");

    assert!(written.is_err(), "{written:?}");
    assert!(!picked.exists(), "nothing written");
}

/// Data loss: an export picked onto a link to a design file leaves both the
/// link and the design as they were, and says why.
#[cfg(unix)]
#[test]
fn an_export_onto_a_link_keeps_the_link_and_the_design_behind_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let design = dir.path().join("board.snxpcb");
    std::fs::write(&design, b"design").expect("a design");
    let picked = dir.path().join("board.pdf");
    std::os::unix::fs::symlink(&design, &picked).expect("a link");

    let refused = export(&window_app(), &picked, b"%PDF");

    let why = refused.expect_err("a link is refused");
    assert!(why.contains("link"), "{why}");
    assert_eq!(std::fs::read(&design).expect("read"), b"design");
    assert_eq!(std::fs::read_link(&picked).expect("a link"), design);
}
