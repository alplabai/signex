//! The export scope `bom`, `pdf` and `netlist` print from: the project read
//! through the port and put into `signex_output::context::build`, the
//! function the GUI's `build_scope` calls with the sheets it assembled.
//!
//! The GUI roots the scope at the project's root sheet and shows the root
//! sheet's title block as the current page; so does this.

use std::path::PathBuf;

use signex_output::context::{self, ContextInput, ContextIssues, ProjectInput};
use signex_output::template::FrameSet;
use signex_output::{DocumentFacts, ExportContext};

use crate::erc::{push_refusal, sheet_notes, unusable_sheets};
use crate::files::ProjectFiles;
use crate::frames::read_project_frames;
use crate::outcome::Outcome;
use crate::project::{Project, ProjectRead, SheetSet, read_project};

/// What an export subcommand needs of the project.
pub(crate) struct Scope {
    pub(crate) project: Project,
    pub(crate) ctx: ExportContext,
    pub(crate) issues: ContextIssues,
    /// The project's frame templates (only read when `wants_frames`).
    pub(crate) frames: FrameSet,
    /// What reading the project said: lines for standard error.
    pub(crate) notes: Vec<String>,
    /// The sheets the scope was built from: an Export Job's Validate checks
    /// these, not a second read of the files (#3767).
    pub(crate) sheets: SheetSet,
}

/// Read the project at `path` and build its export scope. `label` leads the
/// notes (`BOM`, `PDF`, `Netlist`); `wants_frames` reads the project's frame
/// templates (the PDF prints frames, the others do not); `facts` are the
/// date and time the pages print.
///
/// An unreadable project, or one with a sheet that is there and cannot be
/// used, is the `Err` outcome (exit 2): an export of it would be wrong without
/// saying so. What the GUI shows for the rest (a missing child, a missing
/// page) is left to the subcommand, which refuses or notes it as the GUI does.
pub(crate) fn build_scope(
    files: &dyn ProjectFiles,
    path: &std::path::Path,
    label: &str,
    wants_frames: bool,
    facts: DocumentFacts,
) -> Result<Scope, Outcome> {
    let read = read_project(files, path);
    scope_from(files, read, label, wants_frames, facts)
}

/// [`build_scope`] over the project and sheets `read` already holds: the run
/// reads its project once (#3767).
pub(crate) fn scope_from(
    files: &dyn ProjectFiles,
    read: ProjectRead,
    label: &str,
    wants_frames: bool,
    facts: DocumentFacts,
) -> Result<Scope, Outcome> {
    let (project, set) =
        read.map_err(|error| Outcome::usage(format!("cannot read the project: {error}")))?;
    let mut notes = sheet_notes(&set, label);
    if let Some(refusal) = unusable_sheets(&project, &set) {
        notes.push(refusal);
        return Err(Outcome::usage_with(notes));
    }
    let sheets = &set.assembled.sheets;
    let frames = if wants_frames {
        // The frames are the PDF's, also in an Export Job.
        read_project_frames(files, &project.dir, sheets, "PDF", &mut notes)
    } else {
        FrameSet::default()
    };
    let unreadable: Vec<(PathBuf, String)> = set.assembled.failed.clone();
    // `unusable_sheets` found the root among the sheets.
    let title_block = sheets
        .get(&project.root)
        .map(|root| root.title_block.clone())
        .unwrap_or_default();
    let (ctx, issues) = context::build(ContextInput {
        project: Some(ProjectInput {
            data: &project.data,
            dir: &project.dir,
            pages: &project.pages,
        }),
        loose_pages: Vec::new(),
        sheets,
        root: Some(&project.root),
        pages_outside_the_hierarchy: &set.assembled.pages_outside_the_hierarchy,
        unreadable: &unreadable,
        fold: project.fold,
        current: &project.root,
        title_block: &title_block,
        document_facts: facts,
        templates: &frames,
    });
    for refusal in issues.refused_references.iter().chain(&set.refusals) {
        push_refusal(&mut notes, refusal, label);
    }
    notes.extend(skipped_page_notes(&issues, label));
    Ok(Scope {
        project,
        ctx,
        issues,
        frames,
        notes,
        sheets: set,
    })
}

/// The lines the GUI logs for pages the scope skipped.
fn skipped_page_notes(issues: &ContextIssues, label: &str) -> Vec<String> {
    issues
        .skipped_pages
        .iter()
        .map(|(name, path)| {
            format!(
                "{label}: skipping sheet {name} ({}): not loadable",
                path.display()
            )
        })
        .collect()
}

/// The lines the GUI's `log_stitch_issues` logs for an export of `ctx`:
/// each stitch problem, and a netlist that is missing or incomplete.
pub(crate) fn stitch_notes(scope: &Scope) -> Vec<String> {
    let mut notes: Vec<String> = scope
        .issues
        .messages()
        .into_iter()
        .map(|message| format!("Export: {message}"))
        .collect();
    if scope.ctx.netlist.is_none() {
        notes.push(format!(
            "Export: no netlist derived for {} — NET_NAME() annotations will be unresolved",
            scope.project.root.display()
        ));
    } else if scope.issues.netlist_is_incomplete() {
        notes.push(
            "Export: the project netlist is incomplete — NET_NAME() annotations may be \
             unresolved and may show the WRONG net name, because nets that merge through \
             the missing sheet's ports stay split. Do not use this export as a wiring \
             reference."
                .to_string(),
        );
    }
    notes
}

/// The refusal when the project's saved channel naming cannot be read: the
/// scope's channel names are not the project's, so nothing is written (the
/// GUI's `refused_for_channel_naming`).
pub(crate) fn channel_naming_refusal(scope: &Scope) -> Option<String> {
    scope.issues.channel_naming_unreadable.then(|| {
        "this project's channel naming, harness definitions and differential pair classes \
         cannot be read by this version of Signex, so nothing was written"
            .to_string()
    })
}

/// An outcome that wrote nothing because the export was refused (exit 1):
/// the scope's notes, then `reason`.
pub(crate) fn refused(mut notes: Vec<String>, reason: String) -> Outcome {
    notes.push(reason);
    Outcome::refused(notes)
}
