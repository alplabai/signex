//! What a route or a via answers (`docs/CLI.md`, "Routing a board"), before
//! the check of its copper adds its findings.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::route::{GlossSkip, PadAt, pads_touched};
use signex_engine::pcb::{BoardEngine, BoardItemId};
use signex_types::format::pcb_layer_token;
use signex_types::pcb::{PcbBoard, Point, Segment, Via};
use signex_types::pcb_layer::PcbLayer;
use uuid::Uuid;

use super::order::RouteMade;

/// What a route made, or for a dry run would make, kept until it landed.
pub(super) struct RouteAnswer {
    pub(super) made: RouteMade,
    pub(super) removed: Vec<BoardItemId>,
    pub(super) glossed: Vec<Uuid>,
    pub(super) gloss_skipped: Option<GlossSkip>,
    pub(super) dry_run: bool,
}

impl RouteAnswer {
    /// The answer, read from the board after the run. `revision` is the one
    /// before it for a dry run.
    pub(super) fn of(&self, path: &Path, engine: &BoardEngine) -> Value {
        let board = engine.board();
        let made = &self.made;
        let draft = &made.draft;
        let ids = |uuids: &[Uuid]| uuids.iter().map(Uuid::to_string).collect::<Vec<_>>();
        let removed: Vec<Uuid> = self.removed.iter().map(|id| id.uuid()).collect();
        let mut answer = json!({
            "document": path.display().to_string(),
            "dry_run": self.dry_run,
            "revision": engine.revision(),
            "layer": pcb_layer_token(PcbLayer::Copper(made.layer)),
            "width_mm": made.width_mm,
            "nets": made.nets.iter().map(|net| net_value(board, *net)).collect::<Vec<_>>(),
            "tracks": draft.tracks.iter().map(|t| track_json(board, t)).collect::<Vec<_>>(),
            "vias": draft.vias.iter().map(|v| via_json(board, v)).collect::<Vec<_>>(),
            "pushed": draft.shoved.iter().map(|t| t.uuid.to_string()).collect::<Vec<_>>(),
            "joined_pads": joined_pads(board, made),
            "removed": ids(&removed),
            "glossed": ids(&self.glossed),
            "glossed_away": ids(&draft.glossed_away),
        });
        if let Some(skip) = self.gloss_skipped {
            answer["gloss_skipped"] = json!(skip);
        }
        answer
    }
}

/// The answer of the via placed, or for a dry run the one it would place.
pub(super) fn via_answer(path: &Path, engine: &BoardEngine, via: &Via, dry_run: bool) -> Value {
    json!({
        "document": path.display().to_string(),
        "dry_run": dry_run,
        "revision": engine.revision(),
        "vias": [via_json(engine.board(), via)],
    })
}

/// A net by name; `null` for no net.
pub(crate) fn net_value(board: &PcbBoard, net: u32) -> Value {
    (board.nets.iter())
        .find(|n| n.number == net && net != 0)
        .map_or(Value::Null, |n| json!(n.name))
}

/// A board point as the status bar shows it, `[x, y]` from the origin.
fn user_point(board: &PcbBoard, at: Point) -> Value {
    let shown = board.options.origin.to_user(at);
    json!([shown.x, shown.y])
}

fn track_json(board: &PcbBoard, track: &Segment) -> Value {
    json!({
        "id": track.uuid.to_string(),
        "start": user_point(board, track.start),
        "end": user_point(board, track.end),
        "width_mm": track.width,
        "layer": track.layer,
        "net": net_value(board, track.net),
    })
}

fn via_json(board: &PcbBoard, via: &Via) -> Value {
    json!({
        "id": via.uuid.to_string(),
        "at": user_point(board, via.position),
        "layers": via.layers,
        "via_type": via.via_type,
        "diameter_mm": via.diameter,
        "drill_mm": via.drill,
        "net": net_value(board, via.net),
    })
}

/// Every pad the route's copper lands on (#4106), as `{"pad", "net"}`: a pad
/// of no net the route joins answers the net it joins (a dry run leaves
/// the board's pad without it), every other pad its own net.
fn joined_pads(board: &PcbBoard, made: &RouteMade) -> Vec<Value> {
    let joined_net = |pad: &PadAt| {
        (made.joined.iter())
            .find(|(joined, _)| joined.pad == pad.pad)
            .map(|(_, net)| *net)
    };
    (pads_touched(board, &made.draft).iter())
        .map(|pad| {
            json!({
                "pad": pad.label(),
                "net": net_value(board, joined_net(pad).unwrap_or(pad.net)),
            })
        })
        .collect()
}
