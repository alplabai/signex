//! The fill a pour brought from the file it was imported from (#4540).
//!
//! An imported pour keeps the copper its source file stored, marked as
//! that file's, until it is poured here: an explicit Repour, or an edit
//! that reaches it, fills it as any pour and drops the stored copper. Until
//! then every output and the copper checks use the stored copper as it is,
//! and nothing pours it again at open. The rules: `docs/PCB_TOOLS.md`,
//! "Polygon Pour", "Fill from the source file".

use serde::{Deserialize, Serialize};

use crate::pcb::{PcbBoard, Point, Zone};

/// One area of a source fill: a closed outline and the holes in it, board
/// mm. Neither ring repeats its first point at the end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceFillPiece {
    #[serde(default)]
    pub outline: Vec<Point>,
    /// Not written when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<Point>>,
}

impl SourceFillPiece {
    /// Every point of the piece, the outline then the holes.
    pub fn points_mut(&mut self) -> impl Iterator<Item = &mut Point> {
        self.outline
            .iter_mut()
            .chain(self.holes.iter_mut().flatten())
    }
}

impl Zone {
    /// Whether this zone is a polygon pour that still holds the fill its
    /// source file stored (#4540), shelved or not.
    pub fn has_source_fill(&self) -> bool {
        self.is_pour() && self.source_fill.is_some()
    }

    /// Whether this pour fills with the copper its source file stored: it
    /// has a source fill and fills (neither shelved nor unfilled).
    pub fn fills_from_source(&self) -> bool {
        self.is_filling_pour() && self.source_fill.is_some()
    }

    /// Every point of the source fill, to move it with the zone.
    pub fn source_fill_points_mut(&mut self) -> impl Iterator<Item = &mut Point> {
        (self.source_fill.iter_mut())
            .flatten()
            .flat_map(SourceFillPiece::points_mut)
    }
}

impl PcbBoard {
    /// How many pours of the board still hold their source file's fill.
    pub fn source_fill_pour_count(&self) -> usize {
        self.zones.iter().filter(|z| z.has_source_fill()).count()
    }
}
