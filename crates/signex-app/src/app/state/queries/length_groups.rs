//! `length_matching document=<board>` (#2797): the board's length-matching
//! groups as JSON, the same JSON the commands that edit them answer with. In
//! a window the command opens the tab, so it is no query command
//! (`command/queries`).

use std::path::Path;

use serde_json::{Value, json};
use signex_drc::DrcRules;
use signex_engine::pcb::length_match::{self, AppliedSkew, GroupReport};
use signex_types::pcb::PcbBoard;

use super::{CallContext, DocumentState, OperandValues, QueryAnswer};

/// Every group with its members' routed lengths against the band.
pub(super) fn length_matching(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let path = docs.named_output_board(call, operands.get("document"))?;
    let board = docs.pcb_board(&path).ok_or("the board is not open")?;
    let rules = docs.board_design_rules(&path, board).ok();
    let rules = rules.as_ref().map(|(rules, _)| rules);
    Ok(groups_answer(&path, board, None, rules).into())
}

/// The groups of `board`, held at `path`, or only the group called `only`.
/// `rules` are the ones a check of the board applies, for the skew a
/// written rule holds a group to (#4454); `None` when they do not compile.
pub(crate) fn groups_answer(
    path: &Path,
    board: &PcbBoard,
    only: Option<&str>,
    rules: Option<&DrcRules>,
) -> Value {
    let groups: Vec<Value> = length_match::report(board)
        .iter()
        .filter(|report| only.is_none_or(|name| report.group.name == name))
        .map(|report| {
            group_json(
                report,
                length_match::applied_skew(board, &report.group, rules),
            )
        })
        .collect();
    json!({
        "document": path.display().to_string(),
        "groups": groups,
    })
}

fn group_json(report: &GroupReport, applied: Option<AppliedSkew>) -> Value {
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
        // The group's own skew; the one it is held to, and where that
        // comes from, follow (#4454).
        "skew_mm": group.skew_mm,
        "applied_skew_mm": applied.as_ref().map(|a| a.skew_mm),
        "skew_source": applied.as_ref().map(|a| a.source.token()),
        "skew_rule": applied.as_ref().and_then(|a| a.source.rule_name()),
        "spread_mm": report.spread_mm(),
        "out_of_band": report.out_of_band(),
        "unrouted": report.unrouted(),
        "members": members,
    })
}
