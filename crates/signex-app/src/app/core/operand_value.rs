//! The parsed operands of a command, as its handler reads them.

use std::collections::BTreeMap;

use signex_commands::DocumentTarget;
use uuid::Uuid;

use super::sheet_target::SheetTarget;

/// A command's operands by name.
pub(crate) type OperandValues = BTreeMap<String, OperandValue>;

/// One operand's value, in the unit its `OperandKind` names.
#[derive(Debug, Clone, PartialEq)]
pub enum OperandValue {
    /// `x`, `y` in mm.
    Point(f64, f64),
    /// `<designator>.<pin>` in a point operand: resolved to the pin's tip on
    /// the sheet the edit targets (#2199).
    PinRef {
        designator: String,
        pin: String,
    },
    /// Degrees.
    Angle(f64),
    Text(String),
    /// An absolute path on the host running the command (`C:\...` on Windows).
    Path(String),
    Bool(bool),
    /// An opaque colour: red, green, blue.
    Color(u8, u8, u8),
    /// The document a command names: its id or its path (#2172).
    Document(DocumentTarget),
    /// A length in mm, above zero (#2408).
    Length(f64),
    /// The items a command acts on, each once, in the order first given.
    Targets(Vec<Uuid>),
    /// The same list when a text of a part is in it (#2326).
    SheetTargets(Vec<SheetTarget>),
}

impl OperandValue {
    /// The value of an `ids` list that may name texts of parts: plain uuids
    /// when it names none.
    pub(crate) fn of_sheet_targets(targets: Vec<SheetTarget>) -> Self {
        let object = |target: &SheetTarget| match target {
            SheetTarget::Object(id) => Some(*id),
            SheetTarget::PartText { .. } => None,
        };
        match targets.iter().map(object).collect() {
            Some(ids) => Self::Targets(ids),
            None => Self::SheetTargets(targets),
        }
    }
}
