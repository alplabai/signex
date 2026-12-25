//! #3896: a reveal focuses the named sheet or board and frames its objects
//! as Jump to frames one; a reveal naming an object the document no longer
//! holds reports it and leaves the view where it was.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use iced::{Rectangle, Task};
use signex_types::document_id::DocumentId;
use signex_types::pcb::{PcbBoard, Point as BoardPoint, Segment};
use signex_types::schematic::{
    ChildSheet, Point as SheetPoint, SchematicSheet, SelectedItem, SelectedKind, Wire,
};
use uuid::Uuid;

use super::*;
use crate::app::{Message, Signex};
use crate::extension::{Extension, ExtensionHost, ExtensionId, ExtensionMsg};
use crate::task_driver::TaskDriver;

const NAME: &str = "revealer";
const SHEET_A: u128 = 0x0003_896a;
const SHEET_B: u128 = 0x0003_896b;
const BOARD: u128 = 0x0003_896c;
const WIRE: u128 = 0x0003_8961;
const TRACK_1: u128 = 0x0003_8962;
const TRACK_2: u128 = 0x0003_8963;
const GONE: u128 = 0x0003_8969;
const CHILD: u128 = 0x0003_8964;

/// An extension that records every reveal reply it hears.
struct Revealer {
    heard: Arc<Mutex<Vec<ObjectsRevealed>>>,
}

impl Extension for Revealer {
    fn name(&self) -> &str {
        NAME
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if let Some(reply) = message.payload::<ObjectsRevealed>() {
            self.heard.lock().expect("the replies").push(reply.clone());
        }
        Task::none()
    }
}

fn owner() -> ExtensionId {
    ExtensionId::new(NAME).expect("a valid name")
}

fn doc(id: u128) -> DocumentId {
    DocumentId::from_uuid(Uuid::from_u128(id)).expect("a document id")
}

fn sheet_path(name: &str) -> PathBuf {
    PathBuf::from(format!("/w/reveal/{name}.snxsch"))
}

fn board_path() -> PathBuf {
    PathBuf::from("/w/reveal/board.snxpcb")
}

fn wire() -> Wire {
    Wire {
        color: None,
        uuid: Uuid::from_u128(WIRE),
        start: SheetPoint::new(10.0, 10.0),
        end: SheetPoint::new(30.0, 10.0),
        stroke_width: 0.0,
        unknown_columns: Default::default(),
        locked: false,
    }
}

/// A sheet symbol: a kind with an outline but no single anchor point.
fn child_sheet() -> ChildSheet {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(CHILD), "name": "child", "filename": "child.snxsch",
        "position": {"x": 40.0, "y": 40.0}, "size": [20.0, 10.0]
    }))
    .expect("a child sheet")
}

fn track(id: u128, from: (f64, f64), to: (f64, f64)) -> Segment {
    Segment {
        locked: false,
        attributes: Default::default(),
        uuid: Uuid::from_u128(id),
        start: BoardPoint::new(from.0, from.1),
        end: BoardPoint::new(to.0, to.1),
        width: 0.2,
        layer: "TopCopper".into(),
        net: 0,
        unknown_columns: Default::default(),
    }
}

fn board() -> PcbBoard {
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        uuid: Uuid::from_u128(BOARD),
        version: 1,
        generator: String::new(),
        thickness: 1.6,
        outline: Vec::new(),
        layers: Vec::new(),
        setup: None,
        nets: Vec::new(),
        footprints: Vec::new(),
        segments: vec![
            track(TRACK_1, (0.0, 0.0), (10.0, 0.0)),
            track(TRACK_2, (20.0, 5.0), (30.0, 5.0)),
        ],
        vias: Vec::new(),
        zones: Vec::new(),
        graphics: Vec::new(),
        texts: Vec::new(),
        free: Default::default(),
        unknown: Default::default(),
    }
}

/// The revealer installed, the board and sheet A open, and sheet B (no
/// objects) open last, so it is the one in view.
fn app() -> (Signex, Arc<Mutex<Vec<ObjectsRevealed>>>) {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let revealer: Box<dyn Extension> = Box::new(Revealer {
        heard: Arc::clone(&heard),
    });
    let host = ExtensionHost::install(vec![revealer]).expect("the revealer installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.open_pcb_tab(board_path(), "board".into(), board());
    let a = SchematicSheet {
        uuid: Uuid::from_u128(SHEET_A),
        wires: vec![wire()],
        child_sheets: vec![child_sheet()],
        ..Default::default()
    };
    app.open_schematic_tab(sheet_path("a"), "a".into(), a);
    let b = SchematicSheet {
        uuid: Uuid::from_u128(SHEET_B),
        ..Default::default()
    };
    app.open_schematic_tab(sheet_path("b"), "b".into(), b);
    assert_eq!(app.active_tab_path(), Some(sheet_path("b")), "b is in view");
    (app, heard)
}

/// Send a reveal of `objects` on `document` and return the one reply.
fn reveal_on(
    app: &mut Signex,
    heard: &Arc<Mutex<Vec<ObjectsRevealed>>>,
    document: DocumentId,
    objects: &[u128],
) -> Result<(), RevealRefused> {
    let ids: Vec<Uuid> = objects.iter().copied().map(Uuid::from_u128).collect();
    let ask = reveal_objects(&owner(), document, ids.clone());
    TaskDriver::new()
        .send(app, ask)
        .expect("the reveal settles");
    let heard = heard.lock().expect("the replies");
    assert_eq!(heard.len(), 1, "one reply: {heard:?}");
    assert_eq!(heard[0].document, document);
    assert_eq!(
        heard[0].objects, ids,
        "the reply names the request's objects"
    );
    heard[0].result.clone()
}

fn sheet_fit(app: &Signex) -> Option<Rectangle> {
    app.interaction_state.canvas.pending_fit.get()
}

fn board_fit(app: &Signex) -> Option<Rectangle> {
    app.interaction_state.pcb_canvas.pending_fit.get()
}

#[test]
fn a_sheet_object_is_revealed_on_its_sheet_with_the_jump_to_framing() {
    let (mut app, heard) = app();

    let result = reveal_on(&mut app, &heard, doc(SHEET_A), &[WIRE]);

    assert_eq!(result, Ok(()));
    assert_eq!(app.active_tab_path(), Some(sheet_path("a")), "a is focused");
    // Jump to centres a 16 mm square on the object's anchor, the wire's
    // midpoint (20, 10).
    let jump_to = Rectangle {
        x: 12.0,
        y: 2.0,
        width: 16.0,
        height: 16.0,
    };
    assert_eq!(sheet_fit(&app), Some(jump_to));
    assert!(
        app.interaction_state.canvas.selected.is_empty(),
        "a reveal leaves the selection as it is"
    );
    app.focus_world_point(20.0, 10.0, None);
    assert_eq!(sheet_fit(&app), Some(jump_to), "what Jump to queues");
}

#[test]
fn board_items_are_revealed_with_every_item_in_view() {
    let (mut app, heard) = app();

    let result = reveal_on(&mut app, &heard, doc(BOARD), &[TRACK_1, TRACK_2]);

    assert_eq!(result, Ok(()));
    assert_eq!(
        app.active_tab_path(),
        Some(board_path()),
        "the board is focused"
    );
    let fit = board_fit(&app).expect("a fit is queued");
    for (x, y) in [(0.0, 0.0), (10.0, 0.0), (20.0, 5.0), (30.0, 5.0)] {
        assert!(
            fit.contains(iced::Point::new(x, y)),
            "({x}, {y}) is in view: {fit:?}"
        );
    }
    let board = app.document_state.pcb_board(&board_path()).expect("held");
    let boxes = [TRACK_1, TRACK_2].map(|id| {
        let r = pcb_geom::item_box(board, Uuid::from_u128(id)).expect("a box");
        [
            pcb_geom::nm_to_mm(r.min.x),
            pcb_geom::nm_to_mm(r.min.y),
            pcb_geom::nm_to_mm(r.max.x),
            pcb_geom::nm_to_mm(r.max.y),
        ]
    });
    let union = [
        boxes[0][0].min(boxes[1][0]),
        boxes[0][1].min(boxes[1][1]),
        boxes[0][2].max(boxes[1][2]),
        boxes[0][3].max(boxes[1][3]),
    ];
    assert_eq!(fit, crate::app::fit_rect(union), "framed as a fit frames");
}

#[test]
fn a_gone_object_is_reported_and_the_view_does_not_move() {
    for objects in [&[GONE][..], &[WIRE, GONE][..]] {
        let (mut app, heard) = app();
        let fit_before = sheet_fit(&app);

        let result = reveal_on(&mut app, &heard, doc(SHEET_A), objects);

        assert_eq!(
            result,
            Err(RevealRefused::Gone(vec![Uuid::from_u128(GONE)])),
            "{objects:x?}: only the gone id is named"
        );
        assert_eq!(app.active_tab_path(), Some(sheet_path("b")), "not focused");
        assert_eq!(sheet_fit(&app), fit_before, "{objects:x?}: no fit queued");
    }
}

#[test]
fn an_unknown_document_and_an_empty_list_are_refused() {
    let (mut app, heard) = app();
    let result = reveal_on(&mut app, &heard, doc(0x0003_896f), &[WIRE]);
    assert_eq!(result, Err(RevealRefused::UnknownDocument));

    let (mut app, heard) = self::app();
    let result = reveal_on(&mut app, &heard, doc(SHEET_A), &[]);
    assert_eq!(result, Err(RevealRefused::NoObjects));
    assert_eq!(app.active_tab_path(), Some(sheet_path("b")), "not focused");
}

#[test]
fn the_extent_names_every_missing_object_in_order() {
    let found = Uuid::from_u128(1);
    let (gone_a, gone_b) = (Uuid::from_u128(2), Uuid::from_u128(3));
    let box_of = |id: Uuid| (id == found).then_some([1.0, 2.0, 3.0, 4.0]);
    assert_eq!(extent(&[found], box_of), Ok([1.0, 2.0, 3.0, 4.0]));
    assert_eq!(
        extent(&[gone_b, found, gone_a], box_of),
        Err(RevealRefused::Gone(vec![gone_b, gone_a]))
    );
    let two = |id: Uuid| {
        Some(if id == found {
            [0.0, 0.0, 1.0, 1.0]
        } else {
            [5.0, -2.0, 6.0, 3.0]
        })
    };
    assert_eq!(extent(&[found, gone_a], two), Ok([0.0, -2.0, 6.0, 3.0]));
}

/// The outline the selection draws around a sheet object, in mm.
fn outline(app: &Signex, item: SelectedItem) -> [f64; 4] {
    let engine = app
        .document_state
        .engines
        .get(&sheet_path("a"))
        .expect("held");
    let boxes = crate::schematic_runtime::selection::selection_boxes(
        engine.document(),
        &[item],
        &crate::schematic_runtime::Designators::new(),
        crate::schematic_runtime::WireWidths::default(),
    );
    let b = boxes[0].expect("an outline");
    [b.min_x, b.min_y, b.max_x, b.max_y]
}

#[test]
fn a_sheet_object_with_no_anchor_point_is_revealed_by_its_outline() {
    let (mut app, heard) = app();

    let result = reveal_on(&mut app, &heard, doc(SHEET_A), &[CHILD]);

    assert_eq!(result, Ok(()), "a sheet symbol on the sheet is not gone");
    assert_eq!(app.active_tab_path(), Some(sheet_path("a")), "a is focused");
    let child = SelectedItem::new(Uuid::from_u128(CHILD), SelectedKind::ChildSheet);
    assert_eq!(
        sheet_fit(&app),
        Some(crate::app::fit_rect(outline(&app, child))),
        "framed on its outline"
    );
}

#[test]
fn several_sheet_objects_are_framed_by_their_outlines() {
    let (mut app, heard) = app();

    let result = reveal_on(&mut app, &heard, doc(SHEET_A), &[WIRE, CHILD]);

    assert_eq!(result, Ok(()));
    let fit = sheet_fit(&app).expect("a fit is queued");
    for (x, y) in [(10.0, 10.0), (30.0, 10.0), (40.0, 40.0), (60.0, 50.0)] {
        assert!(
            fit.contains(iced::Point::new(x, y)),
            "({x}, {y}) is in view: {fit:?}"
        );
    }
    let wire = outline(
        &app,
        SelectedItem::new(Uuid::from_u128(WIRE), SelectedKind::Wire),
    );
    let child = outline(
        &app,
        SelectedItem::new(Uuid::from_u128(CHILD), SelectedKind::ChildSheet),
    );
    let union = [
        wire[0].min(child[0]),
        wire[1].min(child[1]),
        wire[2].max(child[2]),
        wire[3].max(child[3]),
    ];
    assert_eq!(fit, crate::app::fit_rect(union), "framed on both outlines");
}

#[test]
fn a_board_parked_with_unsaved_edits_gets_its_tab_back_and_is_revealed() {
    let (mut app, heard) = app();
    let tabs = &app.document_state.tabs;
    let idx = (tabs.iter().position(|tab| tab.path == board_path())).expect("the board tab");
    app.document_state.mark_document_dirty(&board_path());
    let _ = app.close_background_tab_parking_dirty(idx);
    assert!(!app.has_tab_for(&board_path()), "the board is parked");

    let result = reveal_on(&mut app, &heard, doc(BOARD), &[TRACK_1]);

    assert_eq!(result, Ok(()));
    assert_eq!(
        app.active_tab_path(),
        Some(board_path()),
        "the parked board is back in front"
    );
    assert!(
        app.document_state.is_document_dirty(&board_path()),
        "its unsaved edits came back with it"
    );
    assert!(board_fit(&app).is_some(), "a fit is queued");
}
