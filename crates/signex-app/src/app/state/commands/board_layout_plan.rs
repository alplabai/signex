//! `layout_plan_set document=<board> stage=<stage> [<setting>=<list>]...
//! [remove=true]` (#2942): one stage of the board's layout plan as one undo
//! step, answered with the plan as `layout_plan_get` reads it and whether it
//! changed. The plan is not checked by DRC, so the board's DRC run stays
//! current over the step; the router keeps it. See `docs/CLI.md`, "Layout
//! plan".

use serde_json::json;
use signex_drc::layout_plan::is_known_rule;
use signex_engine::pcb::BoardCommand;
use signex_i18n_ids::ids;
use signex_types::pcb_layout_plan::{LayoutPlan, LayoutSetting, LayoutStage};

use super::board::{BoardAnswer, BoardPlan, refused_under};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::queries::{flag, plan_answer_of, plan_net_classes, requirement_ids, text};

impl DocumentState {
    pub(super) fn plan_layout_plan_set(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.layout_stage_edit(call, operands)
            .map(CommandPlan::Board)
            .map_err(|why| refused_under(ids::PCB_BOARD_LAYOUT_PLAN_REFUSED, why.into()))
    }

    fn layout_stage_edit(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<BoardPlan, String> {
        let (path, board) = self.output_board(call, operands)?;
        let held = &board.options.layout_plan;
        let (stage, layout_plan) = edited_plan(held, operands)?;
        let command = (layout_plan != *held).then(|| {
            let mut options = board.options.clone();
            options.layout_plan = layout_plan;
            BoardCommand::SetBoardOptions {
                options: Box::new(options),
            }
        });
        // Of the project, which the step leaves as it is.
        let requirements = requirement_ids(self, &path);
        let net_classes = plan_net_classes(self, &path).to_vec();
        let answer = BoardAnswer::read(move |path, engine, changed| {
            let mut answer = plan_answer_of(path, engine, &net_classes, &requirements);
            answer["stage"] = json!(stage.token());
            answer["changed"] = json!(changed);
            answer
        });
        Ok(BoardPlan {
            board: path,
            commands: command.into_iter().collect(),
            label: Some(ids::PCB_BOARD_LAYOUT_PLAN_UNDO),
            refused_as: Some(ids::PCB_BOARD_LAYOUT_PLAN_REFUSED),
            logs_refusal: false,
            notices: Vec::new(),
            answer,
        })
    }
}

/// The plan `operands` ask for, from the board's `plan`: the stage cleared
/// (`remove=true`) or each of its settings given set. A setting of another
/// stage, an unknown stage, a built-in rule this build does not have, or
/// nothing to set is refused.
fn edited_plan(
    plan: &LayoutPlan,
    operands: &OperandValues,
) -> Result<(LayoutStage, LayoutPlan), String> {
    let stages: Vec<&str> = LayoutStage::ALL.iter().map(|s| s.token()).collect();
    let stage = text(operands, "stage")
        .and_then(LayoutStage::from_token)
        .ok_or_else(|| format!("`stage` is one of {}", stages.join(", ")))?;
    let given: Vec<(LayoutSetting, &str)> = LayoutSetting::ALL
        .into_iter()
        .filter_map(|setting| text(operands, setting.operand()).map(|value| (setting, value)))
        .collect();
    if let Some((setting, _)) = given.iter().find(|(s, _)| s.stage() != stage) {
        return Err(format!(
            "`{}` is a setting of the {} stage, not of {}",
            setting.operand(),
            setting.stage().token(),
            stage.token()
        ));
    }
    let mut edited = plan.clone();
    if flag(operands, "remove") == Some(true) {
        if !given.is_empty() {
            return Err("`remove` clears the whole stage; give it no setting".into());
        }
        edited.clear(stage);
        return Ok((stage, edited));
    }
    if given.is_empty() {
        let names: Vec<&str> = stage.settings().map(|s| s.operand()).collect();
        return Err(format!(
            "give a setting of the {} stage ({}) or `remove=true`",
            stage.token(),
            names.join(", ")
        ));
    }
    for (setting, value) in given {
        edited.set(setting, value).map_err(|e| e.0)?;
    }
    if let Some(rule) = edited.checks.rules.iter().find(|id| !is_known_rule(id)) {
        return Err(format!("`{rule}` is not a DRC rule of this build"));
    }
    Ok((stage, edited))
}
