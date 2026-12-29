//! `gloss_selected_routes` (#2408): the corners of the tracks named, cut on
//! the board the call names. The menu row runs it on the selection.

use std::collections::BTreeSet;

use signex_engine::pcb::board_tools::{ToolRefusal, gloss_tracks};
use signex_i18n_ids::{Translatable, ids};
use uuid::Uuid;

use crate::app::core::operand_value::OperandValues;
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;
use crate::app::state::commands::board::{BoardAnswer, BoardPlan};
use crate::app::state::commands::{CommandCall, CommandPlan, PlanRefusal, named, targets};

impl DocumentState {
    /// `gloss_selected_routes document=.. ids=<tracks>`. Refused whole when
    /// an id names no track of the board (#2326), or when the clearance the
    /// tracks keep cannot be read.
    pub(in crate::app::state::commands) fn plan_gloss_selected_routes(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let entry = named(call)?;
        let path = match &entry.key {
            Some(DocumentKey::Pcb(path)) => path,
            Some(_) => {
                let kind = entry.kind.as_str();
                let reason = format!("this acts on a board, and {} is a {kind}", entry.name);
                return Err(reason.into());
            }
            None => {
                let name = &entry.name;
                let reason =
                    format!("{name} is referenced by a project but not loaded; open it first");
                return Err(reason.into());
            }
        };
        let board = self
            .pcb_board(path)
            .ok_or_else(|| format!("no board is open at {}", path.display()))?;
        let tracks = targets(operands);
        let is_track = |id: Uuid| board.segments.iter().any(|s| s.uuid == id);
        if let Some(id) = tracks.iter().find(|id| !is_track(**id)) {
            let reason = Translatable::new(ids::BOARD_TARGET_UNKNOWN).arg("id", id.to_string());
            return Err(PlanRefusal::Named(reason));
        }
        let (rules, _) = self
            .board_design_rules(path, board)
            .map_err(|why| ToolRefusal::Rules(why).to_string())?;
        let tracks: BTreeSet<Uuid> = tracks.iter().copied().collect();
        let edit = gloss_tracks(board, &tracks, |a, b| rules.net_pair_clearance(a, b))
            .map_err(|refusal| refusal.to_string())?;
        let report = serde_json::to_value(&edit.report).map_err(|error| error.to_string())?;
        Ok(CommandPlan::Board(BoardPlan {
            board: path.clone(),
            commands: edit.commands,
            label: None,
            refused_as: None,
            logs_refusal: false,
            notices: Vec::new(),
            // Not `Planned`: the run would write over the report's own
            // `changed`, the ids of the tracks cut.
            answer: BoardAnswer::read(move |_, _, _| report),
        }))
    }
}
