//! The files of one export in a folder, picked by the person or named by a
//! command: they land with their subfolders, and a name or a link that leads
//! out of the folder writes nothing at all.

use std::path::Path;

use super::folder_export::{FolderFile, FolderTarget};
use super::picked_file_tests::{NoIdentitySink, window_app};
use crate::app::Signex;
use crate::io_ports::FolderPick;

fn made(name: &str) -> FolderFile {
    FolderFile {
        name: name.to_string(),
        bytes: b"new".to_vec(),
    }
}

/// `folder` as a person's pick and as a command's folder.
fn both_targets(app: &Signex, folder: &Path) -> [FolderTarget; 2] {
    [
        app.admit_picked_folder(FolderPick::for_test(folder)),
        FolderTarget::Command(folder.to_path_buf()),
    ]
}

/// The ODB++ folder form: every folder on a file's way is made, the output
/// folder too, and an older file is replaced.
#[test]
fn files_land_with_every_folder_on_their_way() {
    let app = window_app();
    for at in 0..2 {
        let dir = tempfile::tempdir().expect("tempdir");
        let out = dir.path().join("fab/out");
        let [picked, command] = both_targets(&app, &out);
        let target = if at == 0 { picked } else { command };
        std::fs::create_dir_all(&out).expect("the folder");
        std::fs::write(out.join("b.gbr"), b"old").expect("an older file");

        let written = target.write(vec![made("b.gbr"), made("b-odb/b/matrix/matrix")]);

        assert_eq!(written, Ok(()), "target {at}");
        assert_eq!(std::fs::read(out.join("b.gbr")).expect("read"), b"new");
        assert!(out.join("b-odb/b/matrix/matrix").is_file(), "target {at}");
    }
}

#[test]
fn a_missing_picked_folder_is_made() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("fab/out");
    let target = window_app().admit_picked_folder(FolderPick::for_test(&out));

    assert_eq!(target.write(vec![made("b.gbr")]), Ok(()));

    assert!(out.join("b.gbr").is_file());
}

#[test]
fn a_name_outside_the_folder_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("out");
    let app = window_app();
    for name in ["b-odb/../../x", "", "b-odb//x", "/x"] {
        for target in both_targets(&app, &out) {
            let written = target.write(vec![made("b-ok.gbr"), made(name)]);
            assert!(written.is_err(), "{name:?}");
        }
    }
    assert!(!out.exists(), "nothing was written");
}

/// #2983: a link on a file's way below the folder is refused before any
/// file lands, on both sides of the link.
#[cfg(unix)]
#[test]
fn a_link_on_the_way_below_the_folder_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("out");
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(&out).expect("the folder");
    std::fs::create_dir_all(&elsewhere).expect("a folder");
    std::os::unix::fs::symlink(&elsewhere, out.join("b-odb")).expect("a link");
    let app = window_app();

    for target in both_targets(&app, &out) {
        let written = target.write(vec![made("b-ok.gbr"), made("b-odb/b/misc/info")]);

        let stopped = written.expect_err("a link is refused");
        assert_eq!(stopped.at, out.join("b-odb"));
        assert_eq!(stopped.landed, 0);
    }
    assert!(!out.join("b-ok.gbr").exists(), "nothing in the folder");
    let through = std::fs::read_dir(&elsewhere).expect("read").count();
    assert_eq!(through, 0, "nothing through the link");
}

#[test]
fn a_headless_run_gets_no_picked_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("out");
    let mut app = window_app();
    app.configure_headless(Default::default());

    let target = app.admit_picked_folder(FolderPick::for_test(&out));

    assert!(target.write(vec![made("b.gbr")]).is_err());
    assert!(!out.exists(), "nothing written");
}

/// A folder picked on a USB stick or a share whose folders keep no stable
/// identity still takes the export, as a picked file does.
#[test]
fn a_folder_picked_on_a_volume_without_identity_still_takes_the_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = window_app();
    let ports =
        crate::configure::native::native_ports().with_artifact_sink(Box::new(NoIdentitySink));
    app.configure_ports(ports).expect("every port is there");

    let target = app.admit_picked_folder(FolderPick::for_test(dir.path()));

    assert_eq!(target.write(vec![made("b-odb/info")]), Ok(()));
    assert!(dir.path().join("b-odb/info").is_file());
}
