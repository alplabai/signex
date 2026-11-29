//! The SPICE model a Component Preview's Save writes with its row (#3259).
//!
//! The model is saved into the library it lives in (`sim_ref.library_id`),
//! like a symbol or footprint save, before the row is written: a row never
//! lands pointing at a model that was not stored. A model that cannot be
//! written, or that changed in the library since the editor read it,
//! refuses the row save, the way a datasheet PDF that cannot be stored or a
//! stale row does.

use std::sync::Arc;

use signex_library::{
    ComponentRow, LibraryAdapter, LibraryError, PrimitiveRef, RowId, SimModel, WorkflowMode,
    patch_bump,
};

use super::{OwnRevisions, Turn};

/// An edited model to save before its row.
pub struct ModelWrite {
    pub sim: SimModel,
    /// The model as the editor read it; `None` for a model made there.
    pub base: Option<SimModel>,
    /// The library the model lives in, with its write turn, when that is
    /// not the row's library. `None` writes through the row's adapter.
    pub library: Option<(Arc<dyn LibraryAdapter>, Turn)>,
}

/// Save `model` before the row (written through `row_adapter`, whose write
/// ledger is `own`) that points at it, and return the version it was saved
/// at. Under the Personal workflow an edit of a stored model gets a patch
/// bump, as a symbol or footprint save does. The model's library cascades
/// that version onto its rows; every row it moves is recorded in that
/// library's ledger, so an open edit of it is rebased instead of refused as
/// stale (#1840). `saver` is the row being saved with the revision its copy
/// was read at.
pub(super) fn store_before_row(
    row_adapter: &dyn LibraryAdapter,
    own: &OwnRevisions,
    model: ModelWrite,
    saver: (RowId, Option<u64>),
    message: &str,
) -> Result<String, LibraryError> {
    let ModelWrite {
        mut sim,
        base,
        library,
    } = model;
    let (target, target_own): (&dyn LibraryAdapter, &OwnRevisions) = match &library {
        Some((adapter, turn)) => {
            turn.wait();
            (adapter.as_ref(), turn.own_revisions())
        }
        None => (row_adapter, own),
    };
    let stored = match stored_matching_base(target, &sim, base.as_ref())? {
        // This model was written by an earlier attempt of this save whose
        // row write failed: nothing to write again, the row pins it.
        Stored::AlreadySaved(version) => return Ok(version),
        Stored::New => None,
        Stored::AsRead(stored) => Some(stored),
    };
    if let Some(stored) = stored
        && target.manifest().workflow.mode == WorkflowMode::Personal
    {
        sim.version = patch_bump(&stored.version);
    }
    let version = sim.version.clone();
    let name = sim.name.clone();
    let model_ref = PrimitiveRef::new(target.manifest().library.library_id, sim.uuid);
    let bound = rows_bound_to(target, model_ref);
    target.save_sim(sim, message).map_err(|e| {
        LibraryError::Backend(format!(
            "the SPICE model \"{name}\" could not be saved in library {}, so the component was \
             not saved either ({e})",
            target.manifest().library.name
        ))
    })?;
    // The saver's own row lives in the target only when no other library was
    // named.
    let saver = library.is_none().then_some(saver);
    record_cascade_steps(target, target_own, &bound, saver);
    Ok(version)
}

/// What the library holds of the model about to be written.
enum Stored {
    /// Not stored yet: a model made in the editor.
    New,
    /// Still the model the editor read.
    AsRead(SimModel),
    /// Already holds exactly what is being written (an earlier attempt of
    /// this save): its stored version.
    AlreadySaved(String),
}

/// What the library holds of `sim`, checked against `base`, the model as
/// the editor read it. A stored model that is neither the one read nor the
/// one being written refuses the write, so one editor's stale copy never
/// overwrites another's saved model.
fn stored_matching_base(
    target: &dyn LibraryAdapter,
    sim: &SimModel,
    base: Option<&SimModel>,
) -> Result<Stored, LibraryError> {
    match (target.get_sim(sim.uuid), base) {
        (Ok(stored), _) if same_edit(&stored, sim) => Ok(Stored::AlreadySaved(stored.version)),
        (Ok(stored), Some(base)) if same_content(&stored, base) => Ok(Stored::AsRead(stored)),
        (Err(LibraryError::NotFound(_)), None) => Ok(Stored::New),
        (Ok(_), _) | (Err(LibraryError::NotFound(_)), Some(_)) => {
            Err(LibraryError::PrimitiveChanged {
                subject: format!("the SPICE model \"{}\"", sim.name),
                current_revision: 0,
            })
        }
        (Err(e), _) => Err(LibraryError::Backend(format!(
            "the SPICE model \"{}\" could not be read before saving it, so the component was \
             not saved ({e})",
            sim.name
        ))),
    }
}

/// The content an edit can change; the timestamps are left out.
fn same_content(a: &SimModel, b: &SimModel) -> bool {
    same_edit(a, b) && a.version == b.version
}

/// [`same_content`] without the version, which the save itself bumps.
fn same_edit(a: &SimModel, b: &SimModel) -> bool {
    a.name == b.name
        && a.kind == b.kind
        && a.body == b.body
        && a.default_node_map == b.default_node_map
        && a.released == b.released
}

/// Every row of `adapter` bound to `model`, with its table, as it stands
/// before the save. A listing that fails is reported; no step is then
/// recorded and an open edit of a moved row is refused as stale.
fn rows_bound_to(adapter: &dyn LibraryAdapter, model: PrimitiveRef) -> Vec<(String, ComponentRow)> {
    match adapter.iter_rows() {
        Ok(rows) => rows
            .into_iter()
            .filter(|(_, row)| row.sim_ref == Some(model))
            .collect(),
        Err(e) => {
            crate::diagnostics::log_warning(format!(
                "The rows could not be listed before a SPICE model save ({e}); an open edit of \
                 a row it moves may be refused as stale, so reload it."
            ));
            Vec::new()
        }
    }
}

/// Record each bound row the save's cascade moved, when only a cascade's
/// fields changed (#1840). A step continues an earlier cascade of the row,
/// for an editor that read it before both; but the saver's copy was read at
/// the revision this cascade starts from, so its step starts there.
fn record_cascade_steps(
    adapter: &dyn LibraryAdapter,
    own: &OwnRevisions,
    bound: &[(String, ComponentRow)],
    saver: Option<(RowId, Option<u64>)>,
) {
    for (table, before) in bound {
        let row_id = RowId::from_uuid(before.row_id);
        if let Ok(after) = adapter.read_row(table, row_id)
            && after.server_revision != before.server_revision
            && crate::library::preview_rebase::only_cascade_fields_differ(before, &after)
        {
            if saver == Some((row_id, before.server_revision)) {
                own.record(row_id, before.server_revision);
            }
            own.record_cascade(row_id, before.server_revision, after.server_revision);
        }
    }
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
