//! What a person's selection on the sheet in view names, as the `document`
//! and `ids` of the command they ran (`command::translator`, #2326).

use std::path::PathBuf;

use signex_types::schematic::SelectedItem;

use crate::app::Signex;
use crate::app::command::OperandValue;
use crate::app::sheet_in_view::engine_in_view;
use crate::app::state::commands::sheet_targets::target_of;

/// The selected objects the sheet in view holds, in the order they were
/// selected.
pub(super) struct SheetSelection {
    pub(super) sheet: PathBuf,
    pub(super) items: Vec<SelectedItem>,
    /// The `ids` that names them.
    pub(super) ids: OperandValue,
}

/// The selection of the sheet in view; `None` when no sheet is in view or
/// nothing it holds is selected. An object the sheet no longer has is left
/// out: a command refuses a list naming one.
pub(super) fn sheet_selection(app: &Signex) -> Option<SheetSelection> {
    let sheet = app.sheet_in_view().map(std::path::Path::to_path_buf)?;
    let engine = engine_in_view(app)?;
    let (items, targets): (Vec<_>, Vec<_>) =
        (app.interaction_state.active_canvas().selected.iter())
            .filter_map(|item| Some((*item, target_of(engine, item)?)))
            .unzip();
    let ids = OperandValue::of_sheet_targets(targets);
    (!items.is_empty()).then_some(SheetSelection { sheet, items, ids })
}
