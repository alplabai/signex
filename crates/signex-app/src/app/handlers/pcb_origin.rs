//! Edit ▸ Origin (2026-11-18): set the board origin at a clicked point,
//! reset it to the bottom-left of the board outline (of the board area
//! without one), or snap it to the outline corner nearest the pointer. Each
//! change is one `SetBoardOptions` undo step on `BoardOptions::origin`, so it
//! marks the board changed and is written on the next save. A read-only
//! board takes none. See `docs/PCB_BOARD_OPTIONS.md`, "Origin".

use iced::Task;
use signex_i18n::{ids, t};
use signex_types::pcb::Point;
use std::path::Path;

use signex_types::pcb_options::GridUse;
use signex_types::pcb_origin::nearest_area_corner;

use crate::app::command::{OperandValue, translator};
use crate::app::contracts::BoardOriginMsg;
use crate::app::state::commands::board_origin::{move_origin, reset_origin_of};
use crate::app::{Message, Signex};

impl Signex {
    pub(crate) fn handle_board_origin(&mut self, event: BoardOriginMsg) -> Task<Message> {
        handle_board_origin(self, event)
    }

    /// The outline of the board in view when it takes an edit.
    fn editable_board_outline(&self) -> Option<Vec<Point>> {
        editable_board_outline(self)
    }

    /// Set: the next click on the main window's board sets the origin.
    fn arm_pcb_origin_place(&mut self) {
        arm_pcb_origin_place(self)
    }

    /// A click while Set is armed sets the origin there, on the grid for
    /// non-components. `None` when the click did not belong to it.
    pub(crate) fn pcb_origin_place_clicked(&mut self, at: Point) -> Option<Task<Message>> {
        pcb_origin_place_clicked(self, at)
    }

    /// Snap to Outline Corner: the corner nearest the pointer's last place
    /// on this board; Messages says so when the pointer has not been on it.
    fn snap_pcb_origin_to_corner(&mut self) -> Task<Message> {
        snap_pcb_origin_to_corner(self)
    }

    /// Reset on the board at `path`, the menu row's: the origin where the
    /// `reset_board_origin` command puts it (`state/commands/board_origin.rs`),
    /// one undo step. Whether it moved; why not when the board is not open or
    /// read-only.
    pub(crate) fn reset_pcb_origin_at(&mut self, path: &Path) -> Result<bool, String> {
        reset_pcb_origin_at(self, path)
    }

    /// Move the origin of the board in view to `at`, a point of the board, by
    /// `move_board_origin`: one undo step, nothing when it is there.
    fn set_pcb_origin(&mut self, at: Point) -> Task<Message> {
        set_pcb_origin(self, at)
    }
}

fn handle_board_origin(app: &mut Signex, event: BoardOriginMsg) -> Task<Message> {
    match event {
        BoardOriginMsg::SetPicked => app.arm_pcb_origin_place(),
        BoardOriginMsg::ResetPicked => {
            let Some(path) = app.active_tab_path() else {
                return Task::none();
            };
            if let Err(why) = app.reset_pcb_origin_at(&path) {
                crate::diagnostics::log_info(format!("Reset origin: {why}"));
            }
        }
        BoardOriginMsg::SnapToCornerPicked => return app.snap_pcb_origin_to_corner(),
    }
    Task::none()
}

fn editable_board_outline(app: &Signex) -> Option<Vec<Point>> {
    app.active_pcb()
        .filter(|board| board.unknown.newer_minor_source.is_none())
        .map(|board| board.outline.clone())
}

fn arm_pcb_origin_place(app: &mut Signex) {
    if app.editable_board_outline().is_none() {
        return;
    }
    let Some(path) = app.active_tab_path() else {
        return;
    };
    app.interaction_state.pcb_origin_place = Some(path);
    // A guide or Measure would take the click (#2374, #2403).
    app.interaction_state.pcb_guide_place = None;
    app.interaction_state.pcb_query.measure = None;
    let hint = t!(app.ui_state.i18n, ids::PCB_ORIGIN_SET_HINT);
    crate::diagnostics::log_info(hint.into_string());
}

fn pcb_origin_place_clicked(app: &mut Signex, at: Point) -> Option<Task<Message>> {
    let path = app.interaction_state.pcb_origin_place.clone()?;
    let main_window = app.interaction_state.acting_window.is_none();
    if !main_window || app.active_tab_path().as_deref() != Some(path.as_path()) {
        return None;
    }
    app.interaction_state.pcb_origin_place = None;
    let Some(board) = app.active_pcb() else {
        return Some(Task::none());
    };
    let at = app.board_grid_point(board, GridUse::NonComponents, at);
    Some(app.set_pcb_origin(at))
}

fn snap_pcb_origin_to_corner(app: &mut Signex) -> Task<Message> {
    let Some(outline) = app.editable_board_outline() else {
        return Task::none();
    };
    let on_board = app.ui_state.cursor_document.is_some()
        && app.ui_state.cursor_document == app.active_tab_path();
    if !on_board {
        let line = t!(app.ui_state.i18n, ids::PCB_ORIGIN_NO_POINTER);
        crate::diagnostics::log_info(line.into_string());
        return Task::none();
    }
    let pointer = Point::new(app.ui_state.cursor_x, app.ui_state.cursor_y);
    app.set_pcb_origin(nearest_area_corner(&outline, pointer))
}

fn reset_pcb_origin_at(app: &mut Signex, path: &Path) -> Result<bool, String> {
    let board = app
        .document_state
        .pcb_board(path)
        .ok_or("the board is not open")?;
    let at = reset_origin_of(board)?;
    Ok(app.edit_pcb_board_options_at(path, |options| move_origin(options, at)))
}

fn set_pcb_origin(app: &mut Signex, at: Point) -> Task<Message> {
    let (Some(path), Some(board)) = (app.active_tab_path(), app.active_pcb()) else {
        return Task::none();
    };
    let at = board.options.origin.to_user(at);
    let operands = vec![("at", OperandValue::Point(at.x, at.y))];
    // A refused run is said by the command.
    translator::run(app, "move_board_origin", &path, operands).1
}

#[cfg(test)]
#[path = "pcb_origin_menu_tests.rs"]
mod tests;
