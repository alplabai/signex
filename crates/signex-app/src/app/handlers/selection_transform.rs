//! Rotate / mirror / align the selection (Space / Shift+Space, R / Shift+R,
//! X / Y, Active Bar). On a PCB tab the board path in `pcb_placement` takes
//! the request instead. What a sheet's selection does is planned in
//! `state/commands/transform.rs` and `state/commands/align.rs`; here the
//! window gives its selection, its grid and the person's "keep wires" choice.

use std::path::Path;

use iced::Task;
use signex_engine::pcb::align::AlignTo;
use signex_engine::{Engine, MirrorAxis, SelectionTransform};
use signex_types::schematic::BusEntry;
use uuid::Uuid;

use super::dock::row_edit::row_batch;
use super::editing_commands::run_one_edit;
use super::pcb_align::align_to;
use super::selection_targets::sheet_selection;
use crate::active_bar::ActiveBarAction;
use crate::app::command::active_bar::id_for_action;
use crate::app::command::{OperandValue, RunShown, translator};
use crate::app::state::commands::arrange::align_command;
use crate::app::state::commands::transform::transform_command;
use crate::app::{Message, Signex, Tool};

impl Signex {
    /// Whether a rotate key from `window` (`None`: the main window) bends a
    /// run instead of turning anything: a track run on the board that window
    /// shows, or a wire or bus run when that window shows no board. These are
    /// the checks [`Self::handle_selection_rotate_requested`] makes once that
    /// window's board is swapped in (`bend_board_route`, the board path that
    /// takes every board key, then `is_drawing_wire_run`); they resolve the
    /// window themselves, as a key is judged before the swap.
    pub(crate) fn has_open_run_in(&self, window: Option<iced::window::Id>) -> bool {
        has_open_run_in(self, window)
    }

    /// Rotate the selection 90 degrees on screen. With the Bus Entry tool
    /// armed the turn applies to the entry about to be placed instead, and a
    /// part on the cursor turns before either.
    pub(crate) fn handle_selection_rotate_requested(&mut self, clockwise: bool) -> Task<Message> {
        handle_selection_rotate_requested(self, clockwise)
    }

    /// Mirror top to bottom. On a board that is a flip and a half turn.
    pub(crate) fn handle_selection_mirror_x_requested(&mut self) -> Task<Message> {
        handle_selection_mirror_x_requested(self)
    }

    /// Mirror left to right. On a board that is the flip to the other side.
    pub(crate) fn handle_selection_mirror_y_requested(&mut self) -> Task<Message> {
        handle_selection_mirror_y_requested(self)
    }

    /// Flip the part on the cursor or the selected footprints to the other
    /// side of the board in view.
    pub(crate) fn handle_flip_selection_requested(&mut self) -> Task<Message> {
        handle_flip_selection_requested(self)
    }

    /// Re-orient the bus entry about to be placed and refresh its ghost.
    fn set_pending_bus_entry_size(&mut self, turn: impl FnOnce((f64, f64)) -> (f64, f64)) {
        set_pending_bus_entry_size(self, turn)
    }

    /// Run the mirror `command` on the part `part` of the sheet in view, as
    /// its Properties boxes do; nothing when the sheet has no such part.
    pub(crate) fn mirror_part_in_view(&mut self, command: &str, part: Uuid) -> Task<Message> {
        mirror_part_in_view(self, command, part)
    }
}

fn has_open_run_in(app: &Signex, window: Option<iced::window::Id>) -> bool {
    app.is_routing_board_track_in(window)
        || (!app.window_shows_pcb(window) && app.is_drawing_wire_run())
}

fn handle_selection_rotate_requested(app: &mut Signex, clockwise: bool) -> Task<Message> {
    let (command, transform) = if clockwise {
        ("rotate_clockwise", SelectionTransform::RotateClockwise)
    } else {
        (
            "rotate_counterclockwise",
            SelectionTransform::RotateCounterclockwise,
        )
    };
    // On a board a part on the cursor turns, else the selected footprints
    // (#2240, #2364). Mid track run the keys bend it as they bend a wire
    // (#2373).
    if app.bend_board_route(clockwise) || app.rotate_pcb_part(clockwise) {
        return Task::none();
    }
    if let Some(task) = app.transform_pcb_selection(command, "Rotate") {
        return task;
    }
    // Mid wire or bus run, the rotate keys bend the run instead (#2372):
    // counter-clockwise (Space) flips the corner, clockwise
    // (Shift+Space) steps the corner mode.
    if app.is_drawing_wire_run() {
        let rule = app.interaction_state.corner_rule;
        app.set_corner_rule(if clockwise {
            rule.with_next_mode()
        } else {
            rule.flipped()
        });
        return Task::none();
    }
    // A part on the cursor turns instead of the selection; Space flips the
    // side of a dimension under way (mockup row 157).
    if app.rotate_placement(clockwise) || (!clockwise && app.flip_dimension_side()) {
        return Task::none();
    }
    if app.interaction_state.current_tool == Tool::BusEntry {
        let quarter_turns = if clockwise { -1 } else { 1 };
        app.set_pending_bus_entry_size(|size| BusEntry::rotated_size(size, quarter_turns));
        return Task::none();
    }
    transform_sheet_selection(app, command, transform)
}

/// Its command is `mirror_y`: see the "Visual-flip semantics" note in
/// `command/bridge.rs`.
fn handle_selection_mirror_x_requested(app: &mut Signex) -> Task<Message> {
    let command = "mirror_y";
    if app.mirror_pcb_part_top_bottom() {
        return Task::none();
    }
    if let Some(task) = app.transform_pcb_selection(command, "Flip") {
        return task;
    }
    if app.mirror_placement(MirrorAxis::Vertical) {
        return Task::none();
    }
    if app.interaction_state.current_tool == Tool::BusEntry {
        app.set_pending_bus_entry_size(BusEntry::flipped_vertical);
        return Task::none();
    }
    let transform = SelectionTransform::Mirror(MirrorAxis::Vertical);
    transform_sheet_selection(app, command, transform)
}

/// Its command is `mirror_x`, as for [`handle_selection_mirror_x_requested`].
fn handle_selection_mirror_y_requested(app: &mut Signex) -> Task<Message> {
    let command = "mirror_x";
    if app.flip_pcb_part() {
        return Task::none();
    }
    if let Some(task) = app.transform_pcb_selection(command, "Flip") {
        return task;
    }
    if app.mirror_placement(MirrorAxis::Horizontal) {
        return Task::none();
    }
    if app.interaction_state.current_tool == Tool::BusEntry {
        app.set_pending_bus_entry_size(BusEntry::flipped_horizontal);
        return Task::none();
    }
    let transform = SelectionTransform::Mirror(MirrorAxis::Horizontal);
    transform_sheet_selection(app, command, transform)
}

fn handle_flip_selection_requested(app: &mut Signex) -> Task<Message> {
    if app.flip_pcb_part() {
        return Task::none();
    }
    (app.transform_pcb_selection("flip_selection", "Flip")).unwrap_or_else(|| {
        crate::diagnostics::log_info("Flip Selection works on a PCB");
        Task::none()
    })
}

fn set_pending_bus_entry_size(app: &mut Signex, turn: impl FnOnce((f64, f64)) -> (f64, f64)) {
    let size = turn(app.interaction_state.bus_entry_size);
    app.interaction_state.bus_entry_size = size;
    app.interaction_state.active_canvas_mut().ghost_bus_entry = Some(size);
}

fn mirror_part_in_view(app: &mut Signex, command: &str, part: Uuid) -> Task<Message> {
    let holds = |engine: &Engine| engine.document().symbols.iter().any(|s| s.uuid == part);
    match app.document_state.active_path.clone() {
        Some(sheet) if app.document_state.active_engine().is_some_and(holds) => {
            turn_on_sheet(app, command, &sheet, vec![part])
        }
        _ => Task::none(),
    }
}

/// Turn or mirror the selection of the sheet in view with `command`, one
/// undo step; `transform` is what it does to part texts, which no id names.
fn transform_sheet_selection(
    app: &mut Signex,
    command: &str,
    transform: SelectionTransform,
) -> Task<Message> {
    let Some(selection) = sheet_selection(app) else {
        return Task::none();
    };
    if let Some(ids) = selection.ids() {
        return turn_on_sheet(app, command, &selection.sheet, ids);
    }
    let grid_mm = f64::from(app.ui_state.grid_size_mm);
    let keep_wires = app.ui_state.move_keeps_wires;
    let turn = (app.document_state.active_engine()).and_then(|engine| {
        transform_command(engine, &selection.items, transform, keep_wires, grid_mm)
    });
    if let Some(turn) = turn {
        run_one_edit(app, RunShown::ONE_EDIT, turn);
    }
    Task::none()
}

/// Run the turn `command` on the objects `ids` of `sheet`, with the person's
/// grid and "keep wires" choice.
fn turn_on_sheet(app: &mut Signex, command: &str, sheet: &Path, ids: Vec<Uuid>) -> Task<Message> {
    let grid_mm = f64::from(app.ui_state.grid_size_mm);
    let operands = vec![
        ("ids", OperandValue::Targets(ids)),
        (
            "keep_wires",
            OperandValue::Bool(app.ui_state.move_keeps_wires),
        ),
        ("grid_spacing", OperandValue::Length(grid_mm)),
    ];
    translator::run(app, command, sheet, operands).1
}

/// Line the selection up as `action` says: the footprints of the board in
/// view (#2373), else the objects of the sheet in view.
pub(crate) fn align_selection(app: &mut Signex, action: &ActiveBarAction) -> Task<Message> {
    let (Some(to), Some(command)) = (align_to(action), id_for_action(action)) else {
        return Task::none();
    };
    if let Some(task) = app.align_pcb_selection(command) {
        return task;
    }
    align_sheet_selection(app, command, to)
}

/// Run the Align command `command` on the selection of the sheet in view,
/// with the person's grid and "keep wires" choice. Objects already in line are
/// silent whatever the sheet takes, so then nothing is asked.
fn align_sheet_selection(app: &mut Signex, command: &str, to: AlignTo) -> Task<Message> {
    let grid_mm = crate::canvas::grid::pitch_mm_exact(app.ui_state.grid_size_mm);
    let keep_wires = app.ui_state.move_keeps_wires;
    let Some(selection) = sheet_selection(app) else {
        return Task::none();
    };
    let moves = (app.document_state.active_engine())
        .and_then(|engine| align_command(engine, &selection.items, to, keep_wires, grid_mm));
    let Some(moves) = moves else {
        return Task::none();
    };
    let Some(ids) = selection.ids() else {
        row_batch(app, RunShown::COMMAND_PROPERTIES_KEPT, vec![moves]);
        return Task::none();
    };
    let mut operands = vec![
        ("ids", OperandValue::Targets(ids)),
        ("keep_wires", OperandValue::Bool(keep_wires)),
    ];
    if to == AlignTo::Grid {
        operands.push(("grid_spacing", OperandValue::Length(grid_mm)));
    }
    translator::run(app, command, &selection.sheet, operands).1
}

#[cfg(test)]
#[path = "selection_transform_text_tests.rs"]
mod text_tests;
