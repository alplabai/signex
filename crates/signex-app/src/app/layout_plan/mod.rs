//! The status of the board's layout plan (#2942): `layout_plan_status` from
//! its operands. The plan is board data (`BoardOptions::layout_plan`,
//! `signex_types::pcb_layout_plan`), read and changed in the core
//! (`state/queries/layout_plan.rs`, `state/commands/board_layout_plan.rs`);
//! the status is `signex_drc::layout_plan`. Each answers with JSON on every
//! surface. See `docs/CLI.md`, "Layout plan".

#[cfg(test)]
mod tests;

use std::path::Path;

use serde_json::{Value, json};
use signex_drc::layout_plan::{StageStatus, plan_status_keeping_edges};

use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::state::queries;

fn status_json(status: &StageStatus) -> Value {
    let mut out = json!({
        "stage": status.stage.token(),
        "state": status.state.token(),
        "reasons": status.reasons,
    });
    for (name, count) in &status.counts {
        out[*name] = json!(count);
    }
    out
}

impl Signex {
    /// Each stage of the board's plan: not started, done or failing, and why.
    /// The DRC run counts only when it ran on the board as it is now.
    fn layout_plan_status_answer(&self, path: &Path) -> Result<Value, String> {
        let engine = self
            .document_state
            .board_engine(path)
            .ok_or_else(|| format!("no PCB is open at {}", path.display()))?;
        let plan = &engine.board().options.layout_plan;
        let docs = &self.document_state;
        let requirements = queries::requirement_ids(docs, path);
        let drc = self
            .drc_run_for(path)
            .filter(|run| !run.stale)
            .map(|run| &run.done.report);
        let input = queries::plan_input(docs, path, engine.board(), &requirements, drc);
        // Routing reads the pours as the canvas fills them (#4389).
        let gaps = docs.board_pour_edge_gaps(path, engine.board());
        let all = plan_status_keeping_edges(plan, &input, &gaps);
        let next = all
            .iter()
            .find(|status| status.state != signex_drc::layout_plan::StageState::Done)
            .map(|status| status.stage.token());
        let stages: Vec<Value> = all
            .iter()
            .map(|status| {
                let mut out = status_json(status);
                out["set"] = json!(!plan.stage_is_empty(status.stage));
                out
            })
            .collect();
        Ok(json!({
            "document": path.display().to_string(),
            "revision": engine.revision(),
            "drc_current": input.drc.is_some(),
            "stages": stages,
            "next": next,
        }))
    }

    /// The query `layout_plan_status document=<board>` (each stage judged,
    /// and the first one not done).
    pub(crate) fn layout_plan_status(&self, args: &CommandArgs) -> Result<Value, String> {
        let path = self.named_output_board(args)?;
        self.layout_plan_status_answer(&path)
    }
}
