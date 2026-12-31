//! Length matching (#2797, mockup row 107): the edits of a board's
//! length-matching groups. The groups live in the board options, so an
//! edit is the options it leaves, landed by the caller as one
//! [`super::BoardCommand::SetBoardOptions`] undo step. The report of each
//! member against its group's band, and of a group's skew (#4365), is
//! `signex_drc::length_groups`, the one the design rule check reads; it is
//! re-exported here for the Length Matching tab and the commands.

use signex_drc::length_groups::member_net;
use signex_types::format::mm_as_stored_nm;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_length::{LengthGroup, LengthTopology, SKEW_NEGATIVE};
use signex_types::pcb_options::BoardOptions;
use uuid::Uuid;

pub use signex_drc::length_groups::{
    AppliedSkew, GroupReport, MemberReport, MemberStatus, Skew, SkewSource, applied_skew, report,
};

/// Why a group edit changes nothing.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LengthGroupRefusal {
    #[error("a length-matching group needs a name")]
    NoName,
    #[error("the board has no length-matching group called `{0}`")]
    NoSuchGroup(String),
    #[error("the board already has a length-matching group called `{0}`")]
    NameTaken(String),
    #[error("a new length-matching group needs a target and a tolerance, or a skew")]
    NewGroupNeedsBand,
    /// The edit would leave a group with neither a target nor a skew.
    #[error("a length-matching group needs a target and a tolerance, or a skew")]
    NeedsTargetOrSkew,
    #[error("the target must be a length above zero that the board file can store")]
    TargetNotPositive,
    #[error("the tolerance must be a length of zero or more that the board file can store")]
    ToleranceNegative,
    /// A tolerance given to a group with a skew and no target (#4365 item
    /// 1): it makes no band without a target.
    #[error("a tolerance needs a target: give the group a target too")]
    ToleranceNeedsTarget,
    /// A skew below zero, not a number or past what the file stores; the
    /// board file's own wording.
    #[error("{}", SKEW_NEGATIVE)]
    SkewNegative,
    #[error("the board has no net called `{0}`")]
    UnknownNet(String),
}

/// One edit of the group called `name`; a group of that name is made when
/// the board has none. A field left `None` keeps its value.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GroupEdit {
    pub name: String,
    pub rename: Option<String>,
    pub target_mm: Option<f64>,
    pub tolerance_mm: Option<f64>,
    /// The group drops its target and tolerance and keeps only its skew
    /// (#4365 item 1); `target_mm` and `tolerance_mm` are then ignored.
    pub clear_band: bool,
    pub topology: Option<LengthTopology>,
    /// `None` keeps the skew, `Some(None)` clears it, `Some(Some(mm))` sets
    /// it (#4366).
    pub skew_mm: Option<Option<f64>>,
    /// The whole member list, by net name. A net that sits in another
    /// group moves here, in the same step.
    pub members: Option<Vec<String>>,
}

/// The options with `edit` applied to `board`'s groups. `new_id` names a
/// group made by this edit.
pub fn set_group(
    board: &PcbBoard,
    edit: &GroupEdit,
    new_id: impl FnOnce() -> Uuid,
) -> Result<BoardOptions, LengthGroupRefusal> {
    let name = edit.name.trim();
    if name.is_empty() {
        return Err(LengthGroupRefusal::NoName);
    }
    let mut options = board.options.clone();
    let groups = &mut options.length_groups;
    let at = match groups.iter().position(|g| g.name == name) {
        Some(at) => at,
        None => {
            // A target needs its tolerance; with neither, a skew (#4365
            // item 1), checked with the other fields below.
            let skew_set = matches!(edit.skew_mm, Some(Some(_)));
            let band = match (edit.target_mm, edit.tolerance_mm) {
                _ if edit.clear_band => None,
                (Some(target), Some(tolerance)) => Some((target, tolerance)),
                (None, None) => None,
                _ => return Err(LengthGroupRefusal::NewGroupNeedsBand),
            };
            if band.is_none() && !skew_set {
                return Err(LengthGroupRefusal::NewGroupNeedsBand);
            }
            let (target_mm, tolerance_mm) = band.unwrap_or((0.0, 0.0));
            groups.push(LengthGroup {
                uuid: new_id(),
                name: name.to_string(),
                target_mm,
                tolerance_mm,
                topology: LengthTopology::default(),
                members: Vec::new(),
                skew_mm: None,
            });
            groups.len() - 1
        }
    };
    if let Some(rename) = edit.rename.as_deref().map(str::trim) {
        if rename.is_empty() {
            return Err(LengthGroupRefusal::NoName);
        }
        if rename != name && groups.iter().any(|g| g.name == rename) {
            return Err(LengthGroupRefusal::NameTaken(rename.to_string()));
        }
        groups[at].name = rename.to_string();
    }
    if edit.clear_band {
        groups[at].target_mm = 0.0;
        groups[at].tolerance_mm = 0.0;
    }
    if let Some(target) = edit.target_mm.filter(|_| !edit.clear_band) {
        // Judged on the stored nm, as the file reads it back (a target under
        // half a nm would be written as 0 and refused on load).
        if !mm_as_stored_nm(target).is_some_and(|nm| nm > 0) {
            return Err(LengthGroupRefusal::TargetNotPositive);
        }
        groups[at].target_mm = target;
    }
    if let Some(tolerance) = edit.tolerance_mm.filter(|_| !edit.clear_band) {
        if tolerance < 0.0 || !mm_as_stored_nm(tolerance).is_some_and(|nm| nm >= 0) {
            return Err(LengthGroupRefusal::ToleranceNegative);
        }
        // A tolerance alone gives a skew-only group no band: it needs a target.
        if !groups[at].has_target() {
            return Err(LengthGroupRefusal::ToleranceNeedsTarget);
        }
        groups[at].tolerance_mm = tolerance;
    }
    if let Some(skew) = edit.skew_mm {
        if let Some(mm) = skew
            && !(mm >= 0.0 && mm_as_stored_nm(mm).is_some_and(|nm| nm >= 0))
        {
            return Err(LengthGroupRefusal::SkewNegative);
        }
        groups[at].skew_mm = skew;
    }
    if !groups[at].has_target() && groups[at].skew_mm.is_none() {
        return Err(LengthGroupRefusal::NeedsTargetOrSkew);
    }
    if let Some(topology) = edit.topology {
        groups[at].topology = topology;
    }
    if let Some(members) = &edit.members {
        let members = member_list(board, members)?;
        for (i, group) in groups.iter_mut().enumerate() {
            if i != at {
                group.members.retain(|m| !members.contains(m));
            }
        }
        groups[at].members = members;
    }
    Ok(options)
}

/// `wanted` trimmed, without empty names and repeats, each a net of the
/// board.
fn member_list(board: &PcbBoard, wanted: &[String]) -> Result<Vec<String>, LengthGroupRefusal> {
    let mut members: Vec<String> = Vec::new();
    for name in wanted.iter().map(|m| m.trim()).filter(|m| !m.is_empty()) {
        if member_net(board, name).is_none() {
            return Err(LengthGroupRefusal::UnknownNet(name.to_string()));
        }
        if !members.iter().any(|m| m == name) {
            members.push(name.to_string());
        }
    }
    Ok(members)
}

/// The options without the group called `name`. Its nets stay on the
/// board; only the group goes.
pub fn remove_group(board: &PcbBoard, name: &str) -> Result<BoardOptions, LengthGroupRefusal> {
    let mut options = board.options.clone();
    let before = options.length_groups.len();
    options.length_groups.retain(|g| g.name != name.trim());
    if options.length_groups.len() == before {
        return Err(LengthGroupRefusal::NoSuchGroup(name.trim().to_string()));
    }
    Ok(options)
}

#[cfg(test)]
#[path = "length_match_tests.rs"]
mod tests;
