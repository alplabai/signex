//! The SPICE model a Component Preview's Save writes with its row (#3259).
//!
//! An edited model is saved into the library it lives in
//! (`sim_ref.library_id`), like a symbol or footprint save, before the row:
//! the write itself is `library::writes::sim_model`. This side picks the
//! model to write, refuses a library that cannot take it, and settles the
//! editor afterwards.

use std::path::Path;

use signex_library::{ComponentRow, PrimitiveRef, SimModel};

use super::*;
use crate::library::refresh::RefreshFollowUp;
use crate::library::writes::ModelWrite;

/// The edited model `row` points at, owed to the library. `None` when there
/// is no model, it was not edited, or the row points at another one.
pub(super) fn unsaved_sim_of(
    state: &ComponentPreviewState,
    row: &ComponentRow,
) -> Option<SimModel> {
    let sim = state.sim.as_ref().filter(|_| state.has_unsaved_sim)?;
    row.sim_ref
        .is_some_and(|r| r.uuid == sim.uuid)
        .then(|| sim.clone())
}

/// Settle the model after its row was written: still owed only when it was
/// edited again since the save started, and its version follows the one the
/// row now pins.
pub(super) fn settle_saved_sim(
    state: &mut ComponentPreviewState,
    saved: Option<&SimModel>,
    row: &ComponentRow,
) {
    let owed = unsaved_sim_of(state, &state.row).is_some();
    state.has_unsaved_sim = owed && saved != state.sim.as_ref();
    if let Some(sim) = state.sim.as_mut()
        && row.sim_ref.is_some_and(|r| r.uuid == sim.uuid)
        && !row.sim_version.is_empty()
    {
        sim.version.clone_from(&row.sim_version);
    }
}

impl Signex {
    /// The write of `sim`, which `sim_ref` names, for a row of the library
    /// at `row_library`: through that library when the model lives there,
    /// else through the library it lives in, taking that library's write
    /// turn now so the write keeps its place in that queue. A library that
    /// is not open or cannot be written refuses, naming the model.
    pub(super) fn model_write_of(
        &mut self,
        row_library: &Path,
        sim: SimModel,
        sim_ref: PrimitiveRef,
    ) -> anyhow::Result<ModelWrite> {
        let name = sim.name.clone();
        let Some(root) = self
            .library
            .open_libraries
            .iter()
            .find(|lib| lib.library_id == sim_ref.library_id)
            .map(|lib| lib.root.clone())
        else {
            anyhow::bail!(
                "the SPICE model \"{name}\" lives in a library that is not open, so the \
                 component was not saved; open that library and save again"
            );
        };
        if let Some(error) = self.read_only_write_error(&root) {
            anyhow::bail!(
                "the SPICE model \"{name}\" cannot be saved ({error:#}), so the component was \
                 not saved"
            );
        }
        if root == row_library {
            return Ok(ModelWrite { sim, library: None });
        }
        self.refuse_while_path_op(&root, "saved")?;
        let Some(adapter) = self.library.set.get_shared(sim_ref.library_id) else {
            anyhow::bail!(
                "the SPICE model \"{name}\" lives in a library that is not mounted, so the \
                 component was not saved"
            );
        };
        let turn = self.library.writes.turn(&root);
        Ok(ModelWrite {
            sim,
            library: Some((adapter, turn)),
        })
    }

    /// After a row save wrote a model into another library: that library's
    /// caches and its open rows bound to the model, which its cascade may
    /// have moved, are brought up to date.
    pub(super) fn refresh_model_library(
        &mut self,
        row_library: &Path,
        sim_ref: Option<PrimitiveRef>,
    ) -> Task<Message> {
        let Some(sim_ref) = sim_ref else {
            return Task::none();
        };
        let Some(root) = self
            .library
            .open_libraries
            .iter()
            .find(|lib| lib.library_id == sim_ref.library_id)
            .map(|lib| lib.root.clone())
            .filter(|root| root != row_library)
        else {
            return Task::none();
        };
        let rows: Vec<RowId> = self
            .library
            .editors
            .iter()
            .filter(|(a, s)| a.library_path == root && s.row.sim_ref == Some(sim_ref))
            .map(|(a, _)| a.row_id)
            .collect();
        Task::batch([
            self.refresh_library_task(&root, RefreshFollowUp::Nothing),
            self.refresh_editors_in_library(&root, &rows),
        ])
    }
}
