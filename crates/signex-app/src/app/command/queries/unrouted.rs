//! `query_unrouted_connections document= [net=]`: each unrouted connection
//! of a board, the lines of its ratsnest, with the net and both pads. The
//! lines are the ones the canvas draws and `board_status` counts: the same
//! connection counts (`board_status::connection_counts_of`), never worked
//! out again here. Shape: `docs/CLI.md`, "Board queries".

use pcb_geom::{PadName, RatLine};
use serde_json::{Value, json};
use signex_types::pcb::PcbBoard;

use super::board::named_board_at;
use super::board_status::connection_counts_of;
use super::{Answer, text_operand};
use crate::app::Signex;
use crate::app::command::CommandArgs;

impl Signex {
    /// `query_unrouted_connections document= [net=]`: every connection
    /// still to route, or those of the one net named, each with its net and
    /// the pad at either end.
    pub(super) fn query_unrouted_connections(&self, args: &CommandArgs) -> Answer {
        query_unrouted_connections(self, args)
    }
}

/// One end of a connection: the pad as a person names it and where its
/// centre is, from the board origin, Y up, as every board readout gives it.
fn end_json(board: &PcbBoard, pad: &PadName, at: pcb_geom::PointNm) -> Value {
    let user = board.options.origin.to_user(at.to_mm());
    // A free pad belongs to no part.
    let designator = (!pad.designator.is_empty()).then_some(pad.designator.as_str());
    json!({
        "designator": designator,
        "pad": pad.pad,
        "at_mm": [user.x, user.y],
    })
}

fn connection_json(
    board: &PcbBoard,
    net_name: &str,
    line: &RatLine,
    pads: &(PadName, PadName),
    pour_will_connect: bool,
) -> Value {
    let (a, b) = (line.from.to_mm(), line.to.to_mm());
    json!({
        "net": net_name,
        "net_number": line.net,
        "from": end_json(board, &pads.0, line.from),
        "to": end_json(board, &pads.1, line.to),
        "length_mm": (b.x - a.x).hypot(b.y - a.y),
        "pour_will_connect": pour_will_connect,
    })
}

fn query_unrouted_connections(app: &Signex, args: &CommandArgs) -> Answer {
    let (board, path, name) = named_board_at(app, args)?;
    let wanted = match text_operand(args, "net").map(str::trim) {
        Some(net) => Some(
            pcb_geom::net_named(board, net)
                .ok_or_else(|| format!("{name} has no net named {net}"))?,
        ),
        None => None,
    };
    let counts = connection_counts_of(app, &path, board);
    let net_name = |number: u32| {
        board
            .nets
            .iter()
            .find(|def| def.number == number)
            .map_or("", |def| def.name.as_str())
    };
    let mut rows: Vec<Value> = Vec::new();
    for (net, unrouted) in &counts.per_net {
        if wanted.is_some_and(|w| w != *net) {
            continue;
        }
        let lines = unrouted.lines.iter().zip(&unrouted.pads);
        rows.extend(lines.map(|(line, pads)| {
            connection_json(
                board,
                net_name(*net),
                line,
                pads,
                unrouted.pour_will_connect,
            )
        }));
    }
    Ok(json!({ "document": name, "count": rows.len(), "connections": rows }))
}
