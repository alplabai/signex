//! The read-only document viewer (#3071): it draws a sheet and a board, it
//! highlights and frames objects by uuid, and input that would edit on an
//! editor canvas only moves the view, never the document.

use iced::widget::canvas::{Action, Program};
use iced::{Point, Rectangle, keyboard, mouse};
use signex_types::pcb::{LayerDef, PcbBoard, Segment};
use signex_types::schematic::{Point as SchPoint, SchematicSheet, Wire};
use signex_types::theme::{ThemeId, canvas_colors};
use uuid::Uuid;

use super::program::{DocumentViewer, ViewerInput, fit};
use super::{ViewedDocument, ViewerMsg, ViewerState, highlight_boxes};
use crate::canvas::WheelMode;
use crate::preview_gesture::PreviewGesture;

const BOX: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 400.0,
    height: 300.0,
};

fn wire_id() -> Uuid {
    Uuid::from_u128(7)
}

fn track_id() -> Uuid {
    Uuid::from_u128(9)
}

fn sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    sheet.wires.push(Wire {
        uuid: wire_id(),
        start: SchPoint::new(50.0, 50.0),
        end: SchPoint::new(80.0, 50.0),
        stroke_width: 0.25,
        unknown_columns: Default::default(),
        locked: false,
        color: None,
    });
    sheet
}

fn board() -> PcbBoard {
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        unknown: Default::default(),
        uuid: Uuid::from_u128(1),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: vec![],
        layers: vec![LayerDef {
            id: 0,
            name: "TopCopper".to_owned(),
            layer_type: "signal".to_owned(),
            display_name: String::new(),
        }],
        setup: None,
        nets: vec![],
        footprints: vec![],
        segments: vec![Segment {
            uuid: track_id(),
            start: signex_types::pcb::Point::new(0.0, 0.0),
            end: signex_types::pcb::Point::new(20.0, 10.0),
            width: 0.5,
            layer: "TopCopper".to_owned(),
            net: 1,
            unknown_columns: Default::default(),
            attributes: Default::default(),
            locked: false,
        }],
        vias: vec![],
        zones: vec![],
        graphics: vec![],
        texts: vec![],
        free: Default::default(),
    }
}

fn viewer<'a>(document: ViewedDocument<'a>, state: &'a ViewerState) -> DocumentViewer<'a> {
    DocumentViewer {
        document,
        state,
        colors: canvas_colors(ThemeId::GraphiteLight),
        wheel_mode: WheelMode::Zoom,
        revision: 0,
    }
}

fn scene_size(document: ViewedDocument<'_>) -> usize {
    let state = ViewerState::new();
    let viewer = viewer(document, &state);
    let camera = viewer.camera(BOX.size(), &[]);
    let scene = viewer.scene(camera, BOX.size()).expect("a scene");
    scene.lines.len() + scene.polygons.len() + scene.circles.len()
}

#[test]
fn it_draws_a_sheet_and_a_board() {
    assert!(scene_size(ViewedDocument::Schematic(&sheet())) > 0);
    assert!(scene_size(ViewedDocument::Board(&board())) > 0);
}

#[test]
fn a_sheet_is_fitted_on_its_paper() {
    let sheet = sheet();
    let state = ViewerState::new();
    let (w, h) = sheet.paper_mm();
    let camera = viewer(ViewedDocument::Schematic(&sheet), &state).camera(BOX.size(), &[]);
    assert_eq!(camera, fit([0.0, 0.0, w, h], BOX.size()));
}

#[test]
fn objects_are_highlighted_by_their_uuid() {
    let sheet = sheet();
    let board = board();
    let on_sheet = highlight_boxes(ViewedDocument::Schematic(&sheet), &[wire_id()]);
    assert_eq!(on_sheet.len(), 1);
    let [x0, _, x1, _] = on_sheet[0];
    assert!(
        x0 <= 50.0 && x1 >= 80.0,
        "the box covers the wire: {on_sheet:?}"
    );

    let on_board = highlight_boxes(ViewedDocument::Board(&board), &[track_id()]);
    assert_eq!(on_board, [[0.0, 0.0, 20.0, 10.0]]);

    let unknown = Uuid::from_u128(404);
    assert!(highlight_boxes(ViewedDocument::Board(&board), &[unknown]).is_empty());
    assert!(highlight_boxes(ViewedDocument::Schematic(&sheet), &[unknown]).is_empty());
}

#[test]
fn following_a_selection_frames_it_and_stopping_frames_the_document() {
    let board = board();
    let mut state = ViewerState::new();
    state.follow_selection([track_id()]);
    assert_eq!(state.highlighted(), [track_id()]);
    let document = ViewedDocument::Board(&board);
    let boxes = highlight_boxes(document, state.highlighted());
    let camera = viewer(document, &state).camera(BOX.size(), &boxes);
    assert_eq!(camera, fit([0.0, 0.0, 20.0, 10.0], BOX.size()));

    state.stop_following();
    assert!(!state.follows_selection());
    assert_eq!(state.highlighted(), [track_id()], "the highlight stays");
}

#[test]
fn a_zoom_and_a_fit_change_only_the_view() {
    let mut state = ViewerState::new();
    let zoom = ViewerMsg(PreviewGesture::WheelScrolled {
        anchor: Point::new(10.0, 10.0),
        notches: 1.0,
    });
    state.update(zoom, 1.1);
    assert_ne!(state, ViewerState::new());
    state.update(ViewerMsg(PreviewGesture::FitRequested), 1.1);
    assert_eq!(state, ViewerState::new());
}

fn published(action: Option<Action<ViewerMsg>>) -> Option<ViewerMsg> {
    action?.into_inner().0
}

#[test]
fn input_that_would_edit_is_ignored() {
    let sheet = sheet();
    let before = serde_json::to_string(&sheet).expect("serialises");
    let state = ViewerState::new();
    let viewer = viewer(ViewedDocument::Schematic(&sheet), &state);
    let mut input = ViewerInput::default();
    let over = mouse::Cursor::Available(Point::new(100.0, 100.0));
    let key = |named| {
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(named),
            modified_key: keyboard::Key::Named(named),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        })
    };
    for event in [
        key(keyboard::key::Named::Delete),
        key(keyboard::key::Named::Backspace),
        key(keyboard::key::Named::Enter),
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
    ] {
        assert_eq!(
            published(viewer.update(&mut input, &event, BOX, over)),
            None
        );
    }
    // A press and a drag pan the view; nothing else is published.
    let press = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    assert_eq!(
        published(viewer.update(&mut input, &press, BOX, over)),
        None
    );
    let moved = iced::Event::Mouse(mouse::Event::CursorMoved {
        position: Point::new(120.0, 110.0),
    });
    let dragged = mouse::Cursor::Available(Point::new(120.0, 110.0));
    assert!(matches!(
        published(viewer.update(&mut input, &moved, BOX, dragged)),
        Some(ViewerMsg(PreviewGesture::Dragged(_)))
    ));
    let after = serde_json::to_string(&sheet).expect("serialises");
    assert_eq!(after, before, "the document is unchanged");
}

#[test]
fn the_widget_builds_for_both_kinds() {
    let sheet = sheet();
    let board = board();
    let state = ViewerState::new();
    let colors = canvas_colors(ThemeId::GraphiteLight);
    let _ = super::view(
        ViewedDocument::Schematic(&sheet),
        0,
        &state,
        colors,
        WheelMode::Zoom,
    );
    let _ = super::view(
        ViewedDocument::Board(&board),
        0,
        &state,
        colors,
        WheelMode::Zoom,
    );
}

/// The drawing is kept while nothing it shows changes, and redrawn when the
/// view, the highlight, the following or the revision does. The key reads no
/// extent or snapshot, so a kept drawing costs no board snapshot.
#[test]
fn the_drawing_is_redrawn_only_when_what_it_shows_changes() {
    let board = board();
    let document = ViewedDocument::Board(&board);
    let size = BOX.size();
    let mut state = ViewerState::new();
    let key = viewer(document, &state).drawn_at(size);
    assert_eq!(viewer(document, &state).drawn_at(size), key, "kept");

    state.update(
        ViewerMsg(PreviewGesture::WheelScrolled {
            anchor: Point::new(10.0, 10.0),
            notches: 1.0,
        }),
        1.1,
    );
    let zoomed = viewer(document, &state).drawn_at(size);
    assert_ne!(zoomed, key, "a zoom redraws");

    state.highlight([track_id()]);
    let highlighted = viewer(document, &state).drawn_at(size);
    assert_ne!(highlighted, zoomed, "a highlight redraws");

    state.follow_selection([track_id()]);
    assert_ne!(
        viewer(document, &state).drawn_at(size),
        highlighted,
        "following redraws"
    );

    let mut revised = viewer(document, &state);
    let before = revised.drawn_at(size);
    revised.revision += 1;
    assert_ne!(revised.drawn_at(size), before, "a new revision redraws");

    let before = revised.drawn_at(size);
    revised.colors = canvas_colors(ThemeId::GraphiteDark);
    assert_ne!(revised.drawn_at(size), before, "a theme change redraws");
}
