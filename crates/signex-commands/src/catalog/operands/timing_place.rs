//! A timing diagram's operands on a sheet (#3522, mockup #m231): placing
//! one, and setting its source, template, scale, turn or name. Each takes an
//! optional `document`, as the other placements and drawing edits do.

use super::{Operand, OperandKind, optional, required};

/// `place_timing_diagram`: a diagram with its top-left corner on `at` (on
/// the grid, as any placement), holding the timing skeleton, the
/// `template` of that id or `source` (one of the two at most); `scale` in
/// percent, `name` what findings and the caption call it.
pub const PLACE_TIMING_DIAGRAM: &[Operand] = &[
    required("at", OperandKind::Point),
    optional("template", OperandKind::Text),
    optional("source", OperandKind::Text),
    optional("scale", OperandKind::Text),
    optional("name", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// `set_timing_diagram`: the diagram `id` takes `source` or the `template`
/// of that id (one of the two at most), `scale` in percent, `rotation` in
/// degrees (0, 90, 180 or 270) and `name`, as one undo step.
pub const SET_TIMING_DIAGRAM: &[Operand] = &[
    required("id", OperandKind::Text),
    optional("source", OperandKind::Text),
    optional("template", OperandKind::Text),
    optional("scale", OperandKind::Text),
    optional("rotation", OperandKind::Angle),
    optional("name", OperandKind::Text),
    optional("document", OperandKind::Document),
];
