//! A board with no outline (#4095): the rules that measure against the
//! board edge cannot run, so the run says so twice, kept apart on purpose.
//! The finding (`builtin::missing_board_outline`) says the board has no
//! outline; a person can waive it like any finding. The coverage gap
//! ([`DrcReport::edge_rules_unchecked`]) names the edge rules left
//! unchecked; a waiver does not clear it, only a run on a board with an
//! outline does. The finding appears on any board with copper or a part;
//! the gap only when an edge rule in force had something to check: a part
//! for `builtin::part_outside_board`, copper for a written board-edge
//! clearance. An empty board gets neither. The other checks run as before.
//! See `docs/DRC_RULES.md`, "Missing board outline".

use pcb_geom::{CheckedCopper, PointNm, checked_copper};
use signex_types::pcb::PcbBoard;

use crate::{DrcReport, LimitKind, UserRule, Violation, ViolationKind};

/// Fewer outline points than this is no outline for the part-outside-board
/// test (`pcb_geom::board_outline_polygon`).
const POLYGON_POINTS: usize = 3;
/// Fewer outline points than this gives the board-edge clearance check no
/// edge to measure against (`edge::outline_edges`).
const EDGE_POINTS: usize = 2;

/// Adds the missing-outline finding to `report`, the run of `board` with
/// `report.rules`, when `board` has no outline and holds a part or copper,
/// and the coverage gap when an edge rule in force had something to check.
/// A board with an outline, or with nothing on it, keeps its report as it
/// is.
pub fn note_missing_outline(report: &mut DrcReport, board: &PcbBoard) {
    if board.outline.len() >= POLYGON_POINTS || !has_contents(board) {
        return;
    }
    report.violations.push(finding());
    report.violations.sort_unstable();
    report.edge_rules_unchecked = edge_rules_unchecked(report, board);
}

/// Whether `board` holds a part or any copper.
fn has_contents(board: &PcbBoard) -> bool {
    !board.footprints.is_empty() || has_copper(board)
}

/// The ids of the edge rules in force that the run of `board` could not
/// check for want of an outline, `builtin::part_outside_board` first, then
/// the written edge clearance rules in written order. A rule switched off
/// is not in force.
fn edge_rules_unchecked(report: &DrcReport, board: &PcbBoard) -> Vec<String> {
    let rules = &report.rules;
    let mut unchecked = Vec::new();
    let parts_unchecked = board.outline.len() < POLYGON_POINTS
        && !board.footprints.is_empty()
        && rules
            .severities
            .of(ViolationKind::PartOutsideBoard)
            .is_some();
    if parts_unchecked {
        unchecked.push(ViolationKind::PartOutsideBoard.rule_id().to_string());
    }
    if board.outline.len() >= EDGE_POINTS {
        return unchecked;
    }
    let written: Vec<String> = rules
        .user_rules()
        .filter(|rule| rule.limit(LimitKind::MinEdgeClearance).is_some())
        .map(UserRule::id)
        .filter(|id| rules.severities.of_rule(id).is_some())
        .collect();
    if !written.is_empty() && has_copper(board) {
        for id in written {
            if !unchecked.contains(&id) {
                unchecked.push(id);
            }
        }
    }
    unchecked
}

/// Whether `board` holds copper the edge check would measure, converted or
/// not: the lists the run's copper check reads.
fn has_copper(board: &PcbBoard) -> bool {
    let CheckedCopper {
        netted,
        no_net,
        rejected,
    } = checked_copper(board);
    !(netted.is_empty() && no_net.is_empty() && rejected.is_empty())
}

/// The one finding: it names no item, so its waiver key is its rule and
/// the board's zero, the same in every run.
fn finding() -> Violation {
    Violation {
        kind: ViolationKind::MissingBoardOutline,
        items: Vec::new(),
        nets: (0, 0),
        layers: 0,
        at: PointNm::new(0, 0),
        measured_nm: 0,
        required_nm: 0,
        keepout: None,
        rule: None,
    }
}

/// `the board has no outline` ([`crate::findings::describe`]) for the
/// missing-outline finding, which names no net; `None` for any other.
pub fn describe_on(v: &Violation) -> Option<String> {
    (v.kind == ViolationKind::MissingBoardOutline).then(|| crate::findings::describe(v))
}

#[cfg(test)]
#[path = "missing_outline_tests.rs"]
mod tests;
