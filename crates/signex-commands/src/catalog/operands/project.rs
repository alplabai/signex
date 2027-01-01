//! Project commands' operands from the command-line batch (#2943), and the
//! `project_*` commands' (sheets, variants, libraries, requirements).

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
// The `project_*` commands (#1689-#1693): `document` is the project or any
// of its documents.

/// `project_move_sheet`: a sheet file of the project, `up` or `down`.
pub const PROJECT_MOVE_SHEET: &[Operand] = &[
    required("document", OperandKind::Document),
    required("sheet", OperandKind::Text),
    required("direction", OperandKind::Text),
];
/// `project_add_variant`, `project_remove_variant`: a variant name.
pub const PROJECT_VARIANT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("name", OperandKind::Text),
];
/// `project_rename_variant`: the variant `name`, renamed to `value`.
pub const PROJECT_RENAME_VARIANT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("name", OperandKind::Text),
    required("value", OperandKind::Text),
];
/// `project_set_active_variant`: a variant name; none, or `Base`, is Base.
pub const PROJECT_ACTIVE_VARIANT: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("name", OperandKind::Text),
];
/// `project_set_default_variant` (#2949): a variant name; none, or `Base`,
/// is Base.
pub const PROJECT_DEFAULT_VARIANT: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("name", OperandKind::Text),
];
/// `compare_variants` (#2949): the two sides, `from` (none is Base) and
/// `to` (none is the active variant, or the first one while Base is).
pub const COMPARE_VARIANTS: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("from", OperandKind::Text),
    optional("to", OperandKind::Text),
];
/// `variant_bom` (#2949): a variant name; none is the active variant,
/// `Base` is Base.
pub const VARIANT_BOM: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("name", OperandKind::Text),
];
/// `project_move_library`: a library as the project stores its path, `up`
/// or `down`.
pub const PROJECT_MOVE_LIBRARY: &[Operand] = &[
    required("document", OperandKind::Document),
    required("library", OperandKind::Text),
    required("direction", OperandKind::Text),
];
/// `project_set_annotate_undo`: `project` or `per_sheet`; none follows
/// Preferences.
pub const PROJECT_ANNOTATE_UNDO: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("value", OperandKind::Text),
];
/// `project_set_annotate_numbering` (#1292): `continuous`, `page_hundreds`,
/// `page_thousands` or `sheet_prefix` (#3458); none is continuous.
pub const PROJECT_ANNOTATE_NUMBERING: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("value", OperandKind::Text),
];
/// `project_set_version_control`: commit every save, or not.
pub const PROJECT_VERSION_CONTROL: &[Operand] = &[
    required("document", OperandKind::Document),
    required("on", OperandKind::Bool),
];
/// `project_set_board_coordinate_limit` (#4227): the limit per axis, at most
/// 5000 mm; none clears it, so the default 1000 mm is in use.
pub const BOARD_COORDINATE_LIMIT: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("coordinate_limit", OperandKind::Length),
];
/// `project_add_requirement` (#2339): a requirement `kind`, and its `id`
/// (the kind's name made unique when none is given).
pub const PROJECT_ADD_REQUIREMENT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("kind", OperandKind::Text),
    optional("id", OperandKind::Text),
];
/// `project_set_requirement`: one `field` of the requirement with id
/// `requirement`, as typed in `value` (never blank, so it does not clear).
pub const PROJECT_SET_REQUIREMENT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("requirement", OperandKind::Text),
    required("field", OperandKind::Text),
    required("value", OperandKind::Text),
];
/// `project_remove_requirement`: the requirement by id.
pub const PROJECT_REQUIREMENT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("requirement", OperandKind::Text),
];
/// `project_enable_requirement`: the requirement by id, on or off.
pub const PROJECT_ENABLE_REQUIREMENT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("requirement", OperandKind::Text),
    required("on", OperandKind::Bool),
];
