//! #3314: the footprint draft holds every pad edit. A save, an autosave copy,
//! a Save As and a summary read from the draft carry an edit whose own body
//! wrote no pad list into the file, and Undo and Redo of a pad edit are one
//! step that keeps the draft current.

use std::path::{Path, PathBuf};

use signex_library::{Footprint, FootprintFile, Pad};

use crate::app::path_ops::settle_task;
use crate::app::{FootprintDocument, Signex, TabInfo, TabKind};
use crate::library::editor::footprint::apply_footprint_primitive_edit;
use crate::library::messages::FootprintEditorMsg;

/// An app with an active footprint tab on `dir/Lib.snxfpt`, whose one pad is
/// on disk.
fn app_with_one_pad(dir: &Path) -> (Signex, PathBuf) {
    let mut app =
        crate::app::handlers::menu::export::tests::app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("Lib.snxfpt");
    let mut footprint = Footprint::empty("F");
    footprint.pads = vec![Pad {
        number: "1".into(),
        size: [1.0, 1.0],
        ..Pad::default()
    }];
    let file = FootprintFile::from_footprint(footprint);
    std::fs::write(&path, file.to_toml_string().expect("encode")).expect("write");
    app.document_state
        .footprint_editors
        .insert(path.clone(), FootprintDocument::new(path.clone(), file));
    app.document_state.tabs.push(TabInfo {
        title: "Lib".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    (app, path)
}

fn editor<'a>(app: &'a mut Signex, path: &Path) -> &'a mut FootprintDocument {
    app.document_state
        .footprint_editors
        .get_mut(path)
        .expect("the editor")
}

/// A pad edit whose body changes the view's pad list only: no
/// `sync_pads_to_primitive` runs in it.
fn add_pad_without_a_sync(app: &mut Signex, path: &Path) {
    let added = editor(app, path).record_edit(None, |editor| {
        let mut pad = editor.gui.state.pads[0].clone();
        pad.number = "2".into();
        pad.position_mm = (2.0, 0.0);
        editor.gui.state.pads.push(pad);
        editor.mark_dirty();
        true
    });
    assert!(added);
    app.document_state.mark_document_dirty(path);
}

/// The Properties panel's rotation field on pad 1, as typed.
fn rotate_pad_one(app: &mut Signex) {
    assert!(app.fp_editor_set_selected_pad_rotation(0, "45".into()));
}

fn written(path: &Path) -> FootprintFile {
    FootprintFile::from_bytes(&std::fs::read(path).expect("read")).expect("parses")
}

#[test]
fn a_pad_edit_no_sync_wrote_is_in_the_draft_and_in_the_saved_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_one_pad(dir.path());

    add_pad_without_a_sync(&mut app, &path);
    assert_eq!(
        editor(&mut app, &path).primitive().pads.len(),
        2,
        "the draft holds the pad before any save"
    );

    let task = app.save_primitive_tab_at(&path).expect("save starts");
    settle_task(&mut app, task);
    let pads = &written(&path).footprints[0].pads;
    assert_eq!(pads.len(), 2);
    assert_eq!(pads[1].number, "2");
}

#[test]
fn an_autosave_copy_holds_a_pad_edit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_one_pad(dir.path());

    rotate_pad_one(&mut app);

    let bytes = app
        .primitive_autosave_bytes(&path)
        .expect("an editor backs the path")
        .expect("encodes");
    let copy = FootprintFile::from_bytes(&bytes).expect("parses");
    assert_eq!(copy.footprints[0].pads[0].rotation, 45.0);
}

#[test]
fn save_as_carries_a_pad_edit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_one_pad(dir.path());
    let to = dir.path().join("Other.snxfpt");

    rotate_pad_one(&mut app);
    let task = app
        .handle_save_primitive_as(&path, &to)
        .expect("Save As starts");
    settle_task(&mut app, task);

    assert_eq!(written(&to).footprints[0].pads[0].rotation, 45.0);
}

#[test]
fn a_summary_built_from_the_draft_shows_a_pad_edit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_one_pad(dir.path());

    add_pad_without_a_sync(&mut app, &path);
    app.refresh_panel_ctx();

    let ctx = app
        .document_view
        .panel_ctx
        .footprint_editor
        .as_deref()
        .cloned()
        .expect("the footprint editor panel context is built");
    assert_eq!(ctx.pad_count, 2, "counted from the draft's footprint");
    assert_eq!(ctx.pad_count, ctx.editor_pad_count);
}

#[test]
fn a_properties_pad_edit_is_one_undo_step_and_undo_and_redo_keep_the_draft_current() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_one_pad(dir.path());
    let steps = editor(&mut app, &path).draft.history.undo_len();

    rotate_pad_one(&mut app);
    let editor = editor(&mut app, &path);
    assert_eq!(editor.draft.history.undo_len(), steps + 1, "one undo step");
    assert_eq!(editor.primitive().pads[0].rotation, 45.0);

    assert!(editor.undo());
    assert_eq!(editor.draft.history.undo_len(), steps);
    assert_eq!(editor.primitive().pads[0].rotation, 0.0, "the draft");
    assert_eq!(editor.gui.state.pads[0].rotation_deg, 0.0, "the view");

    assert!(editor.redo());
    assert_eq!(editor.primitive().pads[0].rotation, 45.0, "the draft");
    assert_eq!(editor.gui.state.pads[0].rotation_deg, 45.0, "the view");
}

#[test]
fn a_canvas_pad_edit_is_one_undo_step_and_undo_and_redo_keep_the_draft_current() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_one_pad(dir.path());
    let editor = editor(&mut app, &path);
    let steps = editor.draft.history.undo_len();

    apply_footprint_primitive_edit(
        editor,
        FootprintEditorMsg::AddPad {
            x_mm: 3.0,
            y_mm: 0.0,
        },
    );
    assert_eq!(editor.draft.history.undo_len(), steps + 1, "one undo step");
    assert_eq!(editor.primitive().pads.len(), 2);

    assert!(editor.undo());
    assert_eq!(editor.primitive().pads.len(), 1, "the draft");
    assert_eq!(editor.gui.state.pads.len(), 1, "the view");

    assert!(editor.redo());
    assert_eq!(editor.primitive().pads.len(), 2, "the draft");
    assert_eq!(editor.gui.state.pads.len(), 2, "the view");
}
