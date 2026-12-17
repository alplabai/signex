//! `netlist <project.snxprj>`: the project netlist without a window.
//!
//! The scope is `signex_output::context::build` and the writer is
//! `NetlistExporter`, as in the GUI's `handle_export_netlist_finished`, with
//! the same refusals in the same order: unreadable channel naming, a child
//! file placed more than once whose parts share a designator, and a netlist
//! with a hole (a missing child or page, a cycle). The GUI offers "Export
//! anyway (incomplete)" on a hole; a batch run has nobody to ask, so it
//! always refuses and writes nothing.
//!
//! `--variant` is refused (exit 2): the GUI's netlist export has no variant
//! (connectivity does not change with one).

use signex_output::job::{NetlistGaps, NetlistRefusal, netlist_refusal};
use signex_output::{Exporter, NetlistExporter, NetlistFormat as OutputFormat, NetlistOptions};

use crate::args::{NetlistArgs, NetlistFormat};
use crate::clock::document_facts;
use crate::erc::deliver;
use crate::exit::ExitStatus;
use crate::files::ProjectFiles;
use crate::outcome::Outcome;
use crate::project::ProjectRead;
use crate::scope::{channel_naming_refusal, refused, scope_from, stitch_notes};

#[cfg(test)]
mod tests;

/// Run `netlist` over the project `args.project` names, as `read` read it.
pub(crate) fn run_netlist(
    args: &NetlistArgs,
    files: &dyn ProjectFiles,
    read: ProjectRead,
) -> Outcome {
    if args.variant.is_some() {
        return Outcome::usage("netlist has no variants".to_string());
    }
    let facts = document_facts(files.unix_seconds());
    let scope = match scope_from(files, read, "Netlist", false, facts) {
        Ok(scope) => scope,
        Err(outcome) => return outcome,
    };
    let mut notes = scope.notes.clone();
    if let Some(reason) = channel_naming_refusal(&scope) {
        return refused(notes, format!("Netlist export refused: {reason}"));
    }
    notes.extend(stitch_notes(&scope));
    let gaps = NetlistGaps {
        stitch: &scope.issues.stitch,
        missing_pages: &scope.issues.missing_pages,
        unreadable: &scope.issues.unreadable,
    };
    match netlist_refusal(&scope.ctx, &gaps) {
        // Not a hole the user can accept: the file would be wrong, not partial.
        Some(NetlistRefusal::SharedReference(reason)) => return refused(notes, reason),
        // Machine-consumed: a hole becomes missing components on the board.
        Some(NetlistRefusal::Incomplete) => {
            return refused(
                notes,
                "Netlist export refused: the netlist is incomplete (see the lines above); \
                 nothing was written"
                    .to_string(),
            );
        }
        None => {}
    }
    let options = NetlistOptions {
        format: match args.format {
            NetlistFormat::Listing => OutputFormat::Listing,
            NetlistFormat::Net => OutputFormat::NetText,
        },
        ..NetlistOptions::default()
    };
    match NetlistExporter.export(&scope.ctx, &options) {
        Ok(output) => deliver(
            args.out.as_deref(),
            output.bytes,
            ExitStatus::Clean,
            notes,
            files,
        ),
        Err(error) => refused(notes, format!("Netlist export failed: {error}")),
    }
}
