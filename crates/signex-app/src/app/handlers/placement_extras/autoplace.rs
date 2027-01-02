//! Autoplace Fields (#1667): the reference and value of the selected parts
//! go where the autoplacer puts them, as one undo step, fields the user moved
//! included.

use signex_types::schematic::SelectedKind;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{Planned, RunShown, run_on_target};
use crate::app::sheet_in_view::engine_in_view;
use crate::app::state::commands::autoplace_fields::autoplace_command;

impl Signex {
    /// The parts in the active selection; a selected reference or value field
    /// stands for its part.
    fn selected_part_ids(&self) -> Vec<Uuid> {
        // A parameter text stands for its part too (#4070).
        let sheet = engine_in_view(self).map(|e| e.document());
        let mut ids: Vec<Uuid> = self
            .interaction_state
            .active_canvas()
            .selected
            .iter()
            .filter_map(|item| match item.kind {
                SelectedKind::Symbol
                | SelectedKind::SymbolRefField
                | SelectedKind::SymbolValField => Some(item.uuid),
                SelectedKind::SymbolParamField => sheet.and_then(|s| s.part_of_item(item)),
                _ => None,
            })
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// `ids` split into the parts the lock rule lets Autoplace Fields edit and
    /// the references of those it holds, by the engine's own lock rule.
    fn unlocked_parts(&self, ids: Vec<Uuid>) -> (Vec<Uuid>, Vec<String>) {
        let Some(engine) = engine_in_view(self) else {
            return (ids, Vec::new());
        };
        let mut held = Vec::new();
        let free = ids
            .into_iter()
            .filter(|id| {
                let probe = autoplace_command(vec![*id]);
                if engine.lock_refusal(&probe).is_none() {
                    return true;
                }
                let name = engine.document().symbols.iter().find(|s| s.uuid == *id);
                held.push(name.map_or_else(|| id.to_string(), |s| s.reference.clone()));
                false
            })
            .collect();
        (free, held)
    }

    /// The key, the palette and the menu: the selected parts. Says in the
    /// Messages panel when there is nothing to do.
    pub(super) fn autoplace_selected_fields(&mut self) {
        let ids = self.selected_part_ids();
        if ids.is_empty() {
            crate::diagnostics::log_info("Autoplace fields: select one or more parts first.");
            return;
        }
        // A locked part keeps its fields; the others are still placed, as a
        // move of a selection skips its locked items.
        let (ids, held) = self.unlocked_parts(ids);
        crate::diagnostics::log_locked_skips(&held);
        if ids.is_empty() {
            return;
        }
        match self.autoplace_fields_of(ids) {
            Ok(true) => {}
            Ok(false) => crate::diagnostics::log_info(
                "Autoplace fields: the fields are already where autoplace puts them.",
            ),
            Err(reason) => {
                crate::diagnostics::log_warning(format!("Autoplace fields: {reason}"));
            }
        }
    }

    /// Autoplace the fields of the parts `ids` on the sheet the edit acts on.
    /// `Ok(false)` when no field moved.
    pub(crate) fn autoplace_fields_of(&mut self, ids: Vec<Uuid>) -> Result<bool, String> {
        let planned = Planned {
            commands: vec![autoplace_command(ids)],
            kept: (),
            step: None,
        };
        run_on_target(self, RunShown::ONE_EDIT_OVERLAY_KEPT, |_| Ok(planned))
            .map(|landed| landed.changed)
    }
}
