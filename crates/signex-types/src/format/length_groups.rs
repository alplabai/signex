//! `[[board_options.length_groups]]` of a `.snxpcb` (#2797): the board's
//! length-matching groups (`pcb_length`). Written only when the board has
//! one, and then the board writes `snxpcb/1.12` (`format::snxpcb_token`),
//! so a build that does not know them opens it read-only instead of
//! dropping them on save. A group's `skew` (#4365) is written only when
//! set, and then the board writes `snxpcb/1.24`; a skew-only group leaves
//! out `target` and `tolerance`, so it is a 1.24 board too. Lengths are integer nm
//! like every other on-disk length. See `docs/PCB_LENGTH_MATCHING.md`,
//! "File format".

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::FormatError;
use super::units::{NonFiniteField, checked_nm_to_mm, mm_to_nm};
use crate::pcb_length::{LengthGroup, LengthTopology, SKEW_NEGATIVE};

const BLOCK: &str = "board_options.length_groups";

/// Why a group with neither a target nor a skew is refused.
const TARGET_OR_SKEW: &str = "a group needs a target and a tolerance, or a skew";

/// One group as stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(in crate::format) struct LengthGroupRaw {
    uuid: Uuid,
    name: String,
    /// The target and tolerance in nm; both left out of a skew-only group
    /// (#4365 item 1, only in `snxpcb/1.24`, which a skew needs anyway).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tolerance: Option<i64>,
    topology: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    members: Vec<String>,
    /// The skew in nm (#4365, only in `snxpcb/1.24`), written only when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skew: Option<i64>,
}

fn refused(row: usize, field: &str, message: impl Into<String>) -> FormatError {
    FormatError::TsvFieldParse {
        block: BLOCK.to_string(),
        row,
        field: field.to_string(),
        message: message.into(),
    }
}

/// The groups of the file; a group that cannot be read refuses the file,
/// naming its row.
pub(in crate::format) fn read(raw: Vec<LengthGroupRaw>) -> Result<Vec<LengthGroup>, FormatError> {
    raw.into_iter()
        .enumerate()
        .map(|(row, g)| read_group(row, g))
        .collect()
}

fn read_group(row: usize, g: LengthGroupRaw) -> Result<LengthGroup, FormatError> {
    if g.name.trim().is_empty() {
        return Err(refused(row, "name", "a group needs a name"));
    }
    let (target, tolerance) = match (g.target, g.tolerance) {
        (Some(target), Some(tolerance)) => (target, tolerance),
        (None, None) if g.skew.is_some() => (0, 0),
        (None, None) => return Err(refused(row, "target", TARGET_OR_SKEW)),
        (None, Some(_)) => {
            return Err(refused(row, "target", "a tolerance needs a target"));
        }
        (Some(_), None) => {
            return Err(refused(row, "tolerance", "a target needs a tolerance"));
        }
    };
    if g.target.is_some() && target <= 0 {
        return Err(refused(row, "target", "the target must be above zero"));
    }
    if tolerance < 0 {
        return Err(refused(
            row,
            "tolerance",
            "the tolerance cannot be negative",
        ));
    }
    if g.skew.is_some_and(|skew| skew < 0) {
        return Err(refused(row, "skew", SKEW_NEGATIVE));
    }
    let topology = LengthTopology::from_token(&g.topology).ok_or_else(|| {
        refused(
            row,
            "topology",
            format!("{:?} is not star, chain, fly_by or t", g.topology),
        )
    })?;
    Ok(LengthGroup {
        uuid: g.uuid,
        name: g.name,
        target_mm: checked_nm_to_mm(target, BLOCK, row, "target")?,
        tolerance_mm: checked_nm_to_mm(tolerance, BLOCK, row, "tolerance")?,
        topology,
        members: g.members,
        skew_mm: g
            .skew
            .map(|skew| checked_nm_to_mm(skew, BLOCK, row, "skew"))
            .transpose()?,
    })
}

/// The groups as stored; a length that is not finite, or that the reader
/// would refuse, refuses the save.
pub(in crate::format) fn write(groups: &[LengthGroup]) -> Result<Vec<LengthGroupRaw>, FormatError> {
    groups
        .iter()
        .enumerate()
        .map(|(row, g)| write_group(g).map_err(|e| super::non_finite_error(BLOCK, row, e)))
        .collect()
}

/// A target, tolerance or skew the reader would refuse (a target stored as
/// less than 0 nm, or as 0 nm without a skew, a negative tolerance or skew)
/// is not written, so the board can always reopen. A group without a
/// target ([`LengthGroup::has_target`]) writes neither target nor
/// tolerance.
fn write_group(g: &LengthGroup) -> Result<LengthGroupRaw, NonFiniteField> {
    let target = mm_to_nm(g.target_mm, "target")?;
    let tolerance = mm_to_nm(g.tolerance_mm, "tolerance")?;
    let skew = g.skew_mm.map(|mm| mm_to_nm(mm, "skew")).transpose()?;
    if target < 0 || (target == 0 && skew.is_none()) {
        return Err(NonFiniteField("target"));
    }
    if tolerance < 0 || (target == 0 && tolerance != 0) {
        return Err(NonFiniteField("tolerance"));
    }
    if skew.is_some_and(|nm| nm < 0) {
        return Err(NonFiniteField("skew"));
    }
    let (target, tolerance) = if target == 0 {
        (None, None)
    } else {
        (Some(target), Some(tolerance))
    };
    Ok(LengthGroupRaw {
        uuid: g.uuid,
        name: g.name.clone(),
        target,
        tolerance,
        topology: g.topology.token().to_string(),
        members: g.members.clone(),
        skew,
    })
}
