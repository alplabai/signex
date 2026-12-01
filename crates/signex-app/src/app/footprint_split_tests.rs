//! #2326, slice 4a: the footprint editor before its draft and view split.
//! Undo, Redo, a save stamp, owed rows, a footprint switch and a tab close
//! each touch the draft and the view; these pin how, so the split moves
//! fields without moving behaviour. The selection a step gives back is
//! pinned in `footprint_selection_undo_tests`.

use std::path::{Path, PathBuf};

use signex_library::FootprintFile;
use signex_library::primitive::footprint::Footprint;

use super::FootprintDocument;
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::library::editor::footprint::apply_footprint_primitive_edit;
use crate::library::messages::FootprintEditorMsg;

/// A clean editor holding two pads, with no undo step yet.
fn editor() -> FootprintDocument {
    let file = FootprintFile::from_footprint(Footprint::empty("Fp"));
    let mut editor = FootprintDocument::new(PathBuf::from("Lib.snxfpt"), file);
    for x in [0.0, 2.0] {
        editor
            .gui
            .state
            .add_pad_at(&mut editor.draft.content, x, 0.0);
    }
    editor.set_dirty(false);
    editor
}

/// One recorded edit that renames the active footprint.
fn rename(editor: &mut FootprintDocument, name: &str) {
    editor.record_edit(None, |e| {
        e.primitive_mut().name = name.into();
        e.mark_dirty();
        true
    });
}

/// One keystroke in the footprint's name field, coalesced per field.
fn type_name(editor: &mut FootprintDocument, text: &str) {
    editor.record_edit(Some(("name", 0)), |e| {
        e.primitive_mut().name = text.into();
        e.mark_dirty();
        true
    });
}

/// The view an Undo or Redo must leave alone: zoom, pan, the input
/// preferences and the Footprint Library panel's highlighted row.
type ViewPrefs = (
    f32,
    [f32; 2],
    f32,
    bool,
    crate::canvas::WheelMode,
    Option<usize>,
);

fn touch_the_view(editor: &mut FootprintDocument) -> ViewPrefs {
    editor.gui.state.view_px_per_mm = 55.0;
    editor.gui.state.view_offset_px = [12.0, -3.0];
    editor.gui.zoom_step = 1.7;
    editor.gui.trackpad_pan = true;
    editor.gui.wheel_mode = crate::canvas::WheelMode::Scroll;
    editor.gui.panel_selected_idx = Some(0);
    view_prefs(editor)
}

fn view_prefs(editor: &FootprintDocument) -> ViewPrefs {
    (
        editor.gui.state.view_px_per_mm,
        editor.gui.state.view_offset_px,
        editor.gui.zoom_step,
        editor.gui.trackpad_pan,
        editor.gui.wheel_mode,
        editor.gui.panel_selected_idx,
    )
}

#[test]
fn a_kept_edit_marks_the_draft_dirty_and_undo_to_the_opened_state_reads_clean() {
    let mut editor = editor();
    assert!(!editor.is_dirty());

    rename(&mut editor, "A");
    assert!(editor.is_dirty(), "the edit is not on disk");

    assert!(editor.undo());
    assert!(!editor.is_dirty(), "back at the opened state");
    assert!(editor.redo());
    assert!(editor.is_dirty());
}

#[test]
fn undo_to_the_saved_state_reads_clean_and_redo_past_it_dirty() {
    let mut editor = editor();
    rename(&mut editor, "A");
    editor.mark_saved();
    assert!(!editor.is_dirty(), "a save clears the flag");
    rename(&mut editor, "B");
    assert!(editor.is_dirty());

    assert!(editor.undo());
    assert_eq!(editor.primitive().name, "A");
    assert!(!editor.is_dirty(), "back at the saved state");
    assert!(editor.undo());
    assert!(editor.is_dirty(), "below the saved state");
    assert!(editor.redo());
    assert!(!editor.is_dirty());
    assert!(editor.redo());
    assert!(editor.is_dirty(), "past the saved state");
}

#[test]
fn undo_and_redo_give_back_the_selection_and_leave_the_view() {
    let mut editor = editor();
    let view = touch_the_view(&mut editor);
    editor.gui.state.selected_pad = Some(1);
    rename(&mut editor, "A");
    editor.gui.state.selected_pad = Some(0);

    assert!(editor.undo());
    assert_eq!(editor.primitive().name, "Fp", "the content stepped back");
    assert_eq!(
        editor.gui.state.selected_pad,
        Some(1),
        "selected at the edit"
    );
    assert_eq!(view_prefs(&editor), view, "the view survives Undo");

    assert!(editor.redo());
    assert_eq!(editor.primitive().name, "A");
    assert_eq!(
        editor.gui.state.selected_pad,
        Some(0),
        "selected at the Undo"
    );
    assert_eq!(view_prefs(&editor), view, "the view survives Redo");
}

#[test]
fn history_steps_leave_the_save_generation() {
    let mut editor = editor();
    editor.draft.save_generation = 7;
    rename(&mut editor, "A");

    assert!(editor.undo());
    assert!(editor.redo());
    assert_eq!(editor.draft.save_generation, 7, "only a save stamps it");
}

#[test]
fn rows_still_owed_keep_an_undone_draft_dirty() {
    let mut editor = editor();
    editor.draft.cascade_owed.push(uuid::Uuid::now_v7());
    rename(&mut editor, "A");

    assert!(editor.undo());
    assert!(editor.is_dirty(), "the owed rows still need a save");
    assert_eq!(
        editor.draft.cascade_owed.len(),
        1,
        "a step does not pay them"
    );
}

#[test]
fn switching_the_active_footprint_is_not_an_undo_step_and_keeps_the_draft_and_view() {
    let mut editor = editor();
    editor.draft.file.footprints.push(Footprint::empty("Other"));
    rename(&mut editor, "A");
    let view = touch_the_view(&mut editor);
    let steps = editor.draft.history.undo_len();

    apply_footprint_primitive_edit(&mut editor, FootprintEditorMsg::SelectActiveIdx(1));

    assert_eq!(editor.draft.active_idx, 1);
    assert_eq!(editor.primitive().name, "Other");
    assert_eq!(editor.draft.history.undo_len(), steps, "no undo step");
    assert!(editor.is_dirty(), "the edit of the first one is kept");
    let fresh = self::editor();
    let (_, _, zoom_step, trackpad_pan, wheel_mode, panel) = view;
    assert_eq!(
        view_prefs(&editor),
        (
            fresh.gui.state.view_px_per_mm,
            fresh.gui.state.view_offset_px,
            zoom_step,
            trackpad_pan,
            wheel_mode,
            panel
        ),
        "a switch resets the camera for the refit and keeps the input and the panel row"
    );
    assert_eq!(
        editor.draft.content.pads.len(),
        0,
        "the pad list is the new footprint's"
    );
}

#[test]
fn typing_in_a_field_after_switching_away_and_back_opens_a_new_step() {
    let mut editor = editor();
    editor.draft.file.footprints.push(Footprint::empty("Other"));
    type_name(&mut editor, "A");
    type_name(&mut editor, "AB");
    assert_eq!(editor.draft.history.undo_len(), 1, "one coalesced step");

    apply_footprint_primitive_edit(&mut editor, FootprintEditorMsg::SelectActiveIdx(1));
    apply_footprint_primitive_edit(&mut editor, FootprintEditorMsg::SelectActiveIdx(0));
    type_name(&mut editor, "ABC");

    assert_eq!(
        editor.draft.history.undo_len(),
        2,
        "the switch ended the run"
    );
    assert!(editor.undo());
    assert_eq!(editor.primitive().name, "AB");
}

// ─── Save, close and reopen through the app ───────────────────────

fn land(app: &mut Signex, task: iced::Task<Message>) {
    for message in crate::persist::run_task::outputs(task) {
        let _ = app.update(message);
    }
}

/// An app with a footprint tab at `dir/Lib.snxfpt` whose file is on disk.
fn app_with_footprint(dir: &Path) -> (Signex, PathBuf) {
    let mut app =
        crate::app::handlers::menu::export::tests::app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("Lib.snxfpt");
    let file = FootprintFile::from_footprint(Footprint::empty("F"));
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

fn edit_in_app(app: &mut Signex, path: &Path, name: &str) {
    let editor = app
        .document_state
        .footprint_editors
        .get_mut(path)
        .expect("editor");
    rename(editor, name);
    app.document_state.mark_document_dirty(path);
}

#[test]
fn a_save_stamps_a_new_generation_and_the_draft_reads_clean_once_it_lands() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_footprint(dir.path());
    edit_in_app(&mut app, &path, "Saved");

    let task = app.save_primitive_tab_at(&path).expect("save starts");
    let first = app
        .primitive_save_generation(&path)
        .expect("an open editor");
    assert_ne!(first, 0, "the save stamped the draft");
    assert!(
        !app.document_state.footprint_editors[&path].is_dirty(),
        "the draft holds what is being written"
    );
    assert!(
        app.document_state.is_document_dirty(&path),
        "unsaved until the write lands"
    );
    land(&mut app, task);
    assert!(!app.document_state.is_document_dirty(&path));
    let on_disk = FootprintFile::from_toml_str(&std::fs::read_to_string(&path).expect("read"));
    assert_eq!(on_disk.expect("parse").footprints[0].name, "Saved");

    edit_in_app(&mut app, &path, "Again");
    let task = app.save_primitive_tab_at(&path).expect("save starts");
    let second = app.primitive_save_generation(&path).expect("open");
    assert!(second > first, "each save gets its own stamp");
    land(&mut app, task);
}

#[test]
fn closing_a_clean_footprint_tab_drops_its_draft() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_footprint(dir.path());
    let idx = app.document_state.active_tab;

    let _ = app.close_tab_parking_dirty(idx);

    assert!(app.document_state.tabs.is_empty());
    assert!(
        !app.document_state.footprint_editors.contains_key(&path),
        "a clean draft goes with its tab"
    );
}

#[test]
fn a_dirty_footprint_tab_closed_and_reopened_gives_back_its_draft_and_history() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_footprint(dir.path());
    edit_in_app(&mut app, &path, "Edited");
    let idx = app.document_state.active_tab;

    let _ = app.close_tab_parking_dirty(idx);
    assert!(app.document_state.tabs.is_empty());
    assert!(app.document_state.is_document_dirty(&path), "still unsaved");

    let _ = app.handle_open_primitive(path.clone());

    assert!(matches!(
        app.document_state.tabs[app.document_state.active_tab].kind,
        TabKind::FootprintEditor(_)
    ));
    let editor = app
        .document_state
        .footprint_editors
        .get_mut(&path)
        .expect("the parked draft");
    assert_eq!(editor.primitive().name, "Edited", "not the disk copy");
    assert!(editor.is_dirty());
    assert!(editor.undo(), "its history came back with it");
    assert_eq!(editor.primitive().name, "F");
}
