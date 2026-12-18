//! A library part placed on a board from the Components panel (#2364).
//!
//! Place on a board tab (row menu, picker, a row dragged onto the board)
//! reads the row and its footprint off the update thread
//! ([`resolve_board_part`]); the completion arms a Place carry: the footprint
//! follows the pointer on the board's grid, drawn by the board renderer and
//! dimmed. Space turns it, Y or Flip Selection moves it to the other side,
//! and each click places a copy as one undo step with the next designator.
//! Esc, a right-click, a tab switch or a newer pick ends it. A row with no
//! footprint, or one the board cannot hold, is refused with why in the
//! Messages panel and nothing is armed. Graphics on a mechanical layer the
//! board's layer table does not list are placed, and the Messages panel
//! names those layers (#3133). The domain half is
//! `signex_engine::pcb::part_place`.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::pcb::part_place::PartToPlace;
use signex_i18n::{ids, t};
use signex_library::RowId;
use signex_library::primitive::PrimitiveRef;
use signex_renderer::pcb::PcbSnapshot;
use signex_types::pcb::Point;
use signex_types::pcb_options::GridUse;

use crate::app::{Message, Signex};
use crate::library::messages::{BoardPartError, LibraryMessage, ResolvedBoardPart};
use crate::library::place::resolve_board_part;
use crate::pcb_canvas::{CarryKind, PcbCarry, snap_point_on};

impl Signex {
    /// Start placing the row on the board in view: read it off the update
    /// thread, then put its footprint on the cursor. `None` when nothing
    /// started: no board in view, or the library closed.
    pub(crate) fn start_board_part_placement(
        &mut self,
        library_path: PathBuf,
        table: String,
        row_id: RowId,
        footprint: Option<PrimitiveRef>,
    ) -> Option<Task<Message>> {
        start_board_part_placement(self, library_path, table, row_id, footprint)
    }

    /// Completion of [`Self::start_board_part_placement`]: put the part on
    /// the cursor of the board it was picked for, or say why not.
    pub(crate) fn handle_board_part_resolved(
        &mut self,
        board: PathBuf,
        window: Option<iced::window::Id>,
        arm_epoch: u64,
        result: Result<Box<ResolvedBoardPart>, BoardPartError>,
    ) -> Task<Message> {
        handle_board_part_resolved(self, board, window, arm_epoch, result)
    }

    fn arm_board_part(
        &mut self,
        board: &Path,
        result: Result<Box<ResolvedBoardPart>, BoardPartError>,
    ) -> Result<(), String> {
        arm_board_part(self, board, result)
    }

    /// Put `part`, called `label` in the hint, on the cursor of `board`, the
    /// board in view in the acting window.
    pub(super) fn put_part_on_cursor(&mut self, board: &Path, label: &str, part: PartToPlace) {
        put_part_on_cursor(self, board, label, part)
    }

    /// The Place carry of the board this window shows.
    fn own_place_carry(&self) -> Option<&PcbCarry> {
        own_place_carry(self)
    }

    /// Whether a library part is on the cursor of the board in view.
    pub(crate) fn has_pcb_part_in_hand(&self) -> bool {
        has_pcb_part_in_hand(self)
    }

    /// The pointer moved over the board: the part follows it on the grid.
    pub(crate) fn pcb_place_followed(&mut self, at: Point) {
        pcb_place_followed(self, at)
    }

    /// A click on the board while a part is on the cursor: place a copy
    /// there as one undo step and keep the part for the next one. Whether
    /// the click belonged to the placement.
    pub(crate) fn pcb_place_clicked(&mut self, at: Point) -> bool {
        pcb_place_clicked(self, at)
    }

    /// A row dropped on the board: the part on the cursor lands where it
    /// shows and the placement ends. A read still in flight arms the part
    /// on the cursor when it lands, for a click to place.
    pub(crate) fn drop_pcb_part(&mut self) {
        drop_pcb_part(self)
    }

    /// Space: turn the part on the cursor a quarter. `false` when none is.
    pub(crate) fn rotate_pcb_part(&mut self, clockwise: bool) -> bool {
        rotate_pcb_part(self, clockwise)
    }

    /// Y or Flip Selection: move the part on the cursor to the other side.
    pub(crate) fn flip_pcb_part(&mut self) -> bool {
        flip_pcb_part(self)
    }

    /// X: mirror the part on the cursor top to bottom, a flip and a half
    /// turn, as for placed footprints.
    pub(crate) fn mirror_pcb_part_top_bottom(&mut self) -> bool {
        mirror_pcb_part_top_bottom(self)
    }

    fn turn_pcb_part(&mut self, turn: impl FnOnce(&mut PartToPlace)) -> bool {
        turn_pcb_part(self, turn)
    }

    /// What the canvas of `carry`'s board draws on the cursor: the board
    /// holding only the part where the next click puts it, as the view of
    /// that board shows its layers.
    pub(crate) fn pcb_part_ghost(&self, carry: Option<&PcbCarry>) -> Option<PcbSnapshot> {
        pcb_part_ghost(self, carry)
    }
}

fn start_board_part_placement(
    app: &mut Signex,
    library_path: PathBuf,
    table: String,
    row_id: RowId,
    footprint: Option<PrimitiveRef>,
) -> Option<Task<Message>> {
    let board = app.active_tab_path()?;
    if app.library.library_at(&library_path).is_none() {
        app.report_place_failure(crate::app::state::untranslated(format!(
            "Library {} is no longer open.",
            library_path.display()
        )));
        return None;
    }
    let arm_epoch = app.interaction_state.placement_epoch;
    let window = app.interaction_state.acting_window;
    let open_libraries: Vec<(uuid::Uuid, PathBuf)> = app
        .library
        .open_libraries
        .iter()
        .map(|l| (l.library_id, l.root.clone()))
        .collect();
    Some(Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                resolve_board_part(&library_path, &table, row_id, footprint, &open_libraries)
            })
            .await
            .unwrap_or_else(|e| Err(BoardPartError::Read(format!("place worker failed: {e}"))))
        },
        move |result| {
            Message::Library(LibraryMessage::BoardPartResolved {
                board: board.clone(),
                window,
                arm_epoch,
                result: result.map(Box::new),
            })
        },
    ))
}

fn handle_board_part_resolved(
    app: &mut Signex,
    board: PathBuf,
    window: Option<iced::window::Id>,
    arm_epoch: u64,
    result: Result<Box<ResolvedBoardPart>, BoardPartError>,
) -> Task<Message> {
    // A read started in an undocked window arms there.
    if let Some(id) = window.filter(|id| app.interaction_state.acting_window != Some(*id)) {
        return app.run_in_window(id, false, move |app| {
            app.handle_board_part_resolved(board, window, arm_epoch, result)
        });
    }
    if arm_epoch != app.interaction_state.placement_epoch {
        // Esc, a tool change or a newer pick came in meanwhile.
        return Task::none();
    }
    if let Err(detail) = app.arm_board_part(&board, result) {
        app.report_place_failure(crate::app::state::untranslated(detail));
    }
    Task::none()
}

fn arm_board_part(
    app: &mut Signex,
    board: &Path,
    result: Result<Box<ResolvedBoardPart>, BoardPartError>,
) -> Result<(), String> {
    let i18n = &app.ui_state.i18n;
    let refused = |part: &str, reason: &str| {
        t!(i18n, ids::PCB_PLACE_PART_REFUSED, "part" => part, "reason" => reason).into_string()
    };
    let resolved = match result {
        Ok(resolved) => *resolved,
        Err(BoardPartError::Read(detail)) => return Err(detail),
        Err(BoardPartError::Refused { part, reason }) => return Err(refused(&part, &reason)),
    };
    let pn = resolved.placement.internal_pn.clone();
    if app.active_tab_path().as_deref() != Some(board) || !app.has_active_pcb() {
        let board = board.display().to_string();
        return Err(t!(
            app.ui_state.i18n,
            ids::PCB_PLACE_PART_BOARD_GONE,
            "board" => board.as_str(),
            "part" => pn.as_str()
        )
        .into_string());
    }
    app.report_unlisted_layers(board, &pn, &resolved.footprint);
    let prefix = app.placement_prefix_for(board, &resolved.placement);
    let part = PartToPlace::new(resolved.footprint, prefix, resolved.placement.value)
        .map_err(|why| refused(&pn, &why.to_string()))?;
    app.put_part_on_cursor(board, &pn, part);
    Ok(())
}

fn put_part_on_cursor(app: &mut Signex, board: &Path, label: &str, part: PartToPlace) {
    crate::diagnostics::log_info(
        t!(
            app.ui_state.i18n,
            ids::PCB_PLACE_PART_HINT,
            "part" => label,
            "footprint" => part.footprint_name()
        )
        .into_string(),
    );
    let window = app.interaction_state.acting_window;
    app.release_board_tool();
    // Measure would take the placement's clicks (#2403).
    app.interaction_state.pcb_query.measure = None;
    app.interaction_state.pcb_carry = Some(PcbCarry::place(board.to_path_buf(), window, part));
    app.refresh_pcb_highlight();
}

fn own_place_carry(app: &Signex) -> Option<&PcbCarry> {
    app.interaction_state
        .pcb_carry
        .as_ref()
        .filter(|carry| carry.kind == CarryKind::Place && app.has_own_pcb_carry())
}

fn has_pcb_part_in_hand(app: &Signex) -> bool {
    app.own_place_carry().is_some()
}

fn pcb_place_followed(app: &mut Signex, at: Point) {
    let (Some(_), Some(board)) = (app.own_place_carry(), app.active_pcb()) else {
        return;
    };
    let view = app.pcb_snap_view().without_objects();
    let at = snap_point_on(board, at, GridUse::Components, view);
    if let Some(carry) = app.interaction_state.pcb_carry.as_mut()
        && carry.anchor != Some(at)
    {
        carry.anchor = Some(at);
        app.refresh_pcb_highlight();
    }
}

fn pcb_place_clicked(app: &mut Signex, at: Point) -> bool {
    let (Some(carry), Some(board)) = (app.own_place_carry(), app.active_pcb()) else {
        return false;
    };
    let Some(part) = carry.part.as_deref() else {
        return false;
    };
    let view = app.pcb_snap_view().without_objects();
    let at = snap_point_on(board, at, GridUse::Components, view);
    let command = part.place_command(board, uuid::Uuid::now_v7(), at);
    app.run_placement("Place", Ok(vec![command]));
    if let Some(carry) = app.interaction_state.pcb_carry.as_mut() {
        carry.anchor = Some(at);
    }
    // The next copy shows the next designator.
    app.refresh_pcb_highlight();
    true
}

fn drop_pcb_part(app: &mut Signex) {
    let Some(at) = app.own_place_carry().and_then(|carry| carry.anchor) else {
        return;
    };
    app.pcb_place_clicked(at);
    app.end_pcb_carry();
}

fn rotate_pcb_part(app: &mut Signex, clockwise: bool) -> bool {
    // The board's y axis points down the screen: +90° is clockwise.
    let quarter_turns = if clockwise { 1 } else { -1 };
    app.turn_pcb_part(|part| part.rotate(quarter_turns))
}

fn flip_pcb_part(app: &mut Signex) -> bool {
    app.turn_pcb_part(PartToPlace::flip)
}

fn mirror_pcb_part_top_bottom(app: &mut Signex) -> bool {
    app.turn_pcb_part(|part| {
        part.flip();
        part.rotate(2);
    })
}

fn turn_pcb_part(app: &mut Signex, turn: impl FnOnce(&mut PartToPlace)) -> bool {
    if app.own_place_carry().is_none() {
        return false;
    }
    if let Some(part) = app
        .interaction_state
        .pcb_carry
        .as_mut()
        .and_then(|carry| carry.part.as_deref_mut())
    {
        turn(part);
    }
    app.refresh_pcb_highlight();
    true
}

fn pcb_part_ghost(app: &Signex, carry: Option<&PcbCarry>) -> Option<PcbSnapshot> {
    let carry = carry?;
    let part = carry.part.as_deref()?;
    let at = carry.anchor?;
    let board = app.document_state.pcb_board(&carry.path)?;
    Some(app.pcb_ghost_snapshot_for(&carry.path, &part.preview_board(board, at)))
}

#[cfg(test)]
#[path = "pcb_part_place_tests.rs"]
mod tests;
