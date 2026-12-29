//! `length_matching document=<board>` (#2797): the board's length-matching
//! groups as JSON, the same JSON the commands that edit them answer with. The
//! command without operands opens the tab, so it stays registered in the
//! shell (`handlers/length_matching/commands.rs`), which asks here.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::length_match::{self, GroupReport};
use signex_types::pcb::PcbBoard;

use super::{CallContext, DocumentState, OperandValues, QueryAnswer};

/// Every group with its members' routed lengths against the band.
pub(crate) fn length_matching(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let path = docs.named_output_board(call, operands.get("document"))?;
    let board = docs.pcb_board(&path).ok_or("the board is not open")?;
    Ok(groups_answer(&path, board, None))
}

/// The groups of `board`, held at `path`, or only the group called `only`.
pub(crate) fn groups_answer(path: &Path, board: &PcbBoard, only: Option<&str>) -> Value {
    let groups: Vec<Value> = length_match::report(board)
        .iter()
        .filter(|report| only.is_none_or(|name| report.group.name == name))
        .map(group_json)
        .collect();
    json!({
        "document": path.display().to_string(),
        "groups": groups,
    })
}

fn group_json(report: &GroupReport) -> Value {
    let group = &report.group;
    let members: Vec<Value> = report
        .members
        .iter()
        .map(|m| {
            json!({
                "net": m.net,
                "length_mm": m.length_mm,
                "delta_mm": m.delta_mm,
                "status": m.status.token(),
            })
        })
        .collect();
    json!({
        "name": group.name,
        "rule": group.rule_name(),
        // `null` for a skew-only group (#4365 item 1).
        "target_mm": group.has_target().then_some(group.target_mm),
        "tolerance_mm": group.has_target().then_some(group.tolerance_mm),
        "topology": group.topology.token(),
        "skew_mm": group.skew_mm,
        "spread_mm": report.spread_mm(),
        "out_of_band": report.out_of_band(),
        "unrouted": report.unrouted(),
        "members": members,
    })
}
