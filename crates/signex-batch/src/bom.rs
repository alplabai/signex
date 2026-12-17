//! `bom <project.snxprj>`: the bill of materials without a window.
//!
//! The scope is `signex_output::context::build` over the project's sheets and
//! the writer is `BomExporter`, the pair the GUI's BOM export runs
//! (`handle_export_bom_finished`) with the dialog's default options: grouped,
//! the six default columns, not-fitted parts left out. `--variant` is the
//! dialog's variant pick.
//!
//! The library columns (unit price, lifecycle, the library name of a part)
//! are filled from the libraries the project declares, by the code the GUI
//! fills them with (`library_columns`, #3639): the prices are the ones the
//! library files already cache, with no network and no distributor call.
//!
//! Known gaps against the GUI BOM, which reads state only the app holds:
//! - the GUI also reads libraries the user opened that the project does not
//!   declare; this reads the declared ones only;
//! - parts the board leaves out of the BOM (footprint types such as
//!   Mechanical) are read from the board only while it is open in the app, so
//!   every part stays in;
//! - the alternates column is the project's own `bom_alternates`, as in the
//!   GUI, and is filled.

use signex_output::{BomExporter, BomFormat as OutputFormat, BomOptions, Exporter};

use crate::args::{BomArgs, BomFormat};
use crate::clock::document_facts;
use crate::erc::deliver;
use crate::exit::ExitStatus;
use crate::files::ProjectFiles;
use crate::gaps::{self as gap, has_unread_sheet, status_with_gaps};
use crate::library_columns::read_library_columns;
use crate::outcome::Outcome;
use crate::project::ProjectRead;
use crate::scope::{Scope, channel_naming_refusal, refused, scope_from, stitch_notes};
use crate::variant::{named_variant, resolve_variant};

#[cfg(test)]
mod tests;

/// The most validation lines said on standard error, as the GUI's summary
/// card shows.
const SHOWN_ISSUES: usize = 8;

/// Run `bom` over the project `args.project` names, as `read` read it.
pub(crate) fn run_bom(args: &BomArgs, files: &dyn ProjectFiles, read: ProjectRead) -> Outcome {
    // A workbook is binary: standard output is no place for it.
    if args.format == BomFormat::Xlsx && args.out.is_none() {
        return Outcome::usage(
            "`bom --format xlsx` writes a binary file; give `--out FILE`".into(),
        );
    }
    let facts = document_facts(files.unix_seconds());
    let scope = match scope_from(files, read, "BOM", false, facts) {
        Ok(scope) => scope,
        Err(outcome) => return outcome,
    };
    let variant = match resolve_variant(&scope.project.data, args.variant.as_deref()) {
        Ok(variant) => variant,
        Err(reason) => {
            let mut notes = scope.notes;
            notes.push(format!("signex-batch: {reason}"));
            return Outcome::usage_with(notes);
        }
    };
    let mut notes = scope.notes.clone();
    notes.extend(stitch_notes(&scope));
    if let Some(reason) = channel_naming_refusal(&scope) {
        return refused(notes, format!("BOM export refused: {reason}"));
    }
    let Scope {
        project,
        ctx,
        issues,
        sheets,
        ..
    } = scope;
    let mut gaps = BomGaps {
        sheet_unread: has_unread_sheet(&sheets),
        // The parts come from `ctx.netlist_sheets`: a hole drops a sheet's.
        netlist_incomplete: issues.netlist_is_incomplete(),
        // A project whose hierarchy could not be derived falls back to the
        // printed pages, so child-sheet parts would be missing.
        hierarchy_missing: ctx.netlist_sheets.is_empty(),
        cell_failed: false,
    };
    if gaps.hierarchy_missing {
        notes.push(
            "BOM: project hierarchy could not be derived - parts on child sheets are not included"
                .to_string(),
        );
    }
    let libraries = read_library_columns(files, &project, &ctx);
    notes.extend(libraries.notes);
    let options = BomOptions {
        library_names: libraries.names,
        price_book: libraries.price_book,
        lifecycle_book: libraries.lifecycle_book,
        format: match args.format {
            BomFormat::Csv => OutputFormat::Csv,
            BomFormat::Html => OutputFormat::Html,
            BomFormat::Xlsx => OutputFormat::Xlsx,
        },
        active_variant: named_variant(&variant),
        alternates: project.data.bom_alternates.clone(),
        ..BomOptions::default()
    };
    let output = match BomExporter.export(&ctx, &options) {
        Ok(output) => output,
        Err(error) => return refused(notes, format!("BOM export failed: {error}")),
    };
    if let Some(summary) = output.validation_report.summary() {
        notes.push(format!("BOM: validation found {summary}"));
        notes.extend(
            (output.validation_report.issues.iter().take(SHOWN_ISSUES))
                .map(|issue| format!("BOM: - {}", issue.message)),
        );
    }
    // A computed cell that failed is written empty.
    notes.extend(output.computed_issues.iter().map(ToString::to_string));
    gaps.cell_failed = !output.computed_issues.is_empty();
    let status = status_with_gaps(ExitStatus::Clean, &gaps.names(), "BOM", &mut notes);
    deliver(args.out.as_deref(), output.bytes, status, notes, files)
}

/// What the BOM left out (`gaps.rs`). `bom` writes no computed column and
/// its root is always assembled, so the last two only come up once either
/// changes.
#[derive(Debug, Default)]
struct BomGaps {
    sheet_unread: bool,
    netlist_incomplete: bool,
    hierarchy_missing: bool,
    cell_failed: bool,
}

impl BomGaps {
    /// The name of each gap, in a fixed order.
    fn names(&self) -> Vec<&'static str> {
        [
            (self.sheet_unread, gap::UNREAD_SHEET),
            (self.netlist_incomplete, gap::NETLIST_INCOMPLETE),
            (self.hierarchy_missing, gap::CHILD_PARTS_MISSING),
            (self.cell_failed, gap::COMPUTED_CELL_EMPTY),
        ]
        .into_iter()
        .filter_map(|(missing, gap)| missing.then_some(gap))
        .collect()
    }
}
