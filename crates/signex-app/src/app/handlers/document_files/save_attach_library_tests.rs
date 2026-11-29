//! #2326 slice 4a (R2c): a primitive saved into a `.snxlib` that is not
//! mounted mounts it (`attach_library_for_path`). That mount meets the
//! library id clash like any other, so it must see the open rows in the core
//! map: a dirty row in the copy it would replace keeps that copy mounted.

use std::path::{Path, PathBuf};

use crate::app::Signex;
use crate::library::state::{ComponentPreviewState, EditorAddress};
use crate::panels::components_panel::global_prefs::GlobalLibraryEntry;

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("read_dir") {
        let entry = entry.expect("entry");
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), &dest).expect("copy");
        }
    }
}

/// Two copies of the stock library (one id): `installed` outranks `global`,
/// and only `global` is mounted.
fn two_copies(tmp: &Path) -> (Signex, PathBuf, PathBuf) {
    let stock = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/stock-library");
    copy_dir(&stock, &tmp.join("installed"));
    copy_dir(&stock, &tmp.join("global"));
    let installed = tmp.join("installed/Stock.snxlib");
    let global = tmp.join("global/Stock.snxlib");
    let (mut app, _boot) = Signex::new();
    app.library.stock_library_root = None;
    app.library.pending_mounts.clear();
    app.library.installed_libraries.push(installed.clone());
    app.library.global_libraries.push(GlobalLibraryEntry {
        path: global.clone(),
        remote: None,
        auto_pull: None,
    });
    app.library
        .open_library_with_drafts(global.clone(), &mut app.document_state.row_drafts)
        .expect("the global copy mounts");
    (app, installed, global)
}

/// The first row of `root`, open and edited.
fn dirty_row(app: &mut Signex, root: &Path) -> EditorAddress {
    let open = app.library.library_at(root).expect("mounted");
    let (table, rows) = open.tables.iter().next().expect("a table");
    let row = rows[0].clone();
    let address = EditorAddress::new(
        root.to_path_buf(),
        table.clone(),
        signex_library::RowId::from_uuid(row.row_id),
    );
    let mut editor = ComponentPreviewState::from_row(row);
    editor.draft.dirty = true;
    app.open_row_editor(address.clone(), editor);
    address
}

#[test]
fn a_save_into_an_unmounted_library_never_replaces_a_copy_with_a_dirty_row() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, installed, global) = two_copies(tmp.path());
    let address = dirty_row(&mut app, &global);

    app.attach_library_for_path(&installed);

    assert!(app.library.library_at(&global).is_some(), "the copy stays");
    assert!(app.library.library_at(&installed).is_none());
    assert!(
        app.document_state.row_drafts[&address].dirty,
        "the edit is kept"
    );
}
