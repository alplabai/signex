//! #2693 — a polygon room's corners on the board canvas, driven from real
//! pointer events into `Signex::update`: a corner handle dragged, an edge
//! handle dragged to add a corner, and a double-click to remove one, each
//! one undo step; a room that cannot take the edit keeps its corners.

use std::path::PathBuf;

use iced::widget::canvas;
use iced::{Event, Rectangle, mouse};
use pcb_geom::ItemRef;
use signex_types::pcb::{PcbBoard, Point, Room, RoomOutline};
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::pcb_canvas::{PcbCanvasMsg, PcbCanvasState, RoomHandle};

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 1600.0,
    height: 1200.0,
};
const ROOM: Uuid = Uuid::from_u128(0x90);

fn pt(x: f64, y: f64) -> serde_json::Value {
    serde_json::json!({"x": x, "y": y})
}

/// The triangle room's corners.
fn triangle() -> Vec<Point> {
    vec![
        Point::new(10.0, 5.0),
        Point::new(30.0, 5.0),
        Point::new(20.0, 25.0),
    ]
}

/// Two tracks frame the view round a triangle room, on a 0.5 mm grid.
fn board(outline: RoomOutline, locked: bool) -> PcbBoard {
    let track = |n: u128, y: f64| {
        serde_json::json!({"uuid": Uuid::from_u128(n), "start": pt(0.0, y), "end": pt(40.0, y),
                           "width": 0.25, "layer": "TopCopper", "net": 0})
    };
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5},
        "segments": [track(0x10, 0.0), track(0x11, 30.0)],
    }))
    .unwrap();
    let mut room = Room::drawn(ROOM, "R1".into(), "#336699", outline);
    room.locked = locked;
    board.rooms.push(room);
    board
}

struct Rig {
    app: Signex,
    path: PathBuf,
    state: PcbCanvasState,
    _dir: tempfile::TempDir,
}

/// The board open with its room selected, the view settled.
fn rig_with(board: PcbBoard) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    app.ui_state.pcb_snap.objects.clear();
    app.ui_state.pcb_snap.to_guides = false;
    app.ui_state.pcb_snap.to_axes = false;
    // The exact drop points below are grid points; snap on, not by prefs.
    app.ui_state.snap_enabled = true;
    app.select_pcb_items(&[ItemRef::Room(ROOM)]);
    app.refresh_pcb_highlight();
    let mut state = PcbCanvasState::default();
    // The first event settles the view's fit, so pixels read after it hold.
    let settled = canvas::Program::update(
        &app.interaction_state.pcb_canvas,
        &mut state,
        &Event::Mouse(mouse::Event::CursorLeft),
        BOUNDS,
        mouse::Cursor::Unavailable,
    );
    if let Some(message) = settled.and_then(|action| action.into_inner().0) {
        let _ = app.update(message);
    }
    Rig {
        app,
        path,
        state,
        _dir: dir,
    }
}

fn rig() -> Rig {
    rig_with(board(RoomOutline::Polygon(triangle()), false))
}

impl Rig {
    fn pixel(&self, at: Point) -> iced::Point {
        self.app
            .interaction_state
            .pcb_canvas
            .camera_ref()
            .world_to_screen(iced::Point::new(at.x as f32, at.y as f32))
    }

    fn send(&mut self, event: Event, pixel: iced::Point) {
        self.sent(event, pixel);
    }

    /// Send `event` at `pixel`; the canvas message it published, if any,
    /// after the app has handled it.
    fn sent(&mut self, event: Event, pixel: iced::Point) -> Option<PcbCanvasMsg> {
        let cursor = mouse::Cursor::Available(pixel);
        let action = canvas::Program::update(
            &self.app.interaction_state.pcb_canvas,
            &mut self.state,
            &event,
            BOUNDS,
            cursor,
        );
        let message = action.and_then(|action| action.into_inner().0)?;
        let canvas_msg = match &message {
            Message::PcbCanvas(msg) => Some(*msg),
            _ => None,
        };
        let _ = self.app.update(message);
        canvas_msg
    }

    /// Press at `from`, move to `to` past the drag threshold, release.
    fn drag(&mut self, from: Point, to: Point) {
        let (a, b) = (self.pixel(from), self.pixel(to));
        self.send(Event::Mouse(mouse::Event::CursorMoved { position: a }), a);
        let press = mouse::Event::ButtonPressed(mouse::Button::Left);
        self.send(Event::Mouse(press), a);
        self.send(Event::Mouse(mouse::Event::CursorMoved { position: b }), b);
        let release = mouse::Event::ButtonReleased(mouse::Button::Left);
        self.send(Event::Mouse(release), b);
    }

    fn double_click(&mut self, at: Point) {
        let msg = PcbCanvasMsg::DoubleClicked {
            at,
            tolerance_mm: 0.5,
        };
        let _ = self.app.update(Message::PcbCanvas(msg));
    }

    fn corners(&self) -> Vec<Point> {
        self.room().outline.corners()
    }

    fn room(&self) -> Room {
        let board = self
            .app
            .document_state
            .pcb_board(&self.path)
            .expect("board");
        board
            .rooms
            .iter()
            .find(|r| r.uuid == ROOM)
            .expect("room")
            .clone()
    }

    fn undo_len(&self) -> usize {
        let engine = self.app.document_state.board_engine(&self.path);
        engine.expect("engine").undo_len()
    }

    fn undo(&mut self) {
        let _ = self.app.update(Message::Edit(EditMsg::Undo));
    }

    fn redo(&mut self) {
        let _ = self.app.update(Message::Edit(EditMsg::Redo));
    }
}

/// The selected triangle shows a handle on each corner and on the middle
/// of each edge.
#[test]
fn a_selected_polygon_room_shows_corner_and_edge_handles() {
    let r = rig();
    let handles = r.app.rooms_overlay().handles;
    let kinds: Vec<RoomHandle> = handles.iter().map(|h| h.handle).collect();
    assert_eq!(
        kinds,
        [
            RoomHandle::Corner(0),
            RoomHandle::Corner(1),
            RoomHandle::Corner(2),
            RoomHandle::Edge(0),
            RoomHandle::Edge(1),
            RoomHandle::Edge(2),
        ]
    );
    assert_eq!(handles[3].at, [20.0, 5.0], "the middle of the first edge");
    assert!(handles.iter().all(|h| !h.held));
}

/// Dragging a corner handle moves that corner to the grid point under the
/// drop, as one undo step undone and redone exactly; the room does not
/// move as a whole.
#[test]
fn dragging_a_corner_moves_it_as_one_undo_step() {
    let mut r = rig();
    let before = r.room();
    r.drag(Point::new(20.0, 25.0), Point::new(22.0, 28.0));
    let moved = vec![
        Point::new(10.0, 5.0),
        Point::new(30.0, 5.0),
        Point::new(22.0, 28.0),
    ];
    assert_eq!(r.corners(), moved);
    assert_eq!(r.undo_len(), 1, "one undo step");
    assert!(r.app.interaction_state.pcb_room_corner_drag.is_none());
    r.undo();
    assert_eq!(r.room(), before, "undo puts the corner back");
    r.redo();
    assert_eq!(r.corners(), moved, "redo moves it again");
}

/// Dragging an edge's middle adds a corner where it drops, after the
/// edge's first corner, as one undo step.
#[test]
fn dragging_an_edge_middle_adds_a_corner_as_one_undo_step() {
    let mut r = rig();
    r.drag(Point::new(25.0, 15.0), Point::new(32.0, 18.0));
    let added = vec![
        Point::new(10.0, 5.0),
        Point::new(30.0, 5.0),
        Point::new(32.0, 18.0),
        Point::new(20.0, 25.0),
    ];
    assert_eq!(r.corners(), added);
    assert_eq!(r.undo_len(), 1, "one undo step");
    r.undo();
    assert_eq!(r.corners(), triangle());
    r.redo();
    assert_eq!(r.corners(), added);
}

/// A double-click on a corner handle removes the corner as one undo step;
/// a triangle refuses, so no room ever has fewer than three corners.
#[test]
fn a_double_click_removes_a_corner_but_never_below_three() {
    let mut square = triangle();
    square.insert(2, Point::new(32.0, 18.0));
    let mut r = rig_with(board(RoomOutline::Polygon(square.clone()), false));
    r.double_click(Point::new(32.0, 18.0));
    assert_eq!(r.corners(), triangle());
    assert_eq!(r.undo_len(), 1, "one undo step");
    r.double_click(Point::new(20.0, 25.0));
    assert_eq!(r.corners(), triangle(), "a triangle keeps its corners");
    assert_eq!(r.undo_len(), 1, "the refusal made no step");
    assert_eq!(
        r.app
            .interaction_state
            .pcb_selection
            .selection()
            .items()
            .collect::<Vec<_>>(),
        [ItemRef::Room(ROOM)],
        "the room stays selected"
    );
    r.undo();
    assert_eq!(r.corners(), square);
    r.redo();
    assert_eq!(r.corners(), triangle());
}

/// A locked polygon room and a rectangle room show no handles; a drag from
/// a locked room's corner changes nothing.
#[test]
fn a_locked_or_rectangle_room_has_no_handles() {
    let mut r = rig_with(board(RoomOutline::Polygon(triangle()), true));
    assert!(r.app.rooms_overlay().handles.is_empty());
    r.drag(Point::new(20.0, 25.0), Point::new(22.0, 28.0));
    assert_eq!(r.corners(), triangle());
    assert_eq!(r.undo_len(), 0);
    let rect = RoomOutline::rect_between(Point::new(10.0, 5.0), Point::new(30.0, 25.0));
    let r = rig_with(board(rect, false));
    assert!(r.app.rooms_overlay().handles.is_empty());
}

/// While a corner is dragged the canvas draws the room as the drop would
/// leave it, with the held corner filled; Esc drops the drag unmade.
#[test]
fn a_corner_drag_previews_the_room_and_esc_drops_it() {
    let mut r = rig();
    let (a, b) = (
        r.pixel(Point::new(20.0, 25.0)),
        r.pixel(Point::new(22.0, 28.0)),
    );
    r.send(Event::Mouse(mouse::Event::CursorMoved { position: a }), a);
    r.send(
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        a,
    );
    r.send(Event::Mouse(mouse::Event::CursorMoved { position: b }), b);
    let overlay = r.app.rooms_overlay();
    let reshaped = overlay.reshaped.expect("the preview");
    assert_eq!(reshaped.corners[2], [22.0, 28.0]);
    let held: Vec<RoomHandle> = (overlay.handles.iter())
        .filter(|h| h.held)
        .map(|h| h.handle)
        .collect();
    assert_eq!(held, [RoomHandle::Corner(2)]);
    r.app.clear_pcb_selection();
    assert!(r.app.interaction_state.pcb_room_corner_drag.is_none());
    let release = mouse::Event::ButtonReleased(mouse::Button::Left);
    r.send(Event::Mouse(release), b);
    assert_eq!(r.corners(), triangle(), "nothing changed");
    assert_eq!(r.undo_len(), 0);
}

/// A read-only board takes no edit, so its selected polygon room shows no
/// handles and a double-click on a corner removes nothing.
#[test]
fn a_room_on_a_read_only_board_has_no_handles() {
    let mut square = triangle();
    square.insert(2, Point::new(32.0, 18.0));
    let mut read_only = board(RoomOutline::Polygon(square.clone()), false);
    read_only.unknown.newer_minor_source = Some("snxpcb/1.99".into());
    let mut r = rig_with(read_only);
    assert!(r.app.rooms_overlay().handles.is_empty());
    r.double_click(Point::new(32.0, 18.0));
    assert_eq!(r.corners(), square);
    assert_eq!(r.undo_len(), 0);
}

/// With the selection filter's Rooms chip off, rooms take no press: no
/// handles show and a drag from a corner reshapes nothing.
#[test]
fn the_rooms_chip_off_shows_no_handles() {
    let mut r = rig();
    r.app
        .ui_state
        .pcb_pick_filter
        .toggle(pcb_geom::PickKind::Rooms);
    r.app.refresh_pcb_highlight();
    assert!(r.app.rooms_overlay().handles.is_empty());
    r.drag(Point::new(20.0, 25.0), Point::new(22.0, 28.0));
    assert_eq!(r.corners(), triangle());
    assert_eq!(r.undo_len(), 0);
}

/// Rooms hidden in the View Options are not grabbed: a press inside one
/// and a drag draw a box, never a drag of the room, and no handle shows.
#[test]
fn a_press_inside_a_hidden_room_starts_a_box() {
    let mut r = rig();
    let hide = crate::app::PcbViewMsg::ObjectVisibilitySet {
        kind: Some(signex_renderer::pcb::BoardObject::Rooms),
        visible: false,
    };
    let path = r.path.clone();
    assert!(r.app.apply_pcb_view_event_at(&path, hide));
    r.app.refresh_pcb_highlight();
    assert!(r.app.rooms_overlay().handles.is_empty());
    let (a, b) = (
        r.pixel(Point::new(20.0, 12.0)),
        r.pixel(Point::new(24.0, 16.0)),
    );
    r.send(Event::Mouse(mouse::Event::CursorMoved { position: a }), a);
    r.send(
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        a,
    );
    let moved = r.sent(Event::Mouse(mouse::Event::CursorMoved { position: b }), b);
    assert!(
        !matches!(moved, Some(PcbCanvasMsg::FootprintDragged { .. })),
        "{moved:?}"
    );
    let release = mouse::Event::ButtonReleased(mouse::Button::Left);
    let released = r.sent(Event::Mouse(release), b);
    assert!(
        matches!(released, Some(PcbCanvasMsg::BoxSelected { .. })),
        "{released:?}"
    );
    assert_eq!(r.corners(), triangle());
    assert_eq!(r.undo_len(), 0);
}
