//! #2974: the symbol editor is a draft plus a GUI view. Undo and Redo step
//! the draft and touch the view exactly as before the split, except the
//! selection, which they restore from the view's record since #3207.

use std::path::PathBuf;

use iced::Point;
use signex_library::{Symbol, SymbolFile};

use super::{SymbolDocument, SymbolViewRequest};
use crate::library::editor::symbol::SymbolSelection;
use crate::library::editor::symbol::state::FieldKey;

/// Selected when the edit of [`edited_editor`] was recorded.
const RECORDED: SymbolSelection = SymbolSelection::Field(FieldKey::Reference);

fn edited_editor() -> SymbolDocument {
    let mut editor = SymbolDocument::new(
        PathBuf::from("Lib.snxsym"),
        SymbolFile::from_symbol(Symbol::empty("Sym1")),
    );
    editor.gui.selected = Some(RECORDED);
    editor.record_edit(None, |e| {
        e.primitive_mut().name = "Renamed".into();
        e.mark_dirty();
        true
    });
    editor
}

/// A panned, selecting, mid-drag view with no camera request pending.
fn touch_the_view(editor: &mut SymbolDocument) -> Point {
    let offset = Point::new(123.0, -45.0);
    editor.gui.camera.offset = offset;
    editor.gui.pending_view = None;
    editor.gui.selected = Some(SymbolSelection::Field(FieldKey::Value));
    editor.draft.begin_move_run();
    offset
}

#[test]
fn undo_on_the_same_symbol_restores_the_selection_ends_the_drag_and_keeps_the_camera() {
    let mut editor = edited_editor();
    let offset = touch_the_view(&mut editor);

    assert!(editor.undo());

    assert_eq!(editor.primitive().name, "Sym1", "the content stepped back");
    assert_eq!(editor.gui.selected, Some(RECORDED), "selected at the edit");
    assert!(!editor.draft.is_moving());
    assert_eq!(
        editor.gui.camera.offset, offset,
        "the pan survives the step"
    );
    assert_eq!(editor.gui.pending_view, None, "no refit was queued");
}

#[test]
fn redo_on_the_same_symbol_touches_the_view_like_undo() {
    let mut editor = edited_editor();
    assert!(editor.undo());
    let offset = touch_the_view(&mut editor);

    assert!(editor.redo());

    assert_eq!(editor.primitive().name, "Renamed");
    assert_eq!(
        editor.gui.selected,
        Some(RECORDED),
        "selected when Undo recorded the step"
    );
    assert!(!editor.draft.is_moving());
    assert_eq!(editor.gui.camera.offset, offset);
    assert_ne!(
        editor.gui.pending_view,
        Some(SymbolViewRequest::CenterOrigin)
    );
}

fn fresh_editor() -> SymbolDocument {
    SymbolDocument::new(
        PathBuf::from("Lib.snxsym"),
        SymbolFile::from_symbol(Symbol::empty("Sym1")),
    )
}

#[test]
fn redo_onto_fewer_units_clamps_the_active_part_to_the_last_unit() {
    let mut editor = fresh_editor();
    editor.primitive_mut().part_count = 3;
    editor.draft.active_part = 3;
    editor.record_edit(None, |e| {
        e.primitive_mut().part_count = 1;
        e.mark_dirty();
        true
    });
    assert!(editor.undo());
    assert_eq!(editor.draft.active_part, 3, "unit 3 exists again");

    assert!(editor.redo());

    assert_eq!(editor.primitive().part_count, 1);
    assert_eq!(editor.draft.active_part, 1, "no unit past the last one");
}

#[test]
fn typing_again_in_the_same_field_after_undo_records_its_own_step() {
    let mut editor = fresh_editor();
    let type_name = |editor: &mut SymbolDocument, text: &str| {
        editor.record_edit(Some(("name", 1)), |e| {
            e.primitive_mut().name = text.into();
            e.mark_dirty();
            true
        });
    };
    type_name(&mut editor, "A");
    type_name(&mut editor, "AB");
    assert_eq!(editor.draft.history.undo_len(), 1, "one coalesced step");
    assert!(editor.undo());
    let undo_len = editor.draft.history.undo_len();

    type_name(&mut editor, "X");

    assert_eq!(editor.draft.history.undo_len(), undo_len + 1);
    assert!(editor.undo());
    assert_eq!(
        editor.primitive().name,
        "Sym1",
        "back to the post-undo text"
    );
}

#[test]
fn each_history_step_moves_the_generation_once_and_leaves_the_save_stamp() {
    let mut editor = edited_editor();
    editor.draft.save_generation = 7;
    let before = editor.draft.history_generation;

    assert!(editor.undo());
    assert_eq!(editor.draft.history_generation, before + 1);
    assert!(editor.redo());
    assert_eq!(editor.draft.history_generation, before + 2);
    assert_eq!(editor.draft.save_generation, 7, "only a save stamps it");
}
