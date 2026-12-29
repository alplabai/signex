//! `layout_plan_get document=<board>` (#2942): the board's layout plan,
//! every stage and setting; `layout_plan_status document=<board>`: how far
//! each stage is. See `docs/CLI.md`, "Layout plan".

use std::path::Path;

use serde_json::{Map, Value, json};
use signex_drc::layout_plan::{
    PlanInput, StageState, StageStatus, missing_references, plan_status_keeping_edges,
};
use signex_engine::pcb::BoardEngine;
use signex_types::net_class::NetClass;
use signex_types::pcb_layout_plan::{LayoutPlan, LayoutSetting, LayoutStage};

use super::{CallContext, DocumentState, OperandValues, QueryAnswer};

pub(super) fn layout_plan_get(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let path = docs.named_output_board(call, operands.get("document"))?;
    plan_answer(docs, &path)
}

/// The settings of `stage` by operand name, every one listed.
fn settings_json(plan: &LayoutPlan, stage: LayoutStage) -> Value {
    let mut out = Map::new();
    for setting in stage.settings() {
        let value = match setting {
            LayoutSetting::Weights => {
                let weights: Map<String, Value> = plan
                    .placement
                    .weights
                    .iter()
                    .map(|(priority, weight)| (priority.token().to_string(), json!(weight)))
                    .collect();
                Value::Object(weights)
            }
            LayoutSetting::Rooms => json!(plan.placement.rooms),
            LayoutSetting::Keep => json!(plan.placement.keep),
            LayoutSetting::Nets => json!(plan.routing.nets),
            LayoutSetting::Skip => json!(plan.routing.skip),
            LayoutSetting::Pours => json!(plan.pours.pours),
            LayoutSetting::Rules => json!(plan.checks.rules),
            LayoutSetting::Requirements => json!(plan.checks.requirements),
        };
        out.insert(setting.operand().to_string(), value);
    }
    Value::Object(out)
}

fn plan_answer(docs: &DocumentState, path: &Path) -> QueryAnswer {
    let engine = docs
        .board_engine(path)
        .ok_or_else(|| format!("no PCB is open at {}", path.display()))?;
    let requirements = requirement_ids(docs, path);
    let net_classes = plan_net_classes(docs, path);
    Ok(plan_answer_of(path, engine, net_classes, &requirements).into())
}

/// The plan of the board at `path`, its revision and what the plan names
/// that the board or its project (its net classes and `requirements`) does
/// not have.
pub(crate) fn plan_answer_of(
    path: &Path,
    engine: &BoardEngine,
    net_classes: &[NetClass],
    requirements: &[String],
) -> Value {
    let plan = &engine.board().options.layout_plan;
    let stages: Vec<Value> = LayoutStage::ALL
        .into_iter()
        .map(|stage| {
            json!({
                "stage": stage.token(),
                "set": !plan.stage_is_empty(stage),
                "settings": settings_json(plan, stage),
            })
        })
        .collect();
    let input = PlanInput {
        board: engine.board(),
        net_classes,
        requirements,
        drc: None,
    };
    json!({
        "document": path.display().to_string(),
        "revision": engine.revision(),
        "empty": plan.is_empty(),
        "stages": stages,
        "warnings": missing_references(plan, &input),
    })
}

/// The net classes of the project of the board at `path`.
pub(crate) fn plan_net_classes<'a>(docs: &'a DocumentState, path: &Path) -> &'a [NetClass] {
    docs.board_project(path, None)
        .map_or(&[], |project| project.data.net_classes.as_slice())
}

/// The ids of the requirements of the project of the board at `path`.
pub(crate) fn requirement_ids(docs: &DocumentState, path: &Path) -> Vec<String> {
    docs.board_project(path, None)
        .map(|project| {
            project
                .data
                .requirements
                .iter()
                .filter_map(|entry| entry.id().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// `layout_plan_status document=<board>`: each stage judged, and the first
/// one not done.
pub(super) fn layout_plan_status(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let path = docs.named_output_board(call, operands.get("document"))?;
    status_answer(docs, &path)
}

/// Each stage of the board's plan: not started, done or failing, and why.
/// The DRC run counts only when it ran on the board as it is now.
fn status_answer(docs: &DocumentState, path: &Path) -> QueryAnswer {
    let engine = docs
        .board_engine(path)
        .ok_or_else(|| format!("no PCB is open at {}", path.display()))?;
    let plan = &engine.board().options.layout_plan;
    let requirements = requirement_ids(docs, path);
    let input = PlanInput {
        board: engine.board(),
        net_classes: plan_net_classes(docs, path),
        requirements: &requirements,
        drc: docs
            .drc_run_for(path)
            .filter(|run| !run.stale)
            .map(|run| &run.done.report),
    };
    // Routing reads the pours as the canvas fills them (#4389).
    let gaps = docs.board_pour_edge_gaps(path, engine.board());
    let all = plan_status_keeping_edges(plan, &input, &gaps);
    let next = all
        .iter()
        .find(|status| status.state != StageState::Done)
        .map(|status| status.stage.token());
    let stages: Vec<Value> = all.iter().map(|status| status_json(plan, status)).collect();
    Ok(json!({
        "document": path.display().to_string(),
        "revision": engine.revision(),
        "drc_current": input.drc.is_some(),
        "stages": stages,
        "next": next,
    })
    .into())
}

fn status_json(plan: &LayoutPlan, status: &StageStatus) -> Value {
    let mut out = json!({
        "stage": status.stage.token(),
        "state": status.state.token(),
        "reasons": status.reasons,
    });
    for (name, count) in &status.counts {
        out[*name] = json!(count);
    }
    out["set"] = json!(!plan.stage_is_empty(status.stage));
    out
}
