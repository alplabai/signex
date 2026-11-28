//! The SPICE model a Component Preview's Save writes with its row (#3259).
//!
//! The model is written before the row, in the same write turn, so a row
//! never lands pointing at a model the library does not hold. A model that
//! cannot be written refuses the row save, the way a datasheet PDF that
//! cannot be stored does.

use signex_library::{ComponentRow, LibraryAdapter, LibraryError, RowId, SimModel};

use super::OwnRevisions;

/// Write `sim` before the row `row_id` of `table` that points at it. The
/// model save cascades its version onto the rows bound to it; a move of
/// this row by that cascade is recorded so the row's own write that
/// follows is rebased onto it instead of refused as stale (#1840).
pub(super) fn store_before_row(
    adapter: &dyn LibraryAdapter,
    own: &OwnRevisions,
    table: &str,
    row_id: RowId,
    sim: SimModel,
    message: &str,
) -> Result<(), LibraryError> {
    let before = adapter.read_row(table, row_id).ok();
    let name = sim.name.clone();
    adapter.save_sim(sim, message).map_err(|e| {
        LibraryError::Backend(format!(
            "the SPICE model \"{name}\" could not be saved, so the component was not saved \
             either ({e})"
        ))
    })?;
    let Some(before) = before else {
        return Ok(());
    };
    if let Ok(after) = adapter.read_row(table, row_id)
        && after.server_revision != before.server_revision
        && crate::library::preview_rebase::only_cascade_fields_differ(&before, &after)
    {
        own.record_cascade(row_id, before.server_revision, after.server_revision);
    }
    Ok(())
}

/// Refuse a row that newly points at a model of this library the library
/// does not hold (a restored recovery copy carries the row, not its model).
/// A reference the stored row already had is left to the user.
pub(super) fn refuse_missing_model(
    adapter: &dyn LibraryAdapter,
    stored: Option<&ComponentRow>,
    to_write: &ComponentRow,
) -> Result<(), LibraryError> {
    let Some(sim_ref) = to_write.sim_ref else {
        return Ok(());
    };
    let unchanged = stored.is_some_and(|row| row.sim_ref == Some(sim_ref));
    if unchanged || sim_ref.library_id != adapter.manifest().library.library_id {
        return Ok(());
    }
    adapter.get_sim(sim_ref.uuid).map(drop).map_err(|e| {
        LibraryError::Backend(format!(
            "the component points at a SPICE model ({}) the library does not hold, so it was \
             not saved; turn its SPICE model off and on again to start a new one ({e})",
            sim_ref.uuid
        ))
    })
}
