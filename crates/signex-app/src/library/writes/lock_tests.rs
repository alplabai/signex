//! A row write to a library-server library runs under the row's edit lock
//! (#3425): taken and released around the write, refused naming the holder
//! when someone else has the row, left alone when this adapter holds it, and
//! not asked of a local library.

use std::path::Path;
use std::sync::Arc;

use signex_library::adapters::database::{DatabaseAdapter, LockTarget};
use signex_library::{LibraryAdapter, LibraryError, PrimitiveRef, RowId, SimKind, SimModel};
use uuid::Uuid;

use super::lock_server_tests::{HOLDER, Log, Policy, database_file, mount, mount_local, serve};
use super::{
    ModelSave, ModelWrite, RowEdit, RowStart, WriteDone, WriteKind, WritePermit, row_edit_task,
    write_task,
};
use crate::app::Message;
use crate::library::messages::LibraryMessage;
use crate::library::state::LibraryState;
use crate::persist::run_task::outputs;

struct Fixture {
    state: LibraryState,
    root: std::path::PathBuf,
    server: Arc<DatabaseAdapter>,
    log: Log,
    _dir: tempfile::TempDir,
}

fn fixture(policy: Policy) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let (url, log) = serve(policy);
    let (root, _) = database_file(dir.path(), &url);
    let mut state = LibraryState::default();
    let server = mount(&mut state, &root);
    Fixture {
        state,
        root,
        server,
        log,
        _dir: dir,
    }
}

fn delete(f: &mut Fixture, row_id: Uuid) -> WriteDone {
    let kind = WriteKind::RowDeleted {
        table: "R".into(),
        row_id: RowId::from_uuid(row_id),
    };
    let (root, permit) = (f.root.clone(), WritePermit::for_tests(&f.state, &f.root));
    let task = write_task(&mut f.state, &root, permit, kind, move |adapter| {
        adapter
            .delete_row("R", RowId::from_uuid(row_id), None, "delete row")
            .map(|()| None)
    });
    finished(outputs(task))
}

fn finished(messages: Vec<Message>) -> WriteDone {
    messages
        .into_iter()
        .find_map(|m| match m {
            Message::Library(LibraryMessage::WriteFinished(done)) => Some(*done),
            _ => None,
        })
        .expect("the write finishes")
}

fn reason(done: &WriteDone) -> String {
    done.outcome.clone().expect_err("refused").reason
}

#[test]
fn a_row_write_takes_the_lock_and_releases_it() {
    let mut f = fixture(Policy::default());
    let row = Uuid::now_v7();
    let done = delete(&mut f, row);

    assert!(done.outcome.is_ok(), "{:?}", done.outcome);
    let traffic = f.log.lock_traffic();
    assert_eq!(traffic.len(), 3, "{traffic:?}");
    assert!(traffic[0].starts_with("post ") && traffic[0].ends_with("/lock lock=no"));
    assert!(
        traffic[1].starts_with("delete ") && traffic[1].ends_with("lock=yes"),
        "the write carries the lock: {traffic:?}"
    );
    assert!(traffic[2].starts_with("delete ") && traffic[2].contains("/lock"));
    assert!(!f.server.holds_lock(&LockTarget::row("R", row)));
}

#[test]
fn a_row_another_user_holds_is_refused_naming_them_and_nothing_is_written() {
    let mut f = fixture(Policy {
        held_by_other: true,
        ..Policy::default()
    });
    let done = delete(&mut f, Uuid::now_v7());

    let reason = reason(&done);
    assert!(
        reason.contains(&format!("is being edited by {HOLDER}")),
        "{reason}"
    );
    assert!(!done.outcome.unwrap_err().row_changed, "not a stale row");
    let traffic = f.log.lock_traffic();
    assert_eq!(traffic.len(), 1, "only the acquire: {traffic:?}");
    assert!(!traffic.iter().any(|l| l.starts_with("delete ")));
}

#[test]
fn a_row_another_user_holds_stores_no_spice_model() {
    let mut f = fixture(Policy {
        held_by_other: true,
        ..Policy::default()
    });
    let mut row = crate::library::component_preview::test_row();
    let sim = SimModel {
        uuid: Uuid::now_v7(),
        name: "edited".into(),
        kind: SimKind::Spice3,
        body: ".model edited".into(),
        default_node_map: Default::default(),
        version: "0.0.1".into(),
        released: false,
        created: row.updated,
        updated: row.updated,
    };
    row.sim_ref = Some(PrimitiveRef::new(row.symbol_ref.library_id, sim.uuid));
    let row_id = RowId::from_uuid(row.row_id);
    let kind = WriteKind::RowCommand {
        table: "R".into(),
        row_id,
        saved: Box::new(row.clone()),
    };
    let edit = RowEdit {
        table: "R".into(),
        row_id,
        start: RowStart::Full(Box::new(row)),
        patch: None,
        assets: Vec::new(),
        sim: Some(ModelSave::Edited(Box::new(ModelWrite {
            sim,
            base: None,
            library: None,
            cascade_elsewhere: None,
        }))),
        message: "edit",
    };
    let permit = WritePermit::for_tests(&f.state, &f.root);
    let before = f.log.lines().len();
    let task = row_edit_task(&mut f.state, &f.root, permit, kind, edit);
    let done = finished(outputs(task));

    let reason = reason(&done);
    assert!(
        reason.contains(&format!("is being edited by {HOLDER}")),
        "{reason}"
    );
    let sent = f.log.lines().split_off(before);
    assert_eq!(sent.len(), 1, "only the acquire: {sent:?}");
    assert!(sent[0].starts_with("post ") && sent[0].contains("/lock"));
}

#[test]
fn a_row_this_adapter_holds_is_written_without_taking_or_releasing_it() {
    let mut f = fixture(Policy::default());
    let row = Uuid::now_v7();
    let adapter = Arc::clone(&f.server);
    adapter
        .acquire_row_lock("R", row, None)
        .expect("the session's lock");
    let before = f.log.lock_traffic().len();

    let done = delete(&mut f, row);

    assert!(done.outcome.is_ok(), "{:?}", done.outcome);
    let after = f.log.lock_traffic();
    assert_eq!(after.len(), before + 1, "only the write: {after:?}");
    assert!(after[before].starts_with("delete ") && after[before].ends_with("lock=yes"));
    assert!(
        adapter.holds_lock(&LockTarget::row("R", row)),
        "the session still holds its lock"
    );
}

#[test]
fn a_write_succeeds_where_the_server_requires_locks_because_it_locks() {
    let mut f = fixture(Policy {
        require_locks: true,
        ..Policy::default()
    });
    let done = delete(&mut f, Uuid::now_v7());
    assert!(done.outcome.is_ok(), "{:?}", done.outcome);

    // The same write with no lock is what the server refuses.
    let lockless = f
        .server
        .delete_row("R", RowId::from_uuid(Uuid::now_v7()), None, "x");
    assert!(
        matches!(lockless, Err(LibraryError::Backend(_))),
        "{lockless:?}"
    );
}

#[test]
fn a_lock_the_server_cannot_find_for_a_row_that_exists_refuses_the_write() {
    let mut f = fixture(Policy {
        lock_not_found: true,
        row_present: true,
        ..Policy::default()
    });
    let done = delete(&mut f, Uuid::now_v7());

    let reason = reason(&done);
    assert!(reason.contains("could not take the row lock"), "{reason}");
    assert!(
        !f.log.lines().iter().any(|l| l.starts_with("delete ")),
        "nothing is written: {:?}",
        f.log.lines()
    );
}

#[test]
fn a_lock_the_server_cannot_find_for_a_row_that_is_not_there_writes() {
    let mut f = fixture(Policy {
        lock_not_found: true,
        row_present: false,
        ..Policy::default()
    });
    let done = delete(&mut f, Uuid::now_v7());

    assert!(done.outcome.is_ok(), "{:?}", done.outcome);
    let deletes = f
        .log
        .lines()
        .into_iter()
        .filter(|l| l.starts_with("delete ") && l.contains("/rows/"))
        .count();
    assert_eq!(deletes, 1);
}

#[test]
fn a_row_being_added_takes_no_lock() {
    let mut f = fixture(Policy::default());
    let kind = WriteKind::RowCreated {
        table: "R".into(),
        row_id: RowId::from_uuid(Uuid::now_v7()),
        internal_pn: "R-9".into(),
        unbound: Vec::new(),
        then: super::AfterRowCreated::Stay,
    };
    let (root, permit) = (f.root.clone(), WritePermit::for_tests(&f.state, &f.root));
    let task = write_task(&mut f.state, &root, permit, kind, |_| Ok(None));
    let done = finished(outputs(task));
    assert!(done.outcome.is_ok());
    assert!(f.log.lock_traffic().is_empty());
}

#[test]
fn a_local_library_write_is_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let (_url, log) = serve(Policy {
        held_by_other: true,
        ..Policy::default()
    });
    let mut state = LibraryState::default();
    let root = mount_local(&mut state, dir.path());
    let row = Uuid::now_v7();
    let kind = WriteKind::RowDeleted {
        table: "R".into(),
        row_id: RowId::from_uuid(row),
    };
    let permit = WritePermit::for_tests(&state, &root);
    let task = write_task(&mut state, Path::new(&root), permit, kind, |_| Ok(Some(5)));
    let done = finished(outputs(task));
    assert_eq!(done.outcome.expect("written"), Some(5));
    assert!(log.lines().is_empty(), "no server is asked");
}
