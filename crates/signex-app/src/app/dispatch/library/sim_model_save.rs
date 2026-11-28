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
    let sim = state
        .draft
        .sim
        .as_ref()
        .filter(|_| state.draft.has_unsaved_sim)?;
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
    let owed = unsaved_sim_of(state, &state.draft.row).is_some();
    state.draft.has_unsaved_sim = owed && saved != state.draft.sim.as_ref();
    let pinned = |sim: &SimModel| row.sim_ref.is_some_and(|r| r.uuid == sim.uuid);
    // What the library now stores is the base the next write is checked
    // against.
    if let Some(saved) = saved.filter(|sim| pinned(sim)) {
        let mut base = saved.clone();
        base.version.clone_from(&row.sim_version);
        state.draft.sim_base = Some(base);
    }
    if let Some(sim) = state.draft.sim.as_mut()
        && pinned(sim)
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
        base: Option<SimModel>,
        sim_ref: PrimitiveRef,
    ) -> anyhow::Result<ModelWrite> {
        let name = sim.name.clone();
        let Some(root) = self.model_root(sim_ref) else {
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
            return Ok(ModelWrite {
                sim,
                base,
                library: None,
            });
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
            base,
            library: Some((adapter, turn)),
        })
    }

    /// After `saved_by` saved the model `sim_ref` names: every other open
    /// editor bound to it, in every library, is brought up to date. Clean
    /// ones reload; dirty ones are rebased onto the cascade's pins, and the
    /// model they show is read again unless they edited it (their own save
    /// of it is then refused as changed). The model's library, when it is
    /// not the row's, has its caches refreshed.
    pub(super) fn refresh_model_editors(
        &mut self,
        saved_by: &EditorAddress,
        sim_ref: Option<PrimitiveRef>,
    ) -> Task<Message> {
        let Some(sim_ref) = sim_ref else {
            return Task::none();
        };
        let bound: Vec<EditorAddress> = self
            .library
            .editors
            .iter()
            .filter(|(a, s)| *a != saved_by && s.draft.row.sim_ref == Some(sim_ref))
            .map(|(a, _)| a.clone())
            .collect();
        let model_root = self.model_root(sim_ref);
        let mut tasks = self.reread_model_of(&bound);
        // Under Personal the save bumped the model, so its cascade moved
        // every bound row of the model's library: a dirty editor of one takes
        // the new pins. Under Team a row may not have moved, and a rebase of
        // an unmoved row would warn falsely; its save is rebased by the
        // write ledger instead.
        let moved_all =
            self.library.set.get(sim_ref.library_id).is_some_and(|a| {
                a.manifest().workflow.mode == signex_library::WorkflowMode::Personal
            });
        let mut roots: Vec<std::path::PathBuf> =
            bound.iter().map(|a| a.library_path.clone()).collect();
        roots.sort();
        roots.dedup();
        for root in roots {
            let rows: Vec<RowId> = bound
                .iter()
                .filter(|a| a.library_path == root)
                .map(|a| a.row_id)
                .collect();
            tasks.push(self.refresh_clean_editors(&root, &rows));
            if moved_all && model_root.as_ref() == Some(&root) {
                tasks.push(self.rebase_dirty_editors(&root, &rows));
            }
        }
        if let Some(root) = model_root.filter(|root| *root != saved_by.library_path) {
            tasks.push(self.refresh_library_task(&root, RefreshFollowUp::Nothing));
        }
        Task::batch(tasks)
    }

    /// The model a dirty editor in `bound` shows is read again unless it
    /// edited it: its copy is stale once another editor saved the model.
    fn reread_model_of(&mut self, bound: &[EditorAddress]) -> Vec<Task<Message>> {
        let mut tasks = Vec::new();
        for address in bound {
            let Some(state) = self.library.editors.get_mut(address) else {
                continue;
            };
            if state.has_unsaved_edits() && !state.draft.has_unsaved_sim {
                state.draft.sim = None;
                state.gui.sim_body = None;
                state.draft.sim_base = None;
                tasks.push(crate::library::preview_reads::tab_resolve_task(
                    &mut self.library,
                    address,
                    PreviewTab::Simulation,
                ));
            }
        }
        tasks
    }

    /// The root of the open library the model `sim_ref` lives in.
    fn model_root(&self, sim_ref: PrimitiveRef) -> Option<std::path::PathBuf> {
        self.library
            .open_libraries
            .iter()
            .find(|lib| lib.library_id == sim_ref.library_id)
            .map(|lib| lib.root.clone())
    }
}
