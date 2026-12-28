//! Length-matching groups of a board (#2797, mockup row 107): a named set
//! of nets that should route to one target length within a tolerance,
//! with the topology their loads are wired in, and optionally a skew the
//! members must lie within of each other (#4365). The Length Matching tab
//! and its dock panel list them; the board options hold them
//! (`BoardOptions::length_groups`), so every edit is one board undo step
//! and they save with the board. See `docs/PCB_LENGTH_MATCHING.md`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Nanometres per millimetre: band tests compare at the stored resolution,
/// so a length on the band edge is in the band.
const NM_PER_MM: f64 = 1_000_000.0;

/// How a group's loads are wired, as its topology dropdown names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LengthTopology {
    Star,
    #[default]
    Chain,
    FlyBy,
    T,
}

impl LengthTopology {
    pub const ALL: [LengthTopology; 4] = [
        LengthTopology::Star,
        LengthTopology::Chain,
        LengthTopology::FlyBy,
        LengthTopology::T,
    ];

    /// The word the file and the commands use.
    pub const fn token(self) -> &'static str {
        match self {
            LengthTopology::Star => "star",
            LengthTopology::Chain => "chain",
            LengthTopology::FlyBy => "fly_by",
            LengthTopology::T => "t",
        }
    }

    pub fn from_token(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.token() == word)
    }
}

/// One length-matching group. Members are nets, by name, each in at most
/// one group; a name the board does not have is kept and reported as
/// missing, so a renamed net does not drop out silently. A group has a
/// target with its tolerance, a skew, or both; a skew-only group (#4365
/// item 1) holds its target and tolerance at 0 and is checked against its
/// skew only ([`Self::has_target`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LengthGroup {
    pub uuid: Uuid,
    pub name: String,
    /// The length every member should reach, in mm; 0 for none.
    pub target_mm: f64,
    /// How far a member may be from the target, in mm; 0 with no target.
    pub tolerance_mm: f64,
    #[serde(default)]
    pub topology: LengthTopology,
    #[serde(default)]
    pub members: Vec<String>,
    /// How far apart the longest and shortest routed member may be, in
    /// mm (#4365); `None` checks no skew. Checked beside the band, not
    /// instead of it: see `docs/PCB_LENGTH_MATCHING.md`, "Skew".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skew_mm: Option<f64>,
}

impl LengthGroup {
    /// The name of the High Speed rule the group stands for in the Rules
    /// manager (mockup row 107).
    pub fn rule_name(&self) -> String {
        format!("MatchedLengths_{}", self.name)
    }

    /// Whether `net` is a member.
    pub fn has_member(&self, net: &str) -> bool {
        self.members.iter().any(|m| m == net)
    }

    /// Whether the group has a target: one stored as at least 1 nm. A
    /// group without one checks its skew only.
    pub fn has_target(&self) -> bool {
        is_a_target(self.target_mm)
    }

    /// Whether `length` mm is outside this group's band; never for a group
    /// without a target.
    pub fn is_out_of_band(&self, length: f64) -> bool {
        self.has_target() && is_out_of_band(length, self.target_mm, self.tolerance_mm)
    }

    /// Whether a spread of `spread` mm between the longest and shortest
    /// member is over this group's skew; never with no skew set.
    pub fn is_over_skew(&self, spread: f64) -> bool {
        self.skew_mm.is_some_and(|skew| is_over_skew(spread, skew))
    }
}

/// Whether `target_mm` is a group's target: stored as at least 1 nm. 0 is
/// a skew-only group's (#4365 item 1).
pub fn is_a_target(target_mm: f64) -> bool {
    (target_mm * NM_PER_MM).round() >= 1.0
}

/// Why a skew is refused: the board file and the `set_length_group`
/// command say it the same way.
pub const SKEW_NEGATIVE: &str = "the skew cannot be negative";

/// Whether `spread` is over `skew`, both mm, compared in whole nanometres
/// as [`is_out_of_band`] compares, so a spread equal to the skew passes. A
/// spread that is not a number is over; a negative skew counts as zero.
pub fn is_over_skew(spread: f64, skew: f64) -> bool {
    let spread = (spread.abs() * NM_PER_MM).round();
    let allowed = (skew.max(0.0) * NM_PER_MM).round();
    spread.is_nan() || spread > allowed
}

/// Whether `value` is further than `tolerance` from `target`, all mm,
/// compared in whole nanometres. A value that is not a number is out of
/// band; a negative tolerance counts as zero. The one band test the
/// length report, the tab and the `target_band` widget share.
pub fn is_out_of_band(value: f64, target: f64, tolerance: f64) -> bool {
    let off = ((value - target).abs() * NM_PER_MM).round();
    let allowed = (tolerance.max(0.0) * NM_PER_MM).round();
    off.is_nan() || off > allowed
}

#[cfg(test)]
#[path = "pcb_length_tests.rs"]
mod tests;
