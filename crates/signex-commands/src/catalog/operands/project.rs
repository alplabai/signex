//! Project commands' operands from the command-line batch (#2943).

use super::{Operand, OperandKind, optional, required};

/// `project_set_rail` (#2943): the rail `net`'s voltage, tolerance and
/// current limit as typed (an empty tolerance or limit clears it, #3052), or
/// `remove` to take it out.
pub const PROJECT_SET_RAIL: &[Operand] = &[
    required("document", OperandKind::Document),
    required("net", OperandKind::Text),
    optional("voltage", OperandKind::Text),
    optional("tolerance_percent", OperandKind::Text),
    optional("current_limit_a", OperandKind::Text),
    optional("remove", OperandKind::Bool),
];
