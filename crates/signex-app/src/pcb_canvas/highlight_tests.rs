//! #3985: every edge of a selected pour is marked, its closing edge and the
//! edges that run straight across or down the screen included, however the
//! pour was selected.

use iced::Rectangle;
use pcb_geom::{ClickMode, ItemRef};
use signex_renderer::pcb::PcbSnapshot;
use signex_types::pcb::{PcbBoard, Point, Zone};
use uuid::Uuid;

use super::highlight::on_view;
use super::{PcbCanvas, PcbSelectionState};

const VIEWPORT: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 970.0,
    height: 540.0,
};

/// A board with one pour of four corners, its edges along the axes.
fn board_with_a_square_pour() -> PcbBoard {
    let outline = vec![
        Point::new(10.0, 10.0),
        Point::new(30.0, 10.0),
        Point::new(30.0, 25.0),
        Point::new(10.0, 25.0),
    ];
    PcbBoard {
        zones: vec![Zone {
            uuid: Uuid::from_u128(20),
            net: 0,
            net_name: String::new(),
            layer: "TopCopper".into(),
            outline,
            holes: Vec::new(),
            priority: 0,
            fill_type: "pour".into(),
            thermal_relief: false,
            thermal_gap: 0.0,
            thermal_width: 0.0,
            clearance: 0.0,
            min_thickness: 0.0,
            min_island_area: 0.0,
            neck_width: 0.0,
            remove_dead_islands: false,
            edge_clearance: None,
            shelved: false,
            unfilled: false,
            corners: Default::default(),
            corner_size: 0.0,
            fill_mode: Default::default(),
            hatch_width: 0.0,
            hatch_gap: 0.0,
            blanket: None,
            keepout_forbids: None,
            source_fill: None,
            locked: false,
            unknown: Default::default(),
        }],
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        uuid: Uuid::nil(),
        version: 1,
        generator: String::new(),
        thickness: 1.6,
        outline: Vec::new(),
        layers: Vec::new(),
        setup: None,
        nets: Vec::new(),
        footprints: Vec::new(),
        segments: Vec::new(),
        vias: Vec::new(),
        graphics: Vec::new(),
        texts: Vec::new(),
        free: Default::default(),
        unknown: Default::default(),
    }
}

fn fitted_canvas(board: &PcbBoard) -> PcbCanvas {
    let mut canvas = PcbCanvas::new();
    canvas.set_renderer_snapshot(Some(PcbSnapshot::from_board(board)));
    canvas.set_viewport(VIEWPORT);
    canvas.fit_to_board();
    let target = canvas.pending_fit.take().expect("the board has bounds");
    canvas.camera.borrow_mut().fit_rect(target, VIEWPORT);
    canvas
}

/// The selection marks of `state` that paint on the canvas view.
fn marks_on_view(state: &mut PcbSelectionState, board: &PcbBoard, canvas: &PcbCanvas) -> usize {
    let view = Rectangle::with_size(VIEWPORT.size());
    let camera = canvas.camera_ref();
    let highlight = state.highlight(board);
    highlight
        .selected
        .iter()
        .filter(|shape| on_view(shape, &camera, view))
        .count()
}

fn selected_pour(state: &PcbSelectionState) -> bool {
    matches!(
        state.selection().items().collect::<Vec<_>>()[..],
        [ItemRef::Zone { zone, .. }] if zone == Uuid::from_u128(20)
    )
}

#[test]
fn a_crossing_select_marks_every_edge_of_a_pour() {
    let board = board_with_a_square_pour();
    let canvas = fitted_canvas(&board);
    let mut state = PcbSelectionState::default();
    state.sync(None, 1);
    // Right to left: a crossing box that cuts the pour's right edge.
    let (from, to) = (Point::new(35.0, 15.0), Point::new(25.0, 20.0));
    assert!(state.box_select(&board, from, to, ClickMode::Replace, 0.0));
    assert!(selected_pour(&state));
    assert_eq!(marks_on_view(&mut state, &board, &canvas), 4, "four edges");
}

#[test]
fn a_window_select_marks_every_edge_of_a_pour() {
    let board = board_with_a_square_pour();
    let canvas = fitted_canvas(&board);
    let mut state = PcbSelectionState::default();
    state.sync(None, 1);
    let (from, to) = (Point::new(5.0, 5.0), Point::new(35.0, 30.0));
    assert!(state.box_select(&board, from, to, ClickMode::Replace, 0.0));
    assert!(selected_pour(&state));
    assert_eq!(marks_on_view(&mut state, &board, &canvas), 4, "four edges");
}

#[test]
fn a_click_select_marks_every_edge_of_a_pour() {
    let board = board_with_a_square_pour();
    let canvas = fitted_canvas(&board);
    let mut state = PcbSelectionState::default();
    state.sync(None, 1);
    assert!(state.click(&board, Point::new(20.0, 18.0), 0.1, ClickMode::Replace));
    assert!(selected_pour(&state));
    assert_eq!(marks_on_view(&mut state, &board, &canvas), 4, "four edges");
}
