//! #3425: a library row command on a library-server library runs under the
//! row's edit lock. A row another user holds is refused with the holder's
//! name and nothing is written; a server that requires locks still takes the
//! write; and the runner resolves a Database library to its server, not to a
//! local folder.

use serde_json::Value;
use signex_i18n::RenderTranslatable;
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::headless::LibraryWriteTarget;
use crate::keymap::AppCommandId;
use crate::library::component_preview::test_row;
use crate::library::writes::lock_server_tests::{
    HOLDER, Log, Policy, database_file, mount, mount_local, serve,
};
use crate::task_driver::TaskDriver;
use signex_library::InternalPn;

/// An app with a library-server library mounted holding the row `R-1` in its
/// cache, the library's id and file, and the server's request log.
fn app_on_server(policy: Policy) -> (Signex, Uuid, std::path::PathBuf, Log, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let (url, log) = serve(policy);
    let (file, id) = database_file(dir.path(), &url);
    let (mut app, _boot) = Signex::new();
    app.library.pending_mounts.clear();
    mount(&mut app.library, &file);
    let mut row = test_row();
    row.row_id = Uuid::now_v7();
    row.internal_pn = InternalPn::new("R-1");
    app.library
        .library_at_mut(&file)
        .expect("mounted")
        .tables
        .insert("R".into(), vec![row]);
    (app, id, file, log, dir)
}

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    TaskDriver::new().settle(app, task).expect("settles");
}

fn remove_row(app: &mut Signex, id: Uuid) -> CommandOutcome {
    let command = AppCommandId::new("library_remove_row").expect("a catalog id");
    let library = format!("library={id}");
    let operands = [library.as_str(), "part=R-1"];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    settle(app, task);
    outcome
}

fn deletes_of_the_row(log: &Log) -> usize {
    log.lines()
        .iter()
        .filter(|line| {
            line.starts_with("delete ") && line.contains("/rows/") && !line.contains("/lock")
        })
        .count()
}

#[test]
fn a_row_command_on_a_row_another_user_holds_is_refused_naming_them() {
    let (mut app, id, _file, log, _dir) = app_on_server(Policy {
        held_by_other: true,
        ..Policy::default()
    });
    let reason = match remove_row(&mut app, id) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    };
    assert!(
        reason.contains(&format!("is being edited by {HOLDER}")),
        "{reason}"
    );
    assert_eq!(deletes_of_the_row(&log), 0, "the row is not written");
}

#[test]
fn a_row_command_takes_and_releases_the_lock_where_the_server_requires_locks() {
    let (mut app, id, _file, log, _dir) = app_on_server(Policy {
        require_locks: true,
        ..Policy::default()
    });
    match remove_row(&mut app, id) {
        CommandOutcome::Answered(answer) => {
            assert_eq!(answer["removed"]["internal_pn"], Value::from("R-1"));
        }
        other => panic!("not answered: {other:?}"),
    }
    let traffic = log.lock_traffic();
    assert!(
        traffic
            .first()
            .is_some_and(|line| line.starts_with("post ") && line.ends_with("/lock lock=no")),
        "{traffic:?}"
    );
    assert_eq!(deletes_of_the_row(&log), 1, "{traffic:?}");
    assert!(
        traffic
            .last()
            .is_some_and(|line| line.starts_with("delete ") && line.contains("/lock")),
        "released at the end: {traffic:?}"
    );
}

/// A runner whose scope holds every project.
fn anywhere(_: &std::path::Path) -> bool {
    true
}

#[test]
fn the_runner_resolves_a_library_server_library_to_its_server() {
    let (app, id, file, _log, _dir) = app_on_server(Policy::default());
    match app
        .library_write_target(&id.to_string(), None, &anywhere)
        .expect("resolves")
    {
        LibraryWriteTarget::Server {
            file: named,
            origin,
            keychain_entry,
        } => {
            assert_eq!(named, file);
            assert!(origin.starts_with("http://127.0.0.1:"), "{origin}");
            assert_eq!(keychain_entry.as_deref(), Some("team"));
        }
        other => panic!("not a server target: {other:?}"),
    }
}

#[test]
fn the_runner_still_resolves_a_local_library_to_its_file_and_fails_closed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _boot) = Signex::new();
    app.library.pending_mounts.clear();
    let file = mount_local(&mut app.library, dir.path());
    let id = app.library.library_at(&file).expect("mounted").library_id;
    assert_eq!(
        app.library_write_target(&id.to_string(), None, &anywhere)
            .expect("resolves"),
        LibraryWriteTarget::LocalFile(file)
    );
    let reason = app
        .library_write_target(&Uuid::now_v7().to_string(), None, &anywhere)
        .expect_err("not open");
    assert!(reason.contains("is not open"), "{reason}");
}
