//! What an `erc` or `bom` run left out of its result (#4014). A run with a
//! gap still writes its report, and exits 1 with one last line naming each
//! gap: a partial result must not read as a pass (docs/BATCH_CLI.md,
//! "Incomplete results").

use signex_erc::ProjectErcReport;

use crate::exit::ExitStatus;
use crate::project::SheetSet;

/// The ERC did not check the whole design.
pub(crate) const ERC_NOT_WHOLE: &str =
    "the ERC did not check the whole design; the lines above say what it left out";
/// A sheet the project names was not read: absent, a declared page outside
/// the project folder, or a child reference that leaves its folder.
pub(crate) const UNREAD_SHEET: &str = "a sheet of the project was not read";
/// The hierarchy could not be derived, so child sheets were not walked.
pub(crate) const CHILD_PARTS_MISSING: &str = "parts on child sheets are missing";
/// A computed BOM cell failed and was written empty.
pub(crate) const COMPUTED_CELL_EMPTY: &str = "a computed cell was written empty";

/// Whether the walk left out a sheet the project names. A sheet that is
/// there and cannot be used is not here: that run already exits 2.
pub(crate) fn has_unread_sheet(set: &SheetSet) -> bool {
    !set.assembled.absent.is_empty() || !set.refused_pages.is_empty() || !set.refusals.is_empty()
}

/// Whether an ERC run left part of the design unchecked, as the Export
/// Job's Validate counts it for its ERC (docs/DECISIONS.md, 2026-12-12,
/// #3887): a sheet the walk did not read, an issue of the stitch, or any
/// note the check itself made (`noted`: rules not run or not known, a
/// skipped frame check, unreadable channel naming, a refused child). A
/// sheet that waits for symbol bodies was read, so it is not a gap.
pub(crate) fn erc_left_out(set: &SheetSet, report: &ProjectErcReport, noted: bool) -> bool {
    noted || has_unread_sheet(set) || !report.stitch_issues.is_empty()
}

/// `status` when the run has no gap; else exit 1, with the line naming
/// `gaps` added to `notes`, led by `label`.
pub(crate) fn status_with_gaps(
    status: ExitStatus,
    gaps: &[&str],
    label: &str,
    notes: &mut Vec<String>,
) -> ExitStatus {
    if gaps.is_empty() {
        return status;
    }
    notes.push(format!(
        "{label}: incomplete result, exit 1: {}",
        gaps.join("; ")
    ));
    ExitStatus::Failed
}
