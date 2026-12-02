//! Which history a window's Undo / Redo steps, resolved once.
//!
//! The menu's enablement, the keyboard dispatch and the ERC dialog's buttons
//! all ask [`Signex::undo_target`] and read [`Signex::undo_availability`], so
//! what is lit is what runs. Rationale: ADR-0001 A2, "One undo target".

use super::DocumentKey;
use crate::app::Signex;
use crate::app::state::ProjectId;

/// What Ctrl+Z steps in one window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UndoTarget {
    /// The document the window's tab shows.
    Document(DocumentKey),
    /// The project's stored ERC rule set (the ERC dialog).
    ProjectRules(ProjectId),
    /// The project's rule set, stepped from its Rules tab (#2398): the same
    /// history as the ERC dialog's, stepped by `update` directly.
    RulesTab(ProjectId),
    /// The window shows nothing with a history.
    None,
}

impl Signex {
    /// The history `window` (`None`: the main window) steps. A document window
    /// answers by its own tab, found by path; the main window and the detached
    /// panels and modals by the main window's active tab; a document window
    /// whose tab is gone by nothing.
    pub(crate) fn undo_target(&self, window: Option<iced::window::Id>) -> UndoTarget {
        let docs = &self.document_state;
        if self.erc_dialog_takes_input(window) {
            return docs
                .active_document_project()
                .map_or(UndoTarget::None, |p| UndoTarget::ProjectRules(p.id));
        }
        let ui = &self.ui_state;
        let bound = window
            .filter(|id| ui.main_window_id != Some(*id))
            .and_then(|id| ui.windows.get(&id))
            .and_then(|kind| docs.tab_index_of_window_kind(kind));
        let tab = match bound {
            Some(Some(index)) => docs.tabs.get(index),
            Some(None) => return UndoTarget::None,
            None => docs.tabs.get(docs.active_tab),
        };
        if let Some(project) = tab.and_then(|tab| tab.kind.as_rules()) {
            return UndoTarget::RulesTab(project);
        }
        tab.and_then(DocumentKey::of)
            .map_or(UndoTarget::None, UndoTarget::Document)
    }

    /// Whether `window` shows a document or the ERC dialog of its own, so
    /// its Undo / Redo cannot be the main window's.
    pub(crate) fn undo_window_is_own(&self, window: Option<iced::window::Id>) -> bool {
        let ui = &self.ui_state;
        self.erc_dialog_takes_input(window)
            || window
                .filter(|id| ui.main_window_id != Some(*id))
                .and_then(|id| ui.windows.get(&id))
                .and_then(|kind| self.document_state.tab_index_of_window_kind(kind))
                .is_some()
    }

    /// `(can_undo, can_redo)` of `target`.
    pub(crate) fn undo_availability(&self, target: &UndoTarget) -> (bool, bool) {
        let docs = &self.document_state;
        match target {
            UndoTarget::None => (false, false),
            UndoTarget::ProjectRules(id) | UndoTarget::RulesTab(id) => docs
                .rules_history
                .get(id)
                .map_or((false, false), |h| (h.can_undo(), h.can_redo())),
            UndoTarget::Document(key) => match key {
                DocumentKey::Symbol(path) => {
                    docs.symbol_editors.get(path).map_or((false, false), |e| {
                        (e.draft.history.can_undo(), e.draft.history.can_redo())
                    })
                }
                // Neither while the Import DXF card holds the sketch, as on
                // a board (#2818).
                DocumentKey::Footprint(path) if self.footprint_dxf_holds(path) => (false, false),
                DocumentKey::Footprint(path) => docs
                    .footprint_editors
                    .get(path)
                    .map_or((false, false), |e| {
                        (e.draft.history.can_undo(), e.draft.history.can_redo())
                    }),
                // A diagram from a newer minor is read-only: no step runs.
                DocumentKey::BlockDiagram(path) => docs
                    .block_diagrams
                    .editors
                    .get(path)
                    .filter(|editor| !editor.is_read_only())
                    .map_or((false, false), |editor| {
                        (!editor.undo.is_empty(), !editor.redo.is_empty())
                    }),
                DocumentKey::Row(address) => self.component_history_of(address),
                DocumentKey::Project(id) => self.project_history_available(*id),
                DocumentKey::Schematic(path) => self.sheet_history_available(path),
                // In sketch mode Undo steps the sketch, not the board (#2234).
                DocumentKey::Pcb(path) => self
                    .board_sketch_history(path)
                    .unwrap_or_else(|| docs.board_history_available(path)),
            },
        }
    }

    /// `(can_undo, can_redo)` of a project: its General and rule histories
    /// are one timeline to the person in its Project tab.
    fn project_history_available(&self, id: ProjectId) -> (bool, bool) {
        let (general_undo, general_redo) = self.project_tab_history_available(id);
        let (rules_undo, rules_redo) = self.undo_availability(&UndoTarget::RulesTab(id));
        (general_undo || rules_undo, general_redo || rules_redo)
    }

    /// Whether project `id`'s next step (`undo`, else redo) is on its rule
    /// history: the one holding the nearer edit, or the only one that can
    /// step.
    pub(crate) fn project_step_is_rules(&self, id: ProjectId, undo: bool) -> bool {
        let docs = &self.document_state;
        let Some(rules) = docs.rules_history.get(&id) else {
            return false;
        };
        let (general_undo, general_redo) = self.project_tab_history_available(id);
        let (can_rules, can_general) = if undo {
            (rules.can_undo(), general_undo)
        } else {
            (rules.can_redo(), general_redo)
        };
        let position = docs
            .general_history
            .get(&id)
            .map_or(0, |history| history.position());
        can_rules && (!can_general || rules.steps_before_general(undo, position))
    }

    /// `(can_undo, can_redo)` of the sheet at `path`: its one timeline, whose
    /// steps are edits, net colours and net-class picks.
    fn sheet_history_available(&self, path: &std::path::Path) -> (bool, bool) {
        (
            self.sheet_has_step(path, true),
            self.sheet_has_step(path, false),
        )
    }

    /// Step `target` back (`undo`) or forward. Whether a history moved. A
    /// sheet is stepped through the active sheet: a window that shows one is
    /// made the active one first (`run_in_window`).
    pub(crate) fn step_undo_target(&mut self, target: &UndoTarget, undo: bool) -> bool {
        if let UndoTarget::RulesTab(project) = target {
            return self.step_rules_history(*project, undo);
        }
        // The ERC dialog steps its rules through `ErcMsg::RulesUndone`/`Redone`.
        let UndoTarget::Document(key) = target else {
            return false;
        };
        match key {
            DocumentKey::Project(id) if self.project_step_is_rules(*id, undo) => {
                self.step_rules_history(*id, undo)
            }
            DocumentKey::Project(id) => self.step_project_tab_history(*id, undo),
            DocumentKey::Row(address) => self.step_component_editor_at(address, undo),
            DocumentKey::Symbol(path) => {
                let moved = self.editor_step_allowed(path, undo)
                    && self
                        .document_state
                        .symbol_editors
                        .get_mut(path)
                        .is_some_and(|e| if undo { e.undo() } else { e.redo() });
                if moved {
                    self.refresh_panel_ctx();
                }
                moved
            }
            DocumentKey::Footprint(path) => {
                // The Import DXF card holds the sketch, as on a board (#2818).
                let moved = !self.footprint_dxf_holds(path)
                    && self.editor_step_allowed(path, undo)
                    && self
                        .document_state
                        .footprint_editors
                        .get_mut(path)
                        .is_some_and(|e| if undo { e.undo() } else { e.redo() });
                if moved {
                    self.refresh_panel_ctx();
                }
                moved
            }
            DocumentKey::BlockDiagram(path) => {
                let moved = self.step_block_diagram(path, undo);
                if moved {
                    self.refresh_panel_ctx();
                }
                moved
            }
            DocumentKey::Pcb(path) => match self.step_board_sketch_history(path, undo) {
                Some(moved) => moved,
                None => self.step_board_history(path, undo),
            },
            DocumentKey::Schematic(_) if undo => self.undo_active_sheet(),
            DocumentKey::Schematic(_) => self.redo_active_sheet(),
        }
    }
}
