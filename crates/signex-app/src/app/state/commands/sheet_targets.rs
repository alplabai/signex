//! What the `ids` of a command name on a sheet (#2326).

use signex_engine::Engine;
use signex_i18n_ids::{Translatable, ids};
use signex_types::schematic::SelectedItem;
use uuid::Uuid;

use super::PlanRefusal;

/// The objects `targets` names on the sheet, in that order; a uuid that names
/// none refuses the whole command.
pub(super) fn sheet_items(
    engine: &Engine,
    targets: &[Uuid],
) -> Result<Vec<SelectedItem>, PlanRefusal> {
    (targets.iter())
        .map(|id| (engine.item_by_uuid(*id)).ok_or_else(|| unknown_on_sheet(*id)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(PlanRefusal::Named)
}

/// The refusal of a uuid that names nothing on the sheet.
pub(super) fn unknown_on_sheet(id: Uuid) -> Translatable {
    Translatable::new(ids::SHEET_TARGET_UNKNOWN).arg("id", id.to_string())
}
