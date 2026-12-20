//! The copper `set_footprint_position` dragged (docs/DECISIONS.md,
//! 2026-12-20). The move takes the track and copper arc ends on the moved
//! pads along as a drag does; the answer lists each track and arc it moved
//! or bent, by id and net, under `dragged`. Dragged copper that now touches
//! copper of another net (a new DRC short on it, `copper_findings`) is said
//! as a WARN line in Messages. A move that drags nothing answers as before.
//! See `docs/CLI.md`, "Placing footprints on a board".

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};
use signex_drc::ViolationKind;
use signex_types::check::Finding;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::board_route_operands::net_value;
use super::copper_findings;
use crate::app::Signex;

/// The tracks and copper arcs of `after` that `before` did not have, or
/// whose points moved, each with its net.
fn dragged(before: &PcbBoard, after: &PcbBoard) -> Vec<(Uuid, u32)> {
    let tracks: BTreeMap<Uuid, [Point; 2]> = (before.segments.iter())
        .map(|track| (track.uuid, [track.start, track.end]))
        .collect();
    let arcs: BTreeMap<Uuid, [Point; 3]> = (before.free.arcs.iter())
        .map(|arc| (arc.uuid, [arc.start, arc.mid, arc.end]))
        .collect();
    let moved_tracks = (after.segments.iter())
        .filter(|track| tracks.get(&track.uuid) != Some(&[track.start, track.end]))
        .map(|track| (track.uuid, track.net));
    let moved_arcs = (after.free.arcs.iter())
        .filter(|arc| arcs.get(&arc.uuid) != Some(&[arc.start, arc.mid, arc.end]))
        .map(|arc| (arc.uuid, arc.net));
    moved_tracks.chain(moved_arcs).collect()
}

/// `answer` gains `dragged` when the move took copper of the board at
/// `path` along (`before` is the board before the move), and each piece of
/// dragged copper that now touches another net's copper is warned of.
pub(super) fn answer_drag(app: &Signex, path: &Path, before: &PcbBoard, answer: &mut Value) {
    let Some(after) = app.document_state.pcb_board(path) else {
        return;
    };
    let moved = dragged(before, after);
    if moved.is_empty() {
        return;
    }
    let listed: Vec<Value> = (moved.iter())
        .map(|(id, net)| json!({"id": id.to_string(), "net": net_value(after, *net)}))
        .collect();
    answer["dragged"] = json!(listed);
    let ids: BTreeSet<String> = moved.iter().map(|(id, _)| id.to_string()).collect();
    match new_findings(app, path, before, after, &ids) {
        Ok(findings) => warn_shorts(&findings, &ids),
        Err(why) => crate::diagnostics::log_warning(format!(
            "The copper the footprint move dragged was not checked: {why}"
        )),
    }
}

/// The findings on the dragged copper `ids` that the board after the move
/// has and the board before it did not: the dragged copper keeps its ids,
/// so the check before the move tells its old findings from the new ones.
/// The rules are compiled once, for both boards.
fn new_findings(
    app: &Signex,
    path: &Path,
    before: &PcbBoard,
    after: &PcbBoard,
    ids: &BTreeSet<String>,
) -> Result<Vec<Finding>, String> {
    let (rules, _) = app.board_design_rules(path, after)?;
    copper_findings::findings_on(path, &rules, Some(before), after, ids)
}

/// One WARN line per piece of dragged copper in each new short.
fn warn_shorts(findings: &[Finding], moved: &BTreeSet<String>) {
    let shorts = (findings.iter()).filter(|f| f.rule == ViolationKind::Short.rule_id());
    for short in shorts {
        for track in short.items.iter().filter(|item| moved.contains(*item)) {
            crate::diagnostics::log_warning(format!(
                "Track {track}, dragged by the move, now touches another net's copper ({})",
                short.message
            ));
        }
    }
}
