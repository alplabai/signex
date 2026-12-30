//! The queries that have not moved into the core (`state/queries/`), as the
//! app registers them. `find` stays the Find dialog (Ctrl+F); `find_items` is
//! the query.

use iced::Task;

use super::{answered, refused, settled};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome, Ran};
use crate::app::notebook_measurements::query as notebook_query;
use crate::app::state::command_registry::ShellQuery;
use crate::keymap::AppCommandId;

/// Answers one query of the shell from its parsed operands.
pub(crate) type ShellQueryHandler = fn(&mut Signex, &AppCommandId, &CommandArgs) -> Ran;

const fn query(answer: ShellQueryHandler) -> ShellQuery<ShellQueryHandler> {
    ShellQuery {
        answer,
        is_check: false,
    }
}

/// A query that runs a check (`check_run`).
const fn check(answer: ShellQueryHandler) -> ShellQuery<ShellQueryHandler> {
    ShellQuery {
        answer,
        is_check: true,
    }
}

/// The queries of the shell, by id.
pub(crate) const SHELL_QUERIES: &[(&str, ShellQuery<ShellQueryHandler>)] = &[
    ("check_erc", check(Signex::check_erc)),
    ("check_drc", check(Signex::check_drc)),
    ("check_requirements", check(Signex::check_requirements)),
    // Waits for the project's net index when it is not current.
    (
        "query_cross_references",
        query(Signex::query_cross_references),
    ),
    // The project's power tree, stitched off the UI thread (#1313).
    ("query_power_tree", query(Signex::query_power_tree)),
    // The project's notebook files are read first (mockup row 198).
    ("list_annotations", query(Signex::list_annotations)),
    // The notebook's measurement reads wait for the notebook's files.
    ("notebook_measurements", query(notebook_query)),
    ("notebook_timeline", query(notebook_query)),
    ("notebook_attachments", query(notebook_query)),
    // Compare Board with Schematic as a query (#2462) and the board counters
    // with it (#2460), answered once the reads land.
    (
        "check_board_against_schematic",
        query(Signex::check_board_against_schematic),
    ),
    ("board_status", query(Signex::board_status_query)),
    // Waits for the board job when its counts are not kept yet.
    (
        "query_unrouted_connections",
        query(Signex::query_unrouted_connections),
    ),
    // The project's rails against its parts, read off the UI thread.
    ("query_rail_budget", query(Signex::query_rail_budget)),
    // A sheet or a board drawn off the UI thread to a PNG (#3075).
    ("render_view", query(Signex::render_view)),
    // The project's differential pairs (#2952), answered once its sheets that
    // are not open are read (#4112).
    ("list_diff_pairs", query(Signex::list_diff_pairs)),
    // The Project tab's sections (#1689-#1693).
    ("project_settings", query(project_settings)),
    // The Variant Manager's Compare variants and Open in BOM Studio (#2949).
    ("compare_variants", query(compare_variants)),
    ("variant_bom", query(variant_bom)),
    // The Design Checklist tab (#1291).
    ("project_checklist", query(project_checklist)),
    // A profile preset may need the profile library read first.
    ("rules_preset_diff", query(rules_preset_diff)),
    // #1116: answered once the scan of the folder lands.
    ("list_image_assets", query(list_image_assets)),
    // #1283: answered once the project's and the library's folders are read.
    ("list_snippets", query(Signex::list_snippets)),
    ("list_templates", query(Signex::list_templates)),
    // #2938: answered once the BOM, built off the UI thread, lands.
    ("query_bom", query(Signex::query_bom)),
    ("document_info", query(document_info)),
    ("read_document", query(read_document)),
    ("bom_lines", query(bom_lines)),
    // #2937: every part's footprint (`footprint_assign_operands`).
    (
        "query_footprint_assignments",
        query(query_footprint_assignments),
    ),
    ("search_parts", query(search_parts)),
    // #2944: the rows of an open library.
    ("query_library", query(query_library)),
    // #3067: the applied undo steps since a revision and who made them.
    ("query_provenance", query(query_provenance)),
    // #4147: whether a document is editable here, and what holds it.
    ("query_document_holders", query(query_document_holders)),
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

fn document_info(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    answered(app, app.document_info(args))
}

fn read_document(app: &mut Signex, _: &AppCommandId, args: &CommandArgs) -> Ran {
    answered(app, app.read_document(args))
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
