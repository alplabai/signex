//! The routing tools and the Via tool from their operands (#2470): a board
//! routed net by net through the interactive router, on the board `document`
//! names. Each is one undo step. Its answer lists the tracks, vias and pads
//! it made and waits for the check of that copper (`board_then_check`). See
//! `docs/CLI.md`, "Routing a board".

use std::collections::BTreeSet;
use std::path::PathBuf;

use signex_engine::pcb::{BoardCommand, BoardEngine};
use signex_i18n_ids::{MessageId, Translatable, ids};
use signex_types::object_id::IdSource;
use signex_types::pcb::PcbBoard;

use super::answer::{RouteAnswer, via_answer};
use super::operands::{route_order, via_order};
use super::order::{PlannedRoute, RouteMade, plan_route};
use super::route_tool::RouteTool;
use super::via::{VIA_TOOL, add_via, plan_via};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::commands::board_then_check::{AskedCopper, BoardThenCheckPlan, CopperAsk};
use crate::app::state::commands::{BoardAnswer, BoardPlan, CommandCall, CommandPlan, PlanRefusal};

impl DocumentState {
    /// `place_board_track document=.. start=.. end=.. [through=..] [layer=..]
    /// [width=..] [net=..] [corner=..] [dry_run=..]`.
    pub(in crate::app::state::commands) fn plan_place_board_track(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_order(self, call, operands, RouteTool::Track)
    }

    /// `place_board_quick_route`, as `place_board_track`: straight legs at
    /// the rule width, other nets not avoided.
    pub(in crate::app::state::commands) fn plan_place_board_quick_route(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_order(self, call, operands, RouteTool::QuickRoute)
    }

    /// `place_board_route`, as `place_board_track` with
    /// `mode=walkaround|shove`.
    pub(in crate::app::state::commands) fn plan_place_board_route(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_order(self, call, operands, RouteTool::Interactive)
    }

    /// `place_board_diff_pair document=.. net=.. start=.. end=..
    /// [through=..] [layer=..] [corner=..] [dry_run=..]`.
    pub(in crate::app::state::commands) fn plan_place_board_diff_pair(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_order(self, call, operands, RouteTool::DiffPair)
    }

    /// `place_board_multi_route document=.. nets=a,b,.. start=.. end=..
    /// [through=..] [layer=..] [corner=..] [dry_run=..]`.
    pub(in crate::app::state::commands) fn plan_place_board_multi_route(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_order(self, call, operands, RouteTool::MultiRoute)
    }

    /// `place_board_via document=.. at=.. [net=..] [layers=..]
    /// [via_diameter=..] [via_drill=..] [dry_run=..]`.
    pub(in crate::app::state::commands) fn plan_place_board_via(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.editable_output_board(call, operands)?;
        let order = via_order(board, operands).map_err(PlanRefusal::Named)?;
        let new_id = || (&call.ids).next_id();
        let via = plan_via(board, &order, &new_id).map_err(PlanRefusal::Named)?;
        let commands = vec![add_via(&via)];
        let limit = self.board_coordinate_limit(&path);
        // The via is new copper, so no check of the board before is needed.
        let check = CopperAsk {
            rules: None,
            preview: (order.dry_run).then(|| dry_board(board, limit, &commands)),
            copper: AskedCopper::Made {
                items: BTreeSet::from([via.uuid.to_string()]),
                before: None,
            },
        };
        let dry_run = order.dry_run;
        let answer =
            BoardAnswer::read(move |path, engine, _| via_answer(path, engine, &via, dry_run));
        Ok(landing(path, VIA_TOOL, commands, answer, check))
    }
}

/// The route the operands ask `tool` for.
fn plan_order(
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
    tool: RouteTool,
) -> Result<CommandPlan, PlanRefusal> {
    let (path, board) = docs.editable_output_board(call, operands)?;
    let order = route_order(board, operands, tool).map_err(PlanRefusal::Named)?;
    let (rules, classes) = docs.board_design_rules(&path, board).map_err(|why| {
        PlanRefusal::Named(Translatable::new(ids::PCB_ROUTE_NO_RULES).arg("why", why))
    })?;
    let new_id = || (&call.ids).next_id();
    let PlannedRoute {
        made,
        commands,
        removed,
        glossed,
        gloss_skipped,
    } = plan_route(board, (&rules, &classes), &order, &new_id).map_err(PlanRefusal::Named)?;
    let limit = docs.board_coordinate_limit(&path);
    // The board before is checked too only when the route pushes existing
    // tracks: their findings from before are then not listed.
    let check = CopperAsk {
        rules: Some(rules),
        preview: (order.dry_run).then(|| dry_board(board, limit, &commands)),
        copper: AskedCopper::Made {
            items: route_copper(&made),
            before: (!made.draft.shoved.is_empty()).then(|| board.clone()),
        },
    };
    let answer = RouteAnswer {
        made,
        removed,
        glossed,
        gloss_skipped,
        dry_run: order.dry_run,
    };
    let answer = BoardAnswer::read(move |path, engine, _| answer.of(path, engine));
    Ok(landing(path, tool.name(), commands, answer, check))
}

/// The plan that lands `commands` in one undo step named after `tool`, or
/// for a dry run lands nothing, and answers once `check` has run.
fn landing(
    board: PathBuf,
    tool: MessageId,
    commands: Vec<BoardCommand>,
    answer: BoardAnswer,
    check: CopperAsk,
) -> CommandPlan {
    let commands = if check.preview.is_some() {
        Vec::new()
    } else {
        commands
    };
    CommandPlan::BoardThenCheck(BoardThenCheckPlan {
        edit: BoardPlan {
            board,
            commands,
            label: Some(tool),
            refused_as: Some(ids::PCB_ROUTE_ORDER_NOT_PLACED),
            logs_refusal: false,
            notices: Vec::new(),
            answer,
        },
        tool: Some(tool),
        check: Box::new(check),
    })
}

/// For a dry run, the board `commands` would leave of `board`, run on a
/// copy held to the board's coordinate `limit` (#4227) so the answer can be
/// checked; why not, when they would not apply.
fn dry_board(board: &PcbBoard, limit: f64, commands: &[BoardCommand]) -> Result<PcbBoard, String> {
    let mut scratch = BoardEngine::new(board.clone(), 0);
    scratch.set_coordinate_limit(Some(limit));
    scratch
        .execute_batch(commands.to_vec())
        .map_err(|error| format!("the command would not apply: {error}"))?;
    Ok(scratch.into_board())
}

/// The ids of the copper a route made or moved, as a finding's `items`
/// writes them: its tracks and vias, and the tracks of other nets it
/// pushed, which keep their ids.
pub(crate) fn route_copper(made: &RouteMade) -> BTreeSet<String> {
    let draft = &made.draft;
    let tracks = draft.tracks.iter().map(|track| track.uuid);
    let vias = draft.vias.iter().map(|via| via.uuid);
    let pushed = draft.shoved.iter().map(|track| track.uuid);
    tracks
        .chain(vias)
        .chain(pushed)
        .map(|id| id.to_string())
        .collect()
}
