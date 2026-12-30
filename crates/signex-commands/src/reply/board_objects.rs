//! The answers of the commands that make the edits of the board's click tools
//! (#4418): the origin moved, a free pad, string, arc or dimension added, the
//! pours of a layer sliced.

use schemars::JsonSchema;
use serde::Serialize;

/// The board after `move_board_origin`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct BoardOriginReply {
    /// The board's file.
    pub document: String,
    /// The origin after the edit, `[x, y]` in the board file's own mm with Y
    /// down. Points given from now on count from here.
    pub origin: [f64; 2],
    /// Whether the origin moved.
    pub changed: bool,
}

/// The object `add_board_pad`, `add_board_string` or `add_board_arc` added.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct BoardObjectReply {
    /// The board's file.
    pub document: String,
    /// The new object's id.
    pub id: String,
    /// `pad`, `string` or `arc`.
    pub kind: String,
    /// The layers the object is on, by name. A through-hole pad names the top
    /// and the bottom copper and goes through every layer between them.
    pub layers: Vec<String>,
    /// The net the object is on; `null` for no net.
    pub net: Option<String>,
    /// The board's revision after the edit; pass it as `if_revision` next.
    pub revision: u64,
}

/// The dimension `add_board_dimension` added.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct BoardDimensionReply {
    /// The board's file.
    pub document: String,
    /// The new dimension's id.
    pub id: String,
    /// The kind of dimension, as `kind` names it.
    pub kind: String,
    /// The layer it is on, by name.
    pub layer: String,
    /// The ids of the objects it follows as they move; empty when it follows
    /// nothing, as a leader without `target` does.
    pub follows: Vec<String>,
    /// What it reads, as drawn: one text per measured point; empty for a
    /// centre mark and for a leader, whose note starts empty.
    pub values: Vec<String>,
    /// The board's revision after the edit; pass it as `if_revision` next.
    pub revision: u64,
}

/// The pours `slice_board_pours` cut.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct BoardPourSliceReply {
    /// The board's file.
    pub document: String,
    /// The copper layer, by name.
    pub layer: String,
    /// The ids of the pours that were cut; each keeps its largest piece.
    pub cut: Vec<String>,
    /// The ids of the new pours, one for each other piece.
    pub added: Vec<String>,
    /// The ids of the locked pours the line crosses too; they stay whole.
    pub locked: Vec<String>,
    /// The board's revision after the edit; pass it as `if_revision` next.
    pub revision: u64,
}
