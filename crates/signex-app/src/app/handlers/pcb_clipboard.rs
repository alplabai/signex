//! The clipboard on the board in view (#2361): Select All, Copy, Cut, Paste,
//! Paste Special and Duplicate. The copy is a
//! `signex_engine::pcb::BoardClipboard` in `InteractionState::pcb_clipboard`;
//! a cut, a paste and a duplicate are each one `execute_board_commands` step.
//!
//! One clipboard serves sheets and boards: a copy on a board clears the
//! sheet copy (and empties the system clipboard, which holds no board
//! fragment yet), a copy on a sheet clears the board copy, and a paste of
//! the other kind is refused with the reason in the Messages panel.

use iced::Task;
use pcb_geom::{BoardIndex, ItemRef, PickKind};
use signex_engine::pcb::placement::{self, grid_step_mm};
use signex_engine::pcb::{BoardClipboard, BoardCommandError, BoardItemId};
use signex_i18n::{ids, t};
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use crate::app::handlers::clipboard_workflows::{CopyOutcome, DEFAULT_PASTE_OFFSET_MM};
use crate::app::handlers::pcb_placement::deletable_items;
use crate::app::{Message, Signex};
use crate::pcb_canvas::{CarryKind, PasteLoad, PcbCarry, snap_point_on};

impl Signex {
    /// Select All on a board. Whether the active tab is one.
    pub(crate) fn select_all_on_pcb(&mut self) -> bool {
        select_all_on_pcb(self)
    }

    /// Copy on a board: the task that mirrors it on the system clipboard,
    /// or `None` when the active tab is not a board.
    pub(crate) fn copy_pcb_selection(&mut self) -> Option<Task<Message>> {
        copy_pcb_selection(self)
    }

    /// Cut on a board: copy, then delete the copied items as one step; an
    /// item the copy leaves out stays. A locked footprint refuses the whole
    /// cut before anything is copied.
    /// `None` when the active tab is not a board.
    pub(crate) fn cut_pcb_selection(&mut self) -> Option<Task<Message>> {
        cut_pcb_selection(self)
    }

    /// Paste on a board: the copy follows the pointer on the grid until a
    /// click places it. Whether the active tab is a board.
    pub(crate) fn paste_on_pcb(&mut self) -> bool {
        paste_on_pcb(self)
    }

    /// Paste Special on a board: the copy is placed at once beside where it
    /// was copied, as on a sheet. Whether the active tab is a board.
    pub(crate) fn paste_special_on_pcb(&mut self) -> bool {
        paste_special_on_pcb(self)
    }

    /// Duplicate on a board: copy the selection (the copy is the clipboard,
    /// as for any Copy) and place it at once beside itself. `None` when the
    /// active tab is not a board.
    pub(crate) fn duplicate_pcb_selection(&mut self) -> Option<Task<Message>> {
        duplicate_pcb_selection(self)
    }

    /// The pointer moved while a paste is on the cursor: follow it.
    pub(crate) fn pcb_paste_followed(&mut self, at: Point) {
        pcb_paste_followed(self, at)
    }

    /// A click while a paste is on the cursor places it there as one step.
    /// Whether the click belonged to the paste.
    pub(crate) fn pcb_paste_clicked(&mut self, at: Point) -> bool {
        pcb_paste_clicked(self, at)
    }

    /// Copy the board selection to the in-app clipboard; see [`CopyOutcome`].
    fn copy_on_board(&mut self) -> CopyOutcome {
        copy_on_board(self)
    }

    /// What Copy carries of the board selection: footprints (a selected
    /// pad's included), tracks, vias, areas, strings, free arcs, pads and
    /// dimensions, and drawings (#3508). The engine leaves a Net Blanket's
    /// pour out.
    fn pcb_copy_items(&mut self) -> Vec<BoardItemId> {
        pcb_copy_items(self)
    }

    /// The board copy to paste, or `None` with the reason in the Messages
    /// panel.
    fn board_paste_source(&self, what: &str) -> Option<BoardClipboard> {
        board_paste_source(self, what)
    }

    /// Place `copy` at once, shifted by the Duplicate offset from where it
    /// was copied and put on the grid.
    fn paste_beside(&mut self, what: &str, copy: &BoardClipboard) {
        paste_beside(self, what, copy)
    }

    /// Add `copy` to the board in view with its origin at `at` as one step,
    /// and select what was added. Designators follow the paste preference,
    /// as on a sheet. A copy the board cannot take is refused whole, with
    /// the reason in the Messages panel.
    fn place_board_copy(&mut self, what: &str, copy: &BoardClipboard, at: Point) {
        place_board_copy(self, what, copy, at)
    }

    /// The pointer's last board position, when it was over the board at
    /// `path`.
    fn board_cursor(&self, path: &std::path::Path) -> Option<Point> {
        board_cursor(self, path)
    }
}

fn select_all_on_pcb(app: &mut Signex) -> bool {
    if !app.has_active_pcb() {
        return false;
    }
    if app.with_pcb_selection(|state, board| state.select_all(board)) == Some(true) {
        app.refresh_pcb_highlight();
    }
    true
}

fn copy_pcb_selection(app: &mut Signex) -> Option<Task<Message>> {
    if !app.has_active_pcb() {
        return None;
    }
    Some(match app.copy_on_board() {
        CopyOutcome::Carried => board_copy_written(),
        CopyOutcome::NothingToCarry | CopyOutcome::Failed => Task::none(),
    })
}

fn cut_pcb_selection(app: &mut Signex) -> Option<Task<Message>> {
    if !app.has_active_pcb() {
        return None;
    }
    // A board sketch has no pads to cut; the board's items are hidden
    // under it (#3351).
    if app.board_sketch_in_view().is_some() {
        crate::diagnostics::log_warning(
            t!(app.ui_state.i18n, ids::BOARD_SKETCH_CUT_REFUSED).into_string(),
        );
        return Some(Task::none());
    }
    let items = app.pcb_copy_items();
    let (Some(board), Some(path)) = (app.active_pcb(), app.active_tab_path()) else {
        return Some(Task::none());
    };
    // Only what the copy carries is deleted: a pour that may follow a
    // Net Blanket stays on the board (#3549), and Messages says so.
    let carried = BoardClipboard::carried(board, &items);
    let kept_pours = items.len() - carried.len();
    let items = carried;
    let commands = match placement::delete_commands(board, items) {
        Ok(commands) => commands,
        Err(refusal) => {
            crate::diagnostics::log_warning(format!("Cut: {refusal}; nothing changed"));
            return Some(Task::none());
        }
    };
    let before = (
        app.interaction_state.pcb_clipboard.clone(),
        app.interaction_state.clipboard.clone(),
        app.interaction_state.clipboard_text.clone(),
    );
    if app.copy_on_board() != CopyOutcome::Carried {
        crate::diagnostics::log_warning(
            "Cut cancelled: the selection could not be copied, so nothing was deleted.",
        );
        return Some(Task::none());
    }
    match app.execute_board_commands(&path, commands, None) {
        Ok(_) => {
            app.interaction_state.pcb_selection.clear_selection();
            app.refresh_pcb_highlight();
            if kept_pours > 0 {
                crate::diagnostics::log_info(
                    t!(app.ui_state.i18n, ids::PCB_CUT_KEPT_BLANKET_POURS,
                            "count" => kept_pours)
                    .into_string(),
                );
            }
            Some(board_copy_written())
        }
        Err(error) => {
            crate::diagnostics::log_warning(format!(
                "Cut cancelled: {error}; nothing was deleted or copied."
            ));
            let (board_copy, sheet_copy, text) = before;
            app.interaction_state.pcb_clipboard = board_copy;
            app.interaction_state.clipboard = sheet_copy;
            app.interaction_state.clipboard_text = text;
            Some(Task::none())
        }
    }
}

fn paste_on_pcb(app: &mut Signex) -> bool {
    if !app.has_active_pcb() {
        return false;
    }
    let Some(copy) = app.board_paste_source("Paste") else {
        return true;
    };
    let (Some(board), Some(path)) = (app.active_pcb(), app.active_tab_path()) else {
        return true;
    };
    let ghost: Vec<pcb_geom::Shape> = BoardIndex::build_selectable(&copy.preview_board(board))
        .items()
        .map(|indexed| indexed.shape.clone())
        .collect();
    let start = app.board_cursor(&path).unwrap_or(copy.origin());
    let view = app.pcb_snap_view().without_objects();
    let at = snap_point_on(board, start, copy.grid_use(), view);
    let window = app.interaction_state.acting_window;
    let load = PasteLoad { copy, ghost };
    // A paste on the cursor replaces a placement tool (#2373) and
    // Measure, which would take its click (#2403).
    app.release_board_tool();
    app.interaction_state.pcb_query.measure = None;
    app.interaction_state.pcb_carry = Some(PcbCarry::paste(path, window, load, at));
    crate::diagnostics::log_info("Paste: click where the copy should go (Esc to cancel)");
    app.refresh_pcb_highlight();
    true
}

fn paste_special_on_pcb(app: &mut Signex) -> bool {
    if !app.has_active_pcb() {
        return false;
    }
    if let Some(copy) = app.board_paste_source("Paste Special") {
        app.paste_beside("Paste Special", &copy);
    }
    true
}

fn duplicate_pcb_selection(app: &mut Signex) -> Option<Task<Message>> {
    if !app.has_active_pcb() {
        return None;
    }
    if app.copy_on_board() != CopyOutcome::Carried {
        return Some(Task::none());
    }
    if let Some(copy) = app.interaction_state.pcb_clipboard.clone() {
        app.paste_beside("Duplicate", &copy);
    }
    Some(board_copy_written())
}

fn pcb_paste_followed(app: &mut Signex, at: Point) {
    let Some(board) = app.active_pcb() else {
        return;
    };
    let Some(load) = app
        .live_carry(CarryKind::Paste)
        .and_then(|carry| carry.paste.clone())
    else {
        return;
    };
    let view = app.pcb_snap_view().without_objects();
    let to = snap_point_on(board, at, load.copy.grid_use(), view);
    if let Some(carry) = app.interaction_state.pcb_carry.as_mut()
        && carry.delta != to
    {
        carry.delta = to;
        app.refresh_pcb_highlight();
    }
}

fn pcb_paste_clicked(app: &mut Signex, at: Point) -> bool {
    let Some(load) = app
        .live_carry(CarryKind::Paste)
        .and_then(|carry| carry.paste.clone())
    else {
        return false;
    };
    app.end_pcb_carry();
    if let Some(board) = app.active_pcb() {
        let view = app.pcb_snap_view().without_objects();
        let to = snap_point_on(board, at, load.copy.grid_use(), view);
        app.place_board_copy("Paste", &load.copy, to);
    }
    true
}

fn copy_on_board(app: &mut Signex) -> CopyOutcome {
    let items = app.pcb_copy_items();
    let Some(board) = app.active_pcb() else {
        return CopyOutcome::Failed;
    };
    if items.is_empty() {
        return CopyOutcome::Failed;
    }
    match BoardClipboard::copy(board, &items, grid_step_mm(board)) {
        Ok(Some(copy)) => {
            let interaction = &mut app.interaction_state;
            interaction.pcb_clipboard = Some(copy);
            interaction.clipboard = None;
            interaction.clipboard_text = None;
            CopyOutcome::Carried
        }
        Ok(None) => CopyOutcome::NothingToCarry,
        Err(error) => {
            crate::diagnostics::log_warning(format!("Copy failed: {error}."));
            CopyOutcome::Failed
        }
    }
}

fn pcb_copy_items(app: &mut Signex) -> Vec<BoardItemId> {
    app.with_pcb_selection(|state, _| deletable_items(state.selection()))
        .unwrap_or_default()
}

fn board_paste_source(app: &Signex, what: &str) -> Option<BoardClipboard> {
    // The board is hidden under its sketch: nothing is pasted there (#3351).
    if app.board_sketch_in_view().is_some() {
        crate::diagnostics::log_warning(
            t!(app.ui_state.i18n, ids::BOARD_SKETCH_PASTE_REFUSED, "command" => what).into_string(),
        );
        return None;
    }
    if let Some(copy) = &app.interaction_state.pcb_clipboard {
        return Some(copy.clone());
    }
    let reason = if app.interaction_state.clipboard.is_some() {
        "the clipboard holds schematic objects, which cannot be pasted on a board"
    } else {
        "nothing has been copied from a board"
    };
    crate::diagnostics::log_warning(format!("{what}: {reason}; nothing was pasted."));
    None
}

fn paste_beside(app: &mut Signex, what: &str, copy: &BoardClipboard) {
    let Some(board) = app.active_pcb() else {
        return;
    };
    let origin = copy.origin();
    let shifted = Point::new(
        origin.x + DEFAULT_PASTE_OFFSET_MM,
        origin.y + DEFAULT_PASTE_OFFSET_MM,
    );
    let at = app.board_grid_point(board, copy.grid_use(), shifted);
    app.place_board_copy(what, copy, at);
}

fn place_board_copy(app: &mut Signex, what: &str, copy: &BoardClipboard, at: Point) {
    let (Some(board), Some(path)) = (app.active_pcb(), app.active_tab_path()) else {
        return;
    };
    let mut numbering = app.board_paste_numbering(board);
    let mut rename = |old: &str| numbering.rename(old);
    let (command, added) = match copy.paste_command(board, at, &mut Uuid::now_v7, &mut rename) {
        Ok(paste) => paste,
        Err(BoardCommandError::LayerNotOnBoard(layer)) => {
            crate::diagnostics::log_warning(
                t!(app.ui_state.i18n, ids::PCB_PASTE_LAYER_MISSING,
                        "command" => what, "layer" => layer)
                .into_string(),
            );
            return;
        }
        Err(error) => {
            crate::diagnostics::log_warning(format!("{what}: {error}; nothing changed"));
            return;
        }
    };
    match app.execute_board_commands(&path, vec![command], None) {
        Ok(_) => {
            let picked: Vec<ItemRef> = match app.active_pcb() {
                Some(board) => (added.into_iter())
                    .filter_map(|id| item_ref(board, id))
                    .collect(),
                None => Vec::new(),
            };
            app.select_pcb_items(&picked);
            app.refresh_pcb_highlight();
            let left_out = copy.unknown_kind_dimensions();
            if left_out > 0 {
                crate::diagnostics::log_warning(
                    t!(app.ui_state.i18n, ids::PCB_PASTE_UNKNOWN_DIMENSIONS,
                            "command" => what, "count" => left_out)
                    .into_string(),
                );
            }
        }
        Err(error) => {
            crate::diagnostics::log_warning(format!("{what}: {error}; nothing changed"));
        }
    }
}

fn board_cursor(app: &Signex, path: &std::path::Path) -> Option<Point> {
    let ui = &app.ui_state;
    (ui.cursor_document.as_deref() == Some(path))
        .then(|| Point::new(ui.cursor_x, ui.cursor_y))
        .filter(|p| p.x.is_finite() && p.y.is_finite())
}

/// The system-clipboard side of a board copy: emptied, so a sheet fragment
/// left there cannot be pasted in its place.
fn board_copy_written() -> Task<Message> {
    iced::clipboard::write(String::new()).discard()
}

/// What selects the pasted item `id` of `board`. An area or drawing is
/// picked by its kind, as the selection index names it.
fn item_ref(board: &PcbBoard, id: BoardItemId) -> Option<ItemRef> {
    match id {
        BoardItemId::Footprint(id) => Some(ItemRef::Footprint(id)),
        BoardItemId::Segment(id) => Some(ItemRef::Track(id)),
        BoardItemId::Via(id) => Some(ItemRef::Via(id)),
        BoardItemId::Text(id) => Some(ItemRef::Text(id)),
        BoardItemId::Arc(id) => Some(ItemRef::Arc(id)),
        BoardItemId::FreePad(id) => Some(ItemRef::FreePad(id)),
        BoardItemId::Dimension(id) => Some(ItemRef::Dimension(id)),
        BoardItemId::Zone(id) => {
            let zone = board.zones.iter().find(|zone| zone.uuid == id)?;
            Some(ItemRef::Zone {
                zone: id,
                kind: PickKind::of_zone(zone)?,
            })
        }
        BoardItemId::Graphic(id) => {
            let graphic = board.graphics.iter().find(|graphic| graphic.uuid == id)?;
            Some(ItemRef::Graphic {
                graphic: id,
                kind: PickKind::of_graphic(graphic.kind()?),
            })
        }
    }
}
