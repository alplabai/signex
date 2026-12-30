//! The SPICE model a Component Preview's Save writes with its row (#3259).
//!
//! The model is saved into the library it lives in (`sim_ref.library_id`),
//! like a symbol or footprint save, before the row is written: a row never
//! lands pointing at a model that was not stored. A model that cannot be
//! written, or that changed in the library since the editor read it,
//! refuses the row save, the way a datasheet PDF that cannot be stored or a
//! stale row does.

use std::path::PathBuf;
use std::sync::Arc;

use signex_library::{
    ComponentRow, LibraryError, PrimitiveRef, RowId, SimModel, WorkflowMode, patch_bump,
};
use uuid::Uuid;

use super::{OwnRevisions, Turn};
use crate::library::access::LibraryAccess;

/// Rows a cascade moved, per library (its `.snxlib`).
pub type MovedRows = Vec<(PathBuf, Vec<RowId>)>;

/// What a model save's cascade into the other open libraries did (#3271).
#[derive(Debug, Clone, Default)]
pub struct CascadedElsewhere {
    /// Whether it ran: a save that stored nothing new runs none, and leaves
    /// what the model owes as it was.
    pub ran: bool,
    /// The rows it moved, per library.
    pub moved: MovedRows,
    /// A library it skipped (busy, or unreadable for now) still owes the
    /// update of its rows: the next save of a row bound to the model
    /// retries it.
    pub owed: bool,
}

/// The cascade of a saved model into the rows of the other open libraries
/// (#3271), run on the worker once the model is stored. It is given the
/// library the model lives in, the model as saved, and the turn the save
/// has in the row's library.
pub type OtherLibrariesCascade =
    Box<dyn FnOnce(Uuid, &SimModel, &Turn) -> CascadedElsewhere + Send>;

/// The SPICE model a row save writes, or the cascade an earlier save of it
/// still owes.
pub enum ModelSave {
    /// An edited model, stored before the row.
    Edited(Box<ModelWrite>),
    /// A model not edited again whose earlier save left rows of another
    /// library behind: the save retries their cascade.
    Owed(ModelDebt),
}

impl ModelSave {
    /// The edited model, if this save writes one.
    pub fn edited(&self) -> Option<&SimModel> {
        match self {
            Self::Edited(write) => Some(&write.sim),
            Self::Owed(_) => None,
        }
    }

    /// The model's library, when that is not the row's.
    pub(super) fn other_library(&self) -> Option<Arc<LibraryAccess>> {
        let library = match self {
            Self::Edited(write) => &write.library,
            Self::Owed(debt) => &debt.library,
        };
        library.as_ref().map(|(access, _)| Arc::clone(access))
    }
}

/// An edited model to save before its row.
pub struct ModelWrite {
    pub sim: SimModel,
    /// The model as the editor read it; `None` for a model made there.
    pub base: Option<SimModel>,
    /// The library the model lives in, with its write turn, when that is
    /// not the row's library. `None` writes into the row's library.
    pub library: Option<(Arc<LibraryAccess>, Turn)>,
    /// Moves the rows of the other open libraries bound to the model.
    pub cascade_elsewhere: Option<OtherLibrariesCascade>,
}

/// The cascade into the other open libraries a model's earlier save still
/// owes.
pub struct ModelDebt {
    pub model: PrimitiveRef,
    /// The library the model lives in, with its write turn, when that is
    /// not the row's library. `None` reads it from the row's library.
    pub library: Option<(Arc<LibraryAccess>, Turn)>,
    pub cascade: OtherLibrariesCascade,
}

/// A model [`store_before_row`] stored.
pub(super) struct StoredModel {
    /// The version it was saved at.
    pub version: String,
    /// What its cascade into the other open libraries did.
    pub moved_elsewhere: CascadedElsewhere,
}

/// Retry the cascade `debt` owes, with the model as its library stores it,
/// before the row `saver` (as in [`store_before_row`]) is written. A model
/// that cannot be read runs no cascade, so the debt stays.
pub(super) fn pay_debt(
    row_adapter: &LibraryAccess,
    row_turn: &Turn,
    debt: ModelDebt,
    saver: (&str, RowId, Option<u64>),
) -> CascadedElsewhere {
    let ModelDebt {
        model,
        library,
        cascade,
    } = debt;
    let target: &LibraryAccess = match &library {
        Some((access, turn)) => {
            turn.wait();
            access.as_ref()
        }
        None => row_adapter,
    };
    let stored = match target.get_sim(model.uuid) {
        Ok(stored) => stored,
        Err(e) => {
            crate::diagnostics::log_warning(format!(
                "The SPICE model {} could not be read ({e}); rows of other libraries that use \
                 it still await their update, save again to retry.",
                model.uuid
            ));
            return CascadedElsewhere::default();
        }
    };
    if library.is_some() {
        start_saver_step_at_its_copy(row_adapter, row_turn.own_revisions(), saver);
    }
    cascade(model.library_id, &stored, row_turn)
}

/// Save `model` before the row (written through `row_adapter`, in the turn
/// `row_turn`) that points at it, and return the version it was saved
/// at. Under the Personal workflow an edit of a stored model gets a patch
/// bump, as a symbol or footprint save does. The model's library cascades
/// that version onto its rows, then the other open libraries onto theirs
/// (#3271); every row moved is recorded in its library's ledger, so an open
/// edit of it is rebased instead of refused as stale (#1840). `saver` is the
/// row being saved, with its table and the revision its copy was read at.
pub(super) fn store_before_row(
    row_adapter: &LibraryAccess,
    row_turn: &Turn,
    model: ModelWrite,
    saver: (&str, RowId, Option<u64>),
    message: &str,
) -> Result<StoredModel, LibraryError> {
    let ModelWrite {
        mut sim,
        base,
        library,
        cascade_elsewhere,
    } = model;
    let (target, target_turn): (&LibraryAccess, &Turn) = match &library {
        Some((access, turn)) => {
            turn.wait();
            (access.as_ref(), turn)
        }
        None => (row_adapter, row_turn),
    };
    let stored = match stored_matching_base(target, &sim, base.as_ref())? {
        // This model was written by an earlier attempt of this save whose
        // row write failed: nothing to write again, the row pins it.
        Stored::AlreadySaved(version) => {
            return Ok(StoredModel {
                version,
                moved_elsewhere: CascadedElsewhere::default(),
            });
        }
        Stored::New => None,
        Stored::AsRead(stored) => Some(stored),
    };
    if let Some(stored) = stored
        && target.workflow() == WorkflowMode::Personal
    {
        sim.version = patch_bump(&stored.version);
    }
    let version = sim.version.clone();
    let name = sim.name.clone();
    let model_ref = PrimitiveRef::new(target.library_id(), sim.uuid);
    let bound = rows_bound_to(target, model_ref);
    let saved = cascade_elsewhere.as_ref().map(|_| sim.clone());
    let stored = target_turn.hold(|| target.save_sim(sim, message));
    stored.map_err(|e| {
        LibraryError::Backend(format!(
            "the SPICE model \"{name}\" could not be saved in library {}, so the component was \
             not saved either ({e})",
            target.name()
        ))
    })?;
    // The saver's own row lives in the target only when no other library was
    // named.
    let (_table, row_id, read_at) = saver;
    let in_target = library.is_none().then_some((row_id, read_at));
    record_cascade_steps(target, target_turn.own_revisions(), &bound, in_target);
    let moved_elsewhere = match (cascade_elsewhere, saved) {
        (Some(cascade), Some(saved)) => {
            if library.is_some() {
                // The saver's own library is one of the others, and its
                // cascade may move the saver's row.
                start_saver_step_at_its_copy(row_adapter, row_turn.own_revisions(), saver);
            }
            cascade(model_ref.library_id, &saved, row_turn)
        }
        _ => CascadedElsewhere::default(),
    };
    Ok(StoredModel {
        version,
        moved_elsewhere,
    })
}

/// The saver's copy was read at `base`. When its row still stands there, a
/// step the cascade records for it starts at `base`, not at an earlier
/// cascade the copy was already rebased past, so its write is rebased
/// rather than refused as stale; the same rule [`record_cascade_steps`]
/// applies in the model's library.
fn start_saver_step_at_its_copy(
    row_adapter: &LibraryAccess,
    own: &OwnRevisions,
    (table, row_id, base): (&str, RowId, Option<u64>),
) {
    if row_adapter
        .read_row(table, row_id)
        .is_ok_and(|stored| stored.server_revision == base)
    {
        own.record(row_id, base);
    }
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
    target: &LibraryAccess,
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
fn rows_bound_to(adapter: &LibraryAccess, model: PrimitiveRef) -> Vec<(String, ComponentRow)> {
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
    adapter: &LibraryAccess,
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
    adapter: &LibraryAccess,
    stored: Option<&ComponentRow>,
    to_write: &ComponentRow,
) -> Result<(), LibraryError> {
    let Some(sim_ref) = to_write.sim_ref else {
        return Ok(());
    };
    let unchanged = stored.is_some_and(|row| row.sim_ref == Some(sim_ref));
    if unchanged || sim_ref.library_id != adapter.library_id() {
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
