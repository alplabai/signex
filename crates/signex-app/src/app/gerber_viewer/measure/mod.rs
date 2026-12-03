//! Measure on the Gerber Viewer's board (#3310, mockup row 193c). Two modes:
//! Point to point (each click snaps to a pad or hole centre or edge, or a
//! track corner, on visible layers) and Object to object (the edge-to-edge
//! gap and the centre-to-centre distance). Results are drawn on the board
//! and listed in the right column; they live on the open package, so they
//! stay in this tab and are never written. The geometry is
//! `signex_gerber::measure`. Rules: `docs/GERBER_VIEWER.md`, "Measure".
//!
//! The board draws them over its cached picture (`draw.rs`), so the live
//! readout following the pointer redraws no layer.

mod bar;
mod command;
mod draw;
mod facts;
mod keys;
mod list;
mod pick;
mod readout;
mod state;
mod update;

#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod view_tests;

use pcb_geom::PointNm;

pub(super) use bar::bar;
pub(crate) use command::{answer, measure_gerber};
pub(super) use draw::{Style, paint};
pub(super) use facts::{Notes, notes};
pub(super) use keys::measure_key;
pub(super) use list::list;
pub(super) use readout::readout;
pub use state::{MeasureMode, MeasureState, Measurement};

/// What happened to a measurement. Namespaced under
/// `GerberViewerMsg::Measure`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MeasureMsg {
    /// The Measure button or M: measuring starts, or stops.
    Toggled,
    /// Point to point or Object to object was picked (P, O).
    ModePicked(MeasureMode),
    /// The Snap switch was pressed (S).
    SnapToggled,
    /// A click on the board, in the file frame, with how far from an
    /// object it may land.
    Clicked { at: PointNm, tolerance: i64 },
    /// The pointer moved over the board after a first point was placed.
    Moved { at: PointNm, tolerance: i64 },
    /// A half-made measurement was cancelled (right-click).
    Cancelled,
    /// A row of the list or a pinned label was pressed, by its place.
    RowPicked(usize),
    /// Delete: the selected measurement goes.
    DeletePressed,
    /// A row's trash button: that measurement goes, by its place.
    RowDeletePressed(usize),
    /// Clear all.
    ClearPressed,
    /// Done: measuring stops; what was measured stays.
    DonePressed,
    /// Copy, or Ctrl+C: the selected measurement's values go to the
    /// clipboard as text.
    CopyPressed,
}
