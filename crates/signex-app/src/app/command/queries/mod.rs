//! The read-only query commands (#2172): `list_documents`, `document_info`,
//! `resolve`, `find_items`, `read_document`, `query_pins`, the checks
//! `check_erc` and `check_drc` (#2199) and `check_requirements` (#2339),
//! answered once their run lands, and
//! the Rules manager reads `rules_list`, `rules_get`, `rules_effective`,
//! `rules_explain`, `rules_conflicts`, `rules_matrix_get` and
//! `rules_preset_diff` (#2398, `app::state::queries::rules`; a profile preset
//! needs the rule profile library, read off the update loop first), the notebook's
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
//! differential pairs `list_diff_pairs` (#2952, `app::state::reads`),
//! `query_footprint_assignments` (#2937, `footprint_assign_operands`),
//! `check_board_against_schematic` (#2462, `app::compare_board`),
//! `board_status` (#2460), `query_rail_budget` (#2943), the BOM and part
//! search queries `query_bom` (#2938) and `search_parts` (#1297, `bom`),
//! `query_library` (#2944, the rows of an open library),
//! `list_annotations` (mockup row 198, the project's notebook files),
//! `query_cross_references` (#1273, once the project's net index is
//! current), `query_power_tree` (#1313, `app::power_tree`) and
//! `render_view` (#3075, a sheet or a board drawn to a
//! PNG), answered once their reads land, `query_provenance` (#3067, who
//! made each undo step) and `describe` (#2326, a command's schemas). Each
//! answers with data through [`CommandOutcome::Answered`], never a bare
//! `Ran`, and reads only the documents (engines, boards, editors, projects,
//! the library): no active tab (but the one `render_view` draws when it names
//! no document), window, selection or panel is looked at, and
//! none is changed. What it cannot answer yet it refuses with the reason; it
//! never guesses. An id is a query when the registry the app holds
//! (`Signex::commands`) routes it as one: to the core (`app::state::queries`,
//! or `app::state::reads` for one that may need files, which `reading` runs)
//! or, for one that has not moved, to its row in `shell_queries`. One whose
//! row says that it reads its whole project waits, and reads again, until it
//! can answer from one state of it (`whole_read`). A query an extension
//! installed is answered by its own handler, from its operands alone.
//!
//! Which ids the commands print, and where each kind stores one, is in
//! `docs/DOCUMENT_IDS.md`; the answer shapes are in `docs/COMMANDS.md`.

mod annotations;
pub use annotations::AnnotationsListed;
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
mod list_holds;
pub(in crate::app::command) use crate::app::state::queries::pins::pin_id;
pub(crate) use library::{library_json, row_json, rows_answer};
pub(crate) use list_holds::ListHolds;

mod read;
mod read_wait;
pub(crate) use read_wait::{ParkedQuery, Purpose};
mod reading;
pub use reading::ReadingLanded;
mod reading_edit;
pub(super) use reading_edit::read_then_edit;
mod reading_files;
mod render_raster;
mod render_view;
mod settled_work;
pub use settled_work::ReadHold;
pub(crate) use settled_work::SettledWork;
mod shell_queries;
pub(super) use shell_queries::SHELL_QUERIES;
pub(crate) use shell_queries::ShellQueryHandler;
mod transient;
mod unrouted;
mod whole_read;
pub(crate) use whole_read::{
    Writes, answer as answer_settled, branch_changed_since_asked, change as change_settled,
    change_chosen as change_chosen_settled, change_over as change_settled_over, chosen_reads,
    edit as edit_settled, edit_of_another_branch, edit_taken_before, export as export_settled,
    may_change_now, read_named,
};

use iced::Task;
use serde_json::Value;
use signex_i18n::RenderTranslatable;

use super::footprint_ids::with_typed_ids;
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::core::call_context::{CallContext, SketchSteps};
use crate::app::rules_tab::rules_refused;
use crate::app::state::command_registry::QueryRoute;
#[cfg(test)]
use crate::app::state::queries::sheet_view;
use crate::app::state::queries::{CoreQuery, QueryData, QueryRefusal};
use crate::app::{Message, Signex};
use crate::command::catalog::InstalledCatalog;
use crate::keymap::AppCommandId;

/// Every id the built-in commands register as a query.
#[cfg(test)]
pub(crate) fn query_command_ids() -> impl Iterator<Item = &'static str> {
    let commands = super::built_in_commands().expect("no built-in id is registered twice");
    let ids: Vec<&'static str> = commands.query_ids().collect();
    ids.into_iter()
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
    let route = app.commands.query(id)?.clone();
    if let Some(missing) = missing_required(app.commands.catalog(), command, args) {
        return Some(refused(format!("`{id}` needs the operand `{missing}`")));
    }
    // A computed token (`${CurrentDate}`) answers the time of the query.
    app.read_clock();
    // Ids are made unique before anything is listed or addressed.
    app.reconcile_document_ids();
    Some(match route {
        QueryRoute::Core(query) => {
            let args = with_typed_ids(command, args);
            run_core_query(app, command, query, &args)
        }
        QueryRoute::Reads(query) => reading::start_reading(app, command, args, query),
        QueryRoute::Counts(query) => unrouted::ask(app, command, args, query),
        QueryRoute::Shell(query) => whole_read::ask(app, command, args, query),
        QueryRoute::Outside(query) => (query.answer(args), Task::none()),
    })
}

/// Ask `query` of the core for `command`, and put its answer or its refusal
/// into words. A block diagram that is not open is read first where it can be.
pub(crate) fn run_core_query(
    app: &mut Signex,
    command: &AppCommandId,
    query: CoreQuery,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    let mut call = CallContext {
        sketch_steps: (query.lists_sketch_steps)
            .then(|| sketch_steps(app))
            .flatten(),
        rule_profiles: (query.takes_rule_profiles)
            .then(|| app.told_rule_profiles())
            .flatten(),
        ..app.call_context(())
    };
    if query.asks_libraries {
        call.library_refusals = app.library_refusals();
    }
    let answer = (query.answer)(&app.document_state, &call, &args.operands.values);
    if matches!(answer, Err(QueryRefusal::DiagramNotOpen(_)))
        && let Some(waiting) = app.open_diagram_first(command.as_str(), args)
    {
        return waiting;
    }
    let (outcome, started) = match answer {
        Ok(answer) => (CommandOutcome::Answered(in_words(answer)), Task::none()),
        Err(QueryRefusal::Rules(refusal)) => rules_refused(refusal),
        Err(refusal) => (refusal_outcome(refusal), Task::none()),
    };
    if !query.reads_heads {
        return (outcome, started);
    }
    let heads = app.read_all_missing_document_headers();
    (outcome, Task::batch([started, heads]))
}

/// The outcome of a query refused at once.
fn refusal_outcome(refusal: QueryRefusal) -> CommandOutcome {
    match refusal {
        QueryRefusal::Text(reason) => CommandOutcome::disabled(reason),
        QueryRefusal::Named(reason) | QueryRefusal::DiagramNotOpen(reason) => {
            CommandOutcome::Disabled { reason }
        }
        QueryRefusal::Rules(refusal) => rules_refused(refusal).0,
    }
}

/// Every applied step of the board sketch being drawn, if one is.
fn sketch_steps(app: &Signex) -> Option<SketchSteps> {
    let session = app.interaction_state.board_sketch.as_ref()?;
    Some(SketchSteps {
        board: session.board_path.clone(),
        steps: session.editor.applied_steps_since(0),
    })
}

/// The data of `answer` with its catalog texts written in, in English as
/// every answer is.
pub(crate) fn in_words(answer: QueryData) -> Value {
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

/// `answer` as an outcome that starts no work.
fn settled(answer: Answer) -> (CommandOutcome, Task<Message>) {
    let outcome = match answer {
        Ok(value) => CommandOutcome::Answered(value),
        Err(reason) => CommandOutcome::disabled(reason),
    };
    (outcome, Task::none())
}

pub(super) fn refused(reason: String) -> (CommandOutcome, Task<Message>) {
    (CommandOutcome::disabled(reason), Task::none())
}

/// The first required operand `command` was not given.
fn missing_required(
    catalog: &InstalledCatalog,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Option<&'static str> {
    catalog
        .row(command.as_str())?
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
mod one_branch_tests;
#[cfg(test)]
mod path_keys_tests;
#[cfg(test)]
pub(crate) mod power_tree_tests;
#[cfg(test)]
mod provenance_answer_tests;
#[cfg(test)]
mod query_ids_tests;
#[cfg(test)]
mod rail_budget_tests;
#[cfg(test)]
mod reading_tests;
#[cfg(test)]
mod render_view_board_tests;
#[cfg(test)]
mod render_view_ink_tests;
#[cfg(test)]
mod render_view_kinds_tests;
#[cfg(test)]
mod render_view_tests;
#[cfg(test)]
pub(crate) mod schema_check;
#[cfg(test)]
mod typed_reply_tests;
#[cfg(test)]
mod unrouted_pins_tests;
#[cfg(test)]
mod unrouted_tests;
