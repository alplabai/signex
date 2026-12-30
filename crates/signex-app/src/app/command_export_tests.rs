//! A command's export inside an open project goes through the sink: it
//! replaces a file only when asked, follows no link, and writes nothing into
//! a project whose folder is not bound. Outside every open project it lands
//! by path under the same rules.

use std::path::Path;

use futures::executor::block_on;

use super::command_export::CommandRoute;
use super::folder_export::{FolderFile, FolderTarget};
use super::folder_export_tests::dir_link;
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::handlers::menu::export::tests::{app_workspace, bind_projects};
use crate::keymap::AppCommandId;

const COMMAND: &str = "export_board_report";

fn project_app(dir: &Path) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    bind_projects(&mut app);
    app
}

/// The route of the export of the one file `path`.
fn route(app: &mut Signex, path: &Path, confine: Option<&Path>) -> CommandRoute {
    let command = AppCommandId::new(COMMAND).expect("a catalog id");
    let waiting = app.wait_for_command(&command, &CommandArgs::default());
    app.admit_command_file(&waiting, path, confine)
}

fn land(route: CommandRoute, path: &Path, replace: bool) -> Result<(), String> {
    let written = block_on(route.write_file(path, b"new".to_vec(), replace));
    written.map_err(|refusal| refusal.worded(|why| why))
}

/// Export `new` to `path`, a file in the project.
fn export(app: &mut Signex, path: &Path, replace: bool) -> Result<(), String> {
    let route = route(app, path, None);
    assert!(matches!(route, CommandRoute::Project(_)));
    land(route, path, replace)
}

/// Export `new` to `path`, a file outside every open project.
fn export_outside(app: &mut Signex, path: &Path, replace: bool) -> Result<(), String> {
    let route = route(app, path, None);
    assert!(matches!(route, CommandRoute::Outside(_)));
    land(route, path, replace)
}

#[test]
fn a_file_there_is_replaced_only_when_the_command_asks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(dir.path());
    let file = dir.path().join("out/bom.csv");
    assert_eq!(export(&mut app, &file, false), Ok(()), "its folder is made");
    std::fs::write(&file, "mine").expect("the person's file");

    let refused = export(&mut app, &file, false).expect_err("a file is there");

    assert!(refused.contains("overwrite=true"), "{refused}");
    assert_eq!(std::fs::read(&file).expect("kept"), b"mine");
    assert_eq!(export(&mut app, &file, true), Ok(()));
    assert_eq!(std::fs::read(&file).expect("replaced"), b"new");
}

#[cfg(unix)]
#[test]
fn a_link_at_the_name_and_the_file_behind_it_are_kept() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(dir.path());
    let kept = dir.path().join("kept.csv");
    std::fs::write(&kept, "mine").expect("a file");
    let link = dir.path().join("bom.csv");
    std::os::unix::fs::symlink(&kept, &link).expect("a link");

    let refused = export(&mut app, &link, true).expect_err("a link is refused");

    assert!(refused.contains("a link sits at its name"), "{refused}");
    assert_eq!(std::fs::read(&kept).expect("kept"), b"mine");
    assert!(link.is_symlink());
}

#[test]
fn a_project_that_is_not_bound_takes_no_export() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.configure_ports(crate::configure::native::native_ports())
        .expect("every port is there");
    let file = dir.path().join("out/bom.csv");

    let refused = export(&mut app, &file, true).expect_err("the folder is not bound");

    assert!(refused.contains("is not bound for writing"), "{refused}");
    assert!(!dir.path().join("out").exists(), "nothing made");
}

#[test]
fn a_file_outside_every_open_project_is_replaced_only_when_the_command_asks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let outside = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(dir.path());
    let file = outside.path().join("out/bom.csv");
    let made = export_outside(&mut app, &file, false);
    assert_eq!(made, Ok(()), "its folder is made");
    std::fs::write(&file, "mine").expect("the person's file");

    let refused = export_outside(&mut app, &file, false).expect_err("a file is there");

    assert!(refused.contains("overwrite=true"), "{refused}");
    assert_eq!(std::fs::read(&file).expect("kept"), b"mine");
    assert_eq!(export_outside(&mut app, &file, true), Ok(()));
    assert_eq!(std::fs::read(&file).expect("replaced"), b"new");
}

/// An export never replaces a link (2026-12-28).
#[cfg(unix)]
#[test]
fn a_link_outside_every_open_project_is_kept() {
    let dir = tempfile::tempdir().expect("tempdir");
    let outside = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(dir.path());
    let kept = outside.path().join("kept.csv");
    std::fs::write(&kept, "mine").expect("a file");
    let link = outside.path().join("bom.csv");
    std::os::unix::fs::symlink(&kept, &link).expect("a link");

    let refused = export_outside(&mut app, &link, true).expect_err("a link is refused");

    assert!(refused.contains("link"), "{refused}");
    assert_eq!(std::fs::read(&kept).expect("kept"), b"mine");
    assert!(link.is_symlink());
}

/// An agent's export outside its project's folder makes nothing there.
#[test]
fn a_confined_export_outside_its_folder_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let outside = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(dir.path());
    let file = outside.path().join("out/bom.csv");

    let route = route(&mut app, &file, Some(dir.path()));

    assert!(land(route, &file, true).is_err());
    assert!(!outside.path().join("out").exists(), "nothing made");
}

/// The ODB++ folder form in the project: its folders are made, and a link on
/// a file's way stops the export before any file lands.
#[test]
fn files_land_below_the_folder_unless_a_link_is_on_their_way() {
    let dir = tempfile::tempdir().expect("tempdir");
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(dir.path());
    let mut write = |out: &Path| {
        let files = ["b.gbr", "b-odb/b/matrix"].map(|name| FolderFile {
            name: name.to_string(),
            bytes: b"new".to_vec(),
        });
        let command = AppCommandId::new("fabrication_outputs").expect("a catalog id");
        let waiting = app.wait_for_command(&command, &CommandArgs::default());
        let target = app.admit_command_folder(&waiting, out.to_path_buf(), None);
        assert!(matches!(target, FolderTarget::Project { .. }));
        block_on(target.write(files.into()))
    };
    let clear = dir.path().join("fab/out");
    assert_eq!(write(&clear), Ok(()));
    assert!(clear.join("b-odb/b/matrix").is_file());
    let linked = dir.path().join("linked");
    std::fs::create_dir(&linked).expect("the folder");
    if !dir_link(elsewhere.path(), &linked.join("b-odb")) {
        return;
    }

    let stopped = write(&linked).expect_err("a link is refused");

    assert_eq!((stopped.at, stopped.landed), (linked.join("b-odb"), 0));
    assert!(!linked.join("b.gbr").exists(), "nothing in the folder");
    let through = std::fs::read_dir(elsewhere.path()).expect("read").count();
    assert_eq!(through, 0, "nothing through the link");
}
