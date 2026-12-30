//! The SPICE model a Component Preview's Save writes with its row (#3259).
//!
//! An edited model is saved into the library it lives in
//! (`sim_ref.library_id`), like a symbol or footprint save, before the row:
//! the write itself is `library::writes::sim_model`. This side picks the
//! model to write, refuses a library that cannot take it, and settles the
//! editor afterwards.

use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;
use signex_library::{ComponentRow, PrimitiveRef, SimModel};

use super::editor::{OtherLibrary, cascade_saved_model, other_library};
use super::*;
use crate::library::refresh::RefreshFollowUp;
use crate::library::writes::{
    CascadedElsewhere, ModelDebt, ModelWrite, MovedRows, OtherLibrariesCascade, Turn,
};
use uuid::Uuid;

/// The edited model `row` points at, owed to the library. `None` when there
/// is no model, it was not edited, or the row points at another one.
pub(super) fn unsaved_sim_of(draft: &RowDraft, row: &ComponentRow) -> Option<SimModel> {
    let sim = draft.sim.as_ref().filter(|_| draft.has_unsaved_sim)?;
    row.sim_ref
        .is_some_and(|r| r.uuid == sim.uuid)
        .then(|| sim.clone())
}

/// Settle the model after its row was written: still owed only when it was
/// edited again since the save started, and its version follows the one the
/// row now pins.
pub(super) fn settle_saved_sim(draft: &mut RowDraft, saved: Option<&SimModel>, row: &ComponentRow) {
    let owed = unsaved_sim_of(draft, &draft.row).is_some();
    draft.has_unsaved_sim = owed && saved != draft.sim.as_ref();
    let pinned = |sim: &SimModel| row.sim_ref.is_some_and(|r| r.uuid == sim.uuid);
    // What the library now stores is the base the next write is checked
    // against.
    if let Some(saved) = saved.filter(|sim| pinned(sim)) {
        let mut base = saved.clone();
        base.version.clone_from(&row.sim_version);
        draft.sim_base = Some(base);
    }
    if let Some(sim) = draft.sim.as_mut()
        && pinned(sim)
        && !row.sim_version.is_empty()
    {
        sim.version.clone_from(&row.sim_version);
    }
}

/// The file the model `sim_ref` is stored in, in the library at `root`:
/// the key its owed cascade is kept under.
fn model_file(root: &Path, sim_ref: PrimitiveRef) -> PathBuf {
    let dir = root.parent().unwrap_or(root);
    dir.join(signex_library::writer::SIMS_DIR)
        .join(format!("{}.snxsim", sim_ref.uuid))
}

/// The rows `elsewhere` lists for the library at `root`.
fn moved_in<'a>(elsewhere: &'a MovedRows, root: &Path) -> &'a [RowId] {
    elsewhere
        .iter()
        .find(|(moved_root, _)| moved_root == root)
        .map_or(&[][..], |(_, rows)| rows.as_slice())
}

impl Signex {
    /// The write of `sim`, which `sim_ref` names, for a row of the library
    /// at `row_library`: through that library when the model lives there,
    /// else through the library it lives in, taking that library's write
    /// turn now so the write keeps its place in that queue. A library that
    /// is not open or cannot be written refuses, naming the model. Another
    /// library is admitted for `asked_by`, who saves the row.
    pub(super) fn model_write_of(
        &mut self,
        row_library: &Path,
        sim: SimModel,
        base: Option<SimModel>,
        sim_ref: PrimitiveRef,
        asked_by: &Subject,
    ) -> anyhow::Result<ModelWrite> {
        model_write_of(self, row_library, sim, base, sim_ref, asked_by)
    }

    /// The cascade of a model saved in the library at `model_root` into the
    /// rows of every other open, writable library (#3271), the row's own
    /// among them when the model lives elsewhere: the symbol and footprint
    /// saves' cascade, which each such library joins with a place in its
    /// write order taken now, or skips when `asked_by` may not write it. The
    /// row's library is in the save's own turn.
    fn cascade_elsewhere(
        &mut self,
        model_root: &Path,
        row_library: &Path,
        asked_by: &Subject,
    ) -> OtherLibrariesCascade {
        cascade_elsewhere(self, model_root, row_library, asked_by)
    }

    /// After `saved_by` saved the model `sim_ref` names: every other open
    /// editor bound to it, in every library, is brought up to date. Clean
    /// ones reload; dirty ones are rebased onto the cascade's pins, and the
    /// model they show is read again unless they edited it (their own save
    /// of it is then refused as changed). The model's library, when it is
    /// not the row's, has its caches refreshed. The rows the save's cascade
    /// moved in the other open libraries, `elsewhere`, are refreshed as
    /// after a symbol save (#3271).
    pub(super) fn refresh_model_editors(
        &mut self,
        saved_by: &EditorAddress,
        sim_ref: Option<PrimitiveRef>,
        elsewhere: &MovedRows,
    ) -> Task<Message> {
        refresh_model_editors(self, saved_by, sim_ref, elsewhere)
    }

    /// Each library the cascade of `saved_by`'s model moved rows of in
    /// `elsewhere` reloads its caches and editors, as after a symbol save.
    pub(super) fn refresh_moved_elsewhere(
        &mut self,
        saved_by: &EditorAddress,
        elsewhere: &MovedRows,
    ) -> Task<Message> {
        refresh_moved_elsewhere(self, saved_by, elsewhere)
    }

    /// The cascade into the other open libraries the model `sim_ref` still
    /// owes from an earlier save (#3271), for a save of a row of the library
    /// at `row_library` that does not edit it. `None` when nothing is owed
    /// or the model's library is not mounted; a model's library `asked_by`
    /// may not write leaves the debt as it is, said in Messages.
    pub(super) fn model_debt_of(
        &mut self,
        row_library: &Path,
        sim_ref: PrimitiveRef,
        asked_by: &Subject,
    ) -> Option<ModelDebt> {
        model_debt_of(self, row_library, sim_ref, asked_by)
    }

    /// Keep what a landed save's cascade left owed in the record a symbol or
    /// footprint save keeps (#2004), under the model's file, so the next save
    /// of a row bound to the model retries it; a cascade that moved every row
    /// clears it. A save that ran no cascade leaves the record as it was.
    pub(super) fn settle_model_debt(
        &mut self,
        sim_ref: Option<PrimitiveRef>,
        cascade: &CascadedElsewhere,
    ) {
        settle_model_debt(self, sim_ref, cascade)
    }

    /// The model a dirty editor in `bound` shows is read again unless it
    /// edited it: its copy is stale once another editor saved the model.
    fn reread_model_of(&mut self, bound: &[EditorAddress]) -> Vec<Task<Message>> {
        reread_model_of(self, bound)
    }

    /// The root of the open library the model `sim_ref` lives in.
    fn model_root(&self, sim_ref: PrimitiveRef) -> Option<std::path::PathBuf> {
        model_root(self, sim_ref)
    }
}

fn model_write_of(
    app: &mut Signex,
    row_library: &Path,
    sim: SimModel,
    base: Option<SimModel>,
    sim_ref: PrimitiveRef,
    asked_by: &Subject,
) -> anyhow::Result<ModelWrite> {
    let name = sim.name.clone();
    let Some(root) = app.model_root(sim_ref) else {
        anyhow::bail!(
            "the SPICE model \"{name}\" lives in a library that is not open, so the \
                 component was not saved; open that library and save again"
        );
    };
    if let Some(error) = app.read_only_write_error(&root) {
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
            cascade_elsewhere: Some(app.cascade_elsewhere(&root, row_library, asked_by)),
        });
    }
    app.refuse_while_path_op(&root, "saved")?;
    let mut permit = app.admit_library_write(&root, asked_by.clone())?;
    let Some(library) = permit.library.take() else {
        anyhow::bail!(
            "the SPICE model \"{name}\" lives in a library that is not mounted, so the \
                 component was not saved"
        );
    };
    let turn = app.library.writes.library_write_turn(&root, permit);
    Ok(ModelWrite {
        sim,
        base,
        library: Some((library, turn)),
        cascade_elsewhere: Some(app.cascade_elsewhere(&root, row_library, asked_by)),
    })
}

fn cascade_elsewhere(
    app: &mut Signex,
    model_root: &Path,
    row_library: &Path,
    asked_by: &Subject,
) -> OtherLibrariesCascade {
    let targets = app.cascade_targets(&[model_root, row_library], asked_by);
    let row_root = (row_library != model_root).then(|| row_library.to_path_buf());
    let cascade = move |library: Uuid, model: &SimModel, row_turn: &Turn| {
        let wait = |turn: &Turn| {
            turn.wait();
            true
        };
        let mut others: Vec<OtherLibrary<'_>> = (targets.iter())
            .map(|target| other_library(target, &wait))
            .collect();
        if let Some(root) = &row_root {
            others.push(OtherLibrary {
                root,
                turn: Some(row_turn),
                refused: None,
                ready: Box::new(|| true),
            });
        }
        cascade_saved_model(library, model, &others)
    };
    Box::new(cascade)
}

fn refresh_model_editors(
    app: &mut Signex,
    saved_by: &EditorAddress,
    sim_ref: Option<PrimitiveRef>,
    elsewhere: &MovedRows,
) -> Task<Message> {
    let Some(sim_ref) = sim_ref else {
        return Task::none();
    };
    let bound: Vec<EditorAddress> = app
        .document_state
        .row_drafts
        .iter()
        .filter(|(a, draft)| *a != saved_by && draft.row.sim_ref == Some(sim_ref))
        .map(|(a, _)| a.clone())
        .collect();
    let model_root = app.model_root(sim_ref);
    let mut tasks = app.reread_model_of(&bound);
    // Under Personal the save bumped the model, so its cascade moved
    // every bound row of the model's library: a dirty editor of one takes
    // the new pins. Under Team a row may not have moved, and a rebase of
    // an unmoved row would warn falsely; its save is rebased by the
    // write ledger instead.
    let moved_all = app
        .library
        .mounts
        .get(sim_ref.library_id)
        .is_some_and(|a| a.manifest().workflow.mode == signex_library::WorkflowMode::Personal);
    let mut roots: Vec<std::path::PathBuf> = bound.iter().map(|a| a.library_path.clone()).collect();
    roots.sort();
    roots.dedup();
    for root in roots {
        // A row the cascade moved is refreshed with its library below.
        let moved = moved_in(elsewhere, &root);
        let rows: Vec<RowId> = bound
            .iter()
            .filter(|a| a.library_path == root && !moved.contains(&a.row_id))
            .map(|a| a.row_id)
            .collect();
        tasks.push(app.refresh_clean_editors(&root, &rows));
        if moved_all && model_root.as_ref() == Some(&root) {
            tasks.push(app.rebase_dirty_editors(&root, &rows));
        }
    }
    if let Some(root) = model_root.filter(|root| *root != saved_by.library_path) {
        tasks.push(app.refresh_library_task(&root, RefreshFollowUp::Nothing));
    }
    tasks.push(app.refresh_moved_elsewhere(saved_by, elsewhere));
    Task::batch(tasks)
}

fn refresh_moved_elsewhere(
    app: &mut Signex,
    saved_by: &EditorAddress,
    elsewhere: &MovedRows,
) -> Task<Message> {
    let mut tasks = Vec::new();
    for (root, rows) in elsewhere {
        // The saver settles its own row.
        let rows: Vec<RowId> = rows
            .iter()
            .copied()
            .filter(|row| !(*root == saved_by.library_path && *row == saved_by.row_id))
            .collect();
        tasks.push(app.refresh_cascaded_library(root, &rows));
    }
    Task::batch(tasks)
}

fn model_debt_of(
    app: &mut Signex,
    row_library: &Path,
    sim_ref: PrimitiveRef,
    asked_by: &Subject,
) -> Option<ModelDebt> {
    let root = app.model_root(sim_ref)?;
    let file = model_file(&root, sim_ref);
    if !app.library.owed_cascades.of(&file).contains(&sim_ref.uuid) {
        return None;
    }
    let library = if root == row_library {
        None
    } else {
        app.library.mounts.get(sim_ref.library_id)?;
        let mut permit = match app.admit_library_write(&root, asked_by.clone()) {
            Ok(permit) => permit,
            Err(error) => {
                crate::diagnostics::log_warning(format!(
                    "Rows of other libraries that use this row's SPICE model still await \
                     their update, save again to retry: {error:#}"
                ));
                return None;
            }
        };
        let library = permit.library.take()?;
        let turn = app.library.writes.library_write_turn(&root, permit);
        Some((library, turn))
    };
    Some(ModelDebt {
        model: sim_ref,
        library,
        cascade: app.cascade_elsewhere(&root, row_library, asked_by),
    })
}

fn settle_model_debt(app: &mut Signex, sim_ref: Option<PrimitiveRef>, cascade: &CascadedElsewhere) {
    let Some(sim_ref) = sim_ref.filter(|_| cascade.ran) else {
        return;
    };
    let Some(root) = app.model_root(sim_ref) else {
        return;
    };
    let owed = if cascade.owed {
        vec![sim_ref.uuid]
    } else {
        Vec::new()
    };
    app.library
        .owed_cascades
        .set(&model_file(&root, sim_ref), &owed);
}

fn reread_model_of(app: &mut Signex, bound: &[EditorAddress]) -> Vec<Task<Message>> {
    let mut tasks = Vec::new();
    for address in bound {
        let unsaved = app.row_has_unsaved_edits(address);
        let Some(state) = app.row_editor_mut(address) else {
            continue;
        };
        if unsaved && !state.draft.has_unsaved_sim {
            state.draft.sim = None;
            state.gui.sim_body = None;
            state.draft.sim_base = None;
            let (library, drafts, asker) = library_parts(app);
            tasks.push(crate::library::preview_reads::tab_resolve_task(
                library,
                drafts,
                &asker,
                address,
                PreviewTab::Simulation,
            ));
        }
    }
    tasks
}

fn model_root(app: &Signex, sim_ref: PrimitiveRef) -> Option<std::path::PathBuf> {
    app.library
        .open_libraries
        .iter()
        .find(|lib| lib.library_id == sim_ref.library_id)
        .map(|lib| lib.root.clone())
}
