//! The board Tools edits (#2408, #2409): via stitching, teardrops, gloss,
//! board outline and keepout from a selection, arrange in a box, and
//! Remove Unused Pad Shapes and its Restore (#3499).
//!
//! Pure: each reads a board, does its geometry in `pcb_geom`, and returns
//! the commands the caller runs as one undo step with a report of what they
//! do (JSON-serialisable, for an agent). Nothing here writes. A copper tool
//! takes the clearance rule as `clearance(a, b)`, the gap nets `a` and `b`
//! need, so its copper keeps what the design rule check asks for.

mod arrange;
mod gloss;
mod keepout;
mod outline;
mod pad_rings;
mod ring_live;
mod stitch;
mod teardrop;

use serde::{Deserialize, Serialize};

pub use arrange::arrange_in_box;
pub(crate) use arrange::{ARRANGE_GAP_MM, PackGrid, packing_order};
pub use gloss::gloss_tracks;
pub use keepout::keepout_from_selection;
pub use outline::{
    OutlineCornersRefusal, check_outline_corners, outline_from_corners, outline_from_tracks,
};
pub use pad_rings::{
    PadShapeCount, PadShapeKinds, PadShapeScope, remove_unused_pad_shapes, restore_pad_shapes,
    unused_pad_shapes_preview,
};
pub(crate) use ring_live::restore_touched_rings;
pub use stitch::{
    DEFAULT_STITCH_PITCH_MM, StitchArea, default_stitch_pitch_mm, stitch_vias,
    stitch_vias_keeping_edges,
};
pub use teardrop::{add_teardrops, remove_teardrops};

use super::command::BoardCommand;
use super::placement::PlacementRefusal;

/// Why a board tool changed nothing.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ToolRefusal {
    #[error("nothing is selected that this can act on")]
    NothingSelected,
    #[error("{0}")]
    Path(String),
    #[error("the board sketch owns the board outline: change it in Board Sketch")]
    OutlineOwnedBySketch,
    #[error("the area has no net: name the net to stitch with")]
    NoNet,
    #[error("the net {0} is not on the board")]
    UnknownNet(String),
    #[error("the grid step {pitch} mm is smaller than the via ({diameter} mm)")]
    PitchTooSmall { pitch: f64, diameter: f64 },
    #[error("the stitching area has no area")]
    NoArea,
    #[error("no via fits in the area clear of other nets and keepouts")]
    NothingFits,
    #[error("there are no teardrops to remove")]
    NoTeardrops,
    #[error("no via or through-hole pad in the scope has an unused pad shape")]
    NoUnusedPadShapes,
    #[error("no via or through-hole pad in the scope has a removed pad shape")]
    NoRemovedPadShapes,
    #[error("no track of the chosen nets enters a pad or via of its net")]
    NoTeardropPlace,
    #[error(
        "no corner of the selected routes can be cut without breaking the clearance or leaving copper of its net loose"
    )]
    NothingToGloss,
    #[error("{0} is already a keepout")]
    AlreadyKeepout(String),
    #[error("{0} of the selected lines carry a net: only lines on no net become a keepout")]
    LinesOnNet(usize),
    #[error("the clearance rule cannot be read: {0}")]
    Rules(String),
    #[error("{0} is on no layer a keepout can keep clear")]
    NoKeepoutLayer(String),
    #[error("the components do not fit in the box")]
    DoesNotFit,
    #[error("{0}")]
    Placement(#[from] PlacementRefusal),
}

/// The commands a tool built, to run as one undo step, and what they do.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolEdit {
    pub commands: Vec<BoardCommand>,
    pub report: ToolReport,
}

/// What a tool edit does, as an agent reads it back and as the GUI reads
/// it back from the operand handler's answer: a field must round-trip
/// (`a_tool_report_reads_back_as_it_was_written`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolReport {
    /// Items the edit adds (vias, teardrops, a keepout), by uuid.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<uuid::Uuid>,
    /// Items it removes (teardrops replaced, tracks merged or turned into a
    /// keepout).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<uuid::Uuid>,
    /// Items it changes in place (a glossed track, a moved footprint, a zone
    /// turned into a keepout).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<uuid::Uuid>,
    /// Places the tool passed over because the result would break the
    /// clearance or a keepout (teardrops), or locked tracks it left as
    /// they are (gloss).
    #[serde(skip_serializing_if = "is_zero")]
    pub skipped: usize,
    /// The outline points written, for an outline edit.
    #[serde(skip_serializing_if = "is_zero")]
    pub outline_points: usize,
    /// The pad shapes taken off or put back per copper layer (#3499).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pad_shapes: Vec<PadShapeCount>,
    /// Locked items a pad shape tool left as they are (#3499).
    #[serde(skip_serializing_if = "is_zero")]
    pub locked: usize,
    /// Items a pad shape tool could not judge, as the copper of their net
    /// could not be read; their rings are left as they are (#3499).
    #[serde(skip_serializing_if = "is_zero")]
    pub unreadable: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[cfg(test)]
mod pad_rings_tests;
#[cfg(test)]
mod tests;
