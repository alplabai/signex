//! The drawing order of a sheet's selection: of its drawings among
//! themselves (#1583), and of each object within its own kind.

use super::super::*;
use super::editing_commands::run_one_edit;
use super::selection_targets::sheet_selection;
use crate::app::command::{OperandValue, RunShown, translator};
use signex_engine::{Command, DrawingArrange, ReorderDirection};
use signex_types::schematic::SelectedKind;

/// Run `command`, which moves objects per `direction`, on the selection of
/// the sheet in view, one undo step.
pub(super) fn order_selection(
    app: &mut Signex,
    command: &str,
    direction: ReorderDirection,
) -> Task<Message> {
    let Some(selection) = sheet_selection(app) else {
        return Task::none();
    };
    let Some(ids) = selection.ids() else {
        let items = selection.items;
        let reorder = Command::ReorderObjects { items, direction };
        run_one_edit(app, RunShown::ONE_EDIT_OVERLAY_KEPT, reorder);
        return Task::none();
    };
    let operands = vec![("ids", OperandValue::Targets(ids))];
    translator::run(app, command, &selection.sheet, operands).1
}

/// The catalog command of each order step.
fn arrange_command(arrange: DrawingArrange) -> &'static str {
    match arrange {
        DrawingArrange::Forward => "bring_drawings_forward",
        DrawingArrange::ToFront => "bring_drawings_to_front",
        DrawingArrange::Backward => "send_drawings_backward",
        DrawingArrange::ToBack => "send_drawings_to_back",
    }
}

impl Signex {
    /// Reorder the selected drawings per `arrange`, as one undo step: the
    /// sheet in view and the drawings of its selection run the command's
    /// operand handler (`command::translator`). Symbols, wires and the rest
    /// of a mixed selection are ignored.
    pub(crate) fn handle_drawings_arrange_requested(
        &mut self,
        arrange: DrawingArrange,
    ) -> Task<Message> {
        handle_drawings_arrange_requested(self, arrange)
    }

    /// The uuids of the drawings in the active canvas selection.
    pub(crate) fn selected_drawing_ids(&self) -> Vec<uuid::Uuid> {
        selected_drawing_ids(self)
    }
}

fn handle_drawings_arrange_requested(app: &mut Signex, arrange: DrawingArrange) -> Task<Message> {
    let ids = app.selected_drawing_ids();
    if ids.is_empty() || !app.has_active_schematic() {
        return Task::none();
    }
    let (Some(path), Some(engine)) = (
        app.document_state.active_path.clone(),
        app.document_state.active_engine(),
    ) else {
        return Task::none();
    };
    // Only drawings the sheet holds: the engine skipped any other, the
    // handler refuses a list naming one.
    let drawings = &engine.document().drawings;
    let ids: Vec<uuid::Uuid> = (ids.into_iter())
        .filter(|id| drawings.iter().any(|d| d.uuid() == *id))
        .collect();
    if ids.is_empty() {
        return Task::none();
    }
    let operands = vec![("ids", OperandValue::Targets(ids))];
    translator::run(app, arrange_command(arrange), &path, operands).1
}

fn selected_drawing_ids(app: &Signex) -> Vec<uuid::Uuid> {
    app.interaction_state
        .active_canvas()
        .selected
        .iter()
        .filter(|item| item.kind == SelectedKind::Drawing)
        .map(|item| item.uuid)
        .collect()
}
