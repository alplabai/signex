//! `query_unrouted_connections document= [net=]`: each unrouted connection
//! of a board, the lines of its ratsnest, with the net and both pads. They
//! come from the connection counts the app keeps for the board's revision,
//! the same the canvas draws and `board_status` counts. A same-net pour
//! whose fill failed predicts no connection and is named, so the answer says
//! its coverage is incomplete. Shape: `docs/CLI.md`, "Board queries".

use std::path::PathBuf;

use pcb_geom::{ConnectionCounts, FailedFill, NetUnrouted, PadName, RatLine};
use serde_json::{Value, json};
use signex_types::pcb::PcbBoard;

use super::board_nets::named_net;
use super::{
    CallContext, CountingQuery, DocumentState, OperandValues, QueryAnswer, QueryRefusal,
    named_board,
};

pub(super) const QUERY_UNROUTED_CONNECTIONS: CountingQuery = CountingQuery {
    board: |docs, call, operands| Asked::of(docs, call, operands).map(|asked| asked.path),
    answer: unrouted_connections,
};

/// What a call asks about: an open board, and one of its nets or all.
struct Asked<'docs> {
    board: &'docs PcbBoard,
    path: PathBuf,
    name: String,
    net: Option<u32>,
}

impl<'docs> Asked<'docs> {
    fn of(
        docs: &'docs DocumentState,
        call: &CallContext<()>,
        operands: &OperandValues,
    ) -> Result<Self, QueryRefusal> {
        let (board, path, name) = named_board(docs, call, operands.get("document"))?;
        let net = named_net(board, &name, operands)?;
        Ok(Self {
            board,
            path,
            name,
            net,
        })
    }
}

fn unrouted_connections(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
    counts: &ConnectionCounts,
) -> QueryAnswer {
    let asked = Asked::of(docs, call, operands)?;
    Ok(answer_json(asked.board, &asked.name, asked.net, counts).into())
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

/// A same-net pour whose fill failed: its id and the fill's reason.
fn failed_pour_json(fill: &FailedFill) -> Value {
    json!({ "zone": fill.zone.to_string(), "reason": fill.why.as_str() })
}

fn connection_json(
    board: &PcbBoard,
    net_name: &str,
    line: &RatLine,
    pads: &(PadName, PadName),
    unrouted: &NetUnrouted,
) -> Value {
    let (a, b) = (line.from.to_mm(), line.to.to_mm());
    let failed: Vec<Value> = unrouted.failed_pours.iter().map(failed_pour_json).collect();
    json!({
        "net": net_name,
        "net_number": line.net,
        "from": end_json(board, &pads.0, line.from),
        "to": end_json(board, &pads.1, line.to),
        "length_mm": (b.x - a.x).hypot(b.y - a.y),
        "pour_will_connect": unrouted.pour_will_connect,
        "failed_pours": failed,
    })
}

/// The answer to a query of `board` (named `name`), for the net `wanted`
/// or every net, from its connection `counts`.
fn answer_json(
    board: &PcbBoard,
    name: &str,
    wanted: Option<u32>,
    counts: &ConnectionCounts,
) -> Value {
    let net_name = |number: u32| {
        board
            .nets
            .iter()
            .find(|def| def.number == number)
            .map_or("", |def| def.name.as_str())
    };
    let asked = |net: &u32| wanted.is_none_or(|w| w == *net);
    let mut rows: Vec<Value> = Vec::new();
    for (net, unrouted) in counts.per_net.iter().filter(|(net, _)| asked(net)) {
        let lines = unrouted.lines.iter().zip(&unrouted.pads);
        rows.extend(
            lines.map(|(line, pads)| connection_json(board, net_name(*net), line, pads, unrouted)),
        );
    }
    // A failed pour leaves its net's coverage incomplete, routed or not.
    let mut failed: Vec<Value> = Vec::new();
    for (net, fills) in counts.failed_pours.iter().filter(|(net, _)| asked(net)) {
        failed.extend(fills.iter().map(|fill| {
            let mut pour = failed_pour_json(fill);
            pour["net"] = json!(net_name(*net));
            pour
        }));
    }
    json!({
        "document": name,
        "count": rows.len(),
        "connections": rows,
        "coverage_complete": failed.is_empty(),
        "failed_pours": failed,
    })
}
