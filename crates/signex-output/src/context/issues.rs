//! What went wrong while deriving an export scope's netlist, and the walk it
//! was derived from.

use std::path::PathBuf;

use signex_net::assemble::ChildReferenceRefusal;
use signex_net::{ChannelDesignators, SheetOccurrence, StitchIssue};
use signex_types::path_key::CaseFold;

use super::ScopeNumbering;
use crate::ExportContext;

/// Everything that went wrong while deriving the export's netlist.
#[derive(Default)]
pub struct ContextIssues {
    /// What the stitcher reported in-band.
    pub stitch: Vec<StitchIssue>,
    /// Declared pages with no file at their path at all. A page that does not
    /// exist is also dropped from the exported page set, so the PDF comes out
    /// short a page.
    ///
    /// A page that exists and was read but that nothing hierarchically
    /// references is *not* a shortfall of its own (#430): `project_roots`
    /// names it as an entry point in its own right, so the stitcher's
    /// multi-root traversal walks it as an independent top-level page and a
    /// flat multi-page project's second, third, … page contributes instead of
    /// vanishing.
    pub missing_pages: Vec<PathBuf>,
    /// Sheets that exist but could not be read: `(path, why)`.
    pub unreadable: Vec<(PathBuf, String)>,
    /// The project's sheet numbering (#1081), not an issue list: its own
    /// problems never stop an export. `None` for a loose document.
    pub sheet_numbering: Option<ScopeNumbering>,
    /// The project has channels and its saved naming cannot be read: this
    /// scope's channel names are not the project's, so nothing is output.
    pub channel_naming_unreadable: bool,
    /// Child references the graph refused to follow because they leave the
    /// parent sheet's folder (#463), for the caller to report.
    pub refused_references: Vec<ChildReferenceRefusal>,
    /// Declared pages with no assembled sheet, skipped from the printed
    /// pages: `(entry name, path)`.
    pub skipped_pages: Vec<(String, PathBuf)>,
    /// The root sheet, when it is not part of the assembled project (absent,
    /// or present and unparseable), so no netlist was derived.
    pub root_not_assembled: Option<PathBuf>,
    /// The placements the stitcher walked (#1133).
    pub walk: ScopeWalk,
}

/// The occurrences the stitcher walked for a scope, with how sheet paths key
/// against them and the channel designators at each placement. Empty when no
/// hierarchy was derived.
#[derive(Default)]
pub struct ScopeWalk {
    /// Every placement the walk reached, in walk order.
    pub occurrences: Vec<SheetOccurrence>,
    /// The base directory and fold the walk's sheet keys were made with.
    pub keying: Option<(Option<PathBuf>, CaseFold)>,
    /// The channel designators at each placement (#2740).
    pub channels: ChannelDesignators,
}

impl ContextIssues {
    /// [`netlist_is_incomplete`] over these issues.
    pub fn netlist_is_incomplete(&self) -> bool {
        netlist_is_incomplete(&self.stitch, &self.missing_pages, &self.unreadable)
    }

    /// [`shared_reference_refusal`] over these issues' stitch issues.
    pub fn shared_reference_refusal(&self, ctx: &ExportContext) -> Option<String> {
        shared_reference_refusal(&self.stitch, ctx)
    }

    /// [`issue_messages`] over these issues.
    pub fn messages(&self) -> Vec<String> {
        issue_messages(&self.stitch, &self.unreadable, &self.missing_pages)
    }
}

/// One user-facing line per problem of a scope, in a stable order: the
/// stitcher's issues, then the sheets that exist but could not be read, then
/// the declared pages with no file.
pub fn issue_messages(
    stitch: &[StitchIssue],
    unreadable: &[(PathBuf, String)],
    missing_pages: &[PathBuf],
) -> Vec<String> {
    let mut out: Vec<String> = stitch.iter().map(stitch_issue_message).collect();
    // Reported separately from MissingChild on purpose: "could not be
    // found" sends the user hunting for a file that is sitting right
    // there, when the real problem is its contents. Listed first so it
    // explains any page below that is uncovered *because* of it.
    for (path, why) in unreadable {
        out.push(format!("Netlist: sheet '{}' {why}", path.display()));
    }
    for path in missing_pages {
        out.push(format!(
            "Netlist: page '{}' is listed in the project but no file exists at that \
             path — it is dropped from the netlist and from the exported pages",
            path.display()
        ));
    }
    out
}

/// The ERC check's lines for what the run could not check, in the words the
/// app's Validate and `signex-batch outjob` both use (#3920): each sheet that
/// could not be read, each sheet that was not found, then each issue the
/// stitcher reported. Each is a warning, so each fails Validate (#3887).
pub fn erc_unchecked_lines(
    unreadable: &[(PathBuf, String)],
    absent: &[PathBuf],
    stitch: &[StitchIssue],
) -> Vec<String> {
    let unread = unreadable
        .iter()
        .map(|(path, why)| format!("ERC: sheet {} {why}", path.display()));
    let missing = absent
        .iter()
        .map(|path| format!("ERC: sheet {} was not found", path.display()));
    unread
        .chain(missing)
        .chain(stitch.iter().map(stitch_issue_message))
        .collect()
}

/// The line for one issue the stitcher reported in-band. Every consumer of
/// [`signex_net::build_project_netlist`] must surface its issues: the netlist
/// is always produced, so a dropped `MissingChild` means an exported netlist
/// that is quietly missing a whole subtree.
pub fn stitch_issue_message(issue: &StitchIssue) -> String {
    use StitchIssue as I;
    match issue {
        I::MissingChild {
            parent_path,
            sheet_name,
            filename,
        } => format!(
            "Netlist: sheet '{sheet_name}' on '{parent_path}' references a child '{filename}' that could not be found"
        ),
        I::MissingRoot { key } => {
            format!(
                "Netlist: page '{key}' is declared but was not loaded; it is not in the netlist"
            )
        }
        I::SheetCycle {
            parent_path,
            filename,
        } => format!("Netlist: sheet cycle — '{parent_path}' re-enters '{filename}'"),
        I::DuplicateSheetUuid {
            filename_a,
            filename_b,
        } => format!(
            "Netlist: sheets '{filename_a}' and '{filename_b}' share a UUID (copied as a template?)"
        ),
        I::SharedReferenceAcrossInstances {
            filename,
            reference,
        } => format!(
            "Netlist: reference '{reference}' in '{filename}' is shared across sheet instances"
        ),
        I::NameCollision { name } => {
            format!(
                "Netlist: two distinct nets are both named '{name}'; the later one was suffixed"
            )
        }
        // Deliberately names the two FILES, not the derived key: the key is
        // normalized (and case-folded on a case-insensitive host), so it is a
        // string the user never typed and cannot search for. The paths are.
        I::SheetKeyCollision { kept, dropped, .. } => format!(
            "Netlist: '{dropped}' and '{kept}' are indistinguishable to this project \
             (same path once normalized for this filesystem); only '{kept}' is in the \
             netlist — rename one of them so both are included"
        ),
    }
}

/// Whether the derived netlist is missing connectivity rather than merely
/// oddly named, from a scope's `stitch` issues, its `missing_pages` and its
/// `unreadable` sheets.
///
/// A `MissingChild` subtree does not just leave its own nets out: nets that
/// should merge through that sheet's ports stay split, so the surviving nets
/// can carry the *wrong* names. `SheetCycle` truncates the walk with the same
/// effect, and a declared page with no file behind it (or a `MissingRoot`
/// one, absent from the sheets handed to the stitcher) is a whole page of
/// components and nets that never made it in. `SheetKeyCollision` is a hole
/// too, though a different one: the dropped sheet never entered the graph at
/// all, so its components and nets are simply absent — nothing is stitched
/// from the wrong file and nothing is grafted in twice, which is what the
/// pre-#466 filename-keyed model did and what this variant's predecessor
/// described. The remaining `StitchIssue` variants (duplicate UUIDs, shared
/// references, name collisions) describe a complete netlist with a naming or
/// annotation problem — loud, but not a hole.
pub fn netlist_is_incomplete(
    stitch: &[StitchIssue],
    missing_pages: &[PathBuf],
    unreadable: &[(PathBuf, String)],
) -> bool {
    !missing_pages.is_empty()
        || !unreadable.is_empty()
        || stitch.iter().any(|issue| {
            matches!(
                issue,
                StitchIssue::MissingChild { .. }
                    | StitchIssue::MissingRoot { .. }
                    | StitchIssue::SheetCycle { .. }
                    | StitchIssue::SheetKeyCollision { .. }
            )
        })
}

/// The refusal text when one child file is placed more than once and its
/// parts keep one shared designator. The `.NET` file keys every terminal on
/// the designator alone, so the two physical parts would collapse into a
/// single `[ ... ]` block with that part's pin listed in two nets.
///
/// Power references (`#PWR*`, `is_power`) are neither refused nor listed:
/// they get no component block and stay out of the net blocks, so two
/// placements sharing one cannot merge anything. `ctx` is the scope the
/// `stitch` issues came from; its `netlist_sheets` say which references are
/// power.
pub fn shared_reference_refusal(stitch: &[StitchIssue], ctx: &ExportContext) -> Option<String> {
    let placements = ctx.sheet_placements();
    let is_power = |reference: &str| {
        reference.starts_with("#PWR")
            || placements.iter().any(|(sheet, path)| {
                sheet
                    .symbols
                    .iter()
                    .any(|sym| sym.is_power && sym.designator_in(path) == reference)
            })
    };
    let shared: std::collections::BTreeSet<String> = stitch
        .iter()
        .filter_map(|issue| match issue {
            StitchIssue::SharedReferenceAcrossInstances {
                filename,
                reference,
            } if !is_power(reference) => Some(format!("{reference} (in {filename})")),
            _ => None,
        })
        .collect();
    if shared.is_empty() {
        return None;
    }
    Some(format!(
        concat!(
            "Netlist export refused: a sheet file is placed more than once and its ",
            "designator(s) {} are shared by every placement, so two parts would merge ",
            "into one in the .NET file. Give each placement its own designators ",
            "(or use a separate sheet file per instance) and export again.",
        ),
        shared.into_iter().collect::<Vec<_>>().join(", ")
    ))
}
