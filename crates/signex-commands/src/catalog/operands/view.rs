//! View operands: the board view's turn, layers and object visibility, the
//! board net to select or highlight, and the schematic selection filters.

use super::{Operand, OperandKind, optional, required};

/// Turn the board view by `degrees` (90 when left out), clockwise positive
/// (#2316): the view of the board `document` names, in the window that shows
/// it, else the board in view (#2550).
pub const TURN: &[Operand] = &[
    optional("document", OperandKind::Document),
    optional("degrees", OperandKind::Turn),
];

/// One layer of the named board by its name in the board file, e.g.
/// `BottomCopper` (#2394).
pub const LAYER: &[Operand] = &[
    required("layer", OperandKind::Text),
    required("document", OperandKind::Document),
];

/// A kind of layer of the named board: `signal`, `plane`, `overlay`,
/// `mask`, `paste`, `mechanical` or `all` (#2394).
pub const LAYER_GROUP: &[Operand] = &[
    required("group", OperandKind::Text),
    required("document", OperandKind::Document),
];

/// A layer set on the named board: a built-in one (`all`, `signal`,
/// `plane`, `non_signal`, `mechanical`) or a saved one by its name (#2394).
pub const LAYER_SET: &[Operand] = &[
    required("name", OperandKind::Text),
    required("document", OperandKind::Document),
];

/// A saved layer set by its name (#2394): a per-user setting, no board.
pub const LAYER_SET_NAME: &[Operand] = &[required("name", OperandKind::Text)];

/// How the layer tabs name their layers: `short`, `medium` or `long`
/// (#2394).
pub const LAYER_TAB_NAMES: &[Operand] = &[required("style", OperandKind::Text)];

/// One layer of the named board's view shown (`on=true`) or hidden (#2363).
pub const LAYER_VISIBLE: &[Operand] = &[
    required("layer", OperandKind::Text),
    required("on", OperandKind::Bool),
    required("document", OperandKind::Document),
];

/// One layer's colour in the named board's view (#2363); without `color`
/// the board palette's again.
pub const LAYER_COLOR: &[Operand] = &[
    required("layer", OperandKind::Text),
    optional("color", OperandKind::Color),
    required("document", OperandKind::Document),
];

/// A switch of the named board's view (#2363).
pub const ON_BOARD: &[Operand] = &[
    required("on", OperandKind::Bool),
    required("document", OperandKind::Document),
];

/// A kind of object of the named board's view shown or hidden (#2363):
/// `pads`, `vias`, `arcs`, `tracks`, `polygons`, `regions`, `fills`,
/// `texts`, `dimensions`, `keepouts`, or `all`.
pub const OBJECT_VISIBLE: &[Operand] = &[
    required("kind", OperandKind::Text),
    required("on", OperandKind::Bool),
    required("document", OperandKind::Document),
];

/// How transparent a kind of object of the named board's view is drawn
/// (#2363): `value` in percent, 0 to 100; `kind` is `pads`, `vias`, `arcs`,
/// `tracks`, `polygons`, `regions` or `fills`.
pub const OBJECT_TRANSPARENCY: &[Operand] = &[
    required("kind", OperandKind::Text),
    required("value", OperandKind::Text),
    required("document", OperandKind::Document),
];
/// Select Net and Highlight Net on a board (#2403): the net by name; without
/// it, the net of the selection or of what is under the cursor.
pub const BOARD_NET: &[Operand] = &[optional("net", OperandKind::Text)];
/// `set_selection_filters` (#2417): the schematic categories to leave on, as
/// comma-separated tokens (`wires,net_labels`), or `all` or `none`.
pub const SELECTION_FILTER_KINDS: &[Operand] = &[required("kinds", OperandKind::Text)];
/// `apply_selection_filter_preset` (#2417): a saved preset, by its name.
pub const SELECTION_FILTER_PRESET: &[Operand] = &[required("name", OperandKind::Text)];
