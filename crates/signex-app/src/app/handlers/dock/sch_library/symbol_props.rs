//! The symbol editor's Properties panel messages (mockup rows 122 and 123):
//! its tab, the Pins tab filter and part chip and the illustration hover
//! change only the panel state; `‹ Pins`, `+ Pin`, the Parts stepper and the
//! Body choice act on the editor through the same paths as the canvas
//! toolbar. `Edit pins in table…` opens the Pin table tab (mockup row
//! 122b), whose `+ Pin`, Delete selected, Apply to selected and Apply paste
//! each change the symbol as one undo step.

use std::collections::BTreeSet;
use std::path::Path;

use super::*;
use crate::library::editor::symbol::{
    PartStep, PinTableMsg, PinTableUi, SymbolPropsMsg, add_table_pin, apply_bulk, apply_paste,
    drop_pin_selection, parse_mm, remove_pins,
};
use crate::library::messages::{SymbolEditorMsg, SymbolToolMsg};

/// Whether a typed pin length can be stored, by the Properties field's rule.
fn pin_length_ok(value: f64) -> bool {
    crate::panels::NumericFieldKey::PinLength(0).accepts(value)
}

impl Signex {
    pub(super) fn handle_symbol_props(&mut self, msg: &SymbolPropsMsg) -> Task<Message> {
        handle_symbol_props(self, msg)
    }

    /// A Pin table edit of the symbol at `path`. A delete or a paste drops
    /// the editor's pin selection, whose indices may name other pins now.
    fn pin_table_edited(&mut self, path: &Path, msg: &PinTableMsg) {
        pin_table_edited(self, path, msg)
    }

    /// The bulk length to write: `None` when the field is empty, or when it
    /// is not a length a pin can have, which Messages reports.
    fn bulk_length(&self, table: &PinTableUi) -> Option<f64> {
        bulk_length(self, table)
    }

    /// The ticked rows of `path`'s Pin table that it lists now, after the
    /// filter and the issues-only view; none while the panel context shows
    /// another symbol.
    fn pin_table_acted_rows(&self, path: &Path, table: &PinTableUi) -> BTreeSet<usize> {
        pin_table_acted_rows(self, path, table)
    }

    fn with_pin_table(&mut self, path: &Path, change: impl FnOnce(&mut PinTableUi)) {
        with_pin_table(self, path, change)
    }

    /// Clear the active symbol editor's selection, so Properties shows the
    /// symbol again.
    fn sym_editor_clear_selection(&mut self) {
        sym_editor_clear_selection(self)
    }
}

fn handle_symbol_props(app: &mut Signex, msg: &SymbolPropsMsg) -> Task<Message> {
    // A Pin table tab speaks for its symbol.
    let Some(path) = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .and_then(|t| t.symbol_document())
        .cloned()
    else {
        return Task::none();
    };
    let panel_only = app
        .library
        .symbol_props
        .entry(path.clone())
        .or_default()
        .apply(msg);
    if panel_only {
        app.refresh_panel_ctx();
        return Task::none();
    }
    let editor_msg = match msg {
        SymbolPropsMsg::PinsBackPressed => {
            app.sym_editor_clear_selection();
            return Task::none();
        }
        SymbolPropsMsg::EditPinsInTablePressed => {
            app.open_pin_table_tab(path);
            return Task::none();
        }
        SymbolPropsMsg::PinTable(table_msg) => {
            app.pin_table_edited(&path, table_msg);
            return Task::none();
        }
        SymbolPropsMsg::AddPinPressed => SymbolEditorMsg::SetTool(SymbolToolMsg::AddPin),
        SymbolPropsMsg::PartStepPressed(step) => match step {
            PartStep::Previous => SymbolEditorMsg::PrevPart,
            PartStep::Next => SymbolEditorMsg::NextPart,
            PartStep::Added => SymbolEditorMsg::NewPart,
            PartStep::Removed => SymbolEditorMsg::RemovePart,
        },
        SymbolPropsMsg::BodyPicked(body) => SymbolEditorMsg::BodyStyleSelected(*body),
        SymbolPropsMsg::BodyScopePicked(scope) => {
            let Some(editor) = app.document_state.symbol_editors.get(&path) else {
                return Task::none();
            };
            SymbolEditorMsg::SelectionBodyAssigned(scope.tag(editor.view()))
        }
        SymbolPropsMsg::TabPicked(_)
        | SymbolPropsMsg::PinFilterChanged(_)
        | SymbolPropsMsg::PartChipPicked(_)
        | SymbolPropsMsg::IllustrationHovered(_) => return Task::none(),
    };
    // The library dispatcher, not `update`: no re-entry into the root
    // loop, and the editor's edit guards still apply.
    app.dispatch_library_message(
        crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
            path,
            msg: crate::library::messages::PrimitiveEdit::Symbol(editor_msg),
        },
    )
}

fn pin_table_edited(app: &mut Signex, path: &Path, msg: &PinTableMsg) {
    let table = app
        .library
        .symbol_props
        .get(path)
        .map(|props| props.table.clone())
        .unwrap_or_default();
    match msg {
        PinTableMsg::AddPinPressed => {
            app.sym_editor_record_edit(None, |editor| {
                let view = editor.view();
                add_table_pin(editor.primitive_mut(), view);
                true
            });
        }
        PinTableMsg::DeleteSelectedPressed => {
            let rows = app.pin_table_acted_rows(path, &table);
            let mut deleted = false;
            app.sym_editor_record_edit(None, |editor| {
                deleted = remove_pins(editor.primitive_mut(), &rows);
                if deleted {
                    drop_pin_selection(&mut editor.gui.selected);
                }
                deleted
            });
            if deleted {
                app.with_pin_table(path, |ui| ui.forget_removed(&rows));
            }
        }
        // A length typed with a comma refuses the whole apply and keeps
        // the bulk fields as typed, so only the comma needs changing
        // (#2182).
        PinTableMsg::BulkApplied if signex_types::measure::is_comma_decimal(&table.bulk.length) => {
            crate::diagnostics::log_worded_warning(
                signex_i18n::t!(
                    app.ui_state.i18n,
                    signex_i18n::ids::EDITORS_PIN_TABLE_LENGTH_COMMA
                )
                .into_string(),
            );
        }
        PinTableMsg::BulkApplied => {
            let rows = app.pin_table_acted_rows(path, &table);
            let length = app.bulk_length(&table);
            app.sym_editor_record_edit(None, |editor| {
                apply_bulk(editor.primitive_mut(), &rows, &table.bulk, length)
            });
            app.with_pin_table(path, |ui| ui.bulk = Default::default());
        }
        PinTableMsg::PasteApplied => {
            let Some(paste) = &table.paste else {
                return;
            };
            let (rows, mode) = (paste.rows(), paste.mode);
            app.sym_editor_record_edit(None, |editor| {
                let view = editor.view();
                let pasted = apply_paste(editor.primitive_mut(), &rows, mode, view, pin_length_ok);
                if pasted {
                    drop_pin_selection(&mut editor.gui.selected);
                }
                pasted
            });
            app.with_pin_table(path, |ui| {
                ui.paste = None;
                ui.checked.clear();
            });
            // One line for the whole paste: the lengths a comma kept
            // out (#2182).
            let left_out = paste.comma_lengths();
            if left_out > 0 {
                crate::diagnostics::log_worded_warning(
                    signex_i18n::t!(
                        app.ui_state.i18n,
                        signex_i18n::ids::EDITORS_PIN_TABLE_PASTE_LENGTHS_COMMA,
                        "count" => left_out
                    )
                    .into_string(),
                );
            }
        }
        // Tab state, which `PinTableUi::apply` already took.
        PinTableMsg::FilterChanged(_)
        | PinTableMsg::IssuesOnlyToggled
        | PinTableMsg::RowChecked(..)
        | PinTableMsg::AllChecked(..)
        | PinTableMsg::BulkElectricalPicked(_)
        | PinTableMsg::BulkPartChanged(_)
        | PinTableMsg::BulkLengthChanged(_)
        | PinTableMsg::BulkOrientationPicked(_)
        | PinTableMsg::BulkHiddenPicked(_)
        | PinTableMsg::PasteToggled
        | PinTableMsg::PasteEdited(_)
        | PinTableMsg::PasteColumnMapped(..)
        | PinTableMsg::PasteModePicked(_)
        | PinTableMsg::PasteCancelled => {}
    }
    let pins = app
        .document_state
        .symbol_editors
        .get(path)
        .map_or(0, |editor| editor.primitive().pins.len());
    app.with_pin_table(path, |ui| ui.keep_checks_below(pins));
    app.refresh_panel_ctx();
}

fn bulk_length(app: &Signex, table: &PinTableUi) -> Option<f64> {
    let typed = table.bulk.length.trim();
    if typed.is_empty() {
        return None;
    }
    let length = parse_mm(typed).filter(|v| pin_length_ok(*v));
    if length.is_none() {
        crate::diagnostics::log_warning(
            signex_i18n::t!(
                app.ui_state.i18n,
                signex_i18n::ids::EDITORS_PIN_TABLE_LENGTH_REFUSED,
                "value" => typed
            )
            .into_string(),
        );
    }
    length
}

fn pin_table_acted_rows(app: &Signex, path: &Path, table: &PinTableUi) -> BTreeSet<usize> {
    app.document_view
        .panel_ctx
        .symbol_editor
        .as_ref()
        .filter(|sym| sym.path == path)
        .map(|sym| crate::panels::pin_table_acted_rows(sym, table, &app.ui_state.i18n))
        .unwrap_or_default()
}

fn with_pin_table(app: &mut Signex, path: &Path, change: impl FnOnce(&mut PinTableUi)) {
    if let Some(props) = app.library.symbol_props.get_mut(path) {
        change(&mut props.table);
    }
}

fn sym_editor_clear_selection(app: &mut Signex) {
    let Some(editor) = app.active_symbol_editor_mut() else {
        return;
    };
    if editor.gui.selected.take().is_some() {
        editor.gui.graphic_fill_picker = None;
        editor.gui.local_color_picker = None;
        editor.gui.canvas_cache.clear();
    }
    app.refresh_panel_ctx();
}
