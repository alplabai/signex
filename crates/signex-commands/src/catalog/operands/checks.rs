//! Check and rule operands: ERC, DRC and requirement checks, DRC findings,
//! net classes, and the `rules_*` commands.

use super::{Operand, OperandKind, optional, required};

/// `check_erc` (#2199): ERC on the project of the named sheet, answered as a
/// check report; `baseline` is an earlier answer's `run`.
pub const CHECK_ERC: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("baseline", OperandKind::Text),
];
/// `toggle_live_erc` (#1288): the live ERC preference; without `enabled` it
/// flips.
pub const TOGGLE_LIVE_ERC: &[Operand] = &[optional("enabled", OperandKind::Bool)];
/// `check_drc` (#2199): DRC on the named board, answered as a check report;
/// `baseline` is an earlier answer's `run` on the same board; `libraries`
/// the `.snxlib` files the parts' 3D models are read from (#3032).
pub const CHECK_DRC: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("baseline", OperandKind::Text),
    optional("libraries", OperandKind::Text),
];
/// `query_part_heights` (#2939): the named board; `libraries` as in
/// `check_drc`.
pub const PART_HEIGHTS: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("libraries", OperandKind::Text),
];
/// `check_requirements` (#2339): the requirements of the project the named
/// document is (or belongs to), answered as a check report; `id` checks that
/// one requirement alone (#3066); `baseline` is an earlier answer's `run` on
/// the same project (and the same `id`).
pub const CHECK_REQUIREMENTS: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("id", OperandKind::Text),
    optional("baseline", OperandKind::Text),
];
/// Put a net, by its name in the project netlist, in a class of the project
/// the named sheet belongs to; no `class` takes it out of its listed class.
pub const ASSIGN_NET_CLASS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("net_name", OperandKind::Text),
    optional("class", OperandKind::Text),
];

/// One finding of the named board's last DRC run, by its waiver key `id`
/// (#2399).
pub const DRC_VIOLATION: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
];
/// Waive a finding of the named board's last run; `text` is the note and
/// `author` who accepted it (AV-13).
pub const WAIVE_DRC_VIOLATION: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    optional("text", OperandKind::Text),
    optional("author", OperandKind::Text),
];
/// What the DRC results show: one rule id, one copper layer token, one
/// severity (`error`, `warning`, `info`), and whether waived findings show.
/// A filter left out is cleared; `all` clears one too.
pub const DRC_FILTER: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("rule", OperandKind::Text),
    optional("layer", OperandKind::Text),
    optional("severity", OperandKind::Text),
    optional("waived", OperandKind::Bool),
];
/// A new net class in the named board's project, `name` or the next free
/// `Class <n>` (#2400).
pub const ADD_NET_CLASS: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("name", OperandKind::Text),
];
/// Rename `class` of the named board's project to `name`.
pub const RENAME_NET_CLASS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("class", OperandKind::Text),
    required("name", OperandKind::Text),
];
/// One class of the named board's project.
pub const NET_CLASS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("class", OperandKind::Text),
];
/// The colour and board rules of `class`: lengths in mm, an empty one is
/// unset; one left out keeps its value.
pub const NET_CLASS_RULES: &[Operand] = &[
    required("document", OperandKind::Document),
    required("class", OperandKind::Text),
    optional("color", OperandKind::Color),
    optional("width", OperandKind::Text),
    optional("clearance", OperandKind::Text),
    optional("via_diameter", OperandKind::Text),
    optional("via_drill", OperandKind::Text),
    optional("diff_pair_gap", OperandKind::Text),
    optional("diff_pair_width", OperandKind::Text),
];
/// Put a board net, by name, in `class` of the named board's project (out of
/// every other class's list); no `class` takes it out of its listed class.
pub const ASSIGN_BOARD_NET_CLASS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("net_name", OperandKind::Text),
    optional("class", OperandKind::Text),
];

// The `rules_*` commands (#2398): `document` is the project or any of its
// documents; `id` a rule's name or `user::<name>`.

/// `rules_list`: the rules, narrowed by kind or on / off.
pub const RULES_LIST: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("kind", OperandKind::Text),
    optional("enabled", OperandKind::Bool),
];
/// `rules_get`, `rules_remove`: one rule.
pub const RULES_ONE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
];
/// `rules_add`: a rule of `kind` (a rule target: clearance, track, via, hole,
/// edge, silk, mask, paste, courtyard, component) with its limits.
pub const RULES_ADD: &[Operand] = &[
    required("document", OperandKind::Document),
    required("kind", OperandKind::Text),
    required("values", OperandKind::Text),
    optional("scope", OperandKind::Text),
    optional("layer", OperandKind::Text),
    optional("pair", OperandKind::Text),
    optional("severity", OperandKind::Text),
    optional("name", OperandKind::Text),
];
/// `rules_set`: one field of one rule; no `value` clears it.
pub const RULES_SET: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    required("field", OperandKind::Text),
    optional("value", OperandKind::Text),
];
/// `rules_enable`: one rule on or off.
pub const RULES_ENABLE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    required("on", OperandKind::Bool),
];
/// `rules_effective`: the value that governs a net, and why.
pub const RULES_EFFECTIVE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("net", OperandKind::Text),
    optional("kind", OperandKind::Text),
    optional("layer", OperandKind::Text),
];
/// `rules_explain`: why a finding of the last DRC run asks its value.
pub const RULES_EXPLAIN: &[Operand] = &[
    required("document", OperandKind::Document),
    required("violation", OperandKind::Text),
];
/// `rules_matrix_set`: one class-matrix cell; no `value` clears it.
pub const RULES_MATRIX_SET: &[Operand] = &[
    required("document", OperandKind::Document),
    required("class_a", OperandKind::Text),
    required("class_b", OperandKind::Text),
    optional("object_pair", OperandKind::Text),
    optional("layer", OperandKind::Text),
    optional("value", OperandKind::Text),
];
/// `rules_set_create`: a named rule set of `values`.
pub const RULES_SET_CREATE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("name", OperandKind::Text),
    required("values", OperandKind::Text),
    optional("severity", OperandKind::Text),
];
/// `rules_set_edit`: new limits for a set; its rules follow.
pub const RULES_SET_EDIT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("set", OperandKind::Text),
    required("values", OperandKind::Text),
    optional("severity", OperandKind::Text),
];
/// `rules_set_apply`, `rules_set_unapply`: a set applied to, or removed
/// from, a scope.
pub const RULES_SET_APPLY: &[Operand] = &[
    required("document", OperandKind::Document),
    required("set", OperandKind::Text),
    required("scope", OperandKind::Text),
];
/// `rules_preset_diff`, `rules_preset_apply`: a tier or rule profile.
pub const RULES_PRESET: &[Operand] = &[
    required("document", OperandKind::Document),
    required("preset", OperandKind::Text),
];
