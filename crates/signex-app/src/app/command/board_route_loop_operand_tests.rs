//! #3498: a loop removal operand already typed as a flag (as `dry_run`
//! is, by a caller that builds typed operands) is read, never taken as
//! left out; a value of another kind is refused with the reason.

use signex_engine::pcb::route::LoopRemoval;

use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::commands::board_route::operands::loop_operands;
use crate::app::state::commands::board_route::route_tool::RouteTool;

fn operands_with(name: &str, value: OperandValue) -> OperandValues {
    OperandValues::from([(name.to_string(), value)])
}

#[test]
fn a_loop_operand_typed_as_a_flag_is_read_not_dropped() {
    let route = RouteTool::Interactive;
    let typed = operands_with("remove_loops", OperandValue::Bool(true));
    let read = loop_operands(&typed, route).expect("read");
    assert!(read.remove, "a typed true is on, not left out");
    let off = operands_with("remove_loops", OperandValue::Bool(false));
    assert_eq!(
        loop_operands(&off, route).expect("read"),
        LoopRemoval::default()
    );
    let text = operands_with("remove_loops", OperandValue::Text("on".into()));
    assert!(loop_operands(&text, route).expect("read").remove);
    assert!(
        loop_operands(&typed, RouteTool::Track).is_err(),
        "Track refuses it typed too"
    );
    let odd = operands_with("net_antennas", OperandValue::Point(1.0, 2.0));
    assert!(loop_operands(&odd, route).is_err());
    assert_eq!(
        loop_operands(&OperandValues::new(), route).expect("read"),
        LoopRemoval::default(),
        "left out: off"
    );
}
