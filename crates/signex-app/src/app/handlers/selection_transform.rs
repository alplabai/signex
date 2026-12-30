//! Rotate / mirror / align the selection (Space / Shift+Space, R / Shift+R,
//! X / Y, Active Bar). On a PCB tab the board path in `pcb_placement` takes
//! the request instead. What a sheet's selection does is planned in
//! `state/commands/transform.rs` and `state/commands/align.rs`; here the
//! window gives its selection, its grid and the person's "keep wires" choice.

use iced::Task;
use signex_engine::pcb::align::AlignTo;
use signex_engine::pcb::placement::PlacementTransform;
use signex_engine::{Command, MirrorAxis, SelectionTransform};

use signex_types::schematic::BusEntry;

use super::dock::row_edit::row_batch;
use super::editing_commands::run_one_edit;
use super::pcb_align::align_to;
use super::selection_targets::sheet_selection;
use crate::active_bar::ActiveBarAction;
use crate::app::command::active_bar::id_for_action;
use crate::app::command::{OperandValue, RunShown, translator};
use crate::app::state::commands::arrange::align_command;
use crate::app::state::commands::transform::{placed_texts_command, transform_command};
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
    pub(crate) fn handle_selection_rotate_requested(&mut self, clockwise: bool) {
        handle_selection_rotate_requested(self, clockwise)
    }

    /// Mirror top to bottom. On a board that is a flip and a half turn.
    pub(crate) fn handle_selection_mirror_x_requested(&mut self) {
        handle_selection_mirror_x_requested(self)
    }

    /// Mirror left to right. On a board that is the flip to the other side.
    pub(crate) fn handle_selection_mirror_y_requested(&mut self) {
        handle_selection_mirror_y_requested(self)
    }

    /// Re-orient the bus entry about to be placed and refresh its ghost.
    fn set_pending_bus_entry_size(&mut self, turn: impl FnOnce((f64, f64)) -> (f64, f64)) {
        set_pending_bus_entry_size(self, turn)
    }

    /// Turn or mirror the one part `item` about its own origin when its texts
    /// stand where the user put them (#4070); false, with nothing done, for
    /// any other part ([`placed_texts_command`]).
    pub(crate) fn transform_part_with_placed_texts(
        &mut self,
        item: signex_types::schematic::SelectedItem,
        transform: SelectionTransform,
    ) -> bool {
        transform_part_with_placed_texts(self, item, transform)
    }
}

fn has_open_run_in(app: &Signex, window: Option<iced::window::Id>) -> bool {
    app.is_routing_board_track_in(window)
        || (!app.window_shows_pcb(window) && app.is_drawing_wire_run())
}

fn handle_selection_rotate_requested(app: &mut Signex, clockwise: bool) {
    // On a board a part on the cursor turns, else the selected footprints
    // (#2240, #2364). The board's y axis points down the screen, so a
    // model turn of +90° is clockwise.
    let quarter_turns = if clockwise { 1 } else { -1 };
    // Mid track run the keys bend it as they bend a wire (#2373).
    if app.bend_board_route(clockwise)
        || app.rotate_pcb_part(clockwise)
        || app.transform_pcb_selection(PlacementTransform::Rotate { quarter_turns })
    {
        return;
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
        return;
    }
    // A part on the cursor turns instead of the selection.
    if app.rotate_placement(clockwise) {
        return;
    }
    // Space flips the side of a dimension under way (mockup row 157).
    if !clockwise && app.flip_dimension_side() {
        return;
    }
    if app.interaction_state.current_tool == Tool::BusEntry {
        let quarter_turns = if clockwise { -1 } else { 1 };
        app.set_pending_bus_entry_size(|size| BusEntry::rotated_size(size, quarter_turns));
        return;
    }
    let transform = if clockwise {
        SelectionTransform::RotateClockwise
    } else {
        SelectionTransform::RotateCounterclockwise
    };
    transform_sheet_selection(app, transform);
}

fn handle_selection_mirror_x_requested(app: &mut Signex) {
    if app.mirror_pcb_part_top_bottom()
        || app.transform_pcb_selection(PlacementTransform::FlipTopBottom)
    {
        return;
    }
    if app.mirror_placement(MirrorAxis::Vertical) {
        return;
    }
    if app.interaction_state.current_tool == Tool::BusEntry {
        app.set_pending_bus_entry_size(BusEntry::flipped_vertical);
        return;
    }
    transform_sheet_selection(app, SelectionTransform::Mirror(MirrorAxis::Vertical));
}

fn handle_selection_mirror_y_requested(app: &mut Signex) {
    if app.flip_pcb_part() || app.transform_pcb_selection(PlacementTransform::FlipLeftRight) {
        return;
    }
    if app.mirror_placement(MirrorAxis::Horizontal) {
        return;
    }
    if app.interaction_state.current_tool == Tool::BusEntry {
        app.set_pending_bus_entry_size(BusEntry::flipped_horizontal);
        return;
    }
    transform_sheet_selection(app, SelectionTransform::Mirror(MirrorAxis::Horizontal));
}

fn set_pending_bus_entry_size(app: &mut Signex, turn: impl FnOnce((f64, f64)) -> (f64, f64)) {
    let size = turn(app.interaction_state.bus_entry_size);
    app.interaction_state.bus_entry_size = size;
    app.interaction_state.active_canvas_mut().ghost_bus_entry = Some(size);
}

fn transform_part_with_placed_texts(
    app: &mut Signex,
    item: signex_types::schematic::SelectedItem,
    transform: SelectionTransform,
) -> bool {
    let keep_wires = app.ui_state.move_keeps_wires;
    let command = (app.document_state.active_engine())
        .and_then(|engine| placed_texts_command(engine, item, transform, keep_wires));
    let Some(command) = command else {
        return false;
    };
    run_one_edit(app, RunShown::ONE_EDIT, command);
    true
}

/// Turn or mirror the selection of the sheet in view, one undo step.
fn transform_sheet_selection(app: &mut Signex, transform: SelectionTransform) {
    let grid_mm = f64::from(app.ui_state.grid_size_mm);
    if let Some(command) = selection_transform(app, transform, grid_mm) {
        run_one_edit(app, RunShown::ONE_EDIT, command);
    }
}

fn selection_transform(
    app: &Signex,
    transform: SelectionTransform,
    grid_mm: f64,
) -> Option<Command> {
    let engine = app.document_state.active_engine()?;
    let selected = &app.interaction_state.active_canvas().selected;
    let keep_wires = app.ui_state.move_keeps_wires;
    transform_command(engine, selected, transform, keep_wires, grid_mm)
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
