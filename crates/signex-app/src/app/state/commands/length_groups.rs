//! The length-matching groups of a named board (#2797): `set_length_group`
//! makes or changes one and `remove_length_group` removes one, each one undo
//! step. The Length Matching tab's fields plan with the same function
//! (`handlers/length_matching`).

use std::path::PathBuf;

use serde_json::json;
use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::length_match::{self, GroupEdit, LengthGroupRefusal};
use signex_i18n_ids::ids;
use signex_types::object_id::IdSource;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_length::LengthTopology;
use signex_types::pcb_options::BoardOptions;

use super::board::{BoardAnswer, BoardPlan, refuse_read_only};
use super::board_rooms::text;
use super::board_rules::options_command;
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_mm::{operand_mm, operand_mm_number, operand_mm_or_zero};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;
use crate::app::state::queries::groups_answer;

impl DocumentState {
    /// `set_length_group document=<board> name=<group> [rename=<name>]
    /// [target=<mm>] [tolerance=<mm>] [skew=<mm>] [topology=<word>]
    /// [members=<a,b,..>]` (`skew=` empty clears the skew; `target=` empty,
    /// alone or with `tolerance=` empty, drops the band of a group that keeps
    /// a skew, and a new group with a skew needs neither, #4365 item 1):
    /// the group as it is now.
    pub(super) fn plan_set_length_group(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands)?;
        let edit = group_edit(operands)?;
        refuse_read_only(board)?;
        let command = groups_command(board, |board| {
            length_match::set_group(board, &edit, || (&call.ids).next_id())
        })?;
        let now = edit.rename.unwrap_or(edit.name);
        let setup = self.drc_setup(self.board_project(&path, None));
        let answer = BoardAnswer::read(move |path, engine, _| {
            let rules = setup.rules(engine.board());
            groups_answer(path, engine.board(), Some(&now), rules.as_ref())
        });
        Ok(plan(path, command, answer))
    }

    /// `remove_length_group document=<board> name=<group>`: the groups left.
    pub(super) fn plan_remove_length_group(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands)?;
        let name = group_name(operands)?.to_string();
        refuse_read_only(board)?;
        let command = groups_command(board, |board| length_match::remove_group(board, &name))?;
        let setup = self.drc_setup(self.board_project(&path, None));
        let answer = BoardAnswer::read(move |path, engine, _| {
            let rules = setup.rules(engine.board());
            let mut answer = groups_answer(path, engine.board(), None, rules.as_ref());
            answer["removed"] = json!(name);
            answer
        });
        Ok(plan(path, command, answer))
    }
}

fn plan(board: PathBuf, command: Option<BoardCommand>, answer: BoardAnswer) -> CommandPlan {
    CommandPlan::Board(BoardPlan {
        board,
        commands: command.into_iter().collect(),
        label: Some(ids::PANELS_PAIRED_LENGTH_MATCHING),
        refused_as: None,
        logs_refusal: false,
        notices: Vec::new(),
        answer,
    })
}

/// The command that gives `board` the options `build` makes from it; `None`
/// when it has them.
pub(crate) fn groups_command(
    board: &PcbBoard,
    build: impl FnOnce(&PcbBoard) -> Result<BoardOptions, LengthGroupRefusal>,
) -> Result<Option<BoardCommand>, String> {
    let options = build(board).map_err(|refusal| refusal.to_string())?;
    Ok(options_command(board, options))
}

fn group_name(operands: &OperandValues) -> Result<&str, String> {
    text(operands, "name").ok_or_else(|| "name the group with `name`".to_string())
}

/// The edit the operands of `set_length_group` ask for.
fn group_edit(operands: &OperandValues) -> Result<GroupEdit, String> {
    let name = group_name(operands)?;
    let topology = match text(operands, "topology") {
        Some(word) => Some(
            LengthTopology::from_token(word)
                .ok_or_else(|| format!("`topology` is star, chain, fly_by or t, not `{word}`"))?,
        ),
        None => None,
    };
    Ok(GroupEdit {
        name: name.to_string(),
        rename: text(operands, "rename").map(str::to_string),
        target_mm: mm_operand(operands, "target", operand_mm, "above 0 mm")?,
        tolerance_mm: mm_operand(operands, "tolerance", operand_mm_or_zero, "0 mm or more")?,
        clear_band: band_cleared(operands)?,
        topology,
        skew_mm: skew_operand(operands)?,
        members: text(operands, "members")
            .map(|list| list.split(',').map(|m| m.trim().to_string()).collect()),
    })
}

/// `name` as a length in mm, read by `read` (one of the `operand_mm`
/// readers; `band` says what it takes); `None` when not given.
fn mm_operand(
    operands: &OperandValues,
    name: &str,
    read: fn(&str) -> Option<f64>,
    band: &str,
) -> Result<Option<f64>, String> {
    let Some(text) = text(operands, name) else {
        return Ok(None);
    };
    read(text)
        .map(Some)
        .ok_or_else(|| format!("`{name}` is a length {band} the board can store, not `{text}`"))
}

/// Whether operand `name` is given with no text: it clears its value.
fn is_given_empty(operands: &OperandValues, name: &str) -> bool {
    matches!(operands.get(name), Some(OperandValue::Text(text)) if text.trim().is_empty())
}

/// Whether the operands drop the band (#4365 item 1): `target=` empty,
/// alone or with `tolerance=` empty. An emptied band field beside a value
/// for the other, or `tolerance=` empty alone, is refused, so no value
/// given is silently dropped.
fn band_cleared(operands: &OperandValues) -> Result<bool, String> {
    let given = |name: &str| operands.contains_key(name);
    let (target, tolerance) = (
        is_given_empty(operands, "target"),
        is_given_empty(operands, "tolerance"),
    );
    match (target, tolerance) {
        (false, false) => Ok(false),
        (true, true) => Ok(true),
        (true, false) if !given("tolerance") => Ok(true),
        (true, false) => Err(
            "`target=` empty drops the band, so it takes no `tolerance`: give `tolerance=` empty too, or a target"
                .into(),
        ),
        (false, true) if given("target") => Err(
            "`tolerance=` empty is not a tolerance: give one, or drop the band with `target=` empty"
                .into(),
        ),
        (false, true) => Err(
            "`tolerance=` empty is not a tolerance: drop the band with `target=` empty".into(),
        ),
    }
}

/// The `skew` operand (#4366): not given keeps the skew, given empty clears
/// it, a number sets it. A value below zero or not a number is the engine's
/// to refuse; text that is no number at all is refused here.
fn skew_operand(operands: &OperandValues) -> Result<Option<Option<f64>>, String> {
    let Some(OperandValue::Text(text)) = operands.get("skew") else {
        return Ok(None);
    };
    if text.trim().is_empty() {
        return Ok(Some(None));
    }
    operand_mm_number(text)
        .map(|mm| Some(Some(mm)))
        .ok_or_else(|| format!("`skew` is a length in mm, not `{}`", text.trim()))
}
