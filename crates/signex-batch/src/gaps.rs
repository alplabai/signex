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
/// The netlist the BOM's parts come from has a hole (`netlist_is_incomplete`).
pub(crate) const NETLIST_INCOMPLETE: &str = "the netlist the BOM is built from is incomplete";
/// The hierarchy could not be derived, so child sheets were not walked.
pub(crate) const CHILD_PARTS_MISSING: &str = "parts on child sheets are missing";
/// A computed BOM cell failed and was written empty.
pub(crate) const COMPUTED_CELL_EMPTY: &str = "a computed cell was written empty";

/// Whether the walk left out a sheet the project names. A sheet that is
/// there and cannot be used is not here: that run already exits 2.
pub(crate) fn has_unread_sheet(set: &SheetSet) -> bool {
    !set.assembled.absent.is_empty() || !set.refused_pages.is_empty() || !set.refusals.is_empty()
}

/// Whether an ERC run left part of the design unchecked: a sheet the walk
/// did not read, a child reference the run refused, an issue of the stitch,
/// or a check the run left out (`checks_left_out`: user rules not run or not
/// known, unreadable channel naming, a sheet's frame checks skipped). A note
/// that skips no check (a duplicate or unused broken frame template) and a
/// sheet that waits for symbol bodies are no gap, though the Export Job's
/// Validate counts the first (docs/BATCH_CLI.md, "Incomplete results").
pub(crate) fn erc_left_out(
    set: &SheetSet,
    report: &ProjectErcReport,
    checks_left_out: bool,
) -> bool {
    checks_left_out
        || has_unread_sheet(set)
        || !report.refused_references.is_empty()
        || !report.stitch_issues.is_empty()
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
