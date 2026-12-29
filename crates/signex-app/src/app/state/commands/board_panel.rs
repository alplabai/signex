//! Panelisation of a named board (#2410): `remove_board_panel` and
//! `set_board_panel`. The Tools rows and the Panel section of Properties
//! plan with the same functions. A panel that does not lay out on the
//! board's outline is refused before it runs. Rules: `docs/PANELISATION.md`.

use std::path::PathBuf;

use signex_engine::pcb::BoardCommand;
use signex_i18n_ids::{Translatable, ids};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_panel::{BoardPanel, PanelError, PanelField};

use super::board::{BoardAnswer, BoardPlan, BoardRead};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

impl DocumentState {
    /// `remove_board_panel document=<board>`: the board on its own again;
    /// refused for a board without a panel.
    pub(super) fn plan_remove_board_panel(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands)?;
        let command = remove_panel(board).map_err(PlanRefusal::Named)?;
        Ok(plan(path, Some(command)))
    }

    /// `set_board_panel document=<board> field=<setting> value=<text>`: one
    /// setting, a whole number, a length in mm, or `mouse_bites` / `v_score`.
    pub(super) fn plan_set_board_panel(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands)?;
        let Some(field) = text(operands, "field").and_then(PanelField::from_id) else {
            let known: Vec<&str> = PanelField::ALL.iter().map(|f| f.id()).collect();
            return Err(format!("`field` is one of {}", known.join(", ")).into());
        };
        let value =
            text(operands, "value").ok_or_else(|| "needs the operand `value`".to_string())?;
        let command = edit_panel(board, |panel| field.set_text(panel, value))?;
        Ok(plan(path, command))
    }
}

fn plan(board: PathBuf, command: Option<BoardCommand>) -> CommandPlan {
    CommandPlan::Board(BoardPlan {
        board,
        commands: command.into_iter().collect(),
        label: Some(ids::BOARD_PANEL_UNDO),
        refused_as: None,
        notices: Vec::new(),
        answer: BoardAnswer::Read(BoardRead::Panel),
    })
}

/// The command that takes the panel of `board` away.
pub(crate) fn remove_panel(board: &PcbBoard) -> Result<BoardCommand, Translatable> {
    if board.options.panel.is_none() {
        return Err(Translatable::new(ids::BOARD_PANEL_NOTHING_TO_REMOVE));
    }
    Ok(BoardCommand::SetBoardPanel { panel: None })
}

/// The command that gives `board` its panel as `edit` leaves it; `None` when
/// `edit` says it changed nothing. Refused for a board without a panel.
pub(crate) fn edit_panel(
    board: &PcbBoard,
    edit: impl FnOnce(&mut BoardPanel) -> Result<bool, PanelError>,
) -> Result<Option<BoardCommand>, String> {
    let Some(mut panel) = board.options.panel else {
        return Err("the board has no panel: run panelize_board first".to_string());
    };
    if !edit(&mut panel).map_err(|e| e.to_string())? {
        return Ok(None);
    }
    panel.check().map_err(|e| e.to_string())?;
    set_panel(board, panel)
}

/// The command that gives `board` the panel `panel`; `None` when it has it.
/// Refused when it does not lay out on the board's outline.
pub(crate) fn set_panel(
    board: &PcbBoard,
    panel: BoardPanel,
) -> Result<Option<BoardCommand>, String> {
    if board.options.panel == Some(panel) {
        return Ok(None);
    }
    pcb_geom::panel::layout(&board.outline, &panel).map_err(|e| e.to_string())?;
    Ok(Some(BoardCommand::SetBoardPanel {
        panel: Some(Box::new(panel)),
    }))
}
