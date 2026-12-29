//! `gloss_selected_routes` (#2408): the corners of the tracks named, cut on
//! the board the call names. The menu row runs it on the selection.

use std::collections::BTreeSet;

use signex_engine::pcb::board_tools::gloss_tracks;
use uuid::Uuid;

use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::commands::board_outline::tools_board;
use crate::app::state::commands::board_tools::{
    clearance_rules, is_track, plan_tool, refuse_unknown,
};
use crate::app::state::commands::{CommandCall, CommandPlan, PlanRefusal, targets};

impl DocumentState {
    /// `gloss_selected_routes document=.. ids=<tracks>`. Refused whole when
    /// an id names no track of the board (#2326), or when the clearance the
    /// tracks keep cannot be read.
    pub(in crate::app::state::commands) fn plan_gloss_selected_routes(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = tools_board(self, call)?;
        let tracks = targets(operands);
        refuse_unknown(tracks, |id| is_track(board, id))?;
        let rules = clearance_rules(self, path, board)?;
        let tracks: BTreeSet<Uuid> = tracks.iter().copied().collect();
        let built = gloss_tracks(board, &tracks, |a, b| rules.net_pair_clearance(a, b));
        plan_tool(path, built)
    }
}
