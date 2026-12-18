//! What an `erc`, `bom`, `pdf` or `outjob` run left out of its result
//! (#4014). A run with a gap still writes its result, and exits 1 with one
//! last line naming each gap: a partial result must not read as a pass
//! (docs/BATCH_CLI.md, "Incomplete results"). A direct command and an Export
//! Job output of one kind share the computation here.

use signex_erc::ProjectErcReport;
use signex_net::assemble::ChildReferenceRefusal;
use signex_output::ExportContext;
use signex_output::context::ContextIssues;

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

/// How a message names each sheet [`has_unread_sheet`] counts: an absent
/// sheet by its path, a refused declared page by its entry, an escaping
/// child reference as written, an empty one as "an empty child reference".
pub(crate) fn unread_sheet_names(set: &SheetSet) -> Vec<String> {
    let absent = (set.assembled.absent.iter()).map(|path| path.display().to_string());
    let pages = (set.refused_pages.iter()).map(|refusal| refusal.entry.clone());
    let escapes = set.refusals.iter().filter_map(|refusal| match refusal {
        ChildReferenceRefusal::Escapes { reference, .. } => Some(reference.clone()),
        ChildReferenceRefusal::Empty => Some("an empty child reference".to_owned()),
    });
    absent.chain(pages).chain(escapes).collect()
}

/// Whether an ERC run left part of the design unchecked: a sheet the walk
/// did not read (a refused child reference among them), an issue of the
/// stitch, or a check the run left out (`checks_left_out`: user rules not run or not
/// known, unreadable channel naming, a sheet's frame checks skipped). A note
/// that skips no check (a duplicate or unused broken frame template) and a
/// sheet that waits for symbol bodies are no gap, though the Export Job's
/// Validate counts the first (docs/BATCH_CLI.md, "Incomplete results").
pub(crate) fn erc_left_out(
    set: &SheetSet,
    report: &ProjectErcReport,
    checks_left_out: bool,
) -> bool {
    checks_left_out || has_unread_sheet(set) || !report.stitch_issues.is_empty()
}

/// What printed pages (a PDF, or an Export Job's PNG pages) left out: a sheet
/// the walk did not read is a page that is not printed. A page the run was
/// not asked to print is no gap; the caller leaves out the gaps of a
/// selection that cannot reach a missing sheet.
pub(crate) fn page_gaps(set: &SheetSet) -> Vec<&'static str> {
    if has_unread_sheet(set) {
        vec![UNREAD_SHEET]
    } else {
        Vec::new()
    }
}

/// What a BOM left out. `bom` writes no computed column and its root is
/// always assembled, so the last two only come up once either changes.
#[derive(Debug, Default)]
pub(crate) struct BomGaps {
    pub(crate) sheet_unread: bool,
    pub(crate) netlist_incomplete: bool,
    pub(crate) hierarchy_missing: bool,
    pub(crate) cell_failed: bool,
}

impl BomGaps {
    /// The gaps a BOM of `ctx` has before it is written; `cell_failed` is
    /// the writer's to set.
    pub(crate) fn of_scope(set: &SheetSet, issues: &ContextIssues, ctx: &ExportContext) -> Self {
        Self {
            sheet_unread: has_unread_sheet(set),
            // The parts come from `ctx.netlist_sheets`: a hole drops a sheet's.
            netlist_incomplete: issues.netlist_is_incomplete(),
            // A project whose hierarchy could not be derived falls back to the
            // printed pages, so child-sheet parts would be missing.
            hierarchy_missing: ctx.netlist_sheets.is_empty(),
            cell_failed: false,
        }
    }

    /// The name of each gap, in a fixed order.
    pub(crate) fn names(&self) -> Vec<&'static str> {
        [
            (self.sheet_unread, UNREAD_SHEET),
            (self.netlist_incomplete, NETLIST_INCOMPLETE),
            (self.hierarchy_missing, CHILD_PARTS_MISSING),
            (self.cell_failed, COMPUTED_CELL_EMPTY),
        ]
        .into_iter()
        .filter_map(|(missing, gap)| missing.then_some(gap))
        .collect()
    }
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
