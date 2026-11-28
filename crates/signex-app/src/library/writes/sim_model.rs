//! The SPICE model a Component Preview's Save writes with its row (#3259).
//!
//! The model is saved into the library it lives in (`sim_ref.library_id`),
//! like a symbol or footprint save, before the row is written: a row never
//! lands pointing at a model that was not stored. A model that cannot be
//! written refuses the row save, the way a datasheet PDF that cannot be
//! stored does.

use std::sync::Arc;

use signex_library::{
    ComponentRow, LibraryAdapter, LibraryError, RowId, SimModel, WorkflowMode, patch_bump,
};

use super::{OwnRevisions, Turn};

/// An edited model to save before its row.
pub struct ModelWrite {
    pub sim: SimModel,
    /// The library the model lives in, with its write turn, when that is
    /// not the row's library. `None` writes through the row's adapter.
    pub library: Option<(Arc<dyn LibraryAdapter>, Turn)>,
}

/// Save `model` before the row `row_id` of `table` (read through
/// `row_adapter`) that points at it, and return the version it was saved
/// at. Under the Personal workflow an edit of a stored model gets a patch
/// bump, as a symbol or footprint save does. The model's library cascades
/// that version onto its rows; a move of this row by that cascade is
/// recorded so the row's own write is rebased onto it instead of refused as
/// stale (#1840).
pub(super) fn store_before_row(
    row_adapter: &dyn LibraryAdapter,
    own: &OwnRevisions,
    table: &str,
    row_id: RowId,
    model: ModelWrite,
    message: &str,
) -> Result<String, LibraryError> {
    let ModelWrite { mut sim, library } = model;
    let target: &dyn LibraryAdapter = match &library {
        Some((adapter, turn)) => {
            turn.wait();
            adapter.as_ref()
        }
        None => row_adapter,
    };
    if target.manifest().workflow.mode == WorkflowMode::Personal
        && let Ok(stored) = target.get_sim(sim.uuid)
    {
        sim.version = patch_bump(&stored.version);
    }
    let version = sim.version.clone();
    let name = sim.name.clone();
    let before = row_adapter.read_row(table, row_id).ok();
    target.save_sim(sim, message).map_err(|e| {
        LibraryError::Backend(format!(
            "the SPICE model \"{name}\" could not be saved in library {}, so the component was \
             not saved either ({e})",
            target.manifest().library.name
        ))
    })?;
    if let Some(before) = before
        && let Ok(after) = row_adapter.read_row(table, row_id)
        && after.server_revision != before.server_revision
        && crate::library::preview_rebase::only_cascade_fields_differ(&before, &after)
    {
        own.record_cascade(row_id, before.server_revision, after.server_revision);
    }
    Ok(version)
}

/// Refuse a row that newly points at a model of this library the library
/// does not hold (a restored recovery copy carries the row, not its model).
/// A reference the stored row already had is left to the user. Limit: a
/// reference into another library is not checked, since the write holds
/// only the row's adapter.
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
    match adapter.get_sim(sim_ref.uuid) {
        Ok(_) => Ok(()),
        Err(LibraryError::NotFound(_)) => Err(LibraryError::Backend(format!(
            "the component points at a SPICE model ({}) the library does not hold, so it was \
             not saved; turn its SPICE model off and on again to start a new one",
            sim_ref.uuid
        ))),
        Err(e) => Err(LibraryError::Backend(format!(
            "the SPICE model ({}) the component points at could not be read, so the component \
             was not saved ({e})",
            sim_ref.uuid
        ))),
    }
}
