//! `set_layer_color` and `reset_layer_colors` (#2363): the colours a board
//! gives its layers. They are board data, saved with it: one undo step. The
//! Layers panel and the layer tab menu make the same change
//! (`handlers/pcb_view.rs`).

use std::path::{Path, PathBuf};

use signex_engine::pcb::BoardCommand;
use signex_i18n_ids::{Translatable, ids};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb_layer::PcbLayer;
use signex_types::pcb_options::{BoardOptions, takes_layer_color};
use signex_types::theme::Color;

use super::board::is_read_only;
use super::{BoardAnswer, BoardPlan, CommandCall, CommandPlan, PlanRefusal, named};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document::DocumentKey;
use crate::app::document_ids::DocumentEntry;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

/// A change of a board's layer colours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LayerColorChange {
    /// `layer` in `color`, or (`None`) in the palette's again.
    Set {
        layer: PcbLayer,
        color: Option<Color>,
    },
    /// Every layer in the palette's colour again.
    ResetAll,
}

impl LayerColorChange {
    /// Make the change in `options`; whether it changed anything.
    pub(crate) fn apply(self, options: &mut BoardOptions) -> bool {
        match self {
            Self::Set { layer, color } => options.set_layer_color(layer, color),
            Self::ResetAll => {
                let had = !options.layer_colors.is_empty();
                options.layer_colors.clear();
                had
            }
        }
    }
}

impl DocumentState {
    /// `set_layer_color document=<board> layer=<layer> [color=#rrggbb]`;
    /// without `color`, the palette's colour again.
    pub(super) fn plan_set_layer_color(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.refuse_read_only_colors(call, operands)?;
        let board = strip_board(named(call)?)?;
        let layer = strip_layer(text(operands, "layer").unwrap_or_default())?;
        if !takes_layer_color(layer) {
            let reason = "the board view cannot recolour this layer yet";
            return Err(reason.to_string().into());
        }
        let color = match operands.get("color") {
            Some(OperandValue::Color(r, g, b)) => Some(Color::new(*r, *g, *b, 0xFF)),
            _ => None,
        };
        self.plan_layer_colors(&board, LayerColorChange::Set { layer, color })
    }

    /// `reset_layer_colors document=<board>`.
    pub(super) fn plan_reset_layer_colors(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.refuse_read_only_colors(call, operands)?;
        let board = strip_board(named(call)?)?;
        self.plan_layer_colors(&board, LayerColorChange::ResetAll)
    }

    /// Refuse a read-only board (#2684) before anything else is looked at. A
    /// board the call does not name is refused later, in the strip's words.
    fn refuse_read_only_colors(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<(), PlanRefusal> {
        match self.output_board(call, operands) {
            Ok((_, board)) if is_read_only(board) => {
                let reason = Translatable::new(ids::PCB_LAYERS_COLOUR_READ_ONLY);
                Err(PlanRefusal::Named(reason))
            }
            _ => Ok(()),
        }
    }

    fn plan_layer_colors(
        &self,
        path: &Path,
        change: LayerColorChange,
    ) -> Result<CommandPlan, PlanRefusal> {
        let board = self
            .pcb_board(path)
            .ok_or_else(|| "the board is not open".to_string())?;
        let mut options = board.options.clone();
        let command = change
            .apply(&mut options)
            .then(|| BoardCommand::SetBoardOptions {
                options: Box::new(options),
            });
        Ok(CommandPlan::Board(BoardPlan {
            board: path.to_path_buf(),
            commands: command.into_iter().collect(),
            label: Some(ids::PCB_BOARD_OPTIONS_UNDO),
            refused_as: Some(ids::PCB_BOARD_OPTIONS_REFUSED),
            logs_refusal: true,
            notices: Vec::new(),
            answer: BoardAnswer::Ran,
        }))
    }
}

/// The board a command of the layer strip names, in the strip's words.
pub(crate) fn strip_board(entry: &DocumentEntry) -> Result<PathBuf, String> {
    match &entry.key {
        Some(DocumentKey::Pcb(path)) => Ok(path.clone()),
        Some(_) => Err(format!(
            "the layer strip belongs to a board, and {} is a {}",
            entry.name,
            entry.kind.as_str()
        )),
        None => Err(format!(
            "{} is referenced by a project but not loaded; open it first",
            entry.name
        )),
    }
}

/// A board layer by its name in the board file.
pub(crate) fn strip_layer(token: &str) -> Result<PcbLayer, String> {
    let token = token.trim();
    parse_pcb_layer(token).ok_or_else(|| {
        format!(
            "`{token}` is not a board layer: name it as the board file does, e.g. `BottomCopper`"
        )
    })
}
