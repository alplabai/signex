//! #3366: opening, placing or editing a row whose symbol or footprint
//! dangles raises the Broken Binding dialog for that row, one dialog per
//! row, resolved in turn. Skip for now keeps the row and lets the action go on.

use std::path::{Path, PathBuf};

use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::{
    DanglingRef, InternalPn, LibraryAdapter, PrimitiveKind, PrimitiveRef, RefSlot, RowId,
};
use uuid::Uuid;

use crate::app::path_ops::settle_task;
use crate::app::{Message, Signex};
use crate::library::component_preview::test_row;
use crate::library::messages::LibraryMessage;
use crate::library::recovery::{BrokenBindingChoice, RecoveryDialog};

const TABLE: &str = "R";

fn library_on_disk(path: &Path, count: usize) -> (Uuid, Vec<RowId>) {
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: LibrarySection {
            name: "parts".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    let adapter = LocalGitAdapter::init(path, manifest, options).expect("init library");
    let rows = (0..count)
        .map(|n| {
            let mut row = test_row();
            row.internal_pn = InternalPn::new(format!("R-{n}"));
            // `test_row` binds a random symbol that no library holds, which
            // the sweep reports. A nil symbol is unbound and never dangles,
            // so only the injected footprint refs below are broken.
            row.symbol_ref = PrimitiveRef::new(adapter.library_id(), Uuid::nil());
            let id = RowId::from_uuid(row.row_id);
            adapter.insert_row(TABLE, row, "seed").expect("insert row");
            id
        })
        .collect();
    (adapter.library_id(), rows)
}

fn run(app: &mut Signex, msg: LibraryMessage) {
    let task = app.update(Message::Library(msg));
    settle_task(app, task);
}

/// A mounted library with `count` rows; every row in `broken` has a dangling
/// footprint in the sweep result.
fn mounted(count: usize, broken: &[usize]) -> (tempfile::TempDir, PathBuf, Vec<RowId>, Signex) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("parts.snxlib");
    let (library_id, rows) = library_on_disk(&root, count);
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.library.pending_mounts.clear();
    app.library.open_library(root.clone()).expect("mount");
    run(&mut app, LibraryMessage::OpenLibraryBrowser(root.clone()));
    let open = app
        .library
        .open_libraries
        .iter_mut()
        .find(|l| l.root == root)
        .expect("open library");
    for &n in broken {
        open.dangling.refs.push(DanglingRef {
            table: TABLE.to_string(),
            row_id: rows[n].as_uuid(),
            internal_pn: format!("R-{n}"),
            slot: RefSlot::Footprint,
            target: PrimitiveRef::new(library_id, Uuid::now_v7()),
        });
    }
    (dir, root, rows, app)
}

fn open_row(app: &mut Signex, root: &Path, row_id: RowId) {
    run(
        app,
        LibraryMessage::OpenComponentRow {
            library_path: root.to_path_buf(),
            table: TABLE.to_string(),
            row_id,
        },
    );
}

/// The row the open dialog is about, and the side it names.
fn dialog_row(app: &Signex) -> Option<(Uuid, PrimitiveKind)> {
    match app.library.recovery.as_ref() {
        Some(RecoveryDialog::BrokenPrimitiveBinding { row_id, kind, .. }) => Some((*row_id, *kind)),
        _ => None,
    }
}

fn skip(app: &mut Signex) {
    run(
        app,
        LibraryMessage::RecoveryBrokenBinding(BrokenBindingChoice::Cancel),
    );
}

fn tab_count(app: &Signex) -> usize {
    app.document_state.tabs.len()
}

fn edit_modal_open(app: &Signex, root: &Path) -> bool {
    app.library
        .library_browsers
        .get(root)
        .is_some_and(|b| b.edit_modal.is_some())
}

#[test]
fn opening_a_row_with_a_dangling_footprint_raises_the_dialog_for_that_row() {
    let (_dir, root, rows, mut app) = mounted(1, &[0]);
    let tabs = tab_count(&app);

    open_row(&mut app, &root, rows[0]);

    assert_eq!(
        dialog_row(&app),
        Some((rows[0].as_uuid(), PrimitiveKind::Footprint))
    );
    assert_eq!(tab_count(&app), tabs, "the tab waits for the answer");
}

#[test]
fn placing_a_row_with_a_dangling_footprint_raises_the_dialog_for_that_row() {
    let (_dir, root, rows, mut app) = mounted(1, &[0]);
    app.document_state.active_path = Some(PathBuf::from("sheet.snxsch"));

    run(
        &mut app,
        LibraryMessage::PlaceLibraryComponent {
            library_path: root,
            table: TABLE.to_string(),
            row_id: rows[0],
        },
    );

    assert_eq!(
        dialog_row(&app),
        Some((rows[0].as_uuid(), PrimitiveKind::Footprint))
    );
}

#[test]
fn editing_a_row_with_a_dangling_footprint_raises_the_dialog_for_that_row() {
    let (_dir, root, rows, mut app) = mounted(1, &[0]);

    run(
        &mut app,
        LibraryMessage::BrowserOpenEditModal {
            library_path: root.clone(),
            table: TABLE.to_string(),
            row_id: rows[0],
        },
    );

    assert_eq!(
        dialog_row(&app),
        Some((rows[0].as_uuid(), PrimitiveKind::Footprint))
    );
    assert!(
        !edit_modal_open(&app, &root),
        "the modal waits for the answer"
    );
}

#[test]
fn a_clean_row_raises_no_dialog() {
    let (_dir, root, rows, mut app) = mounted(2, &[1]);
    let tabs = tab_count(&app);

    open_row(&mut app, &root, rows[0]);
    run(
        &mut app,
        LibraryMessage::BrowserOpenEditModal {
            library_path: root.clone(),
            table: TABLE.to_string(),
            row_id: rows[0],
        },
    );

    assert!(app.library.recovery.is_none());
    assert_eq!(tab_count(&app), tabs + 1);
    assert!(edit_modal_open(&app, &root));
}

#[test]
fn two_broken_rows_resolve_one_after_the_other() {
    let (_dir, root, rows, mut app) = mounted(2, &[0, 1]);
    let tabs = tab_count(&app);

    open_row(&mut app, &root, rows[0]);
    open_row(&mut app, &root, rows[1]);
    assert_eq!(dialog_row(&app).map(|d| d.0), Some(rows[0].as_uuid()));
    assert_eq!(app.library.broken.waiting_len(), 1);

    skip(&mut app);
    assert_eq!(dialog_row(&app).map(|d| d.0), Some(rows[1].as_uuid()));
    assert_eq!(tab_count(&app), tabs + 1, "the first row's tab opened");

    skip(&mut app);
    assert!(app.library.recovery.is_none());
    assert_eq!(tab_count(&app), tabs + 2);
}

#[test]
fn skip_keeps_the_row_as_it_was_and_the_action_goes_on() {
    let (_dir, root, rows, mut app) = mounted(1, &[0]);
    let tabs = tab_count(&app);
    open_row(&mut app, &root, rows[0]);

    skip(&mut app);

    assert!(app.library.recovery.is_none());
    assert_eq!(tab_count(&app), tabs + 1, "Skip lets the open go on");
    let library = app.library.library_at(&root).expect("mounted");
    assert_eq!(library.tables.get(TABLE).map_or(0, Vec::len), 1);
    assert!(
        library
            .dangling
            .marks_row(rows[0].as_uuid(), RefSlot::Footprint)
    );

    // A skipped row does not ask again for the same action this session.
    run(
        &mut app,
        LibraryMessage::BrowserOpenEditModal {
            library_path: root.clone(),
            table: TABLE.to_string(),
            row_id: rows[0],
        },
    );
    assert!(app.library.recovery.is_none());
    assert!(edit_modal_open(&app, &root));
}

/// The stored manufacturer part number of `row_id`, from the cache.
fn stored_mpn(app: &Signex, root: &Path, row_id: RowId) -> String {
    app.library
        .library_at(root)
        .and_then(|lib| lib.tables.get(TABLE))
        .and_then(|rows| rows.iter().find(|r| r.row_id == row_id.as_uuid()))
        .map(|r| r.primary_mpn.mpn.clone())
        .expect("row in cache")
}

/// What is typed in the `mpn` cell of `row_id`, if anything.
fn typed_mpn(app: &Signex, root: &Path, row_id: RowId) -> Option<String> {
    app.library
        .library_browsers
        .get(root)
        .and_then(|b| b.cell_edit.get(&(row_id, "mpn".to_string())).cloned())
}

/// Type `text` into the `mpn` cell of `row_id` and commit it.
fn commit_mpn(app: &mut Signex, root: &Path, row_id: RowId, text: &str) {
    run(
        app,
        LibraryMessage::BrowserCellEdit {
            library_path: root.to_path_buf(),
            row_id,
            column: "mpn".to_string(),
            value: text.to_string(),
        },
    );
    run(
        app,
        LibraryMessage::BrowserCellCommit {
            library_path: root.to_path_buf(),
            table: TABLE.to_string(),
            row_id,
            column: "mpn".to_string(),
        },
    );
}

#[test]
fn a_cell_commit_on_a_dangling_row_raises_the_dialog_and_keeps_the_typed_text() {
    let (_dir, root, rows, mut app) = mounted(1, &[0]);
    let before = stored_mpn(&app, &root, rows[0]);

    commit_mpn(&mut app, &root, rows[0], "TYPED-MPN");

    assert_eq!(
        dialog_row(&app),
        Some((rows[0].as_uuid(), PrimitiveKind::Footprint))
    );
    assert_eq!(
        typed_mpn(&app, &root, rows[0]).as_deref(),
        Some("TYPED-MPN")
    );
    assert_eq!(stored_mpn(&app, &root, rows[0]), before, "nothing written");
}

#[test]
fn skip_writes_the_held_cell_commit() {
    let (_dir, root, rows, mut app) = mounted(1, &[0]);
    commit_mpn(&mut app, &root, rows[0], "TYPED-MPN");

    skip(&mut app);

    assert!(app.library.recovery.is_none());
    assert_eq!(stored_mpn(&app, &root, rows[0]), "TYPED-MPN");
    assert_eq!(typed_mpn(&app, &root, rows[0]), None, "the write landed");
}

/// Answering the dialog with anything but Skip drops the held commit; the
/// typed text stays in the cell (Decided for Caner (2026-12-01), to confirm).
#[test]
fn answering_the_dialog_without_skip_keeps_the_typed_text_and_writes_nothing() {
    let (_dir, root, rows, mut app) = mounted(1, &[0]);
    let before = stored_mpn(&app, &root, rows[0]);
    commit_mpn(&mut app, &root, rows[0], "TYPED-MPN");

    run(
        &mut app,
        LibraryMessage::RecoveryBrokenBinding(BrokenBindingChoice::Rebind),
    );

    assert!(app.library.broken.take_open().is_none());
    assert_eq!(
        typed_mpn(&app, &root, rows[0]).as_deref(),
        Some("TYPED-MPN")
    );
    assert_eq!(stored_mpn(&app, &root, rows[0]), before, "nothing written");
}

#[test]
fn a_cell_commit_that_changes_nothing_raises_no_dialog() {
    let (_dir, root, rows, mut app) = mounted(1, &[0]);
    let same = stored_mpn(&app, &root, rows[0]);

    commit_mpn(&mut app, &root, rows[0], &same);

    assert!(app.library.recovery.is_none());
}
