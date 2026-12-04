//! #3498: a loop removal operand already typed as a flag (as `dry_run`
//! is, by a caller that builds typed operands) is read, never taken as
//! left out; a value of another kind is refused with the reason.

use std::collections::BTreeMap;

use super::*;
use crate::app::command::args::Operands;

fn args_with(name: &str, value: OperandValue) -> CommandArgs {
    CommandArgs {
        context: Default::default(),
        operands: Operands {
            values: BTreeMap::from([(name.to_string(), value)]),
            texts: BTreeMap::new(),
        },
    }
}

#[test]
fn a_loop_operand_typed_as_a_flag_is_read_not_dropped() {
    let route = BoardPlaceTool::InteractiveRouting;
    let typed = args_with("remove_loops", OperandValue::Bool(true));
    let read = loop_operands(&typed, route).expect("read");
    assert!(read.remove, "a typed true is on, not left out");
    let off = args_with("remove_loops", OperandValue::Bool(false));
    assert_eq!(
        loop_operands(&off, route).expect("read"),
        LoopRemoval::default()
    );
    let text = args_with("remove_loops", OperandValue::Text("on".into()));
    assert!(loop_operands(&text, route).expect("read").remove);
    assert!(
        loop_operands(&typed, BoardPlaceTool::Track).is_err(),
        "Track refuses it typed too"
    );
    let odd = args_with("net_antennas", OperandValue::Point(1.0, 2.0));
    assert!(loop_operands(&odd, route).is_err());
    assert_eq!(
        loop_operands(&CommandArgs::none(), route).expect("read"),
        LoopRemoval::default(),
        "left out: off"
    );
}
