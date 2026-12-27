//! The parsed operands of a command, as its handler reads them.

use std::collections::BTreeMap;

use signex_commands::DocumentTarget;
use uuid::Uuid;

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
}
