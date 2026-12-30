//! The files of one export in a folder, picked by the person or named by a
//! command: they land with their subfolders, and a name or a link that leads
//! out of the folder writes nothing at all.

use std::path::Path;

use futures::executor::block_on;

use super::folder_export::{FolderFile, FolderTarget};
use super::folder_listing::FolderListing;
use super::picked_file_tests::{NoIdentitySink, window_app};
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::io_ports::FolderPick;
use crate::keymap::AppCommandId;

fn made(name: &str) -> FolderFile {
    FolderFile {
        name: name.to_string(),
        bytes: b"new".to_vec(),
    }
}

impl FolderTarget {
    /// `folder` as a command names it outside every open project.
    pub(crate) fn outside_projects(folder: &Path) -> Self {
        let mut app = window_app();
        let command = AppCommandId::new("fabrication_outputs").expect("a catalog id");
        let waiting = app.wait_for_command(&command, &CommandArgs::default());
        app.admit_command_folder(&waiting, folder.to_path_buf(), None)
    }
}

impl FolderListing {
    /// The listing of `folder` as a command names it.
    pub(crate) fn outside_projects(folder: &Path) -> Self {
        let mut app = window_app();
        let command = AppCommandId::new("fabrication_outputs").expect("a catalog id");
        let waiting = app.wait_for_command(&command, &CommandArgs::default());
        app.admit_command_folder_listing(&waiting, folder, None)
    }
}

/// `folder` as a person's pick and as a command's folder.
fn both_targets(app: &Signex, folder: &Path) -> [FolderTarget; 2] {
    [
        app.admit_picked_folder(FolderPick::for_test(folder)),
        FolderTarget::outside_projects(folder),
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

        let written = block_on(target.write(vec![made("b.gbr"), made("b-odb/b/matrix/matrix")]));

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

    assert_eq!(block_on(target.write(vec![made("b.gbr")])), Ok(()));

    assert!(out.join("b.gbr").is_file());
}

#[test]
fn a_name_outside_the_folder_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("out");
    let app = window_app();
    for name in ["b-odb/../../x", "", "b-odb//x", "/x"] {
        for target in both_targets(&app, &out) {
            let written = block_on(target.write(vec![made("b-ok.gbr"), made(name)]));
            assert!(written.is_err(), "{name:?}");
        }
    }
    assert!(!out.exists(), "nothing was written");
}

/// An export stopped part way, by a file where a folder is needed, says how
/// many files are in the folder already.
#[test]
fn a_write_stopped_part_way_says_how_many_files_landed() {
    let app = window_app();
    for at in 0..2 {
        let dir = tempfile::tempdir().expect("tempdir");
        let [picked, command] = both_targets(&app, dir.path());
        let target = if at == 0 { picked } else { command };

        let stopped = block_on(target.write(vec![made("b.gbr"), made("b.gbr/info")]))
            .expect_err("a file is in the way");

        assert_eq!(stopped.landed, 1, "target {at}");
        let said = stopped.said();
        assert!(said.contains("files already written: 1"), "{said}");
        assert!(dir.path().join("b.gbr").is_file(), "target {at}");
    }
}

/// A folder link at `at` to `target`; `false` (skip) on Windows without the
/// privilege to create one.
pub(super) fn dir_link(target: &Path, at: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, at);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(target, at);
    match made {
        Ok(()) => true,
        Err(e) if cfg!(windows) && e.raw_os_error() == Some(1314) => {
            eprintln!("skipped: cannot create symlinks ({e})");
            false
        }
        Err(e) => panic!("link {at:?}: {e}"),
    }
}

/// #2983: a link on a file's way below the folder is refused before any
/// file lands, on both sides of the link.
#[test]
fn a_link_on_the_way_below_the_folder_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("out");
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(&out).expect("the folder");
    std::fs::create_dir_all(&elsewhere).expect("a folder");
    if !dir_link(&elsewhere, &out.join("b-odb")) {
        return;
    }
    let app = window_app();

    for target in both_targets(&app, &out) {
        let written = block_on(target.write(vec![made("b-ok.gbr"), made("b-odb/b/misc/info")]));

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

    assert!(block_on(target.write(vec![made("b.gbr")])).is_err());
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

    assert_eq!(block_on(target.write(vec![made("b-odb/info")])), Ok(()));
    assert!(dir.path().join("b-odb/info").is_file());
}

/// An app whose open project is in `amp` (`Amp/`), with its library open
/// as `Amp/Amp.snxlib`: the library's name is the folder's.
fn project_with_its_library(amp: &Path) -> Signex {
    use crate::app::handlers::menu::export::tests::{app_workspace, open_library_in};
    let mut app = app_workspace(&amp.to_string_lossy(), &[]);
    open_library_in(&mut app, amp);
    let library = app.library.open_libraries.last_mut().expect("opened");
    library.root = amp.join("Amp.snxlib");
    app
}

/// #4313 review: a project folder that holds the project's library of the
/// same name (`Amp/Amp.snxlib`) is the project's folder, as a library
/// delete takes it (`library_delete::plan`), so an export may write there;
/// the library's kind folders are still refused.
#[test]
fn a_project_folder_named_like_its_library_takes_an_export() {
    let dir = tempfile::tempdir().expect("tempdir");
    let amp = dir.path().join("Amp");
    let app = project_with_its_library(&amp);
    assert_eq!(app.refuse_export_folder(&amp), Ok(()));
    assert!(app.refuse_export_folder(&amp.join("symbols")).is_err());

    // The same library folder, not a project's, is the library's own.
    let file = amp.join("Amp.snxlib");
    let fold = crate::app::state::scope::CaseFold::PRESERVE;
    assert!(super::folder_export::library_place(&file, &amp, &[], fold));
    assert!(!super::folder_export::library_place(
        &file,
        &amp,
        &[amp.as_path()],
        fold
    ));
}

/// #4313 review: the export rule reads the folders a library delete knows,
/// plus the writer's `step/`: `classes/` and `3dmodels/` are refused too,
/// so a board STEP never lands where a delete of the library takes it.
#[test]
fn every_folder_a_library_delete_knows_refuses_an_export() {
    let dir = tempfile::tempdir().expect("tempdir");
    let amp = dir.path().join("Amp");
    let app = project_with_its_library(&amp);
    let known = super::library_delete::known_folders();
    let kinds = (known.iter().map(|(kind, _)| *kind)).chain(["step"]);
    for kind in kinds {
        let folder = amp.join(kind);
        assert!(app.refuse_export_folder(&folder).is_err(), "{kind}");
    }
    assert!(app.refuse_export_folder(&amp.join("3dmodels")).is_err());
    assert_eq!(app.refuse_export_folder(&amp.join("Outputs")), Ok(()));
}
