//! Report operands: board and sheet exports to files, and the read-only
//! reports on a project or a board (power tree, BOM, measures, nets).

use super::{Operand, OperandKind, optional, required};

/// A board report written as CSV (#2404): which board, which report
/// (`bom`, `netlist`, `net_length`, `components`) and the file, replaced
/// only with `overwrite=true` (#2470).
pub const BOARD_REPORT_EXPORT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("kind", OperandKind::Text),
    required("path", OperandKind::Path),
    optional("overwrite", OperandKind::Bool),
];
/// A board printed to PDF (#2402): which board and the file (replaced only
/// with `overwrite=true`, #2470); the rest
/// defaults as the dialog opens. `layers` lists sets by id (`top`,
/// `bottom`, `inner`, `mechanical`, `assembly_top`, `assembly_bottom`),
/// `pages` is `per_set` or `composite`, `scale` is `fit` or `one_to_one`.
pub const BOARD_PDF: &[Operand] = &[
    required("document", OperandKind::Document),
    required("path", OperandKind::Path),
    optional("overwrite", OperandKind::Bool),
    optional("layers", OperandKind::Text),
    optional("pages", OperandKind::Text),
    optional("scale", OperandKind::Text),
    optional("monochrome", OperandKind::Bool),
    optional("mirror_bottom", OperandKind::Bool),
    optional("outline", OperandKind::Bool),
    optional("drill_marks", OperandKind::Bool),
    optional("title_block", OperandKind::Bool),
];
/// The assembly drawings as SVG files (#2486): which board and the folder
/// they go in. `sides` lists `top` and `bottom` (both when left out).
pub const ASSEMBLY_SVG_EXPORT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("path", OperandKind::Path),
    optional("sides", OperandKind::Text),
    optional("mirror_bottom", OperandKind::Bool),
    optional("monochrome", OperandKind::Bool),
];
/// One assembly drawing as SVG text (#2486): which board and `side`
/// (`top` or `bottom`).
pub const ASSEMBLY_DRAWING: &[Operand] = &[
    required("document", OperandKind::Document),
    required("side", OperandKind::Text),
    optional("mirror_bottom", OperandKind::Bool),
    optional("monochrome", OperandKind::Bool),
];
/// A board written as a STEP model (#2488): which board and the file;
/// `schema` is `ap214` (the default) or `ap242`; the via drills are left
/// out of the board body unless `vias=true` (#2498).
pub const BOARD_STEP: &[Operand] = &[
    required("document", OperandKind::Document),
    required("path", OperandKind::Path),
    optional("schema", OperandKind::Text),
    optional("vias", OperandKind::Bool),
];
/// A board written as binary glTF: which board and the file, replaced only
/// with `overwrite=true`; the via drills are left out of the board unless
/// `vias=true`.
pub const BOARD_GLB: &[Operand] = &[
    required("document", OperandKind::Document),
    required("path", OperandKind::Path),
    optional("overwrite", OperandKind::Bool),
    optional("vias", OperandKind::Bool),
];
/// The pages of a schematic's project as PNG files (#1299): which sheet, the
/// folder, and `dpi`, whole dots per inch from 36 to 1200 (300 if absent).
pub const SHEET_PNG_EXPORT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("path", OperandKind::Path),
    optional("dpi", OperandKind::Text),
];
/// `query_power_tree` (#1313): the power tree of the project the document
/// belongs to, with the parts fitted in `variant` (a variant's name, or
/// Base); without it, in the project's active variant.
pub const QUERY_POWER_TREE: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("variant", OperandKind::Text),
];
/// `bom_lines` (#1988): the BOM of the named sheet's project; `template` is
/// a BOM template's text (`snxbomt/1`), `variant` a variant of the project
/// or `Base`, `grouping` one of `grouped`, `ungrouped` and `flat`.
pub const BOM_LINES: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("template", OperandKind::Text),
    optional("variant", OperandKind::Text),
    optional("grouping", OperandKind::Text),
];
/// `measure_board` (#2403): point to point from `start` to `end`, or edge to
/// edge between the two items `ids` names; one item alone gives its place,
/// box and outline gap (#4107). An `ids` item is a uuid, a designator or a
/// pad reference `J1.A6` (`IDS_TAKE_ITEM_REFS`).
pub const MEASURE_BOARD: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("start", OperandKind::Point),
    optional("end", OperandKind::Point),
    optional("ids", OperandKind::Targets),
];
/// `query_board_nets` (#2403): every net of the named board, or one.
/// `query_unrouted_connections` takes the same operands.
pub const QUERY_BOARD_NETS: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("net", OperandKind::Text),
];
/// `find_similar_items` (#2403): what agrees with the item `id` on the
/// properties `fields` lists.
pub const FIND_SIMILAR_ITEMS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    optional("fields", OperandKind::Text),
];
