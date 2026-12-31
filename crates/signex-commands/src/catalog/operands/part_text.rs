//! Operands of `set_part_text` (#4070).

use super::{Operand, OperandKind, optional, required};

/// `set_part_text` (#4070): the text `text` (`designator`, `value` or a
/// parameter's name) of the placed part `id`. Each operand given is set,
/// the rest kept: `shown`, a parameter's `show_name` (`Name: value`), `at`
/// (mm on the sheet), `rotation` (relative to the part), `font_size` (mm),
/// `font` (empty: the sheet's) and `justify_h` (`left`, `center`, `right`)
/// and `justify_v` (`top`, `center`, `bottom`), `bold` and `italic`
/// (#4394). At least one is needed.
pub const PART_TEXT: &[Operand] = &[
    required("id", OperandKind::Text),
    required("text", OperandKind::Text),
    optional("shown", OperandKind::Bool),
    optional("show_name", OperandKind::Bool),
    optional("at", OperandKind::Point),
    optional("rotation", OperandKind::Angle),
    optional("font_size", OperandKind::Length),
    optional("font", OperandKind::Text),
    optional("justify_h", OperandKind::Text),
    optional("justify_v", OperandKind::Text),
    optional("bold", OperandKind::Bool),
    optional("italic", OperandKind::Bool),
    optional("document", OperandKind::Document),
];
