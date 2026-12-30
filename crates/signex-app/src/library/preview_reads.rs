//! Disk reads of the Component Preview editors, off the UI thread (#859).
//!
//! Two reads used to run inside `update`: re-reading a row from its
//! library ([`LibraryState::plan_editor_reload`]) and resolving the symbol,
//! footprint or simulation model a preview shows the first time its tab is
//! visited ([`LibraryState::plan_tab_resolve`]). Each is split into a plan
//! made in `update`, a read that runs on the blocking pool behind the
//! library's write order, and an apply that checks the answer against the
//! state it finds when it lands.

use signex_library::{ComponentRow, Footprint, LibraryError, PrimitiveRef, SimModel, Symbol};
use uuid::Uuid;

use super::access::{LibraryAccess, LibraryAsker};
use super::resolve::{ResolvedKind, report_read_failure};
use super::shared_resolver::{OneShotCell, SharedResolver};
use super::state::{
    ComponentPreviewState, EditorAddress, LibraryState, PreviewTab, RowDrafts, RowEditor,
    RowEditorMut, open_row_editor, row_editor, row_editor_mut, row_has_unsaved_edits,
};

/// Which primitives a preview tab needs that the preview does not hold yet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PreviewNeeds {
    symbol: Option<PrimitiveRef>,
    footprint: Option<PrimitiveRef>,
    sim: Option<PrimitiveRef>,
}

impl PreviewNeeds {
    /// What showing `tab` for a preview holding `state`'s resolved copies
    /// has to look up: the Preview tab wants the symbol and footprint, the
    /// Simulation tab the model, the others nothing.
    fn for_tab(row: &ComponentRow, tab: PreviewTab, held: Option<RowEditor<'_>>) -> Self {
        let has_symbol = held.is_some_and(|s| s.gui.symbol.is_some());
        let has_footprint = held.is_some_and(|s| s.gui.footprint.is_some());
        let has_sim = held.is_some_and(|s| s.draft.sim.is_some());
        match tab {
            PreviewTab::Preview | PreviewTab::PinMap => Self {
                symbol: (!has_symbol).then_some(row.symbol_ref),
                footprint: row.footprint_ref.filter(|_| !has_footprint),
                sim: None,
            },
            PreviewTab::Simulation => Self {
                sim: row.sim_ref.filter(|_| !has_sim),
                ..Self::default()
            },
            _ => Self::default(),
        }
    }

    fn is_empty(&self) -> bool {
        self.symbol.is_none() && self.footprint.is_none() && self.sim.is_none()
    }

    fn read(&self, resolver: &SharedResolver) -> PreviewReads {
        PreviewReads {
            symbol: self.symbol.map(|r| resolver.resolve_symbol(&r)),
            footprint: self.footprint.map(|r| resolver.resolve_footprint(&r)),
            sim: self.sim.map(|r| resolver.resolve_sim(&r)),
        }
    }
}

/// The answers to a [`PreviewNeeds`].
pub struct PreviewReads {
    symbol: Option<Result<Option<Symbol>, LibraryError>>,
    footprint: Option<Result<Option<Footprint>, LibraryError>>,
    sim: Option<Result<Option<SimModel>, LibraryError>>,
}

impl PreviewReads {
    /// Fill the slots of `state` that were looked up, unless they were
    /// filled or the row was re-bound since. A failed lookup is reported to
    /// the Messages panel and leaves the slot empty, as a lazy resolve
    /// always did.
    fn apply_to(self, needs: &PreviewNeeds, state: &mut RowEditorMut<'_>) {
        if let (Some(r), Some(result)) = (needs.symbol, self.symbol)
            && state.gui.symbol.is_none()
            && state.draft.row.symbol_ref == r
        {
            state.gui.symbol =
                report_read_failure(result, ResolvedKind::Symbol, &r, "component preview tab");
        }
        if let (Some(r), Some(result)) = (needs.footprint, self.footprint)
            && state.gui.footprint.is_none()
            && state.draft.row.footprint_ref == Some(r)
        {
            state.gui.set_footprint(report_read_failure(
                result,
                ResolvedKind::Footprint,
                &r,
                "component preview tab",
            ));
        }
        if let (Some(r), Some(result)) = (needs.sim, self.sim)
            && state.draft.sim.is_none()
            && state.draft.row.sim_ref == Some(r)
        {
            let resolved = report_read_failure(
                result,
                ResolvedKind::Sim,
                &r,
                "component preview simulation tab",
            );
            if let Some(sim) = resolved.as_ref() {
                state.gui.sim_body = Some(iced::widget::text_editor::Content::with_text(
                    sim.body.as_str(),
                ));
            }
            // The model just read is the stored one: nothing owed, and the
            // base a later write of it is checked against (#3259).
            state.draft.sim_base.clone_from(&resolved);
            state.draft.sim = resolved;
            state.draft.has_unsaved_sim = false;
        }
    }
}

// ── First visit of a tab ────────────────────────────────────────────────

/// What [`LibraryState::plan_tab_resolve`] decided to look up.
pub struct TabResolvePlan {
    address: EditorAddress,
    root: std::path::PathBuf,
    needs: PreviewNeeds,
    resolver: SharedResolver,
    generation: u64,
}

impl TabResolvePlan {
    /// Run the lookups; safe on any thread.
    pub fn read(self) -> TabResolveOutcome {
        let reads = self.needs.read(&self.resolver);
        TabResolveOutcome {
            address: self.address,
            needs: self.needs,
            reads,
            generation: self.generation,
        }
    }
}

/// The answers of one [`TabResolvePlan::read`], not yet applied.
pub struct TabResolveOutcome {
    address: EditorAddress,
    needs: PreviewNeeds,
    reads: PreviewReads,
    generation: u64,
}

// ── Reloading a row ─────────────────────────────────────────────────────

/// What [`LibraryState::plan_editor_reload`] decided to re-read.
pub struct EditorReloadPlan {
    address: EditorAddress,
    library_id: Uuid,
    root: std::path::PathBuf,
    generation: u64,
    own: LibraryAccess,
    resolver: SharedResolver,
    tab: PreviewTab,
    require_clean: bool,
    /// The Reload button or Confirm was pressed for this, as opposed to a
    /// refresh after a write: a reload that cannot apply says so.
    requested: bool,
    /// The preview's `edit_epoch` when planned. A reload replaces the edits
    /// that existed then, not newer ones.
    epoch_at_plan: u64,
    /// A cascade moved the row: a preview with unsaved edits keeps them and
    /// only takes the cascade's fields and base revision
    /// (`preview_rebase`, #1840).
    rebase: bool,
}

impl EditorReloadPlan {
    /// Read the row and what its tab shows; safe on any thread.
    pub fn read(self) -> EditorReloadOutcome {
        let row = self.own.read_row(&self.address.table, self.address.row_id);
        let (needs, reads) = match &row {
            Ok(row) => {
                let needs = PreviewNeeds::for_tab(row, self.tab, None);
                let reads = needs.read(&self.resolver);
                (needs, reads)
            }
            Err(_) => (
                PreviewNeeds::default(),
                PreviewNeeds::default().read(&self.resolver),
            ),
        };
        EditorReloadOutcome {
            address: self.address,
            library_id: self.library_id,
            generation: self.generation,
            tab: self.tab,
            require_clean: self.require_clean,
            requested: self.requested,
            epoch_at_plan: self.epoch_at_plan,
            rebase: self.rebase,
            row,
            needs,
            reads,
        }
    }
}

/// The answer of one [`EditorReloadPlan::read`], not yet applied.
pub struct EditorReloadOutcome {
    address: EditorAddress,
    library_id: Uuid,
    generation: u64,
    tab: PreviewTab,
    require_clean: bool,
    requested: bool,
    epoch_at_plan: u64,
    rebase: bool,
    row: Result<ComponentRow, LibraryError>,
    needs: PreviewNeeds,
    reads: PreviewReads,
}

impl EditorReloadOutcome {
    /// The preview this reload was made for.
    pub fn address(&self) -> &EditorAddress {
        &self.address
    }
}

/// What [`LibraryState::apply_editor_reload`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum ReloadApplied {
    /// The answer was stale, or the preview is gone or a reload nobody asked
    /// for found edits; nothing changed.
    Dropped,
    /// A reload the user asked for was refused, and said so in the Messages
    /// panel; nothing changed.
    Refused,
    /// The row could not be read; it was reported and the copy stands.
    Failed,
    /// A preview with unsaved edits kept them and took the cascade's fields
    /// and the stored base revision.
    Rebased,
    /// The copy was replaced. `resolve_tab` is set when the user moved to
    /// another tab meanwhile, whose primitives still have to be looked up.
    Replaced { resolve_tab: Option<PreviewTab> },
}

/// A reload that cannot apply: refused out loud when the user asked for it,
/// dropped quietly when it was a refresh nobody asked for.
fn refused(requested: bool, why: &str) -> ReloadApplied {
    if !requested {
        return ReloadApplied::Dropped;
    }
    crate::diagnostics::log_info(why);
    ReloadApplied::Refused
}

impl LibraryState {
    /// Plan the first-visit lookups of `tab`; `None` when the preview holds
    /// everything the tab shows (or is not open).
    pub fn plan_tab_resolve(
        &mut self,
        drafts: &RowDrafts,
        asker: &LibraryAsker<'_>,
        address: &EditorAddress,
        tab: PreviewTab,
    ) -> Option<TabResolvePlan> {
        let state = row_editor(drafts, &self.editors, address)?;
        let needs = PreviewNeeds::for_tab(&state.draft.row, tab, Some(state));
        if needs.is_empty() {
            return None;
        }
        self.refresh_generation_counter += 1;
        let generation = self.refresh_generation_counter;
        self.tab_resolve_generations
            .insert(address.clone(), generation);
        Some(TabResolvePlan {
            address: address.clone(),
            root: address.library_path.clone(),
            needs,
            resolver: self.shared_resolver(asker),
            generation,
        })
    }

    /// Apply a tab lookup to the preview it was made for, if that preview
    /// is still open, still binds the same primitives, and no newer lookup
    /// of it was planned meanwhile.
    pub fn apply_tab_resolve(&mut self, drafts: &mut RowDrafts, outcome: TabResolveOutcome) {
        if self.tab_resolve_generations.get(&outcome.address) != Some(&outcome.generation) {
            return;
        }
        self.tab_resolve_generations.remove(&outcome.address);
        if let Some(mut state) = row_editor_mut(drafts, &mut self.editors, &outcome.address) {
            outcome.reads.apply_to(&outcome.needs, &mut state);
        }
    }

    /// Plan re-reading the row of `address`. `require_clean` is for a copy
    /// that was clean when planned: it is replaced only if it is still clean
    /// when the read lands. `requested` is for a Reload the user pressed: if
    /// it cannot apply, it says so. In every case edits made after the plan
    /// (`edit_epoch`) are kept.
    pub fn plan_editor_reload(
        &mut self,
        drafts: &RowDrafts,
        asker: &LibraryAsker<'_>,
        address: &EditorAddress,
        require_clean: bool,
        requested: bool,
    ) -> Option<EditorReloadPlan> {
        self.plan_reload(drafts, asker, address, require_clean, requested, false)
    }

    /// Plan moving a preview with unsaved edits onto the row a cascade just
    /// rewrote, keeping its edits (#1840).
    pub fn plan_editor_rebase(
        &mut self,
        drafts: &RowDrafts,
        asker: &LibraryAsker<'_>,
        address: &EditorAddress,
    ) -> Option<EditorReloadPlan> {
        self.plan_reload(drafts, asker, address, false, false, true)
    }

    fn plan_reload(
        &mut self,
        drafts: &RowDrafts,
        asker: &LibraryAsker<'_>,
        address: &EditorAddress,
        require_clean: bool,
        requested: bool,
        rebase: bool,
    ) -> Option<EditorReloadPlan> {
        let (library_id, root) = self
            .library_at(&address.library_path)
            .map(|lib| (lib.library_id, lib.root.clone()))?;
        let preview = row_editor(drafts, &self.editors, address)?;
        let tab = preview.gui.active_tab;
        let epoch_at_plan = preview.draft.edit_epoch;
        let Some(own) = self.mounts.access(library_id, asker) else {
            crate::diagnostics::log_warning(format!(
                "Row {} could not be reloaded: {}",
                address.row_id,
                LibraryError::NotFound(address.library_path.display().to_string())
            ));
            return None;
        };
        self.refresh_generation_counter += 1;
        let generation = self.refresh_generation_counter;
        self.editor_reload_generations
            .insert(address.clone(), generation);
        Some(EditorReloadPlan {
            address: address.clone(),
            library_id,
            root,
            generation,
            own,
            resolver: self.shared_resolver(asker),
            tab,
            require_clean,
            requested,
            epoch_at_plan,
            rebase,
        })
    }

    /// Apply a reload unless it went stale: its library was closed or
    /// re-opened, a newer reload of the same preview was planned, or the
    /// preview was closed. A reload nobody asked for also yields to edits
    /// typed since it was planned, and no reload replaces a copy that is
    /// being saved.
    pub fn apply_editor_reload(
        &mut self,
        drafts: &mut RowDrafts,
        outcome: EditorReloadOutcome,
    ) -> ReloadApplied {
        let EditorReloadOutcome {
            address,
            library_id,
            generation,
            tab,
            require_clean,
            requested,
            epoch_at_plan,
            rebase,
            row,
            needs,
            reads,
        } = outcome;
        let same_mount = self
            .library_at(&address.library_path)
            .is_some_and(|lib| lib.library_id == library_id);
        if !same_mount || self.editor_reload_generations.get(&address) != Some(&generation) {
            return ReloadApplied::Dropped;
        }
        self.editor_reload_generations.remove(&address);
        let row = match row {
            Ok(row) => row,
            Err(e) => {
                crate::diagnostics::log_warning(format!(
                    "Row {} could not be reloaded: {e}",
                    address.row_id
                ));
                return ReloadApplied::Failed;
            }
        };
        let Some(old) = row_editor(drafts, &self.editors, &address) else {
            return ReloadApplied::Dropped;
        };
        // A typed name or pin override bumps the epoch without counting as
        // unsaved, so a cascade reload rebases then too rather than drop.
        let unsaved = row_has_unsaved_edits(drafts, &self.editors, &address);
        if rebase && (unsaved || old.draft.edit_epoch != epoch_at_plan) {
            if old.draft.saving_row.is_some() || old.draft.binding_primitive {
                return ReloadApplied::Dropped;
            }
            let base = old.draft.row.server_revision;
            if !self.writes.only_cascaded_since(
                &address.library_path,
                address.row_id,
                base,
                row.server_revision,
            ) {
                crate::diagnostics::log_warning(format!(
                    "Row {} was also changed by something other than the symbol or footprint \
                     save, so your unsaved edit was kept as it is; saving it will be refused \
                     until you reload the row.",
                    address.row_id
                ));
                return ReloadApplied::Dropped;
            }
            if let Some(edited) = drafts.get_mut(&address) {
                edited.rebase_onto_cascade(&row);
                edited.stale_base = false;
            }
            return ReloadApplied::Rebased;
        }
        let edited_since = old.draft.edit_epoch != epoch_at_plan || (require_clean && unsaved);
        if edited_since {
            return refused(
                requested,
                "Reload was ignored: this row was edited after the reload was asked for. \
                 Reload again to discard the new edits.",
            );
        }
        if old.draft.saving_row.is_some() || old.draft.binding_primitive {
            return refused(
                requested,
                "Reload was ignored: this row is being saved. Reload again once the save has finished.",
            );
        }
        let current_tab = old.gui.active_tab;
        let mut fresh = ComponentPreviewState::from_row(row);
        fresh.gui.active_tab = current_tab;
        // The epoch counts the edits made to this preview, whatever row it
        // shows; a read planned on the old row is checked against the new row
        // itself (`apply_alternate_symbol`), not reset to 0.
        fresh.draft.edit_epoch = old.draft.edit_epoch;
        let resolve_tab = if current_tab == tab {
            reads.apply_to(&needs, &mut fresh.editor_mut());
            None
        } else {
            Some(current_tab)
        };
        open_row_editor(drafts, &mut self.editors, address, fresh);
        ReloadApplied::Replaced { resolve_tab }
    }

    /// Plan, read and apply a reload on the calling thread. For the one
    /// save path that is blocking by design (`save_primitive_tab_blocking`),
    /// which has no task to return.
    pub fn reload_editor_blocking(
        &mut self,
        drafts: &mut RowDrafts,
        asker: &LibraryAsker<'_>,
        address: &EditorAddress,
        require_clean: bool,
    ) {
        if let Some(plan) = self.plan_editor_reload(drafts, asker, address, require_clean, false) {
            // Same thread, same tab: nothing is left to look up.
            self.apply_editor_reload(drafts, plan.read());
        }
    }

    /// [`Self::plan_editor_rebase`], read and applied on the calling thread.
    pub fn rebase_editor_blocking(
        &mut self,
        drafts: &mut RowDrafts,
        asker: &LibraryAsker<'_>,
        address: &EditorAddress,
    ) {
        if let Some(plan) = self.plan_editor_rebase(drafts, asker, address) {
            self.apply_editor_reload(drafts, plan.read());
        }
    }
}

/// Reload the row of `address` off the UI thread.
pub fn reload_task(
    state: &mut LibraryState,
    drafts: &RowDrafts,
    asker: &LibraryAsker<'_>,
    address: &EditorAddress,
    require_clean: bool,
    requested: bool,
) -> iced::Task<crate::app::Message> {
    let Some(plan) = state.plan_editor_reload(drafts, asker, address, require_clean, requested)
    else {
        return iced::Task::none();
    };
    reload_plan_task(state, plan)
}

fn reload_plan_task(
    state: &mut LibraryState,
    plan: EditorReloadPlan,
) -> iced::Task<crate::app::Message> {
    let turn = state.writes.read_turn(&plan.root);
    iced::Task::perform(
        async move {
            let outcome = crate::io_ports::worker::run_job(move || {
                turn.wait();
                plan.read()
            })
            .await
            .ok();
            OneShotCell::new(outcome)
        },
        |readout| crate::app::Message::Library(super::LibraryMessage::EditorReloaded { readout }),
    )
}

/// Rebase the unsaved-edit preview at `address` off the UI thread.
pub fn rebase_task(
    state: &mut LibraryState,
    drafts: &RowDrafts,
    asker: &LibraryAsker<'_>,
    address: &EditorAddress,
) -> iced::Task<crate::app::Message> {
    let Some(plan) = state.plan_editor_rebase(drafts, asker, address) else {
        return iced::Task::none();
    };
    reload_plan_task(state, plan)
}

/// Look up what `tab` of the preview at `address` shows, off the UI thread.
pub fn tab_resolve_task(
    state: &mut LibraryState,
    drafts: &RowDrafts,
    asker: &LibraryAsker<'_>,
    address: &EditorAddress,
    tab: PreviewTab,
) -> iced::Task<crate::app::Message> {
    let Some(plan) = state.plan_tab_resolve(drafts, asker, address, tab) else {
        return iced::Task::none();
    };
    let turn = state.writes.read_turn(&plan.root);
    iced::Task::perform(
        async move {
            let outcome = crate::io_ports::worker::run_job(move || {
                turn.wait();
                plan.read()
            })
            .await
            .ok();
            OneShotCell::new(outcome)
        },
        |readout| {
            crate::app::Message::Library(super::LibraryMessage::PreviewTabResolved { readout })
        },
    )
}
