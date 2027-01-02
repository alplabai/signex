//! The commands that run their operands (#1934, #2155): a command acts on the
//! operands a caller parsed ([`Signex::parse_operands`]) only if it has
//! a handler here or in the shell's own table (`shell_commands.rs`), or a
//! handler or a query in the core (`state/commands/`, `state/queries/`). One
//! that declares operands and has none is refused
//! ([`run_operands`]), so no caller is ever told `Ran` for operands
//! nobody read. There is no flag to switch: a handler is code that reads them.
//!
//! A handler runs the same app commit path as the click or the button of the
//! same id, so one command id has one behaviour on every surface. A command
//! that names a document (`document_operands`) acts on that document alone and
//! is not gated by what the active tab can do.

use iced::Task;
#[cfg(any(test, feature = "__internal_tests"))]
use signex_commands::admission::RuleId;
use signex_engine::StepOrigin;

use super::agent_edits as agent;
use super::board_operands as board;
use super::core_route::{NOT_RUN, RunBy, run_route};
use super::document_operands as doc;
use super::file_operands as file;
use super::footprint_assign_operands as fp_assign;
use super::library_dialog_operands as lib_dialog;
use super::library_recovery_operands as lib_recovery;
use super::library_row_operands as lib_rows;
use super::library_update_operands as lib_updates;
use super::live_erc_operands as live_erc;
use super::one_state_edits::after_two_states;
use super::part_height_operands as part_heights;
use super::part_operands as part;
use super::queries::{SHELL_QUERIES, ShellQueryHandler, read_then_edit};
#[cfg(any(test, feature = "__internal_tests"))]
use super::request::admission_reason;
use super::reuse_operands as snippet;
use super::shell_commands::SHELL_COMMANDS;
use super::smart_paste_operands as smart_paste;
use super::{CommandArgs, CommandOutcome, enablement};
use crate::app::block_diagram as diagram;
use crate::app::board_output as output;
use crate::app::board_reuse as reuse;
use crate::app::core::ports::admission::RunRight;
use crate::app::handlers::menu::export::pdf_operands as sheet_pdf;
use crate::app::notebook_references::commands as notebook;
use crate::app::rooms;
use crate::app::state::command_registry::{
    CommandRegistry, CommandRegistryBuilder, CommandRoute, DuplicateCommand, GUI_ONLY,
};
use crate::app::state::commands::core_commands;
use crate::app::state::queries::{CORE_QUERIES, CORE_REPORTS, COUNTING_QUERIES};
use crate::app::state::reads::READING_QUERIES;
use crate::app::{Message, Signex};
use crate::command::catalog::{InstalledCatalog, names_its_objects_or_none};
use crate::extension::{ExtensionCommand, ExtensionQuery};
use crate::keymap::AppCommandId;

pub(crate) use super::operand_reasons::needs_operands_reason;

/// What running one command from its operands did, and any follow-up task.
use super::Ran;

/// Runs one command from its parsed operands.
pub(crate) type OperandHandler = fn(&mut Signex, &CommandArgs) -> Ran;

/// The registry the app holds, with the handlers of this shell and what the
/// installed extensions added.
pub(crate) type AppCommands =
    CommandRegistry<OperandHandler, ShellQueryHandler, ExtensionCommand, ExtensionQuery>;

/// [`AppCommands`] being filled.
pub(crate) type AppCommandsBuilder =
    CommandRegistryBuilder<OperandHandler, ShellQueryHandler, ExtensionCommand, ExtensionQuery>;

/// How a command registered in [`AppCommands`] runs.
pub(crate) type AppRoute =
    CommandRoute<OperandHandler, ShellQueryHandler, ExtensionCommand, ExtensionQuery>;

/// The commands that run their operands and have not moved to the core or to
/// the shell's own table, by id. Each needs a click-equivalence
/// test (`operand_handler_tests`, `placement_operand_tests`);
/// `every_operand_command_has_a_handler_or_is_refused`
/// keeps this table and the catalog in step.
const HANDLERS: &[(&str, OperandHandler)] = &[
    (
        "new_project_with_profile",
        crate::app::new_project::new_project_with_profile,
    ),
    ("undo", doc::undo),
    ("redo", doc::redo),
    ("save_document", doc::save),
    ("save_document_as", doc::save_as),
    ("close_active_document", doc::close),
    ("open_document", file::open),
    ("new_document", file::new_project),
    (
        "new_pcb_document",
        crate::app::document_setup::new_pcb_document,
    ),
    (
        "new_schematic_sheet",
        crate::app::document_setup::new_schematic_sheet,
    ),
    (
        "update_pcb_from_schematic",
        crate::app::update_pcb::update_pcb_from_schematic,
    ),
    // #2470: numbering on the document named, answered with each change.
    (
        "annotate_schematic_quietly",
        crate::app::handlers::erc::annotate_quietly_by_operands,
    ),
    (
        "force_annotate_all_schematics",
        crate::app::handlers::erc::force_annotate_by_operands,
    ),
    (
        "back_annotate_schematics",
        crate::app::back_annotate::back_annotate_schematics,
    ),
    // #2462: the Compare Board with Schematic dialog's Apply, by row id.
    (
        "apply_board_schematic_differences",
        crate::app::compare_board::apply_board_schematic_differences,
    ),
    ("apply_edits", agent::apply_edits),
    ("preview_edits", agent::preview_edits),
    ("revert", agent::revert),
    ("restore_revisions", agent::restore_revisions),
    // #1283: snippets, kept per project and in the user's library.
    ("save_snippet", snippet::save_snippet),
    // #2665: the Smart Paste dialog's choices, placed at once.
    ("smart_paste", smart_paste::smart_paste),
    ("place_component", part::place_component),
    // #2968: a block diagram from the sheet hierarchy.
    (
        "generate_block_diagram",
        crate::app::block_diagram_sync::generate_block_diagram,
    ),
    (
        "regenerate_block_diagram",
        crate::app::block_diagram_sync::regenerate_block_diagram,
    ),
    // #1114, mockup row 203: a rich text note's in-place editor.
    ("edit_rich_note", crate::app::rich_note::edit_rich_note),
    // #1288: the live ERC preference.
    ("toggle_live_erc", live_erc::toggle_live_erc),
    ("export_board_report", output::export_board_report),
    ("export_board_pdf", output::export_board_pdf),
    ("export_schematic_pdf", sheet_pdf::export_schematic_pdf),
    ("export_assembly_svg", output::export_assembly_svg),
    ("board_assembly_drawing", output::board_assembly_drawing),
    ("export_board_step", output::export_board_step),
    ("export_board_glb", output::export_board_glb),
    // #1299: the PNG pages of a schematic, and an Export Job run.
    ("export_sheet_png", crate::app::output_job::export_sheet_png),
    ("run_output_job", crate::app::output_job::run_output_job),
    // Mockup row 114: the Export Job tab's actions.
    ("new_output_job", crate::app::output_job::new_output_job),
    ("open_output_job", crate::app::output_job::open_output_job),
    (
        "read_output_job",
        crate::app::output_job::read_output_job_command,
    ),
    ("stop_output_job", crate::app::output_job::stop_output_job),
    // #2796: a block diagram's saved file as SVG or PDF.
    (
        "export_block_diagram",
        crate::app::block_diagram_export::export_block_diagram,
    ),
    // Mockup row 202: the project's notebook as PDF.
    (
        "export_notebook_pdf",
        crate::app::notebook_pdf::export_notebook_pdf,
    ),
    // #2470: the Fabrication Outputs dialog's Generate from operands.
    (
        "fabrication_outputs",
        crate::app::fab_outputs::fabrication_outputs,
    ),
    // #2937: footprint assignment.
    ("assign_footprint", fp_assign::assign_footprint),
    ("change_footprint", fp_assign::change_footprint),
    // #3013: the library dialogs' actions (mockup rows 132-138).
    (
        "set_library_document_options",
        lib_dialog::set_library_document_options,
    ),
    ("apply_library_updates", lib_updates::apply_library_updates),
    ("copy_stock_to_library", lib_dialog::copy_stock_to_library),
    ("recover_library", lib_recovery::recover_library),
    ("new_library", lib_dialog::new_library),
    // #2944: the library row writes, committed through the browser's path.
    ("library_add_row", lib_rows::library_add_row),
    ("library_set_row", lib_rows::library_set_row),
    ("library_remove_row", lib_rows::library_remove_row),
    ("library_set_state", lib_rows::library_set_state),
    ("library_set_part", lib_rows::library_set_part),
    // #2939: each part's height and where it came from.
    ("query_part_heights", part_heights::query_part_heights),
    ("fix_drc_violation", board::fix_drc_violation),
    ("fix_drc", board::fix_drc),
    // #4123: Run DRC on the named board.
    ("run_drc", board::run_drc),
    // #2457, #2941, #2935: rooms on the board `document` names.
    ("create_rooms_from_sheets", rooms::create_rooms_by_operands),
    // Mockup row 199: the notebook's timeline export, Mark still valid and
    // the copy of a file into notebook/attachments/.
    (
        "export_notebook_timeline",
        crate::app::notebook_measurements::export_notebook_timeline,
    ),
    // #3522: a timing block's SVG, given back or written to `path`.
    (
        "notebook_timing_svg",
        crate::app::notebook_measurements::notebook_timing_svg,
    ),
    (
        "mark_notebook_attachment_valid",
        crate::app::notebook_measurements::mark_notebook_attachment_valid,
    ),
    (
        "attach_notebook_file",
        crate::app::notebook_measurements::attach_notebook_file,
    ),
    // #2945, mockup row 201: the design report, answered once it is built.
    (
        "generate_design_notebook",
        crate::app::notebook_generate::generate_design_notebook,
    ),
    ("repour_all", crate::app::handlers::pcb_pour::repour_all),
    ("save_board_reuse_block", reuse::save_board_reuse_block),
    // #1689-#1693: the Project tab's section edits.
    (
        "project_move_library",
        crate::app::project_tab::project_move_library,
    ),
    // #2339: the Project tab's Requirements section.
    (
        "project_run_requirements",
        crate::app::project_tab::project_run_requirements,
    ),
    // #1291: the Design Checklist tab.
    (
        "project_checklist_templates",
        crate::app::project_tab::project_checklist_templates,
    ),
    (
        "project_save_checklist_template",
        crate::app::project_tab::project_save_checklist_template,
    ),
    (
        "project_import_checklist",
        crate::app::project_tab::project_import_checklist,
    ),
    (
        "project_open_checklist_link",
        crate::app::project_tab::project_open_checklist_link,
    ),
    // #2796: the block diagram document (mockup row 171).
    ("new_block_diagram", diagram::new_block_diagram),
    // #2795: the Design Notebook tab, on the project `document` names.
    (
        "notebook_compile",
        crate::app::notebook_tab::notebook_compile,
    ),
    ("notebook_insert", crate::app::notebook_tab::notebook_insert),
    // #2977: Run cell, Run all and stop on the named project's notebook.
    (
        "run_notebook_cells",
        crate::app::notebook_cells::run_notebook_cells,
    ),
    // Mockup rows 196 and 197: the notebook's references and badges.
    ("notebook_references", notebook::notebook_references),
    ("notebook_reference_card", notebook::notebook_reference_card),
    (
        "notebook_reference_picker",
        notebook::notebook_reference_picker,
    ),
    ("notebook_badges", notebook::notebook_badges),
    ("notebook_fix_reference", notebook::notebook_fix_reference),
    // #1178: the Project tab's Fonts section.
    (
        "project_add_font",
        crate::app::project_tab::project_add_font,
    ),
    (
        "project_remove_font",
        crate::app::project_tab::project_remove_font,
    ),
    // #2938: a BOM line's alternates, one General step each.
    (
        "bom_add_alternate",
        crate::app::project_tab::bom_add_alternate,
    ),
    (
        "bom_remove_alternate",
        crate::app::project_tab::bom_remove_alternate,
    ),
    (
        "bom_set_alternate_order",
        crate::app::project_tab::bom_set_alternate_order,
    ),
    // #1297, #2954: the placed part `id` names swapped for a library row,
    // the pins mapped by hand if given.
    (
        "change_component",
        super::change_component_operands::change_component,
    ),
];

/// The turn `view_rotate` asks for: its `degrees`, else a quarter turn
/// clockwise (#2316).
pub(super) fn view_turn_degrees(args: &CommandArgs) -> f32 {
    match args.operand("degrees") {
        Some(super::OperandValue::Angle(degrees)) => *degrees as f32,
        _ => 90.0,
    }
}

/// `view_rotate` from its operands: the message its menu row and Active Bar
/// button send, so the board view turns the same way on every surface. A
/// named `document` turns the window that shows that board and answers its
/// angle (#2550).
pub(super) fn view_rotate(app: &mut Signex, args: &CommandArgs) -> Ran {
    let degrees = view_turn_degrees(args);
    if let Some(super::OperandValue::Document(target)) = args.operand("document") {
        let entry = match app.resolve_document_target(target) {
            Ok(entry) => entry,
            Err(why) => return refused(why),
        };
        return match app.turn_board_view_of(&entry, degrees) {
            Ok((answer, task)) => (CommandOutcome::Answered(answer), task),
            Err(reason) => (CommandOutcome::Disabled { reason }, Task::none()),
        };
    }
    let turn = crate::app::ViewRotationMsg::TurnedBy(degrees);
    let task = app.update(Message::Pcb(crate::app::PcbMsg::ViewRotation(turn)));
    (CommandOutcome::Ran, task)
}

/// The board net `net` names, for Select Net and Highlight Net (#2403).
pub(super) fn board_net_operand(args: &CommandArgs) -> Option<String> {
    super::queries::text_operand(args, "net").map(str::to_owned)
}

/// The board net `net` names, refused when the board in view has no net of
/// that name; `None` for the net of the selection.
fn named_board_net(app: &Signex, args: &CommandArgs) -> Result<Option<String>, Ran> {
    let Some(name) = board_net_operand(args) else {
        return Ok(None);
    };
    match app.active_pcb() {
        Some(board) if pcb_geom::net_named(board, &name).is_none() => {
            Err(refused(format!("the board has no net named `{name}`")))
        }
        _ => Ok(Some(name)),
    }
}

/// `select_board_net net=..` (#2403): what the Net Inspector row's Select
/// sends.
pub(super) fn select_board_net(app: &mut Signex, args: &CommandArgs) -> Ran {
    board_net_request(app, args, crate::app::BoardNetMsg::SelectRequested)
}

/// `highlight_board_net net=..` (#2403): what the Net Inspector row's
/// Highlight sends.
pub(super) fn highlight_board_net(app: &mut Signex, args: &CommandArgs) -> Ran {
    board_net_request(app, args, crate::app::BoardNetMsg::HighlightRequested)
}

/// Send the Net Inspector request `request` makes for the net `args` names.
fn board_net_request(
    app: &mut Signex,
    args: &CommandArgs,
    request: impl FnOnce(Option<String>) -> crate::app::BoardNetMsg,
) -> Ran {
    let name = match named_board_net(app, args) {
        Ok(name) => name,
        Err(refusal) => return refusal,
    };
    let task = app.update(Message::Pcb(crate::app::PcbMsg::Net(request(name))));
    (CommandOutcome::Ran, task)
}

/// How `command`, registered in `commands`, runs its operands, if it does. A
/// query does not: it is asked through `run_query`. Nor does an extension's
/// command, which takes none.
pub(super) fn operand_route(commands: &AppCommands, command: &AppCommandId) -> Option<AppRoute> {
    match commands.route(command.as_str())? {
        CommandRoute::GuiOnly
        | CommandRoute::Shell(None)
        | CommandRoute::Query(_)
        | CommandRoute::Outside(_) => None,
        route => Some(route.clone()),
    }
}

/// The built-in commands as the app registers them, over the built-in catalog
/// rows.
pub(crate) fn built_in_commands() -> Result<AppCommands, DuplicateCommand> {
    with_built_in_routes(InstalledCatalog::built_in()?).build()
}

/// A builder over the rows of `catalog` with every built-in route: the
/// window's own commands, the shell's, the core's commands, queries and
/// reports, the shell's queries, then every handler of the table above.
pub(crate) fn with_built_in_routes(catalog: InstalledCatalog) -> AppCommandsBuilder {
    CommandRegistryBuilder::new(catalog)
        .gui_only(GUI_ONLY.iter().copied().flatten().copied())
        .shell(SHELL_COMMANDS.iter().copied())
        .core(core_commands())
        .queries(CORE_QUERIES.iter().copied())
        .reading_queries(READING_QUERIES.iter().copied())
        .counting_queries(COUNTING_QUERIES.iter().copied())
        .reports(CORE_REPORTS.iter().copied())
        .shell_queries(SHELL_QUERIES.iter().copied())
        .handlers(HANDLERS.iter().copied())
}

/// Commands a headless run hands to their handler even with no operands:
/// the GUI form opens a setup dialog, the headless form makes the document
/// from the project's own setup (#2232), as it did before the dialog.
/// `create_sheet_symbol_from_sheet` (#1276) goes there too: its GUI form only
/// opens a file picker, which a headless run refuses, so the handler refuses
/// it for the missing `path` rather than the picker's refusal reading as run.
/// `repair_pin_junctions` goes there too, so a headless run on the sheet in
/// view answers how many dots it added (0 when nothing needed one) instead of
/// a bare `Ran`. `open_gerber_viewer` (#2896) and the viewer's state
/// commands (mockup row 193) answer with what the tab shows. `toggle_live_erc`
/// too, so a headless flip answers with the preference it left.
/// `update_pcb_from_schematic` (#2470) goes there so a bare headless run is
/// refused for `apply=true` or `dry_run=true` rather than opening a dialog
/// nobody sees. The two numbering commands (#2470) go there so a bare run
/// answers with what it changed and the sheets it did not read: the menu
/// reports `Ran` at once, and the notice it raises later would read as failed.
pub(crate) fn runs_headless_without_operands(command: &AppCommandId) -> bool {
    matches!(
        command.as_str(),
        "new_pcb_document"
            | "new_schematic_sheet"
            | "create_sheet_symbol_from_sheet"
            | "repair_pin_junctions"
            | "open_gerber_viewer"
            | "select_gerber_object"
            | "flip_gerber_view"
            | "show_gerber_drills_on_top"
            | "highlight_gerber_net"
            | "measure_gerber"
            | "compare_gerber_with_board"
            | "new_block_diagram"
            | "toggle_live_erc"
            | "update_pcb_from_schematic"
            | "annotate_schematic_quietly"
            | "force_annotate_all_schematics"
    )
}

/// The ids that run their operands.
#[cfg(test)]
pub(super) fn handled_ids() -> impl Iterator<Item = &'static str> {
    let core = core_commands().map(|(id, _)| id);
    let reports = CORE_REPORTS.iter().map(|(id, _)| *id);
    let shell = (SHELL_COMMANDS.iter()).filter_map(|(id, handler)| handler.map(|_| *id));
    (HANDLERS.iter().map(|(id, _)| *id))
        .chain(core)
        .chain(reports)
        .chain(shell)
}

/// Does every run of `command` from operands name its document: by a required
/// `document`, or because a call that gives any operand must give it
/// (`names_its_objects_or_none`)?
/// A placement takes an optional one and keeps the active tab's gate without it.
pub(crate) fn names_its_document(catalog: &InstalledCatalog, command: &AppCommandId) -> bool {
    catalog.row(command.as_str()).is_some_and(|meta| {
        names_its_objects_or_none(meta.id)
            || (meta.operands.iter()).any(|op| op.name == "document" && op.required)
    })
}

/// Does `command`, run from operands without `document`, pick its project
/// itself rather than through the active tab's gate? The catalog says so
/// (`CommandMetadata::picks_own_project`): `update_pcb_from_schematic`
/// (#2470) takes the active project's board, or the one project's when none
/// is active, and refuses with the boards to name otherwise (Caner,
/// 2026-11-25).
pub(crate) fn picks_its_own_project(catalog: &InstalledCatalog, command: &AppCommandId) -> bool {
    (catalog.row(command.as_str())).is_some_and(|meta| meta.picks_own_project)
}

/// Run `command` from the operands in `args`, once, on the `right` admission
/// gave it: its registered handler (`Signex::commands`). A command with no
/// handler, the window's own included, is refused. One that names its
/// document (`document`) is run on that document, with ids made unique first
/// and without the active tab's enablement; one that [picks its own
/// project](picks_its_own_project) runs without that gate but not past a
/// full-window surface (#3175); any other is behind the same enablement gate
/// as a dispatch.
pub(crate) fn run_operands(
    app: &mut Signex,
    right: RunRight,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Ran {
    run_on_right(app, &right, command, args)
}

/// [`run_operands`] on a right held by it, also for the run again on sheets
/// that had to be read first and were at hand.
pub(super) fn run_on_right(
    app: &mut Signex,
    right: &RunRight,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Ran {
    let Some(route) = operand_route(&app.commands, command) else {
        return refused(NOT_RUN);
    };
    let catalog = app.commands.catalog();
    if names_its_document(catalog, command) || args.operand("document").is_some() {
        app.reconcile_document_ids();
    } else if picks_its_own_project(catalog, command) {
        if let Some(refusal) = app.surface_refusal(command, None) {
            return (refusal, Task::none());
        }
    } else if let Some(reason) =
        enablement::disabled_reason(catalog, command, &app.command_context(None))
    {
        let outcome = CommandOutcome::Disabled {
            reason: reason.into(),
        };
        return (outcome, Task::none());
    }
    // A snippet or template named by name is looked up in a listing
    // read first; the command runs again on it (#3756).
    if let Some(listing) = app.list_reuse_first(command, args) {
        return listing;
    }
    // What its checks read from disk is read off the UI thread first, and
    // the command runs when that lands (#2199).
    if let Some(deferred) = app.defer_for_reads(command, args) {
        return deferred;
    }
    // A design reuse block is placed from the project's blocks, read first.
    if let Some(deferred) = reuse::read_reuse_blocks_first(app, command, args) {
        return deferred;
    }
    app.document_state.take_project_wanted();
    app.document_state.take_sheets_wanted();
    app.document_state.take_unsettled();
    // The socket only: a headless run has no person, and its own `undo`
    // refuses a grouped agent step (docs/AGENT_EDITS.md, "Origin").
    let ran = if app.agent.serving && agent::runs_as_one_step(&app.commands, command) {
        agent::run_command_as_step(app, (command, right), args, route, StepOrigin::Socket)
    } else {
        run_route(app, (command, RunBy::Right(right)), route, args)
    };
    let is_refused = matches!(ran.0, CommandOutcome::Disabled { .. });
    // Refused with nothing applied: the sheets it joins are of two states.
    if app.document_state.take_unsettled() && is_refused {
        return after_two_states(app, (command, args), ran);
    }
    // A check found that it needs the project's closed sheets: it refused
    // with nothing applied; read them and run the command again.
    if app.document_state.take_project_wanted()
        && is_refused
        && let Some(deferred) = app.defer_for_project(command, args)
    {
        return deferred;
    }
    // Its plan asked for a project or its sheets, the same way.
    if let Some(wanted) = app.document_state.take_sheets_wanted()
        && matches!(ran.0, CommandOutcome::Disabled { .. })
        && let Some(read) = read_then_edit(app, (command, right), args, wanted)
    {
        return read;
    }
    ran
}

pub(crate) fn refused(reason: impl Into<String>) -> Ran {
    (CommandOutcome::disabled(reason), Task::none())
}

#[cfg(any(test, feature = "__internal_tests"))]
impl Signex {
    /// [`run_operands`] for a test that has no request around it: on the
    /// right the installed admission gives whoever the command runs for.
    pub(crate) fn run_operands(&mut self, command: &AppCommandId, args: &CommandArgs) -> Ran {
        match asked_right(self, command) {
            Ok(right) => run_operands(self, right, command, args),
            Err(RuleId::NoCatalogRow) => refused(NOT_RUN),
            Err(rule) => refused(admission_reason(command, rule)),
        }
    }
}

/// The right a test runs `command` on, asked of the installed admission and
/// not journaled.
#[cfg(any(test, feature = "__internal_tests"))]
pub(crate) fn asked_right(app: &Signex, command: &AppCommandId) -> Result<RunRight, RuleId> {
    let (subject, row) = (app.command_subject(), app.command_metadata(command));
    let admission = &app.document_state.admission;
    (admission.admit_run(&subject, row, None)).map_err(|decision| decision.rule)
}
