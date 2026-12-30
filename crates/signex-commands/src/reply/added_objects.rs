//! The answer of the commands that add objects to a sheet (#4418). What is
//! not set is `null`, never a key left out.

use schemars::JsonSchema;
use serde::Serialize;

/// What a command added to a sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SheetObjectsReply {
    /// The sheet's file.
    pub document: String,
    /// What was added: `wire`, `bus_entry`, `arc`, `circle`, `polygon`,
    /// `bezier`, `harness_wire`, `harness_connector`, `harness_entry` or
    /// `table`.
    pub kind: String,
    /// The new ids. A bent harness wire has one per segment, from its start.
    /// A harness connector's own id comes first, then its entries' in order.
    pub ids: Vec<String>,
    /// The type of a new harness connector or the name of a new harness
    /// entry; `null` for the rest.
    pub name: Option<String>,
}
