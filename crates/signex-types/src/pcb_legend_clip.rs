//! The board's legend clip (#4426), one of its fabrication output settings:
//! each legend Gerber image cut at its own side's solder mask openings, each
//! cut grown by a clearance. Off by default. Saved as
//! `[board_options.legend_clip]` (`format::board_legend_clip`); an Export
//! Job's Gerber output may set either part of its own, and a part it leaves
//! unset is the board's (`output_job::GerberSettings`). Rules:
//! `docs/OUTPUT_JOBS.md`, "Gerber settings".

use serde::{Deserialize, Serialize};

/// The largest clearance the clip takes, in mm.
pub const MAX_LEGEND_CLEARANCE_MM: f64 = 10.0;

/// Whether the legend is cut at the mask openings, and how far past them.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LegendClip {
    /// Cut each legend image at its side's mask openings.
    pub clip: bool,
    /// How far past each opening the cut reaches, in mm: 0 (the default)
    /// cuts the opening itself.
    pub clearance_mm: f64,
}

impl LegendClip {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Whether `mm` is a clearance the clip takes: a finite number from 0 to
/// [`MAX_LEGEND_CLEARANCE_MM`].
pub fn is_legend_clearance(mm: f64) -> bool {
    (0.0..=MAX_LEGEND_CLEARANCE_MM).contains(&mm)
}

/// Whether `nm` is a clearance the clip takes, in whole nm, as a job file
/// stores it.
pub fn is_legend_clearance_nm(nm: i64) -> bool {
    (0..=(MAX_LEGEND_CLEARANCE_MM * 1e6) as i64).contains(&nm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_off_with_no_clearance() {
        let off = LegendClip::default();
        assert!(!off.clip && off.clearance_mm == 0.0 && off.is_default());
        assert!(is_legend_clearance(0.0) && is_legend_clearance(MAX_LEGEND_CLEARANCE_MM));
        for bad in [
            -0.01,
            MAX_LEGEND_CLEARANCE_MM + 0.01,
            f64::NAN,
            f64::INFINITY,
        ] {
            assert!(!is_legend_clearance(bad), "{bad}");
        }
    }
}
