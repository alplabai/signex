//! The read-only query commands (#2172): `list_documents`, `document_info`,
//! `resolve`, `find_items`, `read_document`, `query_pins`, the checks
//! `check_erc` and `check_drc` (#2199) and `check_requirements` (#2339),
//! answered once their run lands, and
//! the Rules manager reads `rules_list`, `rules_get`, `rules_effective`,
//! `rules_explain`, `rules_conflicts`, `rules_matrix_get` and
//! `rules_preset_diff` (#2398, `app::rules_tab`; a profile preset reads the
//! rule profile library, read off the update loop first), the notebook's
//! `notebook_measurements`, `notebook_timeline` and `notebook_attachments`
//! (mockup row 199, `app::notebook_measurements`), and the board
//! queries `measure_board`, `query_board_nets` and `find_similar_items`
//! (#2403), `query_unrouted_connections` (the ratsnest's lines), `board_panel` (#2410, `app::board_panel`), the layout plan's
//! `layout_plan_get` and `layout_plan_status` (#2942, `app::layout_plan`),
//! the Project tab's `project_settings` (#1689-#1693, `app::project_tab`)
//! with the Variant Manager's `compare_variants` and `variant_bom` (#2949),
//! `project_checklist` (#1291, with the last run of the checklist's checks),
//! `list_snippets` and `list_templates` (#1283, `app::design_reuse`),
//! `query_net_ties` (#1277), the BOM's `bom_lines` (#1988), the project's
//! differential pairs `list_diff_pairs` (#2952, `app::diff_pair_classes`),
//! `query_footprint_assignments` (#2937, `footprint_assign_operands`),
//! `check_board_against_schematic` (#2462, `app::compare_board`),
//! `board_status` (#2460), `query_rail_budget` (#2943), the BOM and part
//! search queries `query_bom` (#2938) and `search_parts` (#1297, `bom`),
//! `query_library` (#2944, the rows of an open library),
//! `list_annotations` (mockup row 198, the project's notebook files),
//! `query_cross_references` (#1273, once the project's net index is
//! current), `query_power_tree` (#1313, `app::power_tree`, run by
//! `off_thread`) and `render_view` (#3075, a sheet or a board drawn to a
//! PNG), answered once their reads land, `query_provenance` (#3067, who
//! made each undo step) and `describe` (#2326, a command's schemas). Each
//! answers with data through [`CommandOutcome::Answered`], never a bare
//! `Ran`, and reads only the documents (engines, boards, editors, projects,
//! the library): no active tab (but the one `render_view` draws when it names
//! no document), window, selection or panel is looked at, and
//! none is changed. What it cannot answer yet it refuses with the reason; it
//! never guesses. The queries that moved into the core answer from its table
//! (`app::state::queries`), asked first.
//!
//! Which ids the commands print, and where each kind stores one, is in
//! `docs/DOCUMENT_IDS.md`; the answer shapes are in `docs/COMMANDS.md`.

mod annotations;
pub use annotations::AnnotationsListed;
mod board;
mod board_status;
mod bom;
mod bom_lines;
#[cfg(test)]
mod bom_tests;
mod check_drc;
mod check_erc;
mod check_requirements;
mod check_run;
pub use check_run::CheckFinished;
mod cross_refs;
mod documents;
mod holders;
mod images;
mod library;
pub(crate) use library::{library_json, row_json, rows_answer};
mod off_thread;
mod provenance;
mod provenance_sub_steps;
pub(in crate::app::command) use crate::app::state::queries::pins::pin_id;
mod power_tree;
mod rail_budget;
mod read;
mod render_raster;
mod render_view;
mod transient;
mod unrouted;

use iced::Task;
use serde_json::Value;
use signex_i18n::RenderTranslatable;

use super::{CommandArgs, CommandOutcome, OperandValue};
#[cfg(test)]
use crate::app::state::queries::sheet_view;
use crate::app::state::queries::{CoreQuery, QueryData, QueryRefusal, core_query};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// The ids of the query commands. `find` stays the Find dialog (Ctrl+F);
/// `find_items` is the query.
const QUERY_IDS: &[&str] = &[
    // #2326: a command's operands and answer, as JSON schemas.
    "describe",
    "list_documents",
    "document_info",
    "resolve",
    "find_items",
    "read_document",
    "query_pins",
    "query_cross_references",
    "query_net_ties",
    "check_erc",
    "check_drc",
    "check_requirements",
    "rules_list",
    "rules_get",
    "rules_effective",
    "rules_explain",
    "rules_conflicts",
    "measure_board",
    "query_board_nets",
    "query_unrouted_connections",
    "find_similar_items",
    "rules_matrix_get",
    "rules_preset_diff",
    "board_panel",
    "project_settings",
    "project_checklist",
    "project_checklist_link_choices",
    // #2796: a block diagram's blocks, ports, connections and groups.
    "query_block_diagram",
    "query_power_tree",
    // #1283: the snippets and templates of the project in view and the
    // library, answered once their folders are read.
    "list_snippets",
    "list_templates",
    "bom_lines",
    // #2949: the Variant Manager's Compare variants and Open in BOM Studio.
    "compare_variants",
    "variant_bom",
    "list_diff_pairs",
    "list_annotations",
    // #1116: the project's image assets, read off the UI thread.
    "list_image_assets",
    // #3522: a sheet's timing diagrams and the net of each lane.
    "query_timing_diagrams",
    // #2937: every part's footprint (`footprint_assign_operands`).
    "query_footprint_assignments",
    "check_board_against_schematic",
    "board_status",
    "layout_plan_get",
    "layout_plan_status",
    "query_rail_budget",
    "query_bom",
    "search_parts",
    // #2944: the rows of an open library.
    "query_library",
    // #3075: a sheet or a board drawn to a PNG the answer carries.
    "render_view",
    // #3067: the applied undo steps since a revision and who made them.
    "query_provenance",
    // #4147: whether a document is editable here, and what holds it.
    "query_document_holders",
    // #3666: the project's layout rules and modules.
    "get_schematic_layout_rules",
    "list_modules",
];

/// The queries that run a check (`check_run`): each says nothing in
/// Messages; its report names what it did not read.
const CHECK_IDS: &[&str] = &["check_erc", "check_drc", "check_requirements"];

/// Is `command` one of the checks?
pub fn is_check(command: &AppCommandId) -> bool {
    CHECK_IDS.contains(&command.as_str())
}

/// Every query command id: these and the notebook's measurement reads.
pub(crate) fn query_command_ids() -> impl Iterator<Item = &'static str> {
    QUERY_IDS
        .iter()
        .copied()
        .chain(crate::app::notebook_measurements::QUERY_IDS)
}

/// Is `command` one of the query commands?
pub fn is_query(command: &AppCommandId) -> bool {
    query_command_ids().any(|query| query == command.as_str())
}

/// What running a query did: the answer or the reason it was refused.
pub(super) type Answer = Result<Value, String>;

/// The text of operand `name`, if it was given.
pub(super) use super::operand_str as text_operand;

/// The `bool` operand `name`, if it was given.
pub(super) fn bool_operand(args: &CommandArgs, name: &str) -> Option<bool> {
    match args.operand(name) {
        Some(OperandValue::Bool(value)) => Some(*value),
        _ => None,
    }
}

/// The items of an operand given as a JSON list of strings (`["R-1","C-1"]`,
/// as `documents` is), each kept whole, commas included; `None` for any
/// other text, which is one value and keeps its single answer (`4,7k`).
pub(super) fn json_list(given: &str) -> Option<Vec<String>> {
    if !given.trim_start().starts_with('[') {
        return None;
    }
    serde_json::from_str(given).ok()
}

impl Signex {
    /// Run `command` if it is a query. `None` when it is not one, so the
    /// caller runs it as it
    /// always did. A query that is missing a required operand, or names a
    /// document that does not exist, is refused with the reason.
    pub(crate) fn run_query(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Option<(CommandOutcome, Task<Message>)> {
        run_query(self, command, args)
    }
}

fn run_query(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Option<(CommandOutcome, Task<Message>)> {
    let id = command.as_str();
    if !query_command_ids().any(|query| query == id) {
        return None;
    }
    if let Some(missing) = missing_required(command, args) {
        return Some(refused(format!("`{id}` needs the operand `{missing}`")));
    }
    // A computed token (`${CurrentDate}`) answers the time of the query.
    app.read_clock();
    // Ids are made unique before anything is listed or addressed.
    app.reconcile_document_ids();
    // A query that moved into the core has no arm below.
    if let Some(query) = core_query(id) {
        return Some(run_core_query(app, command, query, args));
    }
    match id {
        "check_erc" => return Some(app.check_erc(command, args)),
        "check_drc" => return Some(app.check_drc(command, args)),
        "check_requirements" => return Some(app.check_requirements(command, args)),
        // Waits for the project's net index when it is not current.
        "query_cross_references" => return Some(app.query_cross_references(command, args)),
        // The project's power tree, stitched off the UI thread (#1313).
        "query_power_tree" => return Some(app.query_power_tree(command, args)),
        // The project's notebook files are read first (mockup row 198).
        "list_annotations" => return Some(app.list_annotations(command, args)),
        // The notebook's measurement reads wait for the notebook's files.
        "notebook_measurements" | "notebook_timeline" | "notebook_attachments" => {
            return Some(crate::app::notebook_measurements::query(app, command, args));
        }
        // Compare Board with Schematic as a query (#2462) and the board
        // counters with it (#2460), answered once the reads land.
        "check_board_against_schematic" => {
            return Some(app.check_board_against_schematic(command, args));
        }
        "board_status" => return Some(app.board_status_query(command, args)),
        // Waits for the board job when its counts are not kept yet.
        "query_unrouted_connections" => {
            return Some(app.query_unrouted_connections(command, args));
        }
        // The project's rails against its parts, read off the UI thread.
        "query_rail_budget" => return Some(app.query_rail_budget(command, args)),
        // A sheet or a board drawn off the UI thread (#3075).
        "render_view" => return Some(app.render_view(command, args)),
        // The Rules manager's reads (#2398).
        "rules_list" | "rules_get" | "rules_effective" | "rules_explain" | "rules_conflicts" => {
            let outcome = match app.rules_query(id, args) {
                Ok(value) => CommandOutcome::Answered(value),
                Err(reason) => CommandOutcome::disabled(reason),
            };
            return Some((outcome, Task::none()));
        }
        "rules_matrix_get" => {
            let outcome = match app.rules_matrix_get(args) {
                Ok(value) => CommandOutcome::Answered(value),
                Err(reason) => CommandOutcome::disabled(reason),
            };
            return Some((outcome, Task::none()));
        }
        // The project's layout rules and modules (#3666).
        "get_schematic_layout_rules" | "list_modules" => {
            let outcome = match app.schematic_layout_query(id, args) {
                Ok(value) => CommandOutcome::Answered(value),
                Err(reason) => CommandOutcome::Disabled { reason },
            };
            return Some((outcome, Task::none()));
        }
        // The project's differential pairs (#2952), answered once its sheets
        // that are not open are read (#4112).
        "list_diff_pairs" => return Some(app.list_diff_pairs(command, args)),
        // The Project tab's sections (#1689-#1693).
        "project_settings" | "compare_variants" | "variant_bom" => {
            let answer = match id {
                "compare_variants" => app.compare_variants(args),
                "variant_bom" => app.variant_bom(args),
                _ => app.project_settings(args),
            };
            let outcome = match answer {
                Ok(value) => CommandOutcome::Answered(value),
                Err(reason) => CommandOutcome::disabled(reason),
            };
            return Some((outcome, Task::none()));
        }
        // The Design Checklist tab (#1291) and its link picker.
        "project_checklist" | "project_checklist_link_choices" => {
            let answer = if id == "project_checklist" {
                app.project_checklist(args)
            } else {
                app.project_checklist_link_choices(args)
            };
            let outcome = match answer {
                Ok(value) => CommandOutcome::Answered(value),
                Err(reason) => CommandOutcome::Disabled { reason },
            };
            return Some((outcome, Task::none()));
        }
        // A profile preset may need the profile library read first.
        "rules_preset_diff" => return Some(app.rules_preset_diff(args)),
        // #1116: answered once the scan of the folder lands.
        "list_image_assets" => {
            return Some(match app.image_assets_sheet(args) {
                Ok(sheet) => app.list_image_assets(command, args, sheet),
                Err(reason) => refused(reason),
            });
        }
        // #2796: a block diagram, answered by its slice; one not open is
        // read first.
        "query_block_diagram" => {
            if let Some(waiting) = app.open_diagram_first(id, args) {
                return Some(waiting);
            }
            return Some((app.query_block_diagram_outcome(args), Task::none()));
        }
        "list_snippets" => return Some(app.list_snippets(command, args)),
        "list_templates" => return Some(app.list_templates(command, args)),
        // #2938: answered once the BOM, built off the UI thread, lands.
        "query_bom" => return Some(app.query_bom(command, args)),
        _ => {}
    }
    let answer = match id {
        "document_info" => app.document_info(args),
        "bom_lines" => app.bom_lines(args),
        "measure_board" => app.measure_board(args),
        "query_footprint_assignments" => app.query_footprint_assignments(args),
        "layout_plan_status" => app.layout_plan_status(args),
        "search_parts" => app.search_parts_query(args),
        "query_library" => app.query_library(args),
        "query_provenance" => app.query_provenance(args),
        "query_document_holders" => app.query_document_holders(args),
        "query_timing_diagrams" => {
            super::document_operands::named_sheet(app, args, "`query_timing_diagrams`")
                .and_then(|sheet| app.query_timing_diagrams(&sheet))
        }
        _ => app.read_document(args),
    };
    Some(answered(app, answer))
}

/// Ask `query` of the core for `command`, and put its answer or its refusal
/// into words. A block diagram that is not open is read first where it can be.
pub(crate) fn run_core_query(
    app: &mut Signex,
    command: &AppCommandId,
    query: CoreQuery,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    let call = app.call_context(());
    let answer = (query.answer)(&app.document_state, &call, &args.operands.values);
    if matches!(answer, Err(QueryRefusal::DiagramNotOpen(_)))
        && let Some(waiting) = app.open_diagram_first(command.as_str(), args)
    {
        return waiting;
    }
    let outcome = match answer {
        Ok(answer) => CommandOutcome::Answered(in_words(answer)),
        Err(QueryRefusal::Text(reason)) => CommandOutcome::disabled(reason),
        Err(QueryRefusal::Named(reason) | QueryRefusal::DiagramNotOpen(reason)) => {
            CommandOutcome::Disabled { reason }
        }
    };
    let task = if query.reads_heads {
        app.read_all_missing_document_headers()
    } else {
        Task::none()
    };
    (outcome, task)
}

/// The data of `answer` with its catalog texts written in, in English as
/// every answer is.
fn in_words(answer: QueryData) -> Value {
    let QueryData { mut data, texts } = answer;
    for (at, text) in texts {
        let slot = data.pointer_mut(&at);
        debug_assert!(slot.is_some(), "the answer has no slot at `{at}`");
        if let Some(slot) = slot {
            *slot = text.render_en_us().into();
        }
    }
    data
}

/// `answer` as an outcome. The heads of referenced files that were never
/// read are read now, so the next answer names them.
fn answered(app: &Signex, answer: Answer) -> (CommandOutcome, Task<Message>) {
    let task = app.read_all_missing_document_headers();
    match answer {
        Ok(value) => (CommandOutcome::Answered(value), task),
        Err(reason) => (CommandOutcome::disabled(reason), task),
    }
}

pub(super) fn refused(reason: String) -> (CommandOutcome, Task<Message>) {
    (CommandOutcome::disabled(reason), Task::none())
}

/// The first required operand `command` was not given.
fn missing_required(command: &AppCommandId, args: &CommandArgs) -> Option<&'static str> {
    crate::command::catalog::metadata_for(command)?
        .operands
        .iter()
        .find(|op| op.required && args.operand(op.name).is_none())
        .map(|op| op.name)
}

#[cfg(test)]
pub(in crate::app) mod tests;

#[cfg(test)]
pub(in crate::app) mod pins_tests;

#[cfg(test)]
mod annotations_tests;
#[cfg(test)]
mod board_frame_tests;
#[cfg(test)]
mod board_status_tests;
#[cfg(test)]
mod check_baseline_tests;
#[cfg(test)]
mod check_drc_base_rules_tests;
#[cfg(test)]
mod check_drc_bodies_tests;
#[cfg(test)]
pub(crate) mod check_drc_libraries_tests;
#[cfg(test)]
pub(crate) mod check_drc_tests;
#[cfg(test)]
mod check_erc_baseline_tests;
#[cfg(test)]
mod check_erc_tests;
#[cfg(test)]
mod check_erc_unread_tests;
#[cfg(test)]
mod check_requirements_tests;
#[cfg(test)]
mod core_queries_tests;
#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod path_keys_tests;
#[cfg(test)]
pub(crate) mod power_tree_tests;
#[cfg(test)]
mod rail_budget_tests;
#[cfg(test)]
mod render_view_board_tests;
#[cfg(test)]
mod render_view_ink_tests;
#[cfg(test)]
mod render_view_kinds_tests;
#[cfg(test)]
mod render_view_tests;
#[cfg(test)]
pub(super) mod schema_check;
#[cfg(test)]
mod typed_reply_tests;
#[cfg(test)]
mod unrouted_tests;
