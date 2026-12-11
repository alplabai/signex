//! Symbol editor — rotate / flip / delete / pin-field transform update logic.

use super::{SymEditor, close_pickers, mark_dirty, push_undo, rotate_pivot_msg_to_state};
use crate::library::messages::SymbolEditorMsg;

pub(super) fn apply_symbol_transform(editor: &mut SymEditor, msg: SymbolEditorMsg) {
    match msg {
        SymbolEditorMsg::RotateSelected { clockwise, pivot } => {
            // Recorded only when something turned: with nothing selected,
            // or a selection Rotate does not act on, it is no edit (mockup
            // row 141) and Redo survives.
            let snapshot = editor.snapshot();
            let before = editor.primitive().clone();
            let selected = editor.gui.selected.clone();
            let pivot_mode = rotate_pivot_msg_to_state(pivot);
            crate::library::editor::symbol::state::rotate_selected_with_pivot(
                editor.primitive_mut(),
                selected,
                clockwise,
                pivot_mode,
            );
            if *editor.primitive() != before {
                editor.commit_history(snapshot);
                mark_dirty(editor);
            }
            editor.gui.active_bar_menu = None;
        }
        // Flip Selection (#2602): one undo step, none when nothing turned.
        SymbolEditorMsg::FlipSelected => {
            let snapshot = editor.snapshot();
            let before = editor.primitive().clone();
            let selected = editor.gui.selected.clone();
            let view = editor.view();
            crate::library::editor::symbol::state::flip_selected_horizontal(
                editor.primitive_mut(),
                &selected,
                view,
            );
            if *editor.primitive() != before {
                editor.commit_history(snapshot);
                mark_dirty(editor);
            }
            editor.gui.active_bar_menu = None;
        }
        // Align and Distribute rows (#3482): one undo step, none when
        // nothing moves, so a click on a row that does nothing keeps Redo.
        SymbolEditorMsg::AlignSelected(op) => {
            let snapshot = editor.snapshot();
            let selected = editor.gui.selected.clone();
            let view = editor.view();
            if crate::library::editor::symbol::state::align_selected(
                editor.primitive_mut(),
                &selected,
                view,
                op,
            ) {
                editor.commit_history(snapshot);
                mark_dirty(editor);
            }
            editor.gui.active_bar_menu = None;
        }
        SymbolEditorMsg::AlignSelectedToGrid => {
            // #426/#477 — mirrors the footprint editor's
            // `ActiveBarAlignSelectionToGrid`: gate the undo snapshot
            // on the selection actually being alignable (None/Field
            // are clean no-ops), same discipline as DeleteSelected
            // above, then snap onto the exact grid the canvas already
            // places/drags onto. `All`/`Multiple` are alignable-shaped
            // even when there's nothing to actually snap (e.g. Ctrl+A
            // on an empty symbol), so mark_dirty — and the undo push
            // itself — are gated on align_selected_to_grid's own "did
            // anything move" return value, not just the shape of the
            // selection.
            //
            // Snapshot BEFORE mutating and commit it with
            // `commit_history` only once `changed` is known, rather
            // than `push_undo` (which clears the redo stack
            // unconditionally) followed by a pop on the no-op path: the
            // pop used to restore the undo stack but never restored
            // the redo stack, so a no-op align (e.g. Select-All on an
            // empty symbol, or a selection already on-grid) silently
            // destroyed the user's redo stack.
            let selected = editor.gui.selected.clone();
            if crate::library::editor::symbol::state::selected_is_alignable(&selected) {
                let snapshot = editor.snapshot();
                let view = editor.view();
                let changed = crate::library::editor::symbol::state::align_selected_to_grid(
                    editor.primitive_mut(),
                    &selected,
                    view,
                    crate::library::editor::symbol::canvas::SNAP_GRID_MM,
                );
                if changed {
                    editor.commit_history(snapshot);
                    mark_dirty(editor);
                }
            }
            editor.gui.active_bar_menu = None;
        }
        SymbolEditorMsg::DeleteSelected => {
            let selected = editor.gui.selected.clone();
            // Validate before snapshotting: a no-op delete (None / All /
            // Field selection) must not push an undo entry that would
            // evict real history — same discipline as apply_symbol_join.
            if crate::library::editor::symbol::state::selected_is_deletable(&selected) {
                push_undo(editor);
                if let Some(new_sel) = crate::library::editor::symbol::state::delete_selected(
                    editor.primitive_mut(),
                    selected,
                ) {
                    editor.gui.selected = new_sel;
                    close_pickers(editor);
                    mark_dirty(editor);
                }
            }
        }
        // Only a pin that exists records a step: a stale index must not
        // push an empty undo entry that evicts real history.
        SymbolEditorMsg::SetPinNumber { idx, number } if idx < editor.primitive().pins.len() => {
            set_pin_text(editor, |pins| pins[idx].number = number);
        }
        SymbolEditorMsg::SetPinName { idx, name } if idx < editor.primitive().pins.len() => {
            set_pin_text(editor, |pins| pins[idx].name = name);
        }
        _ => {}
    }
}

/// Write a pin's text as one undo step, unless it holds a character a save
/// would refuse (#3129): then nothing changes and the editor says why.
fn set_pin_text(editor: &mut SymEditor, write: impl FnOnce(&mut [signex_library::SymbolPin])) {
    let mut after = editor.primitive().clone();
    write(after.pins.as_mut_slice());
    if let Some(refusal) = super::new_unstorable_pin_text(editor.primitive(), &after) {
        super::refuse_pin_text(editor, refusal);
        return;
    }
    push_undo(editor);
    *editor.primitive_mut() = after;
    editor.mark_dirty();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{GraphicFillPicker, SymbolDocument};
    use crate::library::editor::symbol::state::SymbolSelection;
    use signex_library::{Symbol, SymbolFile, SymbolGraphic, SymbolGraphicKind};
    use std::path::PathBuf;

    /// Mockup row 141: Rotate that turns nothing leaves the document clean,
    /// records no undo step and keeps Redo.
    #[test]
    fn rotate_that_turns_nothing_is_no_edit() {
        use crate::library::messages::SymbolRotatePivotMsg;
        for selected in [None, Some(SymbolSelection::All)] {
            let file = SymbolFile::from_symbol(Symbol::empty("T"));
            let mut editor = SymbolDocument::new(PathBuf::from("t.snxsym"), file);
            let spare = editor.snapshot();
            editor.draft.history.redo_steps_mut().push(spare);
            editor.gui.selected = selected;

            apply_symbol_transform(
                &mut editor,
                SymbolEditorMsg::RotateSelected {
                    clockwise: false,
                    pivot: SymbolRotatePivotMsg::WorldOrigin,
                },
            );

            assert!(!editor.is_dirty());
            assert!(!editor.draft.history.can_undo());
            assert_eq!(editor.draft.history.redo_len(), 1, "Redo survives");
        }
    }

    /// Deleting the selected graphic must close a fill picker that was
    /// open on it, so the transient picker state can't reopen on a
    /// different graphic that later reuses the freed index.
    #[test]
    fn delete_selected_closes_open_fill_picker() {
        let mut sym = Symbol::empty("T");
        sym.graphics.push(SymbolGraphic {
            body_style: 1,
            kind: SymbolGraphicKind::Rectangle {
                from: [0.0, 0.0],
                to: [2.0, 1.0],
            },
            stroke_width: 0.15,
            fill: Some([220, 60, 60, 255]),
            part_number: 0,
            unfilled: false,
        });
        let file = SymbolFile::from_symbol(sym);
        let mut editor = SymbolDocument::new(PathBuf::from("t.snxsym"), file);
        editor.gui.selected = Some(SymbolSelection::Graphic(0));
        editor.gui.graphic_fill_picker = Some(GraphicFillPicker {
            idx: 0,
            advanced: true,
        });

        apply_symbol_transform(&mut editor, SymbolEditorMsg::DeleteSelected);

        assert!(
            editor.primitive().graphics.is_empty(),
            "graphic should be deleted"
        );
        assert!(
            editor.gui.graphic_fill_picker.is_none(),
            "fill picker must close when its graphic is deleted"
        );
    }

    fn new_editor() -> SymbolDocument {
        SymbolDocument::new(
            PathBuf::from("t.snxsym"),
            SymbolFile::from_symbol(Symbol::empty("T")),
        )
    }

    /// #426 — no selection is a clean no-op: no dirty flag, no undo
    /// snapshot. Mirrors the footprint editor's
    /// `issue_146_align_to_grid_with_no_selection_stays_clean`.
    #[test]
    fn align_selected_to_grid_with_no_selection_stays_clean() {
        let mut editor = new_editor();
        editor.gui.selected = None;

        apply_symbol_transform(&mut editor, SymbolEditorMsg::AlignSelectedToGrid);

        assert!(
            !editor.is_dirty(),
            "no-op align must not dirty the document"
        );
        assert!(
            !editor.draft.history.can_undo(),
            "no-op align must not stack undo history"
        );
    }

    /// #426 — a real selection snaps onto the 1.27 mm symbol-canvas
    /// grid and dirties/snapshots exactly once (dispatch test, driving
    /// the message through the same `apply_symbol_transform` entry
    /// point the active bar uses).
    #[test]
    fn align_selected_to_grid_snaps_the_selected_pin_and_dirties_once() {
        let mut sym = Symbol::empty("T");
        let idx = crate::library::editor::symbol::state::add_pin(
            &mut sym,
            1.0,
            1.0,
            crate::library::editor::symbol::state::PartView::normal(1),
        );
        let mut editor =
            SymbolDocument::new(PathBuf::from("t.snxsym"), SymbolFile::from_symbol(sym));
        editor.gui.selected = Some(SymbolSelection::Pin(idx));
        let current = editor.snapshot();
        editor.draft.history.redo_steps_mut().push(current);

        apply_symbol_transform(&mut editor, SymbolEditorMsg::AlignSelectedToGrid);

        assert!(editor.is_dirty(), "a real align dirties the document");
        assert_eq!(
            editor.draft.history.undo_len(),
            1,
            "exactly one undo snapshot per real align (no double-push)"
        );
        assert!(
            !editor.draft.history.can_redo(),
            "a real align still clears the redo stack, same as every other mutation"
        );
        assert_eq!(
            editor.primitive().pins[idx].position,
            [1.27, 1.27],
            "pin lands on the 1.27 mm snap grid"
        );
    }

    /// #477 — `All` is alignable-shaped even on an empty symbol
    /// (Ctrl+A with nothing placed yet), but `align_selected_to_grid`
    /// snaps zero pins/graphics, so the handler must not leave a
    /// spurious undo snapshot or dirty flag behind — and, the actual
    /// bug, must not destroy the redo stack either. `push_undo` clears
    /// the redo stack unconditionally; the earlier fix popped the
    /// undo snapshot back off on a no-op but never restored
    /// the redo stack, so an ordinary no-op Align-To-Grid click (e.g.
    /// Ctrl+A on an empty symbol, or a selection already on-grid)
    /// silently wiped the user's redo history. Seed one redo entry up
    /// front and assert it survives the no-op.
    #[test]
    fn align_selected_to_grid_with_all_selection_on_empty_symbol_stays_clean() {
        let mut editor = new_editor();
        editor.gui.selected = Some(SymbolSelection::All);
        let current = editor.snapshot();
        editor.draft.history.redo_steps_mut().push(current);

        apply_symbol_transform(&mut editor, SymbolEditorMsg::AlignSelectedToGrid);

        assert!(
            !editor.is_dirty(),
            "no-op align on an empty symbol must not dirty the document"
        );
        assert!(
            !editor.draft.history.can_undo(),
            "no-op align on an empty symbol must not stack undo history"
        );
        assert_eq!(
            editor.draft.history.redo_len(),
            1,
            "no-op align must not clear the redo stack"
        );
    }

    /// #426 — `All` is alignable (unlike Delete, snapping never
    /// destroys data), so a full-symbol Align To Grid actually snaps
    /// every pin and graphic rather than silently no-op'ing.
    #[test]
    fn align_selected_to_grid_with_all_selection_snaps_every_pin() {
        let mut sym = Symbol::empty("T");
        crate::library::editor::symbol::state::add_pin(
            &mut sym,
            1.0,
            1.0,
            crate::library::editor::symbol::state::PartView::normal(1),
        );
        crate::library::editor::symbol::state::add_pin(
            &mut sym,
            2.5,
            2.5,
            crate::library::editor::symbol::state::PartView::normal(1),
        );
        let mut editor =
            SymbolDocument::new(PathBuf::from("t.snxsym"), SymbolFile::from_symbol(sym));
        editor.gui.selected = Some(SymbolSelection::All);

        apply_symbol_transform(&mut editor, SymbolEditorMsg::AlignSelectedToGrid);

        assert!(editor.is_dirty());
        assert_eq!(editor.primitive().pins[0].position, [1.27, 1.27]);
        assert_eq!(editor.primitive().pins[1].position, [2.54, 2.54]);
    }

    /// #477 — a selection that resolves to a real pin is
    /// "alignable-shaped", but when that pin already sits exactly on
    /// the 1.27 mm grid, snapping it moves nothing. `changed` must be
    /// delta-based (did a coordinate actually move), not existence-
    /// based (did the index resolve to a pin) — otherwise this no-op
    /// still pushes an undo snapshot and clears the redo stack, same
    /// bug as the empty-`All` case above just reached through a
    /// different selection shape. Seed one redo entry and assert
    /// neither stack moves.
    #[test]
    fn align_selected_to_grid_with_already_aligned_pin_stays_clean() {
        let mut sym = Symbol::empty("T");
        let idx = crate::library::editor::symbol::state::add_pin(
            &mut sym,
            1.27,
            1.27,
            crate::library::editor::symbol::state::PartView::normal(1),
        );
        let mut editor =
            SymbolDocument::new(PathBuf::from("t.snxsym"), SymbolFile::from_symbol(sym));
        editor.gui.selected = Some(SymbolSelection::Pin(idx));
        let current = editor.snapshot();
        editor.draft.history.redo_steps_mut().push(current);

        apply_symbol_transform(&mut editor, SymbolEditorMsg::AlignSelectedToGrid);

        assert!(
            !editor.is_dirty(),
            "aligning an already-on-grid pin must not dirty the document"
        );
        assert!(
            !editor.draft.history.can_undo(),
            "aligning an already-on-grid pin must not stack undo history"
        );
        assert_eq!(
            editor.draft.history.redo_len(),
            1,
            "no-op align of an already-aligned pin must not clear the redo stack"
        );
    }
}
