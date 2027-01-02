//! Home of the Command Registry (#278): the id->[`crate::app::Message`] bridge
//! (`bridge.rs`), the dispatch entry point ([`Signex::dispatch_command`]) and
//! its argument type ([`CommandArgs`]), and the enablement gate
//! ([`enablement::CommandGate`]) the menu bar reads too. The palette and the
//! keymap run commands through [`Signex::dispatch_command`], and so do the
//! context menus' command rows (`ContextAction::Command`, #1727), which pass
//! the click point and project in [`InvocationContext`]. The menu bar's rows
//! that carry a command id run it here too (`MenuMessage::Command`, #1922):
//! the main window's, an undocked window's and the native menu's.

pub(crate) mod active_bar;
#[cfg(test)]
mod agent_edit_cross_sheet_tests;
#[cfg(test)]
mod agent_edit_restore_board_tests;
#[cfg(test)]
pub(crate) mod agent_edit_restore_busy_tests;
#[cfg(test)]
mod agent_edit_restore_expect_tests;
#[cfg(test)]
mod agent_edit_restore_tests;
#[cfg(test)]
mod agent_edit_revert_board_tests;
#[cfg(test)]
mod agent_edit_revert_older_tests;
#[cfg(test)]
mod agent_edit_revert_several_tests;
#[cfg(test)]
mod agent_edit_selection_tests;
#[cfg(test)]
mod agent_edit_sub_step_sheet_tests;
#[cfg(test)]
mod agent_edit_sub_step_tests;
#[cfg(test)]
mod agent_edit_tests;
mod agent_edits;
#[cfg(test)]
mod annotation_plan_tests;
mod args;
#[cfg(test)]
mod board_area_operand_tests;
#[cfg(test)]
mod board_call_id_tests;
#[cfg(test)]
pub(in crate::app) mod board_click_operand_tests;
#[cfg(test)]
mod board_graphic_operand_tests;
#[cfg(test)]
mod board_layer_color_tests;
pub(crate) mod board_layers;
mod board_operands;
#[cfg(test)]
mod board_rule_operand_tests;
#[cfg(test)]
mod board_string_operand_tests;
#[cfg(test)]
mod board_undo_step_tests;
#[cfg(test)]
mod board_view_operand_tests;
mod board_view_operands;
pub(crate) mod bridge;
#[cfg(test)]
mod change_component_operand_tests;
mod change_component_operands;
mod check_stop;
mod copper_findings;
mod core_route;
#[cfg(test)]
mod core_route_tests;
#[cfg(test)]
mod curve_operand_tests;
#[cfg(test)]
mod dimension_operand_tests;
#[cfg(test)]
mod directive_operand_tests;
#[cfg(test)]
mod document_operand_tests;
mod document_operands;
mod dragged_tracks;
mod drc_coverage;
#[cfg(test)]
mod edit_read_list_tests;
#[cfg(test)]
mod edit_read_tests;
mod edit_reads;
#[cfg(test)]
mod edit_target_tests;
pub(crate) mod enablement;
#[cfg(test)]
pub(crate) mod failed_pour_fixture;
#[cfg(test)]
mod file_operand_tests;
mod file_operands;
#[cfg(test)]
mod file_placement_operand_tests;
#[cfg(test)]
mod find_similar_sheet_tests;
#[cfg(test)]
mod footprint_assign_operand_tests;
mod footprint_assign_operands;
mod footprint_ids;
#[cfg(test)]
mod footprint_pad_operand_tests;
mod footprint_pad_operands;
#[cfg(test)]
mod footprint_place_operand_tests;
mod footprint_place_operands;
#[cfg(test)]
mod footprint_sketch_operand_tests;
mod footprint_sketch_operands;
#[cfg(test)]
mod footprint_text_operand_tests;
#[cfg(test)]
mod free_text_operand_tests;
#[cfg(test)]
mod headless_gui_only_tests;
#[cfg(test)]
mod hierarchy_operand_tests;
mod image_operands;
#[cfg(test)]
mod installed_rows_answer_tests;
#[cfg(test)]
mod installed_rows_list_tests;
#[cfg(test)]
mod installed_rows_tests;
#[cfg(test)]
pub(in crate::app) mod interaction_snapshot_tests;
#[cfg(test)]
mod junction_already_there_tests;
mod layer_strip_operands;
#[cfg(test)]
mod library_dialog_operand_tests;
mod library_dialog_operands;
mod library_named;
#[cfg(test)]
mod library_recovery_operand_tests;
mod library_recovery_operands;
#[cfg(test)]
mod library_row_lock_tests;
#[cfg(test)]
mod library_row_operand_tests;
mod library_row_operands;
mod library_scope;
#[cfg(test)]
mod library_update_operand_tests;
mod library_update_operands;
#[cfg(test)]
mod live_erc_operand_tests;
mod live_erc_operands;
#[cfg(test)]
mod named_sheet_check_tests;
mod need_context;
mod needs;
#[cfg(test)]
mod needs_reason_tests;
#[cfg(test)]
mod timing_lane_tests;
/// The enablement gate, for the hostile-operand test's not-reached set.
#[cfg(test)]
pub(crate) use needs::needs as enablement_gate;
#[cfg(test)]
mod net_color_operand_tests;
#[cfg(test)]
mod net_tie_operand_tests;
#[cfg(test)]
mod no_erc_operand_tests;
#[cfg(test)]
mod notebook_generate_tests;
mod one_state_edits;
mod opened;
#[cfg(test)]
mod operand_error_tests;
#[cfg(test)]
mod operand_handler_tests;
mod operand_handlers;
mod operand_reasons;
#[cfg(test)]
mod operand_reasons_tests;
mod operands;
#[cfg(test)]
mod parity;
#[cfg(test)]
mod part_height_operand_tests;
mod part_height_operands;
#[cfg(test)]
pub(in crate::app) mod part_operand_tests;
pub(crate) use part_height_operands::PartHeightsRead;
mod part_operands;
#[cfg(test)]
mod placed_field_text_tests;
#[cfg(test)]
pub(crate) mod placed_move_tests;
#[cfg(test)]
mod placed_operand_tests;
mod placed_operands;
#[cfg(test)]
mod placed_rotation_tests;
#[cfg(test)]
mod placed_run_order_tests;
#[cfg(test)]
mod placed_value_operand_tests;
#[cfg(test)]
mod placement_defaults_tests;
#[cfg(test)]
mod placement_extras_operand_tests;
mod placement_extras_operands;
#[cfg(test)]
mod placement_operand_tests;
mod placement_operands;
#[cfg(test)]
mod placement_refusal_tests;
#[cfg(test)]
mod placement_run_order_tests;
mod primitive_runs;
#[cfg(test)]
pub(crate) mod project_name_tests;
pub(crate) mod queries;
mod reorder_noop;
#[cfg(test)]
mod repair_reset_operand_tests;
mod replay;
pub mod request;
mod reuse_operands;
mod rich_note_operands;
mod routing;
pub(crate) use routing::steps_the_erc_rule_history;
#[cfg(test)]
mod schematic_pdf_operand_tests;
#[cfg(test)]
mod selection_filter_operand_tests;
mod selection_filter_operands;
#[cfg(test)]
mod selection_operand_tests;
#[cfg(test)]
mod sheet_click_command_tests;
#[cfg(test)]
mod sheet_entry_ref_tests;
#[cfg(test)]
mod sheet_grid_snap_tests;
#[cfg(test)]
mod sheet_symbol_check_tests;
#[cfg(test)]
mod sheet_sync_operand_tests;
mod sheet_sync_operands;
#[cfg(test)]
mod sheet_variable_operand_tests;
mod shell_commands;
#[cfg(test)]
mod smart_paste_operand_tests;
mod smart_paste_operands;
#[cfg(test)]
mod solid_area_drc_tests;
#[cfg(test)]
mod start_project_operand_tests;
mod start_project_operands;
#[cfg(test)]
mod symbol_pin_operand_tests;
#[cfg(test)]
mod symbol_shape_operand_tests;
#[cfg(test)]
mod text_note_format_tests;
#[cfg(test)]
mod text_note_style_tests;
#[cfg(test)]
mod thermal_operand_tests;
// #3522 W5: placing and setting a sheet timing diagram.
mod timing_operands;
pub(crate) mod translator;
#[cfg(test)]
mod undo_agreement_tests;
mod window_document;
mod window_values;
#[cfg(test)]
mod window_values_tests;
#[cfg(test)]
mod wire_run_tests;
#[cfg(test)]
mod wire_snap_sheet_tests;

pub use agent_edits::edit_refusal;
pub(crate) use agent_edits::{
    TakenBack, board_step_refusal, sheet_step_refusal, take_back_on_board, take_back_on_sheet,
};
pub use args::CommandArgs;
pub(crate) use args::InvocationContext;
use bridge::core_to_message_in;
pub(crate) use check_stop::CheckStop;
pub use copper_findings::CopperChecked;
#[cfg(test)]
pub(crate) use copper_findings::{CheckFailure, CheckResult};
pub(crate) use copper_findings::{CheckedAnswer, answer_landed_check, answer_stale_check};
pub(crate) use drc_coverage::{answered_row_outcome, checked_row_outcome};
pub use edit_reads::{EditReads, ReadsLoaded};
pub(crate) use edit_reads::{PartKey, args_on_target};
#[cfg(test)]
pub(crate) use enablement::is_enabled;
pub(crate) use enablement::{CommandContext, CommandGate, disabled_reason, needs_met};
pub(crate) use one_state_edits::read_before_refusal;
pub(crate) use opened::{answers_with_the_new_document, library_open_refusal};
#[cfg(test)]
pub(crate) use operand_handlers::asked_right;
pub(crate) use operand_handlers::{
    AppCommands, AppCommandsBuilder, built_in_commands, refused, run_operands,
    runs_headless_without_operands, with_built_in_routes,
};
pub use operands::{OperandError, OperandValue};
pub(crate) use operands::{missing_headless_operand, operand_str};
pub(crate) use part_operands::library_row;
pub(crate) use placed_operands::PlacedRefusal;
pub(crate) use placed_operands::field_text::{
    set_parameter_font, set_parameter_shown, set_parameter_style,
};
pub(crate) use placed_operands::{rename_regroup_warning, set_sheet_text_size, set_text_style};
pub(crate) use placement_operands::{
    OwnStep, Planned, RunShown, run_click, run_from_row, run_on_target,
};
pub(crate) use replay::ReplayRefusal;
pub use request::{AgentGatePassed, CommandRequest, RefusalCause, RequestOutcome, RequestSurface};
pub use signex_commands::CommandOutcome;
pub(crate) use window_values::sheets_above_known;

use iced::Task;
// The tests under this module read an outcome's reason through it.
#[cfg(test)]
use signex_i18n::RenderTranslatable;

use super::*;

/// What a command's handler returns: its outcome and the work it started.
pub(crate) type Ran = (CommandOutcome, Task<Message>);

impl Signex {
    /// The Command Registry's dispatch entry point — resolve a stable
    /// [`crate::keymap::AppCommandId`] and run it exactly as if the
    /// resolved [`Message`] had been sent directly.
    ///
    /// Deliberately takes an id + args, never a [`Message`] — the whole
    /// point of the registry is that a caller (keyboard, menu, command
    /// palette, context menu, and a future CLI) names *what* to run
    /// without knowing the app's internal message shape.
    ///
    /// Keymap, palette and menu callers have no use for the result; this is
    /// [`Self::dispatch_command_reporting`] without it.
    pub(crate) fn dispatch_command(
        &mut self,
        command: &crate::keymap::AppCommandId,
        args: CommandArgs,
        window: Option<iced::window::Id>,
    ) -> Task<Message> {
        dispatch_command(self, command, args, window)
    }

    /// A menu row's command, from the window `window` (`None`: the main one).
    /// The row was live, so it normally runs; if it does not, the Messages
    /// panel says why: a command the window cannot act on is named here, and
    /// an unknown or unmapped id is logged by the bridge.
    pub(crate) fn run_menu_command(
        &mut self,
        command: &crate::keymap::AppCommandId,
        window: Option<iced::window::Id>,
    ) -> Task<Message> {
        run_menu_command(self, command, window)
    }

    /// [`Self::dispatch_command`], reporting what happened (#1928).
    ///
    /// `args` carries what the caller knows that the id does not (see
    /// [`CommandArgs`]); the bridge reads it for the commands that take it.
    ///
    /// An id can fail to resolve two ways, and both are a no-op that is
    /// reported, never a panic: it isn't in the catalog at all
    /// ([`CommandOutcome::UnknownId`]), or it's a real catalog id with no
    /// live arm in `core_to_message` yet ([`CommandOutcome::NoBridgeArm`]).
    /// Ids come from user-editable TOML keymap profiles today and a CLI
    /// later — both are untrusted input, not a programmer error.
    ///
    /// `window` is the window the command was invoked from, if any. A canvas
    /// event goes to the canvas of the undocked window it was typed in; the
    /// plain [`Message::CanvasEvent`] always targets the main window (#525).
    ///
    /// A command [`is_enabled`] says has nothing to act on in that window is
    /// dropped here, the same rule the menu bar greys its row by (#368), and
    /// reported as [`CommandOutcome::Disabled`] with the reason, unless its
    /// handler tells the user why it did nothing
    /// ([`enablement::explains_when_unavailable`]): that one still runs, and
    /// is reported as `Disabled` too, so a caller is never told `Ran` for a
    /// command that had nothing to act on.
    ///
    /// Every call adds one Command Log row (#2458); a call made while
    /// another runs (an undocked window's undo, an agent request) does not.
    pub(crate) fn dispatch_command_reporting(
        &mut self,
        command: &crate::keymap::AppCommandId,
        args: CommandArgs,
        window: Option<iced::window::Id>,
    ) -> (CommandOutcome, Task<Message>) {
        dispatch_command_reporting(self, command, args, window)
    }

    /// [`Self::dispatch_command_reporting`] without the Command Log row.
    fn dispatch_command_unlogged(
        &mut self,
        command: &crate::keymap::AppCommandId,
        args: CommandArgs,
        window: Option<iced::window::Id>,
    ) -> (CommandOutcome, Task<Message>) {
        dispatch_command_unlogged(self, command, args, window)
    }

    /// Run a resolved command message where [`routing::in_window_route`]
    /// sends it for the window it was typed in.
    fn run_resolved(
        &mut self,
        message: Message,
        window: Option<iced::window::Id>,
    ) -> Task<Message> {
        run_resolved(self, message, window)
    }
}

fn dispatch_command(
    app: &mut Signex,
    command: &crate::keymap::AppCommandId,
    args: CommandArgs,
    window: Option<iced::window::Id>,
) -> Task<Message> {
    let request = CommandRequest::new(command.clone(), args);
    let person = app.window_subject();
    let (outcome, task) = app.run_command_request(RequestSurface::Gui { window }, person, request);
    // The missing-operand refusal is said here, and a board tool asked
    // for where no board is in view (#3848); every other command
    // reports (or stays silent) exactly as before.
    let board_tool = crate::app::pcb_tools::BoardPlaceTool::of_command(command.as_str()).is_some();
    if let RequestOutcome::Refused {
        reason,
        cause: RefusalCause::NotAvailable,
    } = outcome
        && (operand_handlers::needs_operands_reason(command) == Some(reason.as_str()) || board_tool)
    {
        // "No PCB is open" misleads while another window shows one; a
        // read-only board in this window keeps it.
        let elsewhere = board_tool
            && !app.window_shows_board(window)
            && app.board_shown_in_another_window(window);
        let reason = if elsewhere {
            signex_i18n::t!(
                &app.ui_state.i18n,
                signex_i18n::ids::PCB_TOOL_BOARD_IN_OTHER_WINDOW
            )
            .into_string()
        } else {
            reason
        };
        crate::diagnostics::log_info(format!(
            "Command: {} did nothing: {reason}",
            command.as_str()
        ));
    }
    task
}

fn run_menu_command(
    app: &mut Signex,
    command: &crate::keymap::AppCommandId,
    window: Option<iced::window::Id>,
) -> Task<Message> {
    let request = CommandRequest::new(command.clone(), CommandArgs::none());
    let person = app.window_subject();
    let (outcome, task) = app.run_command_request(RequestSurface::Gui { window }, person, request);
    if let RequestOutcome::Refused {
        reason,
        cause: RefusalCause::NotAvailable,
    } = outcome
    {
        crate::diagnostics::log_info(format!("Menu: {} did nothing: {reason}", command.as_str()));
    }
    task
}

fn dispatch_command_reporting(
    app: &mut Signex,
    command: &crate::keymap::AppCommandId,
    args: CommandArgs,
    window: Option<iced::window::Id>,
) -> (CommandOutcome, Task<Message>) {
    let mut operands = crate::app::handlers::command_log::operands_of(&args);
    let targets = app.command_targets(command, args.has_operands(), window);
    if let Some(targets) = &targets {
        operands.insert(
            crate::panels::command_log::RECORDED_TARGETS.to_string(),
            targets.to_operand(),
        );
    }
    app.logged_command_on(command, operands, targets, window, |app| {
        app.dispatch_command_unlogged(command, args, window)
    })
}

fn dispatch_command_unlogged(
    app: &mut Signex,
    command: &crate::keymap::AppCommandId,
    args: CommandArgs,
    window: Option<iced::window::Id>,
) -> (CommandOutcome, Task<Message>) {
    // An installed extension's command runs its own handler (#2495); no
    // built-in route below names an `ext.` id.
    if command.is_extension()
        && let Some(result) = app.dispatch_extension_command(command, &args)
    {
        return result;
    }
    // A query answers an agent or the CLI with data; no GUI surface shows
    // that answer, so a palette, key or menu call is refused rather than
    // reported as run (#2172).
    if app.commands.is_query(command.as_str()) {
        return (
            CommandOutcome::disabled(format!(
                "`{}` is for agents and the CLI: it answers with data",
                command.as_str()
            )),
            Task::none(),
        );
    }
    // Undo / Redo typed in an undocked tab step that window's document
    // and are gated by its history, not the main window's active tab
    // (#1546).
    if let Some(window_id) = window
        && routing::is_history_step(command)
        && app.undocked_tab_has_canvas(window)
        && routing::steps_through_window_swap(&app.undo_target(window))
    {
        let mut outcome = CommandOutcome::Ran;
        let task = app.run_in_window(window_id, true, |app| {
            let (inner, task) = app.dispatch_command_reporting(command, args, None);
            outcome = inner;
            task
        });
        return (outcome, task);
    }
    // Undo / Redo typed in a window that shows a document of its own
    // (a Component Preview, an undocked editor) step that document, gated
    // by its history, never the main window's tab (#1854). A sheet is
    // stepped through the swap above; the ERC dialog through its message.
    if routing::is_history_step(command)
        && app.undo_window_is_own(window)
        && let target = app.undo_target(window)
        && routing::steps_own_document(&target)
    {
        let undo = command.as_str() == "undo";
        let (can_undo, can_redo) = app.undo_availability(&target);
        if !(if undo { can_undo } else { can_redo }) {
            let reason = if undo {
                "Nothing to undo"
            } else {
                "Nothing to redo"
            };
            return (CommandOutcome::disabled(reason), Task::none());
        }
        app.step_undo_target(&target, undo);
        return (CommandOutcome::Ran, Task::none());
    }
    // A command whose surface is another widget does nothing without its
    // operands, and says why: it never opens or focuses that widget.
    if !args.has_operands()
        && let Some(reason) = operand_handlers::needs_operands_reason(command)
    {
        return (CommandOutcome::disabled(reason), Task::none());
    }
    // An edit of a document a full-window surface hides (#3175).
    if let Some(refusal) = app.surface_refusal(command, window) {
        return (refusal, Task::none());
    }
    // Bring to Front / Send to Back with the selection already in place
    // records no step, so it is not reported as run.
    if window.is_none()
        && let Some(noop) = app.reorder_noop_outcome(command)
    {
        return (noop, Task::none());
    }
    // Close Document follows the window the stroke came from (#1787).
    if routing::closes_in_its_window(command)
        && let Some(result) = app.close_document_in_window(window)
    {
        return result;
    }
    // Save, Save As, Print and the tab stepper act on the document the
    // window shows (#1794).
    if let Some(result) = app.window_document_command(command, &args, window) {
        return result;
    }
    let context = app.command_context(window);
    let unmet = enablement::disabled_reason(app.commands.catalog(), command, &context);
    if let Some(reason) = unmet
        && !enablement::explains_when_unavailable(command)
        && !enablement::explains_refusal_in(command, &context)
    {
        return (
            CommandOutcome::Disabled {
                reason: reason.into(),
            },
            Task::none(),
        );
    }
    // Undo / Redo follow the window the stroke came from: in the ERC
    // dialog they step the project's rule history and never reach the
    // sheet, whatever that history holds.
    let to_message = || core_to_message_in(app.commands.catalog(), command, &args);
    let resolved = if app.erc_dialog_takes_input(window) {
        routing::erc_dialog_step(command).or_else(to_message)
    } else {
        to_message()
    };
    let outcome = match (unmet, &resolved) {
        (Some(reason), _) => CommandOutcome::Disabled {
            reason: reason.into(),
        },
        (None, Some(_)) => CommandOutcome::Ran,
        (None, None) if app.commands.row(command.as_str()).is_some() => CommandOutcome::NoBridgeArm,
        (None, None) => CommandOutcome::UnknownId,
    };
    let task = match resolved {
        Some(message) => app.run_resolved(message, window),
        None => Task::none(),
    };
    (outcome, task)
}

fn run_resolved(
    app: &mut Signex,
    message: Message,
    window: Option<iced::window::Id>,
) -> Task<Message> {
    use routing::InWindowRoute as Route;
    let window = app.command_window(&message, window);
    let facts = app.window_facts(window);
    match routing::in_window_route(message, window, facts) {
        Route::CanvasInWindow(window_id, event) => {
            app.dispatch_update(Message::CanvasEventInWindow { window_id, event })
        }
        Route::BoardViewInWindow(window, event) => {
            app.dispatch_update(Message::Pcb(PcbMsg::ViewInWindow { window, event }))
        }
        Route::BoardTurnInWindow(window, event) => {
            app.dispatch_update(Message::Pcb(PcbMsg::ViewRotationInWindow { window, event }))
        }
        Route::DocumentWindow(window_id, message) => app.run_command_in_window(window_id, message),
        // `None` is main: F3, the menu and the palette.
        Route::FindFromMain(message) => match app.ui_state.main_window_id {
            Some(main_id) => app.step_find_in_window(main_id, message),
            None => app.dispatch_update(message),
        },
        Route::Plain(message) => app.dispatch_update(message),
    }
}

#[cfg(test)]
mod arrange_tests;

#[cfg(test)]
mod place_part_tests;

#[cfg(test)]
mod shortcut_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::AppCommandId;
    use crate::schematic_runtime::hit_test::SelectionMode;

    /// A known id resolves through the bridge and reaches the right
    /// handler — observed here via its state mutation rather than by
    /// comparing `Message`/`Task` values.
    #[test]
    fn known_id_dispatches_to_the_right_message() {
        let (mut app, _task) = Signex::new();
        app.ui_state.selection_mode = SelectionMode::Touching;

        let command = AppCommandId::new("cycle_selection_mode").unwrap();
        let _ = app.dispatch_command(&command, CommandArgs::none(), None);

        assert_eq!(app.ui_state.selection_mode, SelectionMode::Inside);
    }

    /// #791 — the `next_grid` command (the `N` key in the Classic profile) steps the grid through the
    /// same presets as View > Cycle Grid Size.
    #[test]
    fn next_grid_command_steps_the_grid() {
        let (mut app, _task) = Signex::new();
        app.ui_state.grid_size_mm = 1.27;
        app.ui_state.visible_grid_mm = 1.27;

        let command = AppCommandId::new("next_grid").unwrap();
        let _ = app.dispatch_command(&command, CommandArgs::none(), None);

        assert_eq!(app.ui_state.grid_size_mm, 2.54);
        assert_eq!(app.ui_state.visible_grid_mm, 2.54);
    }

    /// #1057 - the click snap lands on an exact nm multiple of the grid
    /// (100 steps of 1.27 mm is 127000000 nm, not 126999998).
    #[test]
    fn snap_to_grid_is_exact_in_nanometres() {
        let (mut app, _task) = Signex::new();
        app.ui_state.snap_enabled = true;
        app.ui_state.grid_size_mm = 1.27;

        let (x, y) = app.snap_to_grid(127.0 + 0.2, 254.0 - 0.3);

        assert_eq!((x * 1e6).round() as i64, 127_000_000);
        assert_eq!((y * 1e6).round() as i64, 254_000_000);
    }

    /// An id with no catalog entry at all is untrusted input, not a
    /// programmer error — it must resolve to a no-op, never panic, and say
    /// it was unknown (#1928).
    #[test]
    fn unknown_id_is_a_no_op_and_does_not_panic() {
        let (mut app, _task) = Signex::new();

        let command = AppCommandId::new("not_a_real_command").unwrap();
        let (outcome, task) = app.dispatch_command_reporting(&command, CommandArgs::none(), None);

        assert_eq!(outcome, CommandOutcome::UnknownId);
        assert_eq!(task.units(), 0);
    }

    /// `reset_local_coordinates` is a real catalog entry
    /// (`signex-commands/src/catalog`) with no arm in `core_to_message`
    /// yet — it must resolve to a no-op too, not panic.
    #[test]
    fn catalog_id_with_no_bridge_arm_is_a_no_op_and_does_not_panic() {
        let (mut app, _task) = Signex::new();

        let command = AppCommandId::new("reset_local_coordinates").unwrap();
        assert!(
            crate::command::catalog::metadata_for(&command).is_some(),
            "test fixture drifted: reset_local_coordinates is no longer a catalog id"
        );

        let (outcome, task) = app.dispatch_command_reporting(&command, CommandArgs::none(), None);

        assert_eq!(outcome, CommandOutcome::NoBridgeArm);
        assert_eq!(task.units(), 0);
    }

    /// A command with nothing to act on is dropped and says why (#1928).
    #[test]
    fn a_disabled_command_reports_why_it_did_nothing() {
        let (mut app, _task) = Signex::new();

        let command = AppCommandId::new("place_wire").unwrap();
        let (outcome, task) = app.dispatch_command_reporting(&command, CommandArgs::none(), None);

        assert!(
            matches!(&outcome, CommandOutcome::Disabled { reason }
                if reason.render_en_us() == "No schematic is open"),
            "{outcome:?}"
        );
        assert_eq!(task.units(), 0);
        assert_eq!(app.interaction_state.current_tool, Tool::Select);
    }

    /// A command whose handler explains itself still runs while disabled,
    /// and is reported as disabled rather than as having run (#1928).
    #[test]
    fn an_explaining_command_runs_but_is_reported_disabled() {
        let _ = crate::diagnostics::init_logging();
        let (mut app, _task) = Signex::new();

        // Up Hierarchy with no sheet open: no tool is planned since #3511
        // and #3512, so a handler that explains itself stands in.
        let command = AppCommandId::new("navigate_up_hierarchy").unwrap();
        let (outcome, _task) = app.dispatch_command_reporting(&command, CommandArgs::none(), None);

        assert!(
            matches!(&outcome, CommandOutcome::Disabled { reason }
                if reason.render_en_us() == "The active sheet has no parent sheet"),
            "{outcome:?}"
        );
        assert!(
            crate::diagnostics::recent_entries()
                .iter()
                .any(|e| e.message.starts_with("Up Hierarchy:")),
            "the handler ran and explained"
        );
    }

    #[test]
    fn an_enabled_known_command_reports_that_it_ran() {
        let (mut app, _task) = Signex::new();

        let command = AppCommandId::new("cycle_selection_mode").unwrap();
        let (outcome, _task) = app.dispatch_command_reporting(&command, CommandArgs::none(), None);

        assert_eq!(outcome, CommandOutcome::Ran);
    }

    /// Close Document typed in a detached modal or panel does nothing; the
    /// outcome says so instead of `Ran` (#1792, #1928).
    #[test]
    fn close_document_in_a_detached_modal_is_reported_disabled() {
        let (mut app, _task) = Signex::new();
        let window = iced::window::Id::unique();
        app.ui_state.windows.insert(
            window,
            crate::app::state::WindowKind::DetachedModal(crate::app::state::ModalId::ErcDialog),
        );

        let command = AppCommandId::new("close_active_document").unwrap();
        let (outcome, task) =
            app.dispatch_command_reporting(&command, CommandArgs::none(), Some(window));

        assert!(matches!(outcome, CommandOutcome::Disabled { .. }));
        assert_eq!(task.units(), 0);
    }

    /// #1922: a menu click that does not run says why in the Messages panel.
    #[test]
    fn a_menu_click_that_cannot_run_is_logged() {
        let _ = crate::diagnostics::init_logging();
        let (mut app, _task) = Signex::new();
        let click = |app: &mut Signex, id: &str| {
            let _ = app.update(Message::Menu(crate::menu_bar::MenuMessage::command(id)));
        };
        let count = |needle: &str| crate::diagnostics::logged_count(needle);

        // The click is handled in `update`, on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        click(&mut app, "place_wire");
        assert_eq!(
            caught.count("Menu: place_wire did nothing: No schematic is open"),
            1
        );

        let unmapped = count("command 'reset_local_coordinates'");
        click(&mut app, "reset_local_coordinates");
        assert!(
            count("command 'reset_local_coordinates'") > unmapped,
            "no bridge arm"
        );

        let unknown = count("command 'no_such_menu_command'");
        click(&mut app, "no_such_menu_command");
        assert!(
            count("command 'no_such_menu_command'") > unknown,
            "unknown id"
        );
    }

    /// #103 - `unselect_all` empties the active canvas selection. It used
    /// to be a catalog id with no bridge arm, so Ctrl+Shift+A did nothing.
    #[test]
    fn unselect_all_command_clears_the_selection() {
        use signex_types::schematic::{SelectedItem, SelectedKind};

        let (mut app, _task) = Signex::new();
        app.interaction_state.active_canvas_mut().selected =
            vec![SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::Wire)];

        let command = AppCommandId::new("unselect_all").unwrap();
        let _ = app.dispatch_command(&command, CommandArgs::none(), None);

        assert!(
            app.interaction_state
                .active_canvas_mut()
                .selected
                .is_empty()
        );
    }

    fn app_with_tabs(kinds: Vec<TabKind>) -> Signex {
        let (mut app, _task) = Signex::new();
        for (i, kind) in kinds.into_iter().enumerate() {
            app.document_state
                .tabs
                .push(crate::test_adapter::boardless_tab(
                    format!("t{i}"),
                    format!("t{i}.snxsch"),
                    kind,
                ));
        }
        app.document_state.active_tab = 0;
        app
    }

    /// #103 - `next_sheet` / `previous_sheet` walk the schematic tabs,
    /// wrap at both ends, and step over a non-schematic tab in between.
    #[test]
    fn sheet_commands_cycle_the_schematic_tabs_and_wrap() {
        let mut app = app_with_tabs(vec![TabKind::Schematic, TabKind::Pcb, TabKind::Schematic]);
        let next = AppCommandId::new("next_sheet").unwrap();
        let previous = AppCommandId::new("previous_sheet").unwrap();

        let _ = app.update(core_message(&next));
        assert_eq!(app.document_state.active_tab, 2, "skips the PCB tab");
        let _ = app.update(core_message(&next));
        assert_eq!(app.document_state.active_tab, 0, "wraps forward");
        let _ = app.update(core_message(&previous));
        assert_eq!(app.document_state.active_tab, 2, "wraps backward");
    }

    #[test]
    fn sheet_commands_do_nothing_from_a_non_schematic_tab() {
        let mut app = app_with_tabs(vec![TabKind::Schematic, TabKind::Pcb]);
        app.document_state.active_tab = 1;
        let next = AppCommandId::new("next_sheet").unwrap();

        let _ = app.update(core_message(&next));

        assert_eq!(app.document_state.active_tab, 1);
    }

    fn run(app: &mut Signex, id: &str) {
        let _ = app.update(core_message(&AppCommandId::new(id).unwrap()));
    }

    /// #103 - `next_document_tab` / `previous_document_tab` step through
    /// every tab kind, wrapping at both ends.
    #[test]
    fn document_tab_commands_cycle_all_tabs_and_wrap() {
        let mut app = app_with_tabs(vec![TabKind::Schematic, TabKind::Pcb, TabKind::Schematic]);
        run(&mut app, "next_document_tab");
        assert_eq!(app.document_state.active_tab, 1, "lands on the PCB tab");
        run(&mut app, "next_document_tab");
        run(&mut app, "next_document_tab");
        assert_eq!(app.document_state.active_tab, 0, "wraps forward");
        run(&mut app, "previous_document_tab");
        assert_eq!(app.document_state.active_tab, 2, "wraps backward");
    }

    /// #103 - `previous_grid` and `cycle_snap_grid_backward` undo `next_grid`.
    #[test]
    fn previous_grid_commands_step_the_grid_back() {
        let sizes = crate::canvas::grid::GRID_SIZES_MM;
        for id in ["previous_grid", "cycle_snap_grid_backward"] {
            let (mut app, _task) = Signex::new();
            app.ui_state.grid_size_mm = sizes[1];
            run(&mut app, id);
            assert_eq!(app.ui_state.grid_size_mm, sizes[0], "{id}");
            run(&mut app, id);
            assert_eq!(
                app.ui_state.grid_size_mm,
                sizes[sizes.len() - 1],
                "{id} wraps"
            );
        }
    }

    fn core_message(command: &AppCommandId) -> Message {
        bridge::core_to_message(command, &CommandArgs::none()).expect("the command resolves")
    }
}
