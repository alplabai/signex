//! The runs of the plans that edit an open symbol or footprint in its draft
//! (`CommandPlan::Symbol`, `CommandPlan::Footprint`): the editor's own
//! mutators record the one undo step, and the editor's window state (the
//! canvas, the selection, the Pin table's ticks, Properties) follows the
//! edit as it follows the editor's own.

use std::path::Path;

use iced::Task;
use serde_json::{Value, json};
use signex_i18n_ids::{Translatable, ids};

use super::footprint_pad_operands::send;
use crate::app::state::commands::{
    FootprintEdit, FootprintPlan, PinsEdit, PlanRefusal, SymbolEdit, SymbolPlan, pad_centres,
    pads_answer,
};
use crate::app::{Message, Signex};
use crate::library::editor::symbol::{drop_pin_selection, place_graphic};
use crate::library::messages::FootprintEditorMsg;

/// Run an edit of a symbol file.
pub(super) fn run_symbol(app: &mut Signex, plan: SymbolPlan) -> Result<Value, PlanRefusal> {
    let SymbolPlan {
        symbol,
        edit,
        answer,
    } = plan;
    match edit {
        SymbolEdit::Graphic(graphic) => {
            let editor = (app.document_state.symbol_editors.get_mut(&symbol)).ok_or_else(|| {
                PlanRefusal::Named(Translatable::new(ids::EDITORS_SYMBOL_NOT_OPEN))
            })?;
            place_graphic(editor, *graphic);
            // The Properties panel reads the editor's graphics, as after a click.
            app.refresh_panel_ctx();
        }
        SymbolEdit::Pins(edit) => {
            // Asked also when nothing is written, as a dry run says it too.
            if let Some(refusal) = app.editor_edit_refusal(&symbol) {
                return Err(PlanRefusal::Text(refusal));
            }
            if let Some(edit) = edit {
                write_pins(app, &symbol, *edit);
            }
        }
    }
    Ok(answer)
}

/// Write the edited symbol over the file's symbol as one undo step, then keep
/// the Pin table's ticks and the editor's selection on the pins they named,
/// as the tab's own Delete selected and Apply paste do.
fn write_pins(app: &mut Signex, path: &Path, edit: PinsEdit) {
    let PinsEdit {
        index,
        symbol,
        pasted,
        removed,
    } = edit;
    let Some(editor) = app.document_state.symbol_editors.get_mut(path) else {
        return;
    };
    let shown = index
        == editor
            .draft
            .active_idx
            .min(editor.draft.file.symbols.len().saturating_sub(1));
    let moves_pins = pasted || !removed.is_empty();
    editor.record_edit(None, |editor| {
        editor.draft.file.symbols[index] = symbol;
        if shown && moves_pins {
            drop_pin_selection(&mut editor.gui.selected);
        }
        editor.mark_dirty();
        editor.gui.canvas_cache.clear();
        true
    });
    let pins = editor.primitive().pins.len();
    app.document_state.mark_document_dirty(path);
    if shown && let Some(props) = app.library.symbol_props.get_mut(path) {
        if pasted {
            props.table.checked.clear();
        } else {
            props.table.forget_removed(&removed);
        }
        props.table.keep_checks_below(pins);
    }
    app.refresh_panel_ctx();
}

/// Run an edit of a footprint's pads: the footprint editor gets the one
/// message the dialog's button sends (`pad_moves`), so it is one undo step of
/// that footprint, and what the message starts is returned.
pub(super) fn run_footprint(app: &mut Signex, plan: FootprintPlan) -> (Value, Task<Message>) {
    let FootprintPlan {
        footprint,
        pads,
        edit,
    } = plan;
    let before = pad_centres(&app.document_state, &footprint, &pads);
    let (msg, skipped) = match edit {
        FootprintEdit::Move { dx, dy } => {
            let pads = pads.clone();
            (FootprintEditorMsg::PadsMoveRequested { pads, dx, dy }, None)
        }
        FootprintEdit::Align {
            horizontal,
            vertical,
            skipped,
        } => (
            FootprintEditorMsg::PadsAlignRequested {
                pads: pads.clone(),
                horizontal,
                vertical,
            },
            Some(skipped),
        ),
    };
    let task = send(app, &footprint, msg);
    let mut answer = pads_answer(&app.document_state, &footprint, &pads, &before);
    if let Some(skipped) = skipped {
        answer["skipped"] = json!(skipped);
    }
    (answer, task)
}
