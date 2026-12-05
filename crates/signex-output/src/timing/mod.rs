//! Timing diagrams on a sheet (#3522): how one is drawn, the same way on
//! the canvas and in the SVG and PDF export. [`draw_timing`] renders the
//! WaveJSON in a [`TimingPalette`] (through [`timing_theme`]) and lowers it
//! to vector paths with `signex_notebook::note::svg_drawing`;
//! [`TimingPlacement`] puts the drawing on the sheet. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Drawing".

mod drawn;
mod placement;
mod theme;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::Arc;

pub use drawn::{
    CAPTION_BAND_EM, FRAME_LINE_EM, TimingDrawError, TimingDrawing, TimingLaneBand, draw_timing,
    lane_bands, timing_size_mm, timing_unit_mm,
};
pub use placement::TimingPlacement;
pub use theme::{Rgba, TimingPalette, mix, opaque, timing_theme};

/// The last source of each diagram that drew, by diagram uuid. An export
/// prints a diagram whose source no longer reads from it, greyed, as the
/// canvas shows it (Caner, 2026-12-05). The app fills it from what its
/// canvas last drew; a diagram not in it prints as its empty frame.
#[derive(Debug, Clone, Default)]
pub struct TimingLastGood(HashMap<uuid::Uuid, Arc<str>>);

impl TimingLastGood {
    /// Keep `source` as the last good source of `diagram`.
    pub fn insert(&mut self, diagram: uuid::Uuid, source: Arc<str>) {
        self.0.insert(diagram, source);
    }

    /// The last good source of `diagram`.
    #[must_use]
    pub fn get(&self, diagram: uuid::Uuid) -> Option<&str> {
        self.0.get(&diagram).map(|source| &**source)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A diagram an export could not draw from its source: what the export
/// summary lists (Caner, 2026-12-05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenTiming {
    /// The sheet's name as the export prints it.
    pub sheet: String,
    /// The diagram's display name (`SchTimingDiagram::display_name`).
    pub name: String,
    /// Why it did not draw, with the line and column of a source error.
    pub error: String,
}
