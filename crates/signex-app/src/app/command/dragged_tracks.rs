//! The tracks `set_footprint_position` dragged (docs/DECISIONS.md,
//! 2026-12-20, P6). The move takes the track ends on the moved pads along
//! as a drag does; the answer lists each track it moved or bent, by id and
//! net, under `dragged`. A dragged track that now touches copper of another
//! net (a new DRC short on it, `copper_findings`) is said as a WARN line in
//! Messages. A move that drags nothing answers as before. See
//! `docs/CLI.md`, "Placing footprints on a board".

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};
use signex_drc::ViolationKind;
use signex_types::check::Finding;
use signex_types::pcb::{PcbBoard, Point, Segment};

use super::board_route_operands::net_value;
use super::copper_findings;
use crate::app::Signex;

/// The tracks of `after` that `before` did not have, or whose ends moved.
fn dragged<'a>(before: &PcbBoard, after: &'a PcbBoard) -> Vec<&'a Segment> {
    let was: BTreeMap<_, (Point, Point)> = (before.segments.iter())
        .map(|track| (track.uuid, (track.start, track.end)))
        .collect();
    (after.segments.iter())
        .filter(|track| was.get(&track.uuid) != Some(&(track.start, track.end)))
        .collect()
}

/// `answer` gains `dragged` when the move took tracks of the board at
/// `path` along (`before` is the board before the move), and each
/// dragged track that now touches another net's copper is warned of.
pub(super) fn answer_drag(app: &Signex, path: &Path, before: &PcbBoard, answer: &mut Value) {
    let Some(after) = app.document_state.pcb_board(path) else {
        return;
    };
    let moved = dragged(before, after);
    if moved.is_empty() {
        return;
    }
    let listed: Vec<Value> = (moved.iter())
        .map(|track| json!({"id": track.uuid.to_string(), "net": net_value(after, track.net)}))
        .collect();
    answer["dragged"] = json!(listed);
    let ids: BTreeSet<String> = moved.iter().map(|track| track.uuid.to_string()).collect();
    let found = copper_findings::board_findings(app, path, before)
        .and_then(|earlier| copper_findings::added_findings(app, path, &earlier, after, &ids));
    match found {
        Ok(findings) => warn_shorts(&findings, &ids),
        Err(why) => crate::diagnostics::log_warning(format!(
            "The tracks the footprint move dragged were not checked: {why}"
        )),
    }
}

/// One WARN line per dragged track in each new short.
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
