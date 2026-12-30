//! `align_left document=.. ids=<objects>` and its siblings (#2326): the
//! objects `ids` names, by uuid, on an open sheet, or the footprints on an
//! open board, lined up as one undo step; never the person's selection.

use std::collections::BTreeSet;
use std::path::Path;

use signex_engine::Engine;
use signex_engine::pcb::align::{AlignTo, align_commands};
use signex_i18n_ids::ids;
use signex_types::pcb::PcbBoard;

use super::arrange::align_command;
use super::selection::{answer_passing_over, refuse_given};
use super::sheet_targets::{footprint_targets, named_items, named_targets, names_where};
use super::{
    AskedAs, BoardAnswer, BoardPlan, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer,
    SheetPlan,
};

use crate::app::core::event::{Notice, NoticeLevel, locked_skips};
use crate::app::core::locked_items::locked_items_pruned;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_align_left(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_align(call, operands, AlignTo::Left)
    }

    pub(super) fn plan_align_right(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_align(call, operands, AlignTo::Right)
    }

    pub(super) fn plan_align_top(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_align(call, operands, AlignTo::Top)
    }

    pub(super) fn plan_align_bottom(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_align(call, operands, AlignTo::Bottom)
    }

    pub(super) fn plan_align_horizontal_centers(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_align(call, operands, AlignTo::HorizontalCenters)
    }

    pub(super) fn plan_align_vertical_centers(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_align(call, operands, AlignTo::VerticalCenters)
    }

    pub(super) fn plan_distribute_horizontally(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_align(call, operands, AlignTo::DistributeHorizontally)
    }

    pub(super) fn plan_distribute_vertically(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_align(call, operands, AlignTo::DistributeVertically)
    }

    pub(super) fn plan_align_to_grid(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_align(call, operands, AlignTo::Grid)
    }

    fn plan_align(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        to: AlignTo,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_on_sheet_or_board(
            call,
            ids::ARRANGE_DOCUMENT_NOT_OPEN,
            |engine, path| align_on_sheet(engine, path, operands, to),
            |board, path| align_on_board(board, path, operands, to),
        )
    }
}

/// Whether wires follow what moves: `keep_wires`, true when left out.
pub(super) fn keeps_wires(operands: &OperandValues) -> bool {
    !matches!(operands.get("keep_wires"), Some(OperandValue::Bool(false)))
}

/// The grid a sheet command works on: `grid_spacing`, or without it the grid
/// of the sheet named, never that of the person's window.
pub(super) fn sheet_grid_mm(engine: &Engine, operands: &OperandValues) -> f64 {
    match operands.get("grid_spacing") {
        Some(OperandValue::Length(mm)) => *mm,
        _ => engine.document().grid_mm,
    }
}

/// Line up the objects named on the sheet at `path`. A locked object, and a
/// part on a locked wire, stays and still sets the line, as for a person; how
/// an agent's call should take one is asked (#2326), and here is the one place
/// to change it. The answer names what stayed: a locked object as Messages
/// does, one no alignment moves by its uuid.
fn align_on_sheet(
    engine: &Engine,
    path: &Path,
    operands: &OperandValues,
    to: AlignTo,
) -> Result<SheetPlan, PlanRefusal> {
    let targets = named_targets(operands);
    let items = named_items(engine, &targets)?;
    let grid_mm = sheet_grid_mm(engine, operands);
    let command = align_command(engine, &items, to, keeps_wires(operands), grid_mm);
    let (kept, skipped) = locked_items_pruned(engine, command.clone().into_iter().collect());
    // A drawing, a sheet symbol, a text of a part and the like have no single
    // point to line up.
    let without_point = names_where(&targets, &items, |item| {
        engine.selection_anchors(&[*item]).is_empty()
    });
    let passed_over: Vec<String> = skipped.iter().cloned().chain(without_point).collect();
    let answer = answer_passing_over(path, &targets, &passed_over);
    // The run names what it skips; with nothing left to move there is none.
    let (commands, notices) = if kept.is_empty() {
        let line = locked_skips(&skipped).map(|text| Notice::new(NoticeLevel::Warning, text));
        (Vec::new(), line.into_iter().collect())
    } else {
        (command.into_iter().collect(), Vec::new())
    };
    Ok(SheetPlan {
        sheet: path.to_path_buf(),
        commands,
        answer: SheetAnswer::Planned(answer),
        shown: RunShown::COMMAND_PROPERTIES_KEPT,
        asked: AskedAs::Click,
        notices,
    })
}

/// Line up the footprints named on the board at `path` by their origins. An
/// unknown or a locked one refuses the whole command, in the placement's
/// words.
fn align_on_board(
    board: &PcbBoard,
    path: &Path,
    operands: &OperandValues,
    to: AlignTo,
) -> Result<BoardPlan, PlanRefusal> {
    refuse_given(operands, &["keep_wires", "grid_spacing"], "a board")?;
    let targets = footprint_targets(operands)?;
    let footprints: BTreeSet<_> = targets.iter().copied().collect();
    let commands = align_commands(board, &footprints, to).map_err(|refusal| refusal.to_string())?;
    Ok(BoardPlan {
        board: path.to_path_buf(),
        commands,
        label: None,
        refused_as: None,
        logs_refusal: false,
        notices: Vec::new(),
        answer: BoardAnswer::Planned(answer_passing_over(path, targets, &[])),
    })
}

#[cfg(test)]
#[path = "align_tests.rs"]
mod tests;
