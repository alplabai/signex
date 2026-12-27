//! #4306: a folder an export writes into is listed under the export's own
//! grant first, and refused with nothing written when it is a library's
//! own folder, a library no project lists and the app has not opened.

use std::path::Path;

use signex_io::{
    ArtifactOutcome, ArtifactSink, ArtifactWrite, EffectScope, Failure, ListOutcome,
    PickedFolderOutcome, PickedFolderWrite, ProbeOutcome, Reply, StoreKey,
};

use super::command::CommandArgs;
use super::folder_export::{FolderFile, FolderTarget};
use super::picked_file_tests::window_app;
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::{app_workspace, bind_projects};
use crate::io_ports::FolderPick;
use crate::keymap::AppCommandId;

fn made(name: &str) -> FolderFile {
    FolderFile {
        name: name.to_string(),
        bytes: b"new".to_vec(),
    }
}

/// `folder` as a person's pick and as a command's folder outside every
/// open project.
fn both_targets(app: &Signex, folder: &Path) -> [FolderTarget; 2] {
    [
        app.admit_picked_folder(FolderPick::for_test(folder)),
        FolderTarget::outside_projects(folder),
    ]
}

/// A library's own folder, `X/` holding `X.snxlib`, below `dir`.
fn library_folder(dir: &Path) -> std::path::PathBuf {
    let folder = dir.join("X");
    std::fs::create_dir_all(&folder).expect("the library folder");
    std::fs::write(folder.join("X.snxlib"), b"library").expect("the library");
    folder
}

/// A folder holding `X.snxlib` is refused for a pick and for the Outside
/// command route, and no file lands.
#[test]
fn a_library_folder_is_refused_with_nothing_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = library_folder(dir.path());
    let app = window_app();
    for (at, target) in both_targets(&app, &folder).into_iter().enumerate() {
        let refused = target.write(vec![made("b.gbr")]).expect_err("refused");

        assert_eq!(refused.landed, 0, "target {at}");
        assert!(refused.why.contains('X'), "target {at}: {}", refused.why);
        assert!(
            refused.why.contains("library"),
            "target {at}: {}",
            refused.why
        );
        assert!(
            !folder.join("b.gbr").exists(),
            "target {at}: nothing written"
        );
    }
}

/// A plain folder takes the export, whatever names it holds: a folder named
/// like a library's file is no library.
#[test]
fn a_plain_folder_takes_the_export() {
    let app = window_app();
    for at in 0..2 {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("notes.txt"), b"notes").expect("a file");
        std::fs::create_dir(dir.path().join("old.snxlib")).expect("a folder");
        let target = both_targets(&app, dir.path()).into_iter().nth(at);

        let written = target.expect("a target").write(vec![made("b.gbr")]);

        assert_eq!(written, Ok(()), "target {at}");
        assert!(dir.path().join("b.gbr").is_file(), "target {at}");
    }
}

/// A folder that is not there is made and takes the export: its listing
/// says `NotFound`, which no library is in.
#[test]
fn a_missing_folder_is_made_and_takes_the_export() {
    let app = window_app();
    for at in 0..2 {
        let dir = tempfile::tempdir().expect("tempdir");
        let out = dir.path().join("fab/out");
        let target = both_targets(&app, &out).into_iter().nth(at);

        let written = target.expect("a target").write(vec![made("b.gbr")]);

        assert_eq!(written, Ok(()), "target {at}");
        assert!(out.join("b.gbr").is_file(), "target {at}");
    }
}

/// A sink whose listing fails for another reason than a missing folder;
/// its writes would land nothing either.
struct UnlistableSink;

impl ArtifactSink for UnlistableSink {
    fn write(&self, _: &EffectScope, _: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        reply.send(Err(Failure::Io("not reached".into())));
    }

    fn write_picked(&self, _: &EffectScope, _: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        reply.send(Err(Failure::Io("not reached".into())));
    }

    fn write_picked_folder(
        &self,
        _: &EffectScope,
        _: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        reply.send(Ok(()));
    }

    fn write_folder_by_path(
        &self,
        _: &EffectScope,
        _: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        reply.send(Ok(()));
    }

    fn make_folder(&self, _: &EffectScope, _: StoreKey, reply: Reply<ArtifactOutcome>) {
        reply.send(Err(Failure::Io("not reached".into())));
    }

    fn probe(&self, _: &EffectScope, _: StoreKey, reply: Reply<ProbeOutcome>) {
        reply.send(Err(Failure::Io("not reached".into())));
    }

    fn list_folder(&self, _: &EffectScope, _: StoreKey, reply: Reply<ListOutcome>) {
        reply.send(Err(Failure::PermissionNeeded("denied".into())));
    }
}

/// A folder that could not be listed for another reason is refused before
/// any write is asked for: the sink's write would have said it landed.
#[test]
fn a_folder_that_cannot_be_listed_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = window_app();
    let ports =
        crate::configure::native::native_ports().with_artifact_sink(Box::new(UnlistableSink));
    app.configure_ports(ports).expect("every port is there");

    let target = app.admit_picked_folder(FolderPick::for_test(dir.path()));
    let refused = target.write(vec![made("b.gbr")]).expect_err("refused");

    assert_eq!(refused.landed, 0);
    assert!(
        refused.why.contains("could not be checked"),
        "{}",
        refused.why
    );
    assert!(refused.why.contains("denied"), "{}", refused.why);
}

/// The Project route: a library's own folder inside the open project, which
/// the project does not list, is refused with nothing written.
#[test]
fn a_project_folder_holding_an_unlisted_library_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    bind_projects(&mut app);
    let folder = library_folder(dir.path());
    assert_eq!(
        app.refuse_export_folder(&folder),
        Ok(()),
        "no list knows it"
    );
    let command = AppCommandId::new("fabrication_outputs").expect("a catalog id");
    let waiting = app.wait_for_command(&command, &CommandArgs::default());
    let target = app.admit_command_folder(&waiting, folder.clone(), None);
    assert!(matches!(target, FolderTarget::Project { .. }));

    let refused = target.write(vec![made("b.gbr")]).expect_err("refused");

    assert_eq!(refused.landed, 0);
    assert!(refused.why.contains("library"), "{}", refused.why);
    assert!(!folder.join("b.gbr").exists(), "nothing written");
}
