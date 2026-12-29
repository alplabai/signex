//! The plan of a board edit, and what the board commands share: the board a
//! call names, in the words each command uses, and the answer read from the
//! board the run left.

use std::path::{Path, PathBuf};

use pcb_geom::BoardTextField;
use serde_json::Value;
use signex_engine::pcb::{BoardCommand, BoardEngine};
use signex_i18n_ids::{MessageId, Translatable, ids};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::{
    CommandCall, CommandPlan, PlanRefusal, board_items, board_layers, board_outline, board_rules,
    footprints, named,
};
use crate::app::core::event::Notice;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;
use crate::app::state::queries::panel_state;

/// Board commands, run as one undo step.
#[derive(Debug)]
pub(crate) struct BoardPlan {
    pub(crate) board: PathBuf,
    /// None when the edit would change nothing: then nothing is run.
    pub(crate) commands: Vec<BoardCommand>,
    /// The name of the undo step, if it has one.
    pub(crate) label: Option<MessageId>,
    /// The refusal that gives a failed run's reason as its `$why`; without
    /// one the reason is said as it is.
    pub(crate) refused_as: Option<MessageId>,
    /// Said once the run has landed; not when it changed nothing.
    pub(crate) notices: Vec<Notice>,
    pub(crate) answer: BoardAnswer,
}

/// What a board command answers. A run fills in `changed` where the answer
/// has it; with nothing to run the answer stands as it is.
#[derive(Debug)]
pub(crate) enum BoardAnswer {
    /// Known before the run.
    Planned(Value),
    /// Read from the board as the run left it.
    Read(BoardRead),
}

/// What an answer reads from the board.
#[derive(Debug)]
pub(crate) enum BoardRead {
    LayerStack,
    /// The board outline, and whether it took the place of another.
    Outline {
        replaced: bool,
    },
    Panel,
    ViaSpans(Vec<Uuid>),
    /// The per-layer copper sizes of vias or pads.
    LayerSizes(Vec<Uuid>),
    PadShapes(Vec<Uuid>),
    PadThermals(Vec<Uuid>),
    PourThermals(Vec<Uuid>),
    TeardropRule,
    PadTeardrops(Vec<Uuid>),
    Footprint(Uuid),
    Footprints(Vec<Uuid>),
    FootprintText {
        footprint: Uuid,
        which: BoardTextField,
        /// As the board stores it.
        designator: String,
    },
}

impl BoardRead {
    /// The answer from the board of `engine`, held at `path`.
    pub(crate) fn answer(&self, path: &Path, engine: &BoardEngine) -> Value {
        let board = engine.board();
        match self {
            Self::LayerStack => board_layers::stack_answer(path, board),
            Self::Outline { replaced } => board_outline::outline_answer(path, engine, *replaced),
            Self::Panel => {
                let mut answer = panel_state(path, engine);
                answer["changed"] = false.into();
                answer
            }
            Self::ViaSpans(vias) => board_items::via_spans(path, board, vias),
            Self::LayerSizes(items) => board_items::layer_sizes(path, board, items),
            Self::PadShapes(pads) => board_items::pad_shapes(path, board, pads),
            Self::PadThermals(pads) => board_rules::pad_thermals(path, board, pads),
            Self::PourThermals(pours) => board_rules::pour_thermals(path, board, pours),
            Self::TeardropRule => board_rules::teardrop_rule(path, board),
            Self::PadTeardrops(pads) => board_rules::pad_teardrops(path, board, pads),
            Self::Footprint(id) => {
                footprints::edited(path, footprints::footprint_answer(board, *id))
            }
            Self::Footprints(ids) => footprints::edited(path, footprints::listed(board, ids)),
            Self::FootprintText {
                footprint,
                which,
                designator,
            } => footprints::edited(
                path,
                footprints::text_answer(board, *footprint, *which, designator),
            ),
        }
    }
}

/// The plan of an edit in an undo step named `label`. A board opened
/// read-only refuses it once it has something to run.
pub(super) fn labelled_edit(
    path: &Path,
    board: &PcbBoard,
    commands: impl IntoIterator<Item = BoardCommand>,
    label: MessageId,
    answer: BoardAnswer,
) -> Result<CommandPlan, PlanRefusal> {
    let commands: Vec<BoardCommand> = commands.into_iter().collect();
    if !commands.is_empty() && is_read_only(board) {
        let reason = Translatable::new(ids::PCB_PRIM_READ_ONLY);
        return Err(PlanRefusal::Named(reason));
    }
    Ok(CommandPlan::Board(BoardPlan {
        board: path.to_path_buf(),
        commands,
        label: Some(label),
        refused_as: None,
        notices: Vec::new(),
        answer,
    }))
}

/// Whether the board was written by a newer Signex and takes no edit.
pub(super) fn is_read_only(board: &PcbBoard) -> bool {
    board.unknown.newer_minor_source.is_some()
}

/// `ids`: the items an edit acts on.
pub(super) fn item_ids(operands: &OperandValues) -> Result<&[Uuid], String> {
    match operands.get("ids") {
        Some(OperandValue::Targets(ids)) => Ok(ids),
        _ => Err("the operand `ids` is needed".to_string()),
    }
}

fn names_document(operands: &OperandValues) -> bool {
    matches!(operands.get("document"), Some(OperandValue::Document(_)))
}

impl DocumentState {
    /// The open board the call of `what` names. Refused with `what` in the
    /// reason.
    pub(super) fn board_for<'a>(
        &'a self,
        call: &'a CommandCall,
        operands: &OperandValues,
        what: &str,
    ) -> Result<(&'a Path, &'a PcbBoard), PlanRefusal> {
        if !names_document(operands) {
            return Err(format!("{what} needs the operand `document`").into());
        }
        let entry = named(call)?;
        let path = match &entry.key {
            Some(DocumentKey::Pcb(path)) => Some(path.as_path()),
            None => None,
            Some(_) => {
                let kind = entry.kind.as_str();
                let reason = format!("{what} acts on a board, and {} is a {kind}", entry.name);
                return Err(reason.into());
            }
        };
        path.and_then(|path| Some((path, self.pcb_board(path)?)))
            .ok_or_else(|| format!("{} is not open; open it first", entry.name).into())
    }

    /// The open board the call names, in the words of the board outputs
    /// ([`Self::output_board_of`]).
    pub(super) fn output_board<'a>(
        &'a self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<(PathBuf, &'a PcbBoard), String> {
        if !names_document(operands) {
            return Err("needs the operand `document`".to_string());
        }
        let path = self.output_board_of(named(call)?)?;
        let board = self.pcb_board(&path).ok_or("the board is not open")?;
        Ok((path, board))
    }
}
