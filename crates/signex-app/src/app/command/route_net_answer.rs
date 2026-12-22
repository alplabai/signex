//! `route_net` (#4118): every unrouted connection of one net routed in one
//! command, the shortest first, by Interactive Routing's order from pad to
//! pad (`handlers::pcb_tool::net_order`), as one undo step. The answer lists
//! each connection routed and each not routed with the reason, and the
//! net's connection counts after it, read from the computed connectivity:
//! a same-net pour whose fill failed connects nothing, is named, and keeps
//! the net from being answered as fully routed. Shape: `docs/CLI.md`,
//! "Routing a whole net".

use std::path::Path;

use iced::Task;
use pcb_geom::{FailedFill, PadName};
use serde_json::{Value, json};
use signex_i18n::{RenderTranslatable, Translatable};
use signex_types::pcb::PcbBoard;

use super::board_route_operands::{net_order, net_value};
use super::operand_handlers::refused;
use super::{CommandArgs, CommandOutcome, Ran};
use crate::app::Signex;
use crate::app::handlers::pcb_tool::{NetConnection, NetOrder, NetRouted};

fn disabled(reason: Translatable) -> Ran {
    (CommandOutcome::Disabled { reason }, Task::none())
}

/// `route_net document=.. net=.. [layer=..] [width=..] [dry_run=..]`.
pub(super) fn route_net(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match app.editable_named_board(args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused("the board is not open");
    };
    let order = match net_order(board, args) {
        Ok(order) => order,
        Err(why) => return disabled(why),
    };
    let routed = match app.run_net_order(&path, &order) {
        Ok(routed) => routed,
        Err(why) => return disabled(why),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused("the board is not open");
    };
    let answer = net_answer(board, &path, &order, &routed);
    (CommandOutcome::Answered(answer), Task::none())
}

/// A pad as the answer names it: `<designator>.<pad>`, or the pad number
/// alone for a free pad.
fn pad_label(pad: &PadName) -> String {
    if pad.designator.is_empty() {
        pad.pad.clone()
    } else {
        format!("{}.{}", pad.designator, pad.pad)
    }
}

/// One connection: the pads it joins, where their centres are (from the
/// board origin, Y up) and, routed, the copper it made (its tracks' length,
/// the layers they are on and the vias); else the reason.
fn connection_json(board: &PcbBoard, connection: &NetConnection) -> Value {
    let (from, to) = &connection.pads;
    let at = |point: pcb_geom::PointNm| {
        let user = board.options.origin.to_user(point.to_mm());
        json!([user.x, user.y])
    };
    let mut row = json!({
        "from": pad_label(from),
        "to": pad_label(to),
        "from_at_mm": at(connection.line.from),
        "to_at_mm": at(connection.line.to),
    });
    match &connection.outcome {
        Ok(made) => {
            let tracks = &made.draft.tracks;
            let length: f64 = (tracks.iter())
                .map(|t| (t.end.x - t.start.x).hypot(t.end.y - t.start.y))
                .sum();
            let mut layers: Vec<&str> = tracks.iter().map(|t| t.layer.as_str()).collect();
            layers.sort_unstable();
            layers.dedup();
            let ids = |uuids: Vec<String>| json!(uuids);
            row["length_mm"] = json!(length);
            row["layers"] = json!(layers);
            row["tracks"] = ids(tracks.iter().map(|t| t.uuid.to_string()).collect());
            row["vias"] = ids(made.draft.vias.iter().map(|v| v.uuid.to_string()).collect());
        }
        Err(why) => row["reason"] = json!(why.render_en_us()),
    }
    row
}

/// A same-net pour whose fill failed: its id and the fill's reason.
fn failed_pour_json(fill: &FailedFill) -> Value {
    json!({ "zone": fill.zone.to_string(), "reason": fill.why.as_str() })
}

/// The answer, as `docs/CLI.md` "Routing a whole net" lists it.
fn net_answer(board: &PcbBoard, path: &Path, order: &NetOrder, routed: &NetRouted) -> Value {
    let (made, not_made): (Vec<&NetConnection>, Vec<&NetConnection>) =
        (routed.connections.iter()).partition(|c| c.outcome.is_ok());
    let failed: Vec<Value> = routed.failed_pours.iter().map(failed_pour_json).collect();
    let coverage_complete = failed.is_empty();
    let after = routed.after;
    json!({
        "document": path.display().to_string(),
        "dry_run": order.dry_run,
        "revision": routed.revision,
        "net": net_value(board, order.net),
        "nothing_to_route": routed.connections.is_empty(),
        "routed": made.into_iter().map(|c| connection_json(board, c)).collect::<Vec<_>>(),
        "not_routed": not_made.into_iter().map(|c| connection_json(board, c)).collect::<Vec<_>>(),
        "connections": {
            "total": after.total,
            "routed": after.total.saturating_sub(after.unrouted),
            "unrouted": after.unrouted,
        },
        "unrouted_before": routed.before.unrouted,
        "coverage_complete": coverage_complete,
        "failed_pours": failed,
        "fully_routed": after.unrouted == 0 && coverage_complete,
    })
}
