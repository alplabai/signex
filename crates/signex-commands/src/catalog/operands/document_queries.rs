//! The operands of the read-only queries on one named document: its data,
//! a picture of it, who made its undo steps, and the pins of one part.

use super::{Operand, OperandKind, optional, required};

/// `read_document`: the named document's data, narrowed and paged.
pub const READ_DOCUMENT: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("ids", OperandKind::Text),
    optional("kinds", OperandKind::Text),
    optional("region", OperandKind::Text),
    optional("fields", OperandKind::Text),
    optional("offset", OperandKind::Text),
    optional("limit", OperandKind::Text),
];
/// `render_view` (#3075): a sheet or a board (the active document when
/// `document` is left out) drawn to a PNG; `region` is `x1,y1,x2,y2` in mm
/// (the whole document when left out), `width` and `height` are pixels,
/// `theme` is `light` or `dark`.
pub const RENDER_VIEW: &[Operand] = &[
    optional("document", OperandKind::Document),
    optional("region", OperandKind::Text),
    optional("width", OperandKind::Text),
    optional("height", OperandKind::Text),
    optional("theme", OperandKind::Text),
];
/// `query_provenance` (#3067): the applied undo steps of a document (any
/// open document keeps them) since the revision `since` (all without it).
pub const QUERY_PROVENANCE: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("since", OperandKind::Text),
];
/// `query_pins`: the pins, with their tip positions, of the part a designator
/// names on one sheet.
pub const QUERY_PINS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("designator", OperandKind::Text),
];
/// `preview_edits`: the edit list of `apply_edits` run on a throwaway copy of
/// the named sheet, shown on its canvas as a pending ghost. The sheet never
/// changes; a stale `expect_revision` refuses the call.
pub const PREVIEW_EDITS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("expect_revision", OperandKind::Text),
    required("edits", OperandKind::Text),
];
/// `clear_preview`: take the pending ghost off the named sheet.
pub const CLEAR_PREVIEW: &[Operand] = &[required("document", OperandKind::Document)];
