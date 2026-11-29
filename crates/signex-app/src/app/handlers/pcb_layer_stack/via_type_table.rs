//! The Via types table of the Layer Stack manager (#2576, mockup row 105):
//! its rows, read from `signex_engine::pcb::via_types`, and its events.
//! Storing, removing or setting the protection of a type is one board undo
//! step built by `signex_engine::pcb::via_type_store`; a refusal changes
//! nothing and says why in Messages. The Via panel's links open the table
//! here.

use std::path::PathBuf;

use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::drill_pairs::via_type_counts;
use signex_engine::pcb::via_type_store::{
    remove_type_command, store_type_command, type_protection_commands,
};
use signex_engine::pcb::via_types::{ViaTypeDef, via_types};
use signex_i18n::{I18n, ids, t};
use signex_types::pcb::{PcbBoard, ViaType};
use signex_types::pcb_via_protection::Ipc4761;

use super::pair_name;
use crate::app::{Signex, TabKind};
use crate::panels::layer_stack::{ProtectionChoice, StackSubTab, ViaTypeRow, ViaTypesMsg};
use crate::panels::pcb_primitive_properties::class_label;

impl Signex {
    pub(super) fn handle_stack_via_types(&mut self, msg: &ViaTypesMsg) {
        let Some((board, commands)) = self.via_type_commands(msg) else {
            return;
        };
        if commands.is_empty() {
            return;
        }
        let label = t!(self.ui_state.i18n, ids::PCB_STACK_VIA_TYPE_EDIT).into_string();
        if let Err(why) = self.run_board_step(&board, commands, &label) {
            self.refuse_stack_edit(why);
        }
    }

    /// The board an event names and the commands it makes; `None` when the
    /// board is not open. A protection edit a via refuses says why here.
    fn via_type_commands(
        &self,
        msg: &ViaTypesMsg,
    ) -> Option<(PathBuf, Vec<BoardCommand>)> {
        let (board, key) = match msg {
            ViaTypesMsg::Stored { board, key }
            | ViaTypesMsg::Removed { board, key }
            | ViaTypesMsg::ProtectionPicked { board, key, .. } => (board, *key),
        };
        let pcb = self.document_state.pcb_board(board)?;
        let commands = match msg {
            ViaTypesMsg::Stored { .. } => store_type_command(pcb, key).into_iter().collect(),
            ViaTypesMsg::Removed { .. } => remove_type_command(pcb, key).into_iter().collect(),
            ViaTypesMsg::ProtectionPicked { class, .. } => {
                // II and Custom have no one set of settings: nothing to set.
                let preset = class.preset()?;
                match type_protection_commands(pcb, key, preset) {
                    Ok(commands) => commands,
                    Err(refusal) => {
                        self.refuse_stack_edit(refusal.to_string());
                        return None;
                    }
                }
            }
        };
        Some((board.clone(), commands))
    }

    /// Focus the Layer Stack tab of the board in view on its Via Types /
    /// Drill Pairs sub-tab: the Via panel's links land here.
    pub(crate) fn open_via_types_tab(&mut self) {
        let Some(board) = self.open_board_page_tab(TabKind::LayerStack) else {
            return;
        };
        let panel = &mut self.interaction_state.pcb_layer_stack;
        panel.follow(&board);
        panel.sub_tab = StackSubTab::Drills;
        self.document_view.panel_ctx.layer_stack = self.layer_stack_facts();
    }
}

/// The Via types table: the stored types, then those read from the vias,
/// as the Via panel picks them; the finished hole after `plating` mm
/// (#2587).
pub(super) fn via_type_rows(i18n: &I18n, board: &PcbBoard, plating: f64) -> Vec<ViaTypeRow> {
    let types = via_types(board);
    let counts = via_type_counts(board, &types);
    let classes: Vec<ProtectionChoice> = Ipc4761::ALL
        .into_iter()
        .map(|class| ProtectionChoice {
            class,
            label: t!(i18n, class_label(class)).into_string(),
        })
        .collect();
    types
        .iter()
        .zip(counts)
        .map(|(def, used)| row(i18n, def, used, plating, &classes))
        .collect()
}

fn row(
    i18n: &I18n,
    def: &ViaTypeDef,
    used: usize,
    plating: f64,
    classes: &[ProtectionChoice],
) -> ViaTypeRow {
    let class = def.protection.class();
    let protection = class.code().map_or_else(
        || t!(i18n, ids::PCB_STACK_NONE).into_string(),
        str::to_string,
    );
    let (from, to) = def.span;
    let span = match def.kind {
        ViaType::Through => ids::PCB_PRIM_VIA_SPAN_THROUGH,
        ViaType::Blind => ids::PCB_PRIM_VIA_SPAN_BLIND,
        ViaType::Micro => ids::PCB_PRIM_VIA_SPAN_MICRO,
    };
    let stored = def.stored.is_some();
    ViaTypeRow {
        key: def.key(),
        name: t!(i18n, span, "from" => from, "to" => to).into_string(),
        pair: pair_name(i18n, def.kind, def.span),
        drill_mm: def.drill,
        finished_mm: ViaTypeDef::finished_hole(def.drill, plating),
        pad_mm: def.diameter,
        protection,
        class,
        used,
        stored,
        classes: if stored { classes.to_vec() } else { Vec::new() },
    }
}

#[cfg(test)]
#[path = "via_type_table_tests.rs"]
mod tests;
