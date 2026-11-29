//! A polygon room's corners on the board canvas (#2693). The one selected,
//! unlocked polygon room shows a handle on each corner and on the middle of
//! each edge. Dragging a corner moves it, dragging an edge's middle adds a
//! corner where it drops, and a double-click on a corner removes it. Each is
//! one board undo step (`signex_engine::pcb::rooms::corner_edit`); a refusal
//! is said in Messages and changes nothing. See `docs/PCB_ROOMS.md`,
//! "Corners".

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use signex_engine::pcb::rooms::corner_edit;
use signex_i18n::{MessageId, ids};
use signex_renderer::pcb::BoardObject;
use signex_types::pcb::room::CornerEdit;
use signex_types::pcb::{Point, Room, RoomOutline};
use signex_types::pcb_options::GridUse;
use uuid::Uuid;

use crate::app::Signex;
use crate::pcb_canvas::{HandleMark, RoomHandle, RoomMark, room_handle_at, room_handles};

/// A room handle held by a drag: the board and window it is on, the room,
/// the handle, where the press landed and where the pointer is, board mm.
#[derive(Debug, Clone, PartialEq)]
pub struct CornerDrag {
    pub(crate) path: PathBuf,
    pub(crate) window: Option<iced::window::Id>,
    pub(crate) room: Uuid,
    pub(crate) handle: RoomHandle,
    pub(crate) from: Point,
    pub(crate) to: Point,
}

impl CornerDrag {
    /// The edit a drop at `at` makes: the corner moves there, or a new
    /// corner goes there on the edge.
    fn edit(&self, at: Point) -> CornerEdit {
        match self.handle {
            RoomHandle::Corner(index) => CornerEdit::Move { index, to: at },
            RoomHandle::Edge(after) => CornerEdit::Insert { after, at },
        }
    }

    /// The handle the drag holds once its edit is made: the moved corner,
    /// or the corner it added after `after`.
    fn held_after_edit(&self) -> RoomHandle {
        match self.handle {
            RoomHandle::Corner(index) => RoomHandle::Corner(index),
            RoomHandle::Edge(after) => RoomHandle::Corner(after + 1),
        }
    }
}

impl Signex {
    /// The board in view and its one selected room while it shows handles:
    /// a polygon, unlocked, on an editable board the selection is for, with
    /// rooms shown in the board view and pickable by the selection filter.
    /// A tool, Measure or a carry takes the pointer, so none shows then.
    fn room_with_handles(&self) -> Option<(PathBuf, Room)> {
        let busy = self.own_board_tool().is_some()
            || self.own_board_measure().is_some()
            || self.has_own_pcb_carry();
        if busy {
            return None;
        }
        let path = self.active_tab_path().filter(|_| self.has_active_pcb())?;
        let selection = &self.interaction_state.pcb_selection;
        if selection.document() != Some(path.as_path()) {
            return None;
        }
        let views = &self.ui_state.pcb_layer_views;
        if views
            .get(&path)
            .is_some_and(|view| !view.shows_object(BoardObject::Rooms))
        {
            return None;
        }
        let id = super::shown_room(selection)?;
        // The Rooms chip of the selection filter off: rooms take no press.
        if !self.ui_state.pcb_pick_filter.allows(ItemRef::Room(id)) {
            return None;
        }
        let board = self.document_state.pcb_board(&path)?;
        // A read-only board takes no edit (#2405).
        if board.unknown.newer_minor_source.is_some() {
            return None;
        }
        let room = board.rooms.iter().find(|r| r.uuid == id)?;
        let polygon = matches!(room.outline, RoomOutline::Polygon(_));
        (polygon && !room.locked).then(|| (path, room.clone()))
    }

    /// The handle of the selected polygon room within `reach_mm` of `at`,
    /// with the board and the room.
    pub(crate) fn room_handle_at(
        &self,
        at: Point,
        reach_mm: f64,
    ) -> Option<(PathBuf, Uuid, RoomHandle)> {
        let (path, room) = self.room_with_handles()?;
        let handle = room_handle_at(&room.outline.corners(), at, reach_mm)?;
        Some((path, room.uuid, handle))
    }

    /// A drag pressed at `from` reached `to`. Whether the press holds a room
    /// handle: the drag in flight follows the pointer, or a new press on a
    /// handle starts one. A handle wins the press over what lies under it.
    pub(crate) fn room_corner_dragged(&mut self, from: Point, to: Point, reach_mm: f64) -> bool {
        let window = self.interaction_state.acting_window;
        let following = match self.interaction_state.pcb_room_corner_drag.as_mut() {
            Some(drag) if drag.from == from && drag.window == window => {
                drag.to = to;
                true
            }
            _ => false,
        };
        if following {
            self.refresh_pcb_highlight();
            return true;
        }
        // A press another drag already carries holds no handle: no handle
        // shows while a carry is live.
        let Some((path, room, handle)) = self.room_handle_at(from, reach_mm) else {
            self.interaction_state.pcb_room_corner_drag = None;
            return false;
        };
        self.interaction_state.pcb_room_corner_drag = Some(Box::new(CornerDrag {
            path,
            window,
            room,
            handle,
            from,
            to,
        }));
        self.refresh_pcb_highlight();
        true
    }

    /// The drag pressed at `from` was released at `to`. Whether it held a
    /// room handle; its edit, on the Non-Components grid, is one undo step.
    pub(crate) fn room_corner_dropped(&mut self, from: Point, to: Point) -> bool {
        let window = self.interaction_state.acting_window;
        let held = (self.interaction_state.pcb_room_corner_drag.as_ref())
            .is_some_and(|drag| drag.from == from && drag.window == window);
        if !held {
            return false;
        }
        let Some(drag) = self.interaction_state.pcb_room_corner_drag.take() else {
            return false;
        };
        let Some(board) = self.document_state.pcb_board(&drag.path) else {
            return true;
        };
        let at = self.board_grid_point(board, GridUse::NonComponents, to);
        let label = match drag.handle {
            RoomHandle::Corner(_) => ids::ROOMS_UNDO_MOVE_CORNER,
            RoomHandle::Edge(_) => ids::ROOMS_UNDO_ADD_CORNER,
        };
        self.run_corner_edit(&drag.path, drag.room, drag.edit(at), label);
        true
    }

    /// A double-click at `at`. Whether it landed on a corner handle of the
    /// selected polygon room; that corner then goes as one undo step, unless
    /// the room would keep fewer than three.
    pub(crate) fn room_corner_double_clicked(&mut self, at: Point, reach_mm: f64) -> bool {
        let Some((path, room, RoomHandle::Corner(index))) = self.room_handle_at(at, reach_mm)
        else {
            return false;
        };
        let edit = CornerEdit::Remove { index };
        self.run_corner_edit(&path, room, edit, ids::ROOMS_UNDO_REMOVE_CORNER);
        true
    }

    /// Make `edit` on room `room` of the board at `path` as one step
    /// labelled `label`; a refusal is said in Messages.
    fn run_corner_edit(&mut self, path: &Path, room: Uuid, edit: CornerEdit, label: MessageId) {
        let built = self
            .document_state
            .pcb_board(path)
            .map(|board| corner_edit(board, room, edit));
        match built {
            Some(Ok(Some(command))) => {
                self.run_room_commands(path, vec![command], label);
            }
            Some(Err(why)) => self.say_room_refused(why.to_string()),
            Some(Ok(None)) | None => {}
        }
        // The handles leave the drag's preview either way.
        self.refresh_pcb_highlight();
    }

    /// The handles of the selected polygon room, and the room as the corner
    /// drag in flight would leave it, for the canvas.
    pub(crate) fn room_handles_overlay(&self) -> (Option<RoomMark>, Vec<HandleMark>) {
        let Some((path, room)) = self.room_with_handles() else {
            return (None, Vec::new());
        };
        let window = self.interaction_state.acting_window;
        let drag = (self.interaction_state.pcb_room_corner_drag.as_deref())
            .filter(|d| d.room == room.uuid && d.path == path && d.window == window);
        let reshaped = drag.and_then(|d| {
            let board = self.document_state.pcb_board(&path)?;
            let at = self.board_grid_point(board, GridUse::NonComponents, d.to);
            let outline = room.outline.with_corner_edit(d.edit(at))?;
            Some(Room {
                outline,
                ..room.clone()
            })
        });
        let held = drag.map(|d| {
            if reshaped.is_some() {
                d.held_after_edit()
            } else {
                d.handle
            }
        });
        let shown = reshaped.as_ref().unwrap_or(&room);
        let handles = room_handles(&shown.outline.corners())
            .into_iter()
            .map(|(handle, p)| HandleMark {
                handle,
                at: [p.x as f32, p.y as f32],
                held: Some(handle) == held,
            })
            .collect();
        (reshaped.as_ref().map(RoomMark::of_room), handles)
    }
}
