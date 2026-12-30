//! What a person's selection on the sheet in view names, as the `document`
//! and `ids` of the command they ran (`command::translator`, #2326).

use std::path::PathBuf;

use signex_types::schematic::{SelectedItem, SelectedKind};
use uuid::Uuid;

use crate::app::Signex;

/// The selected objects the sheet in view holds, in the order they were
/// selected.
pub(super) struct SheetSelection {
    pub(super) sheet: PathBuf,
    pub(super) items: Vec<SelectedItem>,
}

impl SheetSelection {
    /// The uuids that name the objects; `None` when a text of a part is among
    /// them, which carries its part's uuid and so has no name of its own.
    pub(super) fn ids(&self) -> Option<Vec<Uuid>> {
        (self.items.iter())
            .map(|item| (!is_part_text(item.kind)).then_some(item.uuid))
            .collect()
    }
}

fn is_part_text(kind: SelectedKind) -> bool {
    matches!(
        kind,
        SelectedKind::SymbolRefField
            | SelectedKind::SymbolValField
            | SelectedKind::SymbolParamField
    )
}

/// The selection of the sheet in view; `None` when no sheet is in view or
/// nothing it holds is selected. An object the sheet no longer has is left
/// out: a command refuses a list naming one.
pub(super) fn sheet_selection(app: &Signex) -> Option<SheetSelection> {
    let sheet = app.document_state.active_path.clone()?;
    let engine = app.document_state.active_engine()?;
    let items: Vec<SelectedItem> = (app.interaction_state.active_canvas().selected.iter())
        .filter(|item| {
            is_part_text(item.kind) || engine.item_by_uuid(item.uuid).as_ref() == Some(*item)
        })
        .copied()
        .collect();
    (!items.is_empty()).then_some(SheetSelection { sheet, items })
}
