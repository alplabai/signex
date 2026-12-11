//! The sheet grid in the `.snxsch` header (`grid_mm`, #2874): written only
//! when it is not the default, so a sheet that never set one keeps its bytes;
//! a missing key reads as the default.

use super::FormatError;
use crate::schematic::DEFAULT_SHEET_GRID_MM;

/// The header value of `grid_mm`: none at the default.
pub(super) fn encode(grid_mm: f64) -> Option<f64> {
    (grid_mm != DEFAULT_SHEET_GRID_MM).then_some(grid_mm)
}

/// The sheet grid of a header that holds `raw`; a grid of zero or less is
/// refused.
pub(super) fn decode(raw: Option<f64>) -> Result<f64, FormatError> {
    match raw {
        None => Ok(DEFAULT_SHEET_GRID_MM),
        Some(grid_mm) if grid_mm > 0.0 => Ok(grid_mm),
        Some(grid_mm) => Err(FormatError::SheetGridNotPositive { grid_mm }),
    }
}
