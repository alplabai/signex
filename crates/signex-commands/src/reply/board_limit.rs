//! The answer of `project_set_board_coordinate_limit` (#4227): the limit the
//! project's boards are held to after the edit, and what of its open boards
//! lies past it.

use schemars::JsonSchema;
use serde::Serialize;

/// A project's board coordinate limit.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct BoardCoordinateLimitReply {
    /// The project's file.
    pub document: String,
    /// The limit in use, in mm from the board file's zero point on each
    /// axis: the project's, or the default 1000 mm.
    pub limit_mm: f64,
    /// Whether the project sets the limit (`false`: the default is in use).
    pub set: bool,
    /// The project's open boards with items past the limit, in path order.
    /// They are kept as they are; an edit that leaves an item past the limit
    /// is refused.
    pub outside: Vec<BoardLimitOutside>,
    /// Whether the edit changed the project.
    pub changed: bool,
}

/// An open board with items past the limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct BoardLimitOutside {
    /// The board's file.
    pub document: String,
    /// Each item past the limit.
    pub items: Vec<BoardLimitItem>,
}

/// An item past the limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct BoardLimitItem {
    /// The item's full id, to address it in a command; `null` for the board
    /// outline and the board origin, one per board.
    pub id: Option<String>,
    /// The item named as an edit's refusal names it: a footprint by its
    /// designator (`footprint U1`), a room by its name, a zone by its net,
    /// anything else by a short id (`track 1a2b3c4d`), or `the board
    /// outline`, `the board origin`. Two zones on one net share a label;
    /// the id tells them apart.
    pub label: String,
}
