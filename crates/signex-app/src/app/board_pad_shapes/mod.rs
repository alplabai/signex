//! The Remove Unused Pad Shapes and Restore Pad Shapes dialog (#3499). It
//! opens on the board in view from Tools, the palette or the board menu,
//! takes a scope (the whole board, the selection or chosen nets) and the
//! kinds of item, and lists per copper layer how many via and pad rings the
//! run would take off (or put back) before anything changes. OK runs it as
//! one undo step. The rings and the counts are
//! `signex_engine::pcb::board_tools` (`unused_pad_shapes_preview`,
//! `restore_pad_shapes`); the operand form is planned in the core
//! (`state/commands/pad_shapes.rs`).

pub(crate) mod preview;
mod update;

use std::collections::BTreeSet;
use std::path::PathBuf;

use signex_engine::pcb::board_tools::{PadShapeCount, PadShapeKinds, PadShapeScope};
use signex_types::pcb_copper_order::CopperOrder;
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use crate::app::BoardToolsMsg;

impl From<PadShapesMsg> for crate::app::Message {
    fn from(msg: PadShapesMsg) -> Self {
        Self::Pcb(crate::app::PcbMsg::PadShapes(msg))
    }
}

/// Which of the two tools the dialog runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadShapesMode {
    /// Remove Unused Pad Shapes.
    Remove,
    /// Restore Pad Shapes.
    Restore,
}

impl PadShapesMode {
    /// The mode a board Tools event opens; `None` for another tool.
    pub(crate) fn of(event: BoardToolsMsg) -> Option<Self> {
        match event {
            BoardToolsMsg::PadShapesRemoveRequested => Some(Self::Remove),
            BoardToolsMsg::PadShapesRestoreRequested => Some(Self::Restore),
            _ => None,
        }
    }

    /// The catalog command the dialog's OK runs.
    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::Remove => "remove_unused_pad_shapes",
            Self::Restore => "restore_pad_shapes",
        }
    }
}

/// What the run acts on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PadShapesScopeChoice {
    #[default]
    WholeBoard,
    /// The vias, pads and footprints selected when the dialog opened.
    Selection,
    /// The vias and pads of the ticked nets.
    Nets,
}

/// What happened in the dialog, namespaced under `PcbMsg::PadShapes` and
/// routed to `dispatch_pad_shapes_message`. The dialog opens from
/// `BoardToolsMsg::PadShapesRemoveRequested` and `PadShapesRestoreRequested`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadShapesMsg {
    ScopePicked(PadShapesScopeChoice),
    KindsPicked(PadShapeKinds),
    /// The Include outer layers (vias) box was ticked or unticked.
    OuterLayersToggled(bool),
    /// A net of the Chosen nets list was ticked or unticked, by number.
    NetToggled(u32),
    /// A copper layer of Restore's layer pick was ticked or unticked.
    LayerToggled(CopperLayer),
    ExecuteRequested,
    CancelRequested,
}

/// Why OK is off or did not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PadShapesProblem {
    /// The board opened read-only (a newer format).
    ReadOnly,
    /// The board changed after the preview was made; the preview is remade.
    Stale,
    /// The board engine refused the run; the reason as it gave it.
    Refused(String),
}

/// One net of the Chosen nets list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetChoice {
    pub number: u32,
    pub name: String,
}

/// The open dialog: the board, the options, and the preview made from
/// them at `revision`.
#[derive(Debug, Clone, PartialEq)]
pub struct PadShapesState {
    pub mode: PadShapesMode,
    pub board: PathBuf,
    pub board_name: String,
    pub scope: PadShapesScopeChoice,
    pub kinds: PadShapeKinds,
    /// Remove takes a via's ring off the outer layers too.
    pub include_outer: bool,
    /// The vias, pads and footprints selected when the dialog opened.
    pub selection: BTreeSet<Uuid>,
    /// The board's nets with a number, for the Chosen nets list.
    pub nets: Vec<NetChoice>,
    pub chosen_nets: BTreeSet<u32>,
    /// The board's copper layers, top to bottom, for Restore's layer pick.
    pub copper: CopperOrder,
    /// Restore's layers; none ticked puts the rings back on every layer.
    pub layers: BTreeSet<CopperLayer>,
    /// Per copper layer, the via and pad rings OK would change.
    pub preview: Vec<PadShapeCount>,
    pub revision: u64,
    pub problem: Option<PadShapesProblem>,
}

impl PadShapesState {
    /// The engine's scope for the options picked.
    pub fn scope(&self) -> PadShapeScope {
        let (ids, nets) = match self.scope {
            PadShapesScopeChoice::WholeBoard => (None, None),
            PadShapesScopeChoice::Selection => (Some(self.selection.clone()), None),
            PadShapesScopeChoice::Nets => (None, Some(self.chosen_nets.clone())),
        };
        PadShapeScope {
            ids,
            nets,
            kinds: self.kinds,
        }
    }

    /// Restore's layers for the engine: `None` for every layer.
    pub fn restore_layers(&self) -> Option<Vec<CopperLayer>> {
        (!self.layers.is_empty()).then(|| self.layers.iter().copied().collect())
    }

    /// Whether OK can run: the preview changes something and the board is
    /// not read-only. After a stale preview or a refusal it may run again.
    pub fn can_execute(&self) -> bool {
        !self.preview.is_empty() && self.problem != Some(PadShapesProblem::ReadOnly)
    }
}

#[cfg(test)]
mod dialog_tests;
#[cfg(test)]
mod tests;
