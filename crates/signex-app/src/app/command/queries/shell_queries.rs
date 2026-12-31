//! The queries that have not moved into the core (`state/queries/`), as the
//! app registers them. `find` stays the Find dialog (Ctrl+F); `find_items` is
//! the query.

use iced::Task;

use super::{answered, refused, settled};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome, Ran};
use crate::app::notebook_measurements::query as notebook_query;
use crate::app::state::command_registry::ShellQuery;
use crate::app::state::reads::ProjectReads::{self, Files, Sheets, SheetsAndBoards};
use crate::keymap::AppCommandId;

/// Answers one query of the shell from its parsed operands.
pub(crate) type ShellQueryHandler = fn(&mut Signex, &AppCommandId, &CommandArgs) -> Ran;

/// A query that only looks something up.
const fn lookup(answer: ShellQueryHandler) -> ShellQuery<ShellQueryHandler> {
    ShellQuery {
        answer,
        is_check: false,
        reads: None,
    }
}

/// A query that runs a check (`check_run`).
const fn check(answer: ShellQueryHandler) -> ShellQuery<ShellQueryHandler> {
    ShellQuery {
        answer,
        is_check: true,
        reads: None,
    }
}

/// `query`, which reads its project in one go (`whole_read`): open documents
/// of the kinds `reads` names, joined with files.
const fn over(
    reads: ProjectReads,
    query: ShellQuery<ShellQueryHandler>,
) -> ShellQuery<ShellQueryHandler> {
    ShellQuery {
        reads: Some(reads),
        ..query
    }
}

/// The queries of the shell, by id.
pub(crate) const SHELL_QUERIES: &[(&str, ShellQuery<ShellQueryHandler>)] = &[
    ("check_erc", over(Sheets, check(Signex::check_erc))),
    ("check_drc", check(Signex::check_drc)),
    (
        "check_requirements",
        over(SheetsAndBoards, check(Signex::check_requirements)),
    ),
    // Waits for the project's net index when it is not current.
    (
        "query_cross_references",
        over(Sheets, lookup(Signex::query_cross_references)),
    ),
    // The project's power tree, stitched off the UI thread (#1313).
    (
        "query_power_tree",
        over(Sheets, lookup(Signex::query_power_tree)),
    ),
    // The project's notebook files are read first (mockup row 198).
    (
        "list_annotations",
        over(Files, lookup(Signex::list_annotations)),
    ),
    // The notebook's measurement reads wait for the notebook's files, and
    // compare its readings with the part values of the sheets.
    (
        "notebook_measurements",
        over(Sheets, lookup(notebook_query)),
    ),
    ("notebook_timeline", over(Sheets, lookup(notebook_query))),
    ("notebook_attachments", over(Sheets, lookup(notebook_query))),
    // Compare Board with Schematic as a query (#2462) and the board counters
    // with it (#2460), answered once the reads land.
    (
        "check_board_against_schematic",
        over(
            SheetsAndBoards,
            lookup(Signex::check_board_against_schematic),
        ),
    ),
    (
        "board_status",
        over(SheetsAndBoards, lookup(Signex::board_status_query)),
    ),
    // Waits for the board job when its counts are not kept yet.
    (
        "query_unrouted_connections",
        lookup(Signex::query_unrouted_connections),
    ),
    // The project's rails against its parts, read off the UI thread.
    (
        "query_rail_budget",
        over(SheetsAndBoards, lookup(Signex::query_rail_budget)),
    ),
    // A sheet or a board drawn off the UI thread to a PNG (#3075).
    ("render_view", lookup(Signex::render_view)),
    // The Project tab's sections (#1689-#1693).
    ("project_settings", lookup(project_settings)),
    // The Variant Manager's Compare variants and Open in BOM Studio (#2949).
    ("compare_variants", over(Sheets, lookup(compare_variants))),
    ("variant_bom", over(SheetsAndBoards, lookup(variant_bom))),
    // The Design Checklist tab (#1291).
    ("project_checklist", lookup(project_checklist)),
    // A profile preset may need the profile library read first.
    ("rules_preset_diff", lookup(rules_preset_diff)),
    // #1116: answered once the scan of the folder lands.
    ("list_image_assets", over(Sheets, lookup(list_image_assets))),
    // #1283: answered once the project's and the library's folders are read.
    ("list_snippets", lookup(Signex::list_snippets)),
    ("list_templates", lookup(Signex::list_templates)),
    // #2938: answered once the BOM, built off the UI thread, lands.
    (
        "query_bom",
        over(SheetsAndBoards, lookup(Signex::query_bom)),
    ),
    ("document_info", lookup(document_query)),
    ("read_document", lookup(document_query)),
    ("bom_lines", over(SheetsAndBoards, lookup(bom_lines))),
    // #2937: every part's footprint (`footprint_assign_operands`). It reads
    // several open sheets, which a branch switch reloads one after another.
    (
        "query_footprint_assignments",
        over(Sheets, lookup(query_footprint_assignments)),
    ),
    ("search_parts", lookup(search_parts)),
    // #2944: the rows of an open library.
    ("query_library", lookup(query_library)),
    // #3067: the applied undo steps since a revision and who made them.
    ("query_provenance", lookup(query_provenance)),
    // #4147: whether a document is editable here, and what holds it.
    ("query_document_holders", lookup(query_document_holders)),
];

fn project_settings(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    settled(app.project_settings(args))
}

fn compare_variants(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    settled(app.compare_variants(args))
}

fn variant_bom(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    settled(app.variant_bom(args))
}

fn project_checklist(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    let outcome = match app.project_checklist(args) {
        Ok(value) => CommandOutcome::Answered(value),
        Err(reason) => CommandOutcome::Disabled { reason },
    };
    (outcome, Task::none())
}

fn rules_preset_diff(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    app.rules_preset_diff(args)
}

fn list_image_assets(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) -> Ran {
    match app.image_assets_sheet(args) {
        Ok(sheet) => app.list_image_assets(command, args, sheet),
        Err(reason) => refused(reason),
    }
}

/// `document_info` and `read_document`.
fn document_query(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) -> Ran {
    let answer = match command.as_str() {
        "document_info" => app.document_info(args),
        _ => app.read_document(args),
    };
    answered(app, answer)
}

fn bom_lines(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    answered(app, app.bom_lines(args))
}

fn query_footprint_assignments(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    answered(app, app.query_footprint_assignments(args))
}

fn search_parts(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    answered(app, app.search_parts_query(args))
}

fn query_library(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    answered(app, app.query_library(args))
}

fn query_provenance(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    answered(app, app.query_provenance(args))
}

fn query_document_holders(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    answered(app, app.query_document_holders(args))
}
