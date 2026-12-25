//! The read-only document viewer (#3071): it draws a sheet and a board, it
//! highlights and frames objects by uuid, and input that would edit on an
//! editor canvas only moves the view, never the document.

use iced::widget::canvas::{Action, Program};
use iced::{Point, Rectangle, keyboard, mouse};
use signex_renderer::pcb::PcbSnapshot;
use signex_types::pcb::{LayerDef, PcbBoard, Segment};
use signex_types::schematic::{Point as SchPoint, SchematicSheet, Wire};
use signex_types::theme::{ThemeId, canvas_colors};
use uuid::Uuid;

use super::program::{DocumentViewer, FramedCache, ViewerInput, fit};
use super::{ViewedDocument, ViewerMsg, ViewerState, default_zoom, highlight_boxes, overlays};
use crate::canvas::WheelMode;
use crate::canvas_overlays::ScreenShape;
use crate::extension::points::{
    CanvasOverlay, MarkTone, OverlayPoint, OverlayShape, OverlayStroke,
};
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
fn a_small_drawing_on_a_sheet_is_fitted_to_the_drawing_not_the_paper() {
    let mut sheet = sheet();
    sheet.paper_size = "A4".to_string();
    let state = ViewerState::new();
    let (w, h) = sheet.paper_mm();
    let camera = viewer(ViewedDocument::Schematic(&sheet), &state).camera(BOX.size(), &[]);
    // The editor's Fit frames the same extent (`fit_to_content`).
    let content = sheet.content_bounds().expect("the wire is content");
    let editor_fit = [content.min_x, content.min_y, content.max_x, content.max_y];
    assert_eq!(camera, fit(editor_fit, BOX.size()));
    let paper = fit([0.0, 0.0, w, h], BOX.size());
    assert!(
        camera.scale > 2.0 * paper.scale,
        "the drawing fills the view: {} px/mm against the paper's {}",
        camera.scale,
        paper.scale
    );
}

#[test]
fn an_empty_sheet_is_fitted_on_its_paper() {
    let sheet = SchematicSheet::default();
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

/// A sheet holding only a junction at (60, 40) mm.
fn junction_sheet(id: Uuid) -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    sheet.junctions.push(signex_types::schematic::Junction {
        uuid: id,
        position: SchPoint::new(60.0, 40.0),
        ..Default::default()
    });
    sheet
}

/// The zoom of the fit of `sheet`'s drawn content in the test box, px per mm.
fn content_fit_scale(sheet: &SchematicSheet) -> f32 {
    let content = sheet.content_bounds().expect("the sheet has content");
    fit(
        [content.min_x, content.min_y, content.max_x, content.max_y],
        BOX.size(),
    )
    .scale
}

/// A change that is one junction with nothing on its net, on a big sheet, is
/// framed as the editor's zoom-to-selection frames it and shown at the default
/// zoom, no closer: the view shows at least the editor's smallest framed box,
/// centred on the junction.
#[test]
fn a_followed_junction_on_a_big_sheet_is_shown_at_the_default_zoom_centred_on_it() {
    let id = Uuid::from_u128(11);
    let mut sheet = junction_sheet(id);
    // A wire far from the junction and on another net: the document is
    // large, so the content fit's zoom is the limit the change is held to.
    sheet.wires.push(Wire {
        uuid: Uuid::from_u128(13),
        start: SchPoint::new(10.0, 200.0),
        end: SchPoint::new(390.0, 200.0),
        stroke_width: 0.25,
        unknown_columns: Default::default(),
        locked: false,
        color: None,
    });
    let document = ViewedDocument::Schematic(&sheet);
    let mut state = ViewerState::new();
    state.follow_selection([id]);
    let boxes = highlight_boxes(document, state.highlighted());
    assert_eq!(boxes.len(), 1, "the junction has a box");
    let camera = viewer(document, &state).camera(BOX.size(), &boxes);
    assert!(
        content_fit_scale(&sheet) < default_zoom(),
        "the sheet is big: its fit is further out than the default zoom"
    );
    assert!(
        (camera.scale - default_zoom()).abs() < 1e-3,
        "a small change on a big sheet is shown at the default zoom: {} against {}",
        camera.scale,
        default_zoom()
    );
    let least = crate::app::fit_rect(boxes[0]);
    let (seen_w, seen_h) = (BOX.width / camera.scale, BOX.height / camera.scale);
    assert!(
        seen_w >= least.width && seen_h >= least.height,
        "{seen_w} x {seen_h} mm shown, under the editor's {least:?}"
    );
    let at = camera.to_screen(60.0, 40.0);
    assert!((at.x - BOX.width / 2.0).abs() < 0.5 && (at.y - BOX.height / 2.0).abs() < 0.5);
}

/// A small supply sheet: U2 and C4 with a pin each on a 140 mm rail, and a
/// junction on the rail, near U2.
fn supply_sheet() -> (SchematicSheet, Uuid, Uuid, Uuid) {
    supply_sheet_to(160.0)
}

/// [`supply_sheet`] with C4 and the rail's far end at `end_x` mm.
fn supply_sheet_to(end_x: f64) -> (SchematicSheet, Uuid, Uuid, Uuid) {
    use signex_types::schematic::{
        Junction, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Symbol,
    };
    let (u2, c4, junction) = (
        Uuid::from_u128(21),
        Uuid::from_u128(22),
        Uuid::from_u128(23),
    );
    let mut sheet = SchematicSheet::default();
    sheet.lib_symbols.insert(
        "P".to_string(),
        LibSymbol {
            id: "P".to_string(),
            reference: String::new(),
            value: String::new(),
            footprint: String::new(),
            datasheet: String::new(),
            description: String::new(),
            keywords: String::new(),
            fp_filters: String::new(),
            in_bom: true,
            on_board: true,
            in_pos_files: true,
            duplicate_pin_numbers_are_jumpers: false,
            graphics: Vec::new(),
            pins: vec![LibPin {
                unit: 0,
                body_style: 1,
                pin: Pin {
                    direction: PinDirection::Passive,
                    shape_style: PinShapeStyle::Plain,
                    inside_mark: None,
                    position: SchPoint::new(0.0, 0.0),
                    rotation: 0.0,
                    length: 0.0,
                    name: String::new(),
                    number: "1".to_string(),
                    visible: true,
                    name_visible: true,
                    number_visible: true,
                },
            }],
            show_pin_numbers: true,
            show_pin_names: true,
            pin_name_offset: 0.0,
        },
    );
    for (uuid, reference, x) in [(u2, "U2", 20.0), (c4, "C4", end_x)] {
        sheet.symbols.push(Symbol {
            uuid,
            lib_id: "P".to_string(),
            reference: reference.to_string(),
            position: SchPoint::new(x, 40.0),
            ..Default::default()
        });
    }
    sheet.wires.push(Wire {
        uuid: Uuid::from_u128(24),
        start: SchPoint::new(20.0, 40.0),
        end: SchPoint::new(end_x, 40.0),
        stroke_width: 0.25,
        unknown_columns: Default::default(),
        locked: false,
        color: None,
    });
    sheet.junctions.push(Junction {
        uuid: junction,
        position: SchPoint::new(40.0, 40.0),
        ..Default::default()
    });
    (sheet, u2, c4, junction)
}

/// A followed junction on the rail is framed with the parts on that net: the
/// view holds U2's and C4's bodies, not only the junction.
#[test]
fn a_followed_junction_on_a_rail_is_framed_with_the_parts_on_the_rail() {
    let (sheet, u2, c4, junction) = supply_sheet();
    let document = ViewedDocument::Schematic(&sheet);
    let mut state = ViewerState::new();
    state.follow_selection([junction]);
    let boxes = highlight_boxes(document, state.highlighted());
    let camera = viewer(document, &state).camera(BOX.size(), &boxes);
    for part in [u2, c4] {
        let body = highlight_boxes(document, &[part]);
        assert_eq!(body.len(), 1, "the part has a body box");
        for (x, y) in [(body[0][0], body[0][1]), (body[0][2], body[0][3])] {
            let at = camera.to_screen(x, y);
            assert!(
                at.x >= 0.0 && at.x <= BOX.width && at.y >= 0.0 && at.y <= BOX.height,
                "the part's corner ({x}, {y}) mm is off the view: {at:?}"
            );
        }
    }
}

/// On a small drawing, whose own fit is closer than the default zoom, a
/// change that would be framed closer still is held to that fit.
#[test]
fn a_small_drawings_change_is_capped_at_its_content_fit() {
    let id = Uuid::from_u128(31);
    let mut sheet = junction_sheet(id);
    // A wire off the junction's net, so the drawing stays small: 80 x 40 mm.
    sheet.wires.push(Wire {
        uuid: Uuid::from_u128(32),
        start: SchPoint::new(30.0, 60.0),
        end: SchPoint::new(90.0, 60.0),
        stroke_width: 0.25,
        unknown_columns: Default::default(),
        locked: false,
        color: None,
    });
    let document = ViewedDocument::Schematic(&sheet);
    let mut state = ViewerState::new();
    state.follow_selection([id]);
    let boxes = highlight_boxes(document, state.highlighted());
    let camera = viewer(document, &state).camera(BOX.size(), &boxes);
    let most = content_fit_scale(&sheet);
    assert!(most > default_zoom(), "the drawing's fit is the closer one");
    let framed = crate::app::fit_rect(boxes[0]);
    assert!(
        fit(
            [
                f64::from(framed.x),
                f64::from(framed.y),
                f64::from(framed.x + framed.width),
                f64::from(framed.y + framed.height),
            ],
            BOX.size(),
        )
        .scale
            > most,
        "the change's own frame would be closer than the drawing's fit"
    );
    assert!(
        (camera.scale - most).abs() < 1e-3,
        "{} against the content fit's {most}",
        camera.scale
    );
}

/// On a big sheet, whose own fit is further out than the default zoom, a
/// small change is shown at exactly the default zoom with the parts on its
/// net in view.
#[test]
fn on_a_big_sheet_a_small_change_zooms_in_to_the_default_zoom_with_its_neighbours() {
    let (mut sheet, u2, c4, junction) = supply_sheet_to(60.0);
    // A wire far off the rail's net makes the sheet big.
    sheet.wires.push(Wire {
        uuid: Uuid::from_u128(33),
        start: SchPoint::new(10.0, 200.0),
        end: SchPoint::new(390.0, 200.0),
        stroke_width: 0.25,
        unknown_columns: Default::default(),
        locked: false,
        color: None,
    });
    let document = ViewedDocument::Schematic(&sheet);
    let mut state = ViewerState::new();
    state.follow_selection([junction]);
    let boxes = highlight_boxes(document, state.highlighted());
    let camera = viewer(document, &state).camera(BOX.size(), &boxes);
    assert!(
        content_fit_scale(&sheet) < default_zoom(),
        "the sheet is big"
    );
    assert!(
        (camera.scale - default_zoom()).abs() < 1e-3,
        "{} against the default {}",
        camera.scale,
        default_zoom()
    );
    for part in [u2, c4] {
        let body = highlight_boxes(document, &[part]);
        for (x, y) in [(body[0][0], body[0][1]), (body[0][2], body[0][3])] {
            let at = camera.to_screen(x, y);
            assert!(
                at.x >= 0.0 && at.x <= BOX.width && at.y >= 0.0 && at.y <= BOX.height,
                "the part's corner ({x}, {y}) mm is off the view: {at:?}"
            );
        }
    }
}

/// The cap only stops zooming in: a change wider than the default view is
/// still fitted whole, below the default zoom.
#[test]
fn a_followed_change_wider_than_the_default_view_is_fitted_whole() {
    let id = Uuid::from_u128(12);
    let mut sheet = SchematicSheet::default();
    sheet.wires.push(Wire {
        uuid: id,
        start: SchPoint::new(10.0, 100.0),
        end: SchPoint::new(390.0, 100.0),
        stroke_width: 0.25,
        unknown_columns: Default::default(),
        locked: false,
        color: None,
    });
    let document = ViewedDocument::Schematic(&sheet);
    let mut state = ViewerState::new();
    state.follow_selection([id]);
    let boxes = highlight_boxes(document, state.highlighted());
    let camera = viewer(document, &state).camera(BOX.size(), &boxes);
    assert!(camera.scale < default_zoom(), "{} px/mm", camera.scale);
    // The box framed is the one the editor's zoom-to-selection frames.
    let framed = crate::app::fit_rect(boxes[0]);
    let editor_box = [
        f64::from(framed.x),
        f64::from(framed.y),
        f64::from(framed.x + framed.width),
        f64::from(framed.y + framed.height),
    ];
    assert_eq!(camera, fit(editor_box, BOX.size()));
    for x in [10.0, 390.0] {
        let end = camera.to_screen(x, 100.0);
        assert!(
            end.x >= 0.0 && end.x <= BOX.width,
            "the wire's end at {x} mm is off the view: {end:?}"
        );
    }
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
    // The track is the whole board, so it is framed with its margin and is
    // not shown closer than the board's own fit; it is centred.
    let most = board_follow_cap(&board, &state, &boxes);
    assert!(camera.scale <= most, "{} px/mm past {most}", camera.scale);
    let at = camera.to_screen(10.0, 5.0);
    assert!((at.x - BOX.width / 2.0).abs() < 0.01 && (at.y - BOX.height / 2.0).abs() < 0.01);

    state.stop_following();
    assert!(!state.follows_selection());
    assert_eq!(state.highlighted(), [track_id()], "the highlight stays");
}

/// The zoom a followed change is held to on `board`, px per mm: the closer
/// of the viewer's own fit of the board and the default zoom.
fn board_follow_cap(board: &PcbBoard, state: &ViewerState, boxes: &[[f64; 4]]) -> f32 {
    let snapshot = PcbSnapshot::from_board(board);
    viewer(ViewedDocument::Board(board), state)
        .content_fit(BOX.size(), boxes, Some(&snapshot))
        .scale
        .max(default_zoom())
}

/// A followed track on a board with more elsewhere, whose own fit is further
/// out than the default zoom, is shown at exactly the default zoom.
#[test]
fn a_followed_board_change_is_capped_at_the_closer_of_the_default_zoom_and_the_boards_fit() {
    let mut board = board();
    board.segments.push(Segment {
        uuid: Uuid::from_u128(10),
        start: signex_types::pcb::Point::new(200.0, 200.0),
        end: signex_types::pcb::Point::new(220.0, 210.0),
        width: 0.5,
        layer: "TopCopper".to_owned(),
        net: 1,
        unknown_columns: Default::default(),
        attributes: Default::default(),
        locked: false,
    });
    let mut state = ViewerState::new();
    state.follow_selection([track_id()]);
    let document = ViewedDocument::Board(&board);
    let boxes = highlight_boxes(document, state.highlighted());
    let camera = viewer(document, &state).camera(BOX.size(), &boxes);
    let most = board_follow_cap(&board, &state, &boxes);
    assert_eq!(most, default_zoom(), "the board's fit is further out");
    assert!(
        (camera.scale - most).abs() < 1e-3,
        "{} against {most}",
        camera.scale
    );
}

/// The nets a followed change touches are walked once per change: a camera
/// built again for the same revision and ids reuses them, a new revision or
/// new ids work them out again.
#[test]
fn the_neighbours_of_a_followed_change_are_worked_out_once_per_change() {
    let (sheet, u2, _, junction) = supply_sheet();
    let document = ViewedDocument::Schematic(&sheet);
    let cache = FramedCache::default();
    let mut state = ViewerState::new();
    state.follow_selection([junction]);
    let boxes = highlight_boxes(document, state.highlighted());
    let camera = |viewer: &DocumentViewer<'_>, boxes: &[[f64; 4]]| {
        viewer.camera_cached(BOX.size(), boxes, &cache)
    };
    let first = viewer(document, &state);
    let kept = camera(&first, &boxes);
    assert_eq!(cache.computed.get(), 1, "worked out once");
    assert_eq!(camera(&first, &boxes), kept);
    assert_eq!(
        cache.computed.get(),
        1,
        "the same change is not worked out again"
    );

    let mut revised = viewer(document, &state);
    revised.revision += 1;
    camera(&revised, &boxes);
    assert_eq!(cache.computed.get(), 2, "a new revision works it out again");

    state.follow_selection([u2]);
    let boxes = highlight_boxes(document, state.highlighted());
    camera(&viewer(document, &state), &boxes);
    assert_eq!(cache.computed.get(), 3, "new ids work it out again");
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

/// The wire's box on the sheet, mm.
const WIRE_BOX: [f64; 4] = [50.0, 50.0, 80.0, 50.25];

fn centre(bounds: [f64; 4]) -> (f64, f64) {
    ((bounds[0] + bounds[2]) / 2.0, (bounds[1] + bounds[3]) / 2.0)
}

/// The editor opens a document at the zoom of its own camera.
#[test]
fn the_default_zoom_is_the_editors_own() {
    assert_eq!(default_zoom(), crate::canvas::Camera::default().scale);
    assert_eq!(
        default_zoom(),
        signex_types::schematic::SCHEMATIC_ZOOM_100_SCALE
    );
}

/// One small item in a large sheet: the view is at the default zoom,
/// centred on the item, not on the whole sheet.
#[test]
fn a_small_item_opens_at_the_default_zoom_centred_on_it() {
    let sheet = sheet();
    let document = ViewedDocument::Schematic(&sheet);
    let mut state = ViewerState::new();
    state.centre_on(WIRE_BOX, default_zoom());
    let camera = viewer(document, &state).camera(BOX.size(), &[]);
    assert_eq!(camera.scale, default_zoom());
    let (cx, cy) = centre(WIRE_BOX);
    let at = camera.to_screen(cx, cy);
    assert!((at.x - BOX.width / 2.0).abs() < 0.01 && (at.y - BOX.height / 2.0).abs() < 0.01);
    // Not the whole document (its drawn content): that is what the viewer
    // does without it.
    let content = sheet.content_bounds().expect("the wire is content");
    let whole = viewer(document, &ViewerState::new()).camera(BOX.size(), &[]);
    assert_eq!(
        whole,
        fit(
            [content.min_x, content.min_y, content.max_x, content.max_y],
            BOX.size()
        )
    );
    assert_ne!(camera.scale, whole.scale);
}

/// Bounds too large for the box are centred at the given zoom and cut off
/// on every side; the zoom is not changed to fit them.
#[test]
fn large_bounds_are_centred_at_the_given_zoom_and_cut_off() {
    let sheet = sheet();
    let document = ViewedDocument::Schematic(&sheet);
    let big = [0.0, 0.0, 1000.0, 800.0];
    let mut state = ViewerState::new();
    state.centre_on(big, default_zoom());
    let camera = viewer(document, &state).camera(BOX.size(), &[]);
    assert_eq!(camera.scale, default_zoom(), "the zoom is the caller's");
    let (cx, cy) = centre(big);
    let at = camera.to_screen(cx, cy);
    assert!((at.x - BOX.width / 2.0).abs() < 0.01 && (at.y - BOX.height / 2.0).abs() < 0.01);
    let top_left = camera.to_screen(big[0], big[1]);
    let bottom_right = camera.to_screen(big[2], big[3]);
    assert!(top_left.x < 0.0 && top_left.y < 0.0, "{top_left:?}");
    assert!(
        bottom_right.x > BOX.width && bottom_right.y > BOX.height,
        "{bottom_right:?}"
    );
    // A whole-bounds fit would have zoomed out below the given zoom.
    assert!(fit(big, BOX.size()).scale < default_zoom());
}

/// Whatever zoom the caller passes is the zoom drawn.
#[test]
fn the_zoom_drawn_is_the_one_passed() {
    let sheet = sheet();
    let document = ViewedDocument::Schematic(&sheet);
    for zoom in [0.5, default_zoom(), 2.0 * default_zoom()] {
        let mut state = ViewerState::new();
        state.centre_on(WIRE_BOX, zoom);
        assert_eq!(viewer(document, &state).camera(BOX.size(), &[]).scale, zoom);
    }
}

/// The view is the state's: a gesture works from it and Fit returns to it;
/// following a selection or stopping replaces it; a zoom that is not
/// positive changes nothing.
#[test]
fn the_centred_view_lasts_until_a_selection_or_the_whole_document_replaces_it() {
    let mut state = ViewerState::new();
    state.centre_on(WIRE_BOX, default_zoom());
    let framed = state.clone();
    let zoom = ViewerMsg(PreviewGesture::WheelScrolled {
        anchor: Point::new(10.0, 10.0),
        notches: 1.0,
    });
    state.update(zoom, 1.1);
    assert_ne!(state, framed);
    state.update(ViewerMsg(PreviewGesture::FitRequested), 1.1);
    assert_eq!(state, framed, "Fit returns to the framing");

    let mut following = framed.clone();
    following.follow_selection([wire_id()]);
    assert_ne!(following, framed);
    let mut stopped = framed.clone();
    stopped.stop_following();
    assert_eq!(stopped, ViewerState::new());

    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let mut ignored = ViewerState::new();
        ignored.centre_on(WIRE_BOX, bad);
        assert_eq!(ignored, ViewerState::new(), "{bad}");
    }
}

fn titled_sheet() -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".to_string(),
        title_block: std::collections::HashMap::from([(
            "title".to_string(),
            "Power supply".to_string(),
        )]),
        ..SchematicSheet::default()
    }
}

/// The sheet's backdrop painted on a bare wgpu frame, as the solid vertex
/// colours drawn and whether any text was emitted. No adapter needed.
fn backdrop_of(
    sheet: &SchematicSheet,
    colors: &signex_types::theme::CanvasColors,
) -> (Vec<[f32; 4]>, bool) {
    use iced::advanced::graphics::Mesh;

    use crate::canvas::grid_order_tests::MeshOnly;

    let size = iced::Size::new(1600.0, 1200.0);
    let (w, h) = sheet.paper_mm();
    let camera = fit([0.0, 0.0, w, h], size);
    let mut frame = iced::widget::canvas::Frame::<MeshOnly>::new(&MeshOnly, size);
    let style = super::SheetStyle::default();
    super::program::paint_sheet_backdrop(&mut frame, sheet, None, camera, colors, style);
    let iced_wgpu::Geometry::Live { sections } = frame.into_geometry() else {
        panic!("a fresh frame is live geometry");
    };
    let text = sections.iter().any(|s| !s.text.is_empty());
    let colors = sections
        .iter()
        .flat_map(|s| s.meshes.iter())
        .filter_map(|mesh| match mesh {
            Mesh::Solid { buffers, .. } => Some(buffers.vertices.iter()),
            Mesh::Gradient { .. } => None,
        })
        .flatten()
        .map(|v| v.color.components())
        .collect();
    (colors, text)
}

fn packed(c: signex_types::theme::Color) -> [f32; 4] {
    iced::advanced::graphics::color::pack(crate::styles::ti(c)).components()
}

#[test]
fn a_viewed_sheet_has_the_frame_zone_marks_and_title_block_of_the_editor() {
    use signex_output::template::FramePrimitive;

    let primitives = super::sheet_frame::sheet_frame(&titled_sheet(), None);
    let has_text = |wanted: &str| {
        primitives
            .iter()
            .any(|p| matches!(p, FramePrimitive::Text { text, .. } if text == wanted))
    };
    assert!(has_text("Power supply"), "the title block shows its title");
    for zone in ["1", "8", "A", "F"] {
        assert!(has_text(zone), "zone mark {zone}");
    }
    assert!(
        primitives
            .iter()
            .any(|p| !matches!(p, FramePrimitive::Text { .. })),
        "the border and the title block's cells are drawn"
    );
}

#[test]
fn a_viewed_sheet_paints_the_grid_over_its_paper() {
    let mut colors = canvas_colors(ThemeId::GraphiteLight);
    colors.paper = colors.background;
    let (grid, body) = (packed(colors.grid), packed(colors.body));
    let (line, paper) = (
        packed(colors.frame_line.expect("the theme sets the frame line")),
        packed(colors.paper),
    );
    assert_ne!(grid, body, "the test tells the grid from the frame");
    assert_ne!(grid, line, "the test tells the grid from the frame lines");
    assert_ne!(grid, paper, "the test tells the grid from the paper");
    let (drawn, _) = backdrop_of(&titled_sheet(), &colors);
    assert!(drawn.contains(&grid), "the grid dots are drawn");
    // Opaque paper hides whatever was drawn before it: the grid must follow
    // the backdrop and the paper in the recorded order.
    let first_grid = drawn.iter().position(|c| *c == grid);
    let last_paper = drawn.iter().rposition(|c| *c == paper);
    assert!(
        matches!((last_paper, first_grid), (Some(p), Some(g)) if p < g),
        "the grid is drawn over the paper, not under it: last paper vertex {last_paper:?}, first grid vertex {first_grid:?}"
    );
}

#[test]
fn a_viewed_sheet_paints_its_frame_lines_and_title_block_text() {
    let colors = canvas_colors(ThemeId::GraphiteLight);
    let line = packed(colors.frame_line.expect("the theme sets the frame line"));
    assert_ne!(
        line,
        packed(colors.body),
        "the test tells the ink from body"
    );
    assert_ne!(line, packed(colors.paper), "the test tells the ink apart");
    let (drawn, text) = backdrop_of(&titled_sheet(), &colors);
    assert!(drawn.contains(&line), "the frame lines draw in line_strong");
    assert!(text, "the title block and zone text are emitted");
}

#[test]
fn the_frame_lines_use_the_ink_the_editor_uses() {
    use crate::canvas::GraphiteCanvasInk;
    use signex_types::theme::theme_tokens;

    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        assert_eq!(
            super::program::frame_line_ink(&canvas_colors(id)),
            GraphiteCanvasInk::from_tokens(&theme_tokens(id)).line_strong,
            "{id:?}"
        );
    }
}

#[test]
fn a_viewed_sheet_with_a_path_shows_its_file_name_in_the_title_block() {
    use signex_output::template::FramePrimitive;

    let shows = |path: Option<&std::path::Path>| {
        super::sheet_frame::sheet_frame(&titled_sheet(), path)
            .iter()
            .any(|p| matches!(p, FramePrimitive::Text { text, .. } if text == "power.snxsch"))
    };
    assert!(shows(Some(std::path::Path::new("/work/power.snxsch"))));
    assert!(!shows(None), "no path, no file name");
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

/// Save As or a rename gives the same sheet a new path: the drawing is redrawn
/// and its title block names the new file.
#[test]
fn a_new_path_redraws_the_title_block_with_the_new_file_name() {
    use signex_output::template::FramePrimitive;
    use std::path::Path;

    let sheet = titled_sheet();
    let state = ViewerState::new();
    let (a, b) = (Path::new("/work/old.snxsch"), Path::new("/work/new.snxsch"));
    let at = |path| viewer(ViewedDocument::Schematic(&sheet).with_path(path), &state);
    assert_eq!(
        at(a).drawn_at(BOX.size()),
        at(a).drawn_at(BOX.size()),
        "kept"
    );
    assert_ne!(
        at(a).drawn_at(BOX.size()),
        at(b).drawn_at(BOX.size()),
        "a new path redraws"
    );
    let names = |path| {
        super::sheet_frame::sheet_frame(&sheet, Some(path))
            .iter()
            .any(|p| matches!(p, FramePrimitive::Text { text, .. } if text == "new.snxsch"))
    };
    assert!(names(b) && !names(a), "the second drawing names its file");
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

fn overlay(shape: OverlayShape, stroke: OverlayStroke) -> CanvasOverlay {
    CanvasOverlay::new(shape, stroke, MarkTone::Warning)
}

#[test]
fn set_overlay_draws_the_shapes_in_the_viewer() {
    let sheet = sheet();
    let document = ViewedDocument::Schematic(&sheet);
    let mut state = ViewerState::new();
    let before = viewer(document, &state).drawn_at(BOX.size());
    let camera = viewer(document, &state).camera(BOX.size(), &[]);
    let colors = canvas_colors(ThemeId::GraphiteLight);
    let placed = |state: &ViewerState| overlays::placed(document, state.overlay(), camera, &colors);
    assert!(placed(&state).is_empty(), "nothing is drawn before");

    state.set_overlay(vec![
        overlay(
            OverlayShape::Rect {
                min: OverlayPoint::new(50.0, 50.0),
                max: OverlayPoint::new(60.0, 55.0),
            },
            OverlayStroke::Dashed,
        ),
        overlay(
            OverlayShape::ObjectGhost {
                object: wire_id(),
                offset_mm: OverlayPoint::new(0.0, 10.0),
            },
            OverlayStroke::Solid,
        ),
        overlay(
            OverlayShape::ObjectGhost {
                object: Uuid::from_u128(404),
                offset_mm: OverlayPoint::new(0.0, 10.0),
            },
            OverlayStroke::Solid,
        ),
    ]);
    let drawn = placed(&state);
    let [rect, ghost] = drawn.as_slice() else {
        panic!("the box and the ghost of the held wire, got {drawn:?}");
    };
    let corner = camera.to_screen(50.0, 50.0);
    assert!(
        matches!(&rect.shape, ScreenShape::Rect { rect } if rect.position() == corner),
        "the box sits where the viewer's camera puts it: {rect:?}"
    );
    assert!(rect.dashed && !ghost.dashed);
    let ScreenShape::Rect { rect: ghost_box } = &ghost.shape else {
        panic!("a ghost is a box, got {ghost:?}");
    };
    assert!(
        ghost_box.y > camera.to_screen(50.0, 59.0).y,
        "the ghost is the wire moved 10 mm down: {ghost_box:?}"
    );
    assert_ne!(
        viewer(document, &state).drawn_at(BOX.size()),
        before,
        "new overlays redraw the drawing"
    );

    state.set_overlay(Vec::new());
    assert!(placed(&state).is_empty(), "an empty list clears them");
}
