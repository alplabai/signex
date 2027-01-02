//! The footprint editor's snap grids (#3284, `snxfpt/1.10`): the Grid
//! Manager's list, one entry per grid, the order being the priority (first is
//! highest) and the last the footprint's own base grid. The list is written
//! only while it differs from [`FpGrid::default_list`], so a file that never
//! changed its grids keeps its lower token and its bytes. See
//! `docs/LIBRARY_FORMAT.md`, "Footprint grids".

use serde::{Deserialize, Serialize};
use signex_types::pcb_options::MARK_COLORS;
use signex_types::theme::Color;

use super::FootprintFile;

/// How a grid's fine or coarse lines are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FpGridDisplay {
    #[default]
    Lines,
    Dots,
    Hidden,
}

/// One snap grid of the footprint editor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FpGrid {
    pub name: String,
    pub step_mm: f64,
    pub fine_display: FpGridDisplay,
    pub coarse_display: FpGridDisplay,
    /// The coarse grid is this many fine steps.
    pub coarse_multiplier: u32,
    /// The swatch colour, `#rrggbbaa`.
    #[serde(with = "hex_color")]
    pub color: Color,
    /// The point the grid counts from, footprint mm.
    pub origin: [f64; 2],
}

impl FpGrid {
    /// The footprint's own grid: what an editor starts with.
    pub fn base() -> Self {
        Self {
            name: "Global Snap Grid".into(),
            step_mm: 1.0,
            fine_display: FpGridDisplay::Lines,
            coarse_display: FpGridDisplay::Lines,
            coarse_multiplier: 5,
            color: MARK_COLORS[0],
            origin: [0.0, 0.0],
        }
    }

    /// The list a footprint file without a stored one means.
    pub fn default_list() -> Vec<FpGrid> {
        vec![Self::base()]
    }
}

impl FootprintFile {
    /// Whether the stored grid list differs from [`FpGrid::default_list`]:
    /// the one rule for what a save writes of it, and for `snxfpt/1.10`.
    pub fn has_custom_grids(&self) -> bool {
        !self.grids.is_empty() && self.grids != FpGrid::default_list()
    }

    /// The grids a save writes: the list when it differs from the defaults,
    /// else none.
    pub(super) fn grids_to_write(&self) -> Vec<FpGrid> {
        if self.has_custom_grids() {
            self.grids.clone()
        } else {
            Vec::new()
        }
    }

    /// Whether a save writes the same grids for both files.
    pub fn holds_grids_of(&self, other: &Self) -> bool {
        self.grids_to_write() == other.grids_to_write()
    }
}

/// A colour as `#rrggbbaa` text.
mod hex_color {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    use signex_types::theme::Color;

    pub fn serialize<S: Serializer>(color: &Color, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&color.to_hex())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Color, D::Error> {
        let text = String::deserialize(deserializer)?;
        Color::parse_hex(&text)
            .ok_or_else(|| D::Error::custom(format!("{text:?} is not #rrggbb or #rrggbbaa")))
    }
}
