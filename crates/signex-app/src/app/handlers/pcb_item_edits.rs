//! Locks of tracks and vias (#2407), and of arcs, strings, dimensions,
//! drawings and copper areas (#2582), and the steps the agent commands
//! share with the Properties rows: the lock, the via span and per-layer
//! copper sizes (#2401). Each is one board undo step through
//! `run_board_step`.

use std::path::Path;

use pcb_geom::ItemRef;
use signex_engine::pcb::primitive_edit::{PadEdit, ViaEdit, pad_edit_command, via_edit_command};
use signex_engine::pcb::{BoardCommand, BoardItemId};
use signex_i18n::{MessageId, ids, t};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::Signex;

/// The lockable items of a board selection: what a lock acts on.
pub(crate) fn lockable_items(selection: &pcb_geom::Selection) -> Vec<BoardItemId> {
    lock_targets(&selection.items().collect::<Vec<_>>())
}

/// The tracks, vias, arcs, strings, dimensions, drawings and copper areas
/// among `items`. A pad's lock is its footprint's; a free pad has none.
pub(crate) fn lock_targets(items: &[ItemRef]) -> Vec<BoardItemId> {
    items
        .iter()
        .filter_map(|item| match *item {
            ItemRef::Track(id) => Some(BoardItemId::Segment(id)),
            ItemRef::Via(id) => Some(BoardItemId::Via(id)),
            ItemRef::Zone { zone, .. } => Some(BoardItemId::Zone(zone)),
            ItemRef::Text(id) => Some(BoardItemId::Text(id)),
            ItemRef::Arc(id) => Some(BoardItemId::Arc(id)),
            ItemRef::Dimension(id) => Some(BoardItemId::Dimension(id)),
            ItemRef::Graphic { graphic, .. } => Some(BoardItemId::Graphic(graphic)),
            ItemRef::Pad { .. }
            | ItemRef::FreePad(_)
            | ItemRef::Footprint(_)
            | ItemRef::FootprintText { .. }
            | ItemRef::FootprintGraphic { .. }
            | ItemRef::Room(_) => None,
        })
        .collect()
}

/// The lockable item with uuid `id` on `board`: a track, via, arc, string,
/// dimension, drawing or copper area.
pub(crate) fn lockable_item(board: &PcbBoard, id: Uuid) -> Option<BoardItemId> {
    let free = &board.free;
    [
        (board.segments.iter().any(|s| s.uuid == id)).then_some(BoardItemId::Segment(id)),
        (board.vias.iter().any(|v| v.uuid == id)).then_some(BoardItemId::Via(id)),
        (board.zones.iter().any(|z| z.uuid == id)).then_some(BoardItemId::Zone(id)),
        (board.texts.iter().any(|t| t.uuid == id)).then_some(BoardItemId::Text(id)),
        (free.arcs.iter().any(|a| a.uuid == id)).then_some(BoardItemId::Arc(id)),
        (free.dimensions.iter().any(|d| d.uuid == id)).then_some(BoardItemId::Dimension(id)),
        (board.graphics.iter().any(|g| g.uuid == id)).then_some(BoardItemId::Graphic(id)),
    ]
    .into_iter()
    .flatten()
    .next()
}

impl Signex {
    /// `lock_board_items` / `unlock_board_items` from a menu, a key or the
    /// palette: the lockable items selected on the board in view. Says why
    /// in Messages when there are none or the board refused.
    pub(crate) fn lock_pcb_selection(&mut self, locked: bool) {
        lock_pcb_selection(self, locked)
    }

    /// Lock or unlock `items` ([`lock_targets`]) on the board at `path` as one
    /// undo step. Items already so are left out; with none left nothing is
    /// done.
    pub(crate) fn set_items_locked(
        &mut self,
        path: &Path,
        items: &[BoardItemId],
        locked: bool,
    ) -> Result<(), String> {
        set_items_locked(self, path, items, locked)
    }

    /// Run a via edit on `vias` of the board at `path` as one step labelled
    /// `what`. Nothing to change is no step.
    pub(crate) fn edit_vias(
        &mut self,
        path: &Path,
        vias: &[Uuid],
        edit: ViaEdit,
        what: MessageId,
    ) -> Result<(), String> {
        edit_vias(self, path, vias, edit, what)
    }

    /// Run a pad edit on `pads` (footprint, pad) of the board at `path` as
    /// one step labelled `what`.
    pub(crate) fn edit_pads(
        &mut self,
        path: &Path,
        pads: &[(Uuid, Uuid)],
        edit: &PadEdit,
        what: MessageId,
    ) -> Result<(), String> {
        edit_pads(self, path, pads, edit, what)
    }

    fn board_gone(&self, what: MessageId) -> String {
        board_gone(self, what)
    }

    /// Say in Messages that `what` was not changed and why.
    pub(crate) fn refuse_item_edit(&self, what: MessageId, why: String) {
        refuse_item_edit(self, what, why)
    }
}

fn lock_pcb_selection(app: &mut Signex, locked: bool) {
    let Some(path) = app.active_tab_path() else {
        return;
    };
    let items = app
        .with_pcb_selection(|state, _| lockable_items(state.selection()))
        .unwrap_or_default();
    if items.is_empty() {
        let line = t!(app.ui_state.i18n, ids::PCB_PRIM_LOCK_NOTHING);
        crate::diagnostics::log_info(line.into_string());
        return;
    }
    if let Err(why) = app.set_items_locked(&path, &items, locked) {
        app.refuse_item_edit(ids::PCB_PRIM_LOCK, why);
    }
    app.sync_pcb_board_summary();
}

fn set_items_locked(
    app: &mut Signex,
    path: &Path,
    items: &[BoardItemId],
    locked: bool,
) -> Result<(), String> {
    let board = app
        .document_state
        .pcb_board(path)
        .ok_or_else(|| app.board_gone(ids::PCB_PRIM_LOCK))?;
    let changes: Vec<(BoardItemId, bool)> = items
        .iter()
        .filter(|id| signex_engine::pcb::lock::is_locked(board, **id) != locked)
        .map(|id| (*id, locked))
        .collect();
    if changes.is_empty() {
        return Ok(());
    }
    let label = t!(app.ui_state.i18n, ids::PCB_PRIM_LOCK).into_string();
    let command = BoardCommand::SetItemsLocked { items: changes };
    app.run_board_step(path, vec![command], &label)
}

fn edit_vias(
    app: &mut Signex,
    path: &Path,
    vias: &[Uuid],
    edit: ViaEdit,
    what: MessageId,
) -> Result<(), String> {
    let board = app
        .document_state
        .pcb_board(path)
        .ok_or_else(|| app.board_gone(what))?;
    let command = via_edit_command(board, vias, edit).map_err(|r| r.to_string())?;
    let Some(command) = command else {
        return Ok(());
    };
    let label = t!(app.ui_state.i18n, what).into_string();
    app.run_board_step(path, vec![command], &label)
}

fn edit_pads(
    app: &mut Signex,
    path: &Path,
    pads: &[(Uuid, Uuid)],
    edit: &PadEdit,
    what: MessageId,
) -> Result<(), String> {
    let board = app
        .document_state
        .pcb_board(path)
        .ok_or_else(|| app.board_gone(what))?;
    let command = pad_edit_command(board, pads, edit).map_err(|r| r.to_string())?;
    let Some(command) = command else {
        return Ok(());
    };
    let label = t!(app.ui_state.i18n, what).into_string();
    app.run_board_step(path, vec![command], &label)
}

fn board_gone(app: &Signex, what: MessageId) -> String {
    let name = t!(app.ui_state.i18n, what).into_string();
    t!(app.ui_state.i18n, ids::PCB_PRIM_BOARD_GONE, "what" => name).into_string()
}

fn refuse_item_edit(app: &Signex, what: MessageId, why: String) {
    let name = t!(app.ui_state.i18n, what).into_string();
    let line = t!(
        app.ui_state.i18n,
        ids::PCB_PRIM_REFUSED,
        "what" => name,
        "why" => why
    );
    crate::diagnostics::log_warning(line.into_string());
}

#[cfg(test)]
#[path = "pcb_item_edits_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "pcb_item_locks_tests.rs"]
mod item_locks_tests;

#[cfg(test)]
#[path = "pcb_graphic_fill_tests.rs"]
mod graphic_fill_tests;
