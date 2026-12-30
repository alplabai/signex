//! What a route or a via answers (`docs/CLI.md`, "Routing a board").

use serde_json::{Value, json};
use signex_types::pcb::PcbBoard;

/// A net by name; `null` for no net.
pub(crate) fn net_value(board: &PcbBoard, net: u32) -> Value {
    (board.nets.iter())
        .find(|n| n.number == net && net != 0)
        .map_or(Value::Null, |n| json!(n.name))
}
