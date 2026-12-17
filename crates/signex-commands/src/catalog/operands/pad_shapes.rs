//! Remove Unused Pad Shapes and Restore Pad Shapes (#3499): which vias and
//! through-hole pads of the named board they act on, as Add Teardrops names
//! its nets.

use super::{Operand, OperandKind, optional, required};

/// `remove_unused_pad_shapes`: the items `ids` names (vias, pads or their
/// footprints), else every one; only those on the `nets` named (comma
/// separated) when given; `kinds` is `vias`, `pads` or `both` (the
/// default); inner layers only, and the outer layers of vias too with
/// `include_outer`.
pub const REMOVE_PAD_SHAPES: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("ids", OperandKind::Targets),
    optional("nets", OperandKind::Text),
    optional("kinds", OperandKind::Text),
    optional("include_outer", OperandKind::Bool),
];

/// `restore_pad_shapes`: the same scope as [`REMOVE_PAD_SHAPES`]; the rings
/// on the copper `layers` named (comma separated tokens) come back, every
/// removed ring when left out.
pub const RESTORE_PAD_SHAPES: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("ids", OperandKind::Targets),
    optional("nets", OperandKind::Text),
    optional("kinds", OperandKind::Text),
    optional("layers", OperandKind::Text),
];
