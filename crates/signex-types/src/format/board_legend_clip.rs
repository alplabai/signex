//! The `[board_options.legend_clip]` table of a `.snxpcb` (#4426): the
//! board's legend clip at the mask openings (`signex_types::pcb_legend_clip`).
//! `clip = true` cuts the legend; `clearance` is the cut's growth in whole
//! nm, left out at 0. Written only when the clip is not off with no
//! clearance; such a board writes `snxpcb/1.29`.

use serde::{Deserialize, Serialize};

use super::FormatError;
use super::units::{checked_nm_to_mm, mm_to_nm};
use crate::pcb_legend_clip::{LegendClip, MAX_LEGEND_CLEARANCE_MM, is_legend_clearance};

const TABLE: &str = "board_options.legend_clip";

/// `[board_options.legend_clip]` as stored.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::format) struct LegendClipRaw {
    clip: bool,
    #[serde(skip_serializing_if = "is_zero")]
    clearance: i64,
}

fn is_zero(nm: &i64) -> bool {
    *nm == 0
}

fn refused(nm: i64) -> FormatError {
    FormatError::TsvFieldParse {
        block: TABLE.to_string(),
        row: 0,
        field: "clearance".to_string(),
        message: format!("{nm} nm is not a clearance from 0 to {MAX_LEGEND_CLEARANCE_MM} mm"),
    }
}

/// The clip of the file; off when it has no table. A clearance the clip
/// does not take refuses the file, as a save never writes one.
pub(in crate::format) fn read(raw: Option<LegendClipRaw>) -> Result<LegendClip, FormatError> {
    let Some(raw) = raw else {
        return Ok(LegendClip::default());
    };
    let clearance_mm = checked_nm_to_mm(raw.clearance, TABLE, 0, "clearance")?;
    if !is_legend_clearance(clearance_mm) {
        return Err(refused(raw.clearance));
    }
    Ok(LegendClip {
        clip: raw.clip,
        clearance_mm,
    })
}

/// The table to write; `None` for the default. A clearance the clip does
/// not take refuses the save.
pub(in crate::format) fn write(clip: &LegendClip) -> Result<Option<LegendClipRaw>, FormatError> {
    if clip.is_default() {
        return Ok(None);
    }
    let clearance = mm_to_nm(clip.clearance_mm, "clearance")
        .map_err(|e| super::non_finite_error(TABLE, 0, e))?;
    if !is_legend_clearance(clip.clearance_mm) {
        return Err(refused(clearance));
    }
    Ok(Some(LegendClipRaw {
        clip: clip.clip,
        clearance,
    }))
}
