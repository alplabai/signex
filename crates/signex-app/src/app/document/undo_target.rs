//! Which history a window's Undo / Redo steps, resolved once.
//!
//! The menu's enablement, the keyboard dispatch and the ERC dialog's buttons
//! all ask [`Signex::undo_target`] and read [`Signex::undo_availability`], so
//! what is lit is what runs. Rationale: ADR-0001 A2, "One undo target".

use super::DocumentKey;
use crate::app::Signex;
use crate::app::state::ProjectId;
use crate::app::state::document_kinds::step_histories;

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
        match target {
            UndoTarget::None => (false, false),
            UndoTarget::ProjectRules(id) | UndoTarget::RulesTab(id) => {
                self.document_state.rules_steps(*id)
            }
            UndoTarget::Document(key) => step_histories()
                .find_map(|history| history.availability(self, key))
                .unwrap_or((false, false)),
        }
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
        step_histories()
            .find_map(|history| history.step(self, key, undo))
            .unwrap_or(false)
    }
}
