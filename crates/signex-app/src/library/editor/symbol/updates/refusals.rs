//! Edits the symbol editor refuses (#3129): any change to a file that opened
//! repaired, until a save writes the repair, and pin text a save could not
//! store. The panel edits call the same two refusals as the canvas ones.

use std::collections::HashMap;

use signex_i18n::{Arg, I18n, Localized, Translatable, ids, t};
use signex_library::UnstorablePinText;

use super::SymEditor;
use crate::library::messages::SymbolEditorMsg;

/// Run `apply` on a read-only draft and take back whatever it changed in the
/// document; camera, tool and selection messages still act.
pub(super) fn apply_read_only(
    editor: &mut SymEditor,
    msg: SymbolEditorMsg,
    apply: fn(&mut SymEditor, SymbolEditorMsg),
) {
    // Pan, zoom and the cursor readout arrive on every pointer move: copy
    // the draft only for a message that can change the document.
    if !can_change_document(&msg) {
        apply(editor, msg);
        return;
    }
    let before = editor.draft.clone();
    apply(editor, msg);
    if editor.draft.file != before.file {
        editor.draft = before;
        // The edit may have selected what it added.
        editor.gui.selected = None;
        editor.gui.canvas_cache.clear();
        refuse_read_only(editor);
    }
}

/// Whether applying `msg` can change the symbol file. The messages that
/// cannot only move the view, select, or open and close menus; a message
/// carrying another one (`then`, a menu action) hands it back to
/// [`super::apply_symbol_primitive_edit`], which checks it on its own.
/// No wildcard: a new message is a compile error until it is placed here.
pub(super) fn can_change_document(msg: &SymbolEditorMsg) -> bool {
    use SymbolEditorMsg as M;
    match msg {
        M::Pan { .. }
        | M::Zoom { .. }
        | M::ZoomFactor { .. }
        | M::Fit
        | M::ViewportMeasured { .. }
        | M::CursorAt { .. }
        | M::SetSheetColor(_)
        | M::ToggleGrid
        | M::CycleUnit
        | M::Select(_)
        | M::Deselect
        | M::ShowContextMenu { .. }
        | M::CloseContextMenu
        | M::ContextMenuOpenSubmenu(_)
        | M::ContextMenuAction(_)
        | M::ToggleActiveBarMenu(_)
        | M::CloseActiveBarMenu
        | M::SnapTargetToggled(_)
        | M::ToggleSelectionFilter(_)
        | M::AllFiltersPicked
        | M::NoFiltersPicked
        | M::PolygonClick { .. }
        | M::PolygonCancel
        | M::ArcSweepRejected
        // Opening Move Selection By changes nothing; its Apply does.
        | M::MoveByOpen => false,
        // SetTool and PinTypePicked can commit a half-drawn polygon.
        M::SetTool(_)
        | M::PinTypePicked(_)
        | M::AddPin { .. }
        | M::AddRectangle { .. }
        | M::AddLine { .. }
        | M::AddCircle { .. }
        | M::AddArc { .. }
        | M::AddPie { .. }
        | M::AddEllipticalArc { .. }
        | M::AddRoundRectangle { .. }
        | M::BezierClick { .. }
        | M::AddText { .. }
        | M::PolygonCommit
        | M::JoinSelectionIntoPolygon
        | M::MoveSelected { .. }
        | M::MoveAll { .. }
        | M::MoveGraphicHandle { .. }
        | M::RotateSelected { .. }
        | M::DeleteSelected
        | M::AlignSelectedToGrid
        | M::AlignSelected(_)
        | M::SetPinNumber { .. }
        | M::SetPinName { .. }
        | M::PrevPart
        | M::NextPart
        | M::NewPart
        | M::RemovePart
        | M::BodyStyleSelected(_)
        | M::SelectionBodyAssigned(_)
        | M::Undo
        | M::Redo
        | M::DragCommit
        | M::FlipSelected
        | M::MoveBy(_) => true,
    }
}

/// Say in the status line why the edit was not applied. The status line
/// words it in the app's language when it is drawn.
pub(crate) fn refuse_read_only(editor: &mut SymEditor) {
    editor.gui.read_only_refused = true;
}

/// The pin text the change from `before` to `after` brought in that a save
/// would refuse; text `before` already held is not counted again. Held text
/// is matched by (column, text) as a multiset over all pins, so removing,
/// inserting or reordering pins does not turn held text into new text, and a
/// copy of held bad text onto another pin still does.
pub(crate) fn new_unstorable_pin_text(
    before: &signex_library::Symbol,
    after: &signex_library::Symbol,
) -> Option<UnstorablePinText> {
    let mut held: HashMap<(&str, &str), usize> = HashMap::new();
    for cell in before.pins.iter().flat_map(pin_text_cells) {
        *held.entry(cell).or_default() += 1;
    }
    after.pins.iter().enumerate().find_map(|(pin_index, pin)| {
        pin_text_cells(pin).find_map(|(column, text)| {
            if let Some(count) = held.get_mut(&(column, text))
                && *count > 0
            {
                *count -= 1;
                return None;
            }
            signex_library::toml_literal::first_unstorable_in_cell(text).map(|character| {
                UnstorablePinText {
                    pin_index,
                    column,
                    character,
                }
            })
        })
    })
}

/// The free-text cells of a pin, with the column names the file uses.
fn pin_text_cells(pin: &signex_library::SymbolPin) -> impl Iterator<Item = (&'static str, &str)> {
    [
        ("number", pin.number.as_str()),
        ("name", pin.name.as_str()),
        ("description", pin.description.as_str()),
    ]
    .into_iter()
    .chain(pin.function.iter().map(|f| ("function", f.as_str())))
}

/// Keep the refusal for the Properties panel and the status line.
pub(crate) fn refuse_pin_text(editor: &mut SymEditor, refusal: UnstorablePinText) {
    // The status line and the Properties panel word it in the app's
    // language when they are drawn.
    editor.gui.pin_text_refusal = Some(refusal);
}

/// "The name of pin 7 cannot hold the control character U+000D; …".
pub(crate) fn pin_text_refused(refusal: &UnstorablePinText, pin: &str, i18n: &I18n) -> Localized {
    t!(
        i18n,
        ids::EDITORS_SYMBOL_PIN_TEXT_REFUSED,
        "column" => pin_column_label(refusal.column),
        "pin" => pin,
        "character" => signex_library::toml_literal::code_point(refusal.character)
    )
}

/// The pin field a refusal names, in the app's language. `column` is the
/// pin table column as the file names it; a column other than the four text
/// cells is never refused and stays as the file names it.
pub(super) fn pin_column_label(column: &str) -> Arg {
    let id = match column {
        "number" => ids::EDITORS_SYMBOL_PIN_COLUMN_NUMBER,
        "name" => ids::EDITORS_SYMBOL_PIN_COLUMN_NAME,
        "description" => ids::EDITORS_SYMBOL_PIN_COLUMN_DESCRIPTION,
        "function" => ids::EDITORS_SYMBOL_PIN_COLUMN_FUNCTION,
        other => return Arg::from(other),
    };
    Arg::from(Translatable::new(id))
}
