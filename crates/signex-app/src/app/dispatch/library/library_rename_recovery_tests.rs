//! #2970: renaming a library from the project tree moves an open row's draft
//! and its recovery copy to the new path together, so a crash after the
//! rename still finds the copy for the renamed library.

use signex_types::project::{LibraryEntry, ProjectData, write_project};

use super::row_draft_lifecycle_tests::{EDITED, edit_mpn, open_from_browser, seen};
use super::*;
use crate::app::state::LoadedProject;
use crate::app::{RenameDialogState, RenameMsg};
use crate::autosave::sidecar::sidecar_path;
use crate::autosave::{AutosaveMsg, RecoveryChoice};

const NEW_NAME: &str = "Moved.snxlib";

/// Turn autosave on, writing recovery copies under `dir`.
fn autosave_into(app: &mut Signex, dir: &Path) {
    app.document_state.autosave.set_dir(Some(dir.to_path_buf()));
    app.ui_state.autosave_enabled = true;
}

fn tick(app: &mut Signex) {
    let task = app.update(Message::Autosave(AutosaveMsg::Ticked));
    run_task(app, task);
}

/// List `f`'s library as a project-local entry of a saved project, then
/// rename it through the project tree, worker and completion included.
fn rename_library(f: &mut Fixture) -> PathBuf {
    let dir = f
        .file
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .to_path_buf();
    let prj = dir.join("proj.snxprj");
    let mut data: ProjectData = serde_json::from_value(serde_json::json!({
        "name": "proj",
        "dir": dir.to_string_lossy(),
        "schematic_root": null,
        "pcb_file": null,
    }))
    .unwrap();
    let entry: LibraryEntry = serde_json::from_value(serde_json::json!({
        "path": "Lib/Lib.snxlib",
        "kind": "project_local",
    }))
    .unwrap();
    data.libraries = vec![entry];
    write_project(&prj, &data).unwrap();
    let id = f.app.document_state.mint_project_id();
    f.app.document_state.projects.push(LoadedProject {
        id,
        path: prj,
        data,
        pending_libraries: Default::default(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    f.app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: f.file.clone(),
        tree_path: vec![0, 0],
        buffer: NEW_NAME.into(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
    crate::test_adapter::saves_to_disk(&mut f.app);
    let task = f.app.update(Message::Rename(RenameMsg::Submit));
    run_task(&mut f.app, task);
    assert!(
        f.app.ui_state.rename_dialog.is_none(),
        "{:?}",
        f.app
            .ui_state
            .rename_dialog
            .as_ref()
            .and_then(|d| d.error.clone())
    );
    let new = f.file.with_file_name(NEW_NAME);
    assert!(f.app.library.library_at(&new).is_some(), "renamed");
    new
}

#[test]
fn a_library_rename_moves_an_open_rows_recovery_copy_and_a_next_run_restores_it() {
    let mut f = fixture();
    let recovery = f._dir.path().join("recovery");
    autosave_into(&mut f.app, &recovery);
    let old = open_from_browser(&mut f, 0);
    edit_mpn(&mut f, &old);
    tick(&mut f.app);
    let old_copy = sidecar_path(&recovery, &old.synthetic_tab_path());
    assert!(old_copy.is_file(), "the row's copy was written");

    let new = rename_library(&mut f);

    let address = EditorAddress::new(new.clone(), TABLE.into(), f.rows[0]);
    assert!(
        f.app.document_state.row_drafts.contains_key(&address),
        "the draft moved"
    );
    assert_eq!(seen(&mut f.app, &address), EDITED);
    assert!(!old_copy.exists(), "nothing is left under the old key");
    assert!(
        sidecar_path(&recovery, &address.synthetic_tab_path()).is_file(),
        "the copy sits under the row's new key"
    );
    assert!(
        !f.app
            .document_state
            .autosave
            .document_keys()
            .any(|key| key.starts_with(&f.file)),
        "autosave holds no key under the old path"
    );

    // A crash now: the next run mounts the renamed library, opens the row
    // and is offered the copy.
    let (mut next, _boot) = Signex::new();
    autosave_into(&mut next, &recovery);
    next.library.open_library(new.clone()).expect("mount");
    let task = next.update(Message::Library(LibraryMessage::OpenComponentRow {
        library_path: new,
        table: TABLE.into(),
        row_id: f.rows[0],
    }));
    run_task(&mut next, task);
    assert_eq!(
        next.document_state
            .autosave
            .current_offer()
            .map(|offer| offer.path.clone()),
        Some(address.synthetic_tab_path()),
        "offered at the new path"
    );
    let task = next.update(Message::Autosave(AutosaveMsg::Recovery(
        RecoveryChoice::Restore,
    )));
    run_task(&mut next, task);
    assert_eq!(
        next.document_state.row_drafts[&address].row.primary_mpn.mpn,
        "EDITED-MPN"
    );
}
