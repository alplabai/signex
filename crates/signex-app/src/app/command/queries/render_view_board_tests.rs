//! #3513: `render_view` draws a board's silkscreen, board drawings and edge
//! stroke, leaves its cutouts and mounting holes open, and draws the board
//! from the document alone, whatever the window shows of it.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_renderer::pcb::{BoardObject, PcbLayerView};
use signex_types::pcb::{BoardGraphic, PcbBoard, Point, Zone};
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
use signex_types::pcb_sketch::{BoardSketch, PcbCutout, PcbHole};
use uuid::Uuid;

use super::render_view_tests::{answer, document, image_of};
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::pcb_query::BoardNetHighlight;

/// Side of the rendered image, px; the region is 12 mm square round the
/// origin, so 25 px per mm and the origin at the centre.
pub(super) const SIDE: u32 = 300;
pub(super) const HALF_MM: f64 = 6.0;
const PX_PER_MM: f64 = SIDE as f64 / (2.0 * HALF_MM);

/// The pixel at board point `(x, y)`, mm.
fn at(image: &image::RgbaImage, x: f64, y: f64) -> [u8; 4] {
    let px = |v: f64| ((v + HALF_MM) * PX_PER_MM) as u32;
    image.get_pixel(px(x), px(y)).0
}

fn near(a: [u8; 4], b: [u8; 4]) -> bool {
    (0..3).all(|i| a[i].abs_diff(b[i]) <= 3)
}

/// The colour the board canvas leaves where there is no board.
fn ground() -> [u8; 4] {
    let c = crate::styles::board_canvas_colors().background;
    [c.r, c.g, c.b, c.a]
}

pub(super) fn silk_line() -> BoardGraphic {
    serde_json::from_value(json!({
        "uuid": Uuid::now_v7(),
        "graphic_type": "line",
        "layer": "TopSilkscreen",
        "width": 0.5,
        "start": { "x": -4.0, "y": -3.0 },
        "end": { "x": 4.0, "y": -3.0 },
    }))
    .expect("a silkscreen line")
}

/// A board 100 mm square round the origin, a silkscreen line along
/// y = -3 mm, a cutout round (0, 2.5) and a 1.6 mm mounting hole at (-4, 3).
fn board() -> PcbBoard {
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.outline = [(-50.0, -50.0), (50.0, -50.0), (50.0, 50.0), (-50.0, 50.0)]
        .map(|(x, y)| Point::new(x, y))
        .to_vec();
    let cutout: PcbCutout = serde_json::from_value(json!({
        "uuid": Uuid::now_v7(),
        "boundary": [
            { "x": -2.0, "y": 1.0 }, { "x": 2.0, "y": 1.0 },
            { "x": 2.0, "y": 4.0 }, { "x": -2.0, "y": 4.0 },
        ],
    }))
    .expect("a cutout");
    let hole: PcbHole = serde_json::from_value(json!({
        "uuid": Uuid::now_v7(),
        "position": { "x": -4.0, "y": 3.0 },
        "drill": 1.6,
    }))
    .expect("a hole");
    board.sketch = Some(BoardSketch {
        cutouts: vec![cutout],
        holes: vec![hole],
        ..BoardSketch::default()
    });
    board.graphics.push(silk_line());
    board
}

/// An app with `board` open as `board.snxpcb`.
pub(super) fn board_app(dir: &tempfile::TempDir, board: PcbBoard) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    (app, path)
}

/// The `region` operand of the 12 mm square round the model's zero, written
/// in the board's edit frame (from its origin, Y up), as `render_view` takes
/// a board's region (#4103).
pub(super) fn square_round_zero(app: &Signex, path: &Path) -> String {
    let origin = (app.document_state.pcb_board(path))
        .expect("the board is open")
        .options
        .origin;
    let a = origin.to_user(Point::new(-HALF_MM, -HALF_MM));
    let b = origin.to_user(Point::new(HALF_MM, HALF_MM));
    format!("region={},{},{},{}", a.x, a.y, b.x, b.y)
}

fn render(app: &mut Signex, path: &Path) -> image::RgbaImage {
    let region = square_round_zero(app, path);
    let size = SIDE.to_string();
    let rendered = answer(
        app,
        &[
            &document(path),
            &region,
            &format!("width={size}"),
            &format!("height={size}"),
        ],
    );
    image_of(&rendered)
}

#[test]
fn a_board_render_draws_the_silkscreen_and_leaves_cutouts_and_holes_open() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir, board());
    let image = render(&mut app, &path);
    let board_area = at(&image, 4.0, 4.0);
    assert!(!near(board_area, ground()), "the board area is drawn");
    let silk = at(&image, 0.0, -3.0);
    assert!(
        !near(silk, board_area),
        "ink on the silkscreen line: {silk:?}"
    );
    assert!(
        !near(silk, ground()),
        "the silkscreen is not a hole: {silk:?}"
    );
    let cutout = at(&image, 0.0, 2.5);
    assert!(near(cutout, ground()), "the cutout is open: {cutout:?}");
    let hole = at(&image, -4.0, 3.0);
    assert!(near(hole, ground()), "the mounting hole is open: {hole:?}");
}

/// A board with no outline and only a silkscreen drawing renders, as it
/// did before the render moved to the window's scene.
#[test]
fn a_board_with_only_silkscreen_renders() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.outline.clear();
    board.sketch = None;
    board.graphics.push(silk_line());
    let (mut app, path) = board_app(&dir, board);
    let rendered = answer(&mut app, &[&document(&path)]);
    // A board's `region` and `bounds` are in its edit frame, and say so
    // (#4103, `docs/CLI.md`, "Board coordinates").
    assert_eq!(rendered["frame"], "edit", "{}", rendered["region"]);
    let image = image_of(&rendered);
    let ground = *image.get_pixel(0, 0);
    assert!(
        image.pixels().any(|p| *p != ground),
        "the silkscreen is drawn"
    );
}

/// #4103: a board's `region` is taken and `region` and `bounds` are
/// answered in the edit frame, from the board origin with Y up, as every
/// other board answer; the square drawn is the stored one it stands for.
#[test]
fn a_board_render_takes_and_answers_its_region_in_the_edit_frame() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = board();
    board.options.origin = signex_types::pcb_origin::BoardOrigin::new(Point::new(20.0, 30.0));
    let (mut app, path) = board_app(&dir, board);
    // The stored square (-6, -6)-(6, 6) is (-26, 24)-(-14, 36) from the
    // origin (20, 30) with Y up.
    assert_eq!(
        square_round_zero(&app, &path),
        "region=-26,36,-14,24",
        "the helper writes the edit frame"
    );
    let size = SIDE.to_string();
    let rendered = answer(
        &mut app,
        &[
            &document(&path),
            "region=-26,24,-14,36",
            &format!("width={size}"),
            &format!("height={size}"),
        ],
    );
    assert_eq!(rendered["frame"], "edit", "{rendered}");
    let rect = json!({"min": [-26.0, 24.0], "max": [-14.0, 36.0]});
    assert_eq!(rendered["region"], rect, "{}", rendered["region"]);
    assert_eq!(rendered["bounds"], rect, "a square image shows the square");
    // The stored square is what is drawn: the silkscreen line at stored
    // y = -3 mm is inked.
    let image = image_of(&rendered);
    let silk = at(&image, 0.0, -3.0);
    assert!(!near(silk, at(&image, 4.0, 4.0)), "silk drawn: {silk:?}");
}

/// ADR-0006: a query reads the document, not another driver's view. A
/// hidden layer, a net in focus and Show only unrouted change nothing.
#[test]
fn a_board_render_ignores_the_windows_layer_view_and_net_focus() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = board();
    let pour: Zone = serde_json::from_value(json!({
        "uuid": Uuid::now_v7(),
        "net": 1,
        "layer": "TopCopper",
        "fill_type": "pour",
        "clearance": 0.3,
        "outline": [
            { "x": 3.0, "y": -6.0 }, { "x": 6.0, "y": -6.0 },
            { "x": 6.0, "y": 6.0 }, { "x": 3.0, "y": 6.0 },
        ],
    }))
    .expect("a pour");
    board.zones.push(pour);
    let (mut app, path) = board_app(&dir, board);
    let plain = render(&mut app, &path);
    assert!(
        !near(at(&plain, 0.0, -3.0), at(&plain, -1.0, -1.0)),
        "silk drawn"
    );

    let mut view = PcbLayerView::default();
    view.toggle_visibility(PcbLayer::Technical(TechnicalLayer::SilkscreenTop));
    view.toggle_visibility(PcbLayer::Copper(CopperLayer::Top));
    view.set_only_unrouted(true);
    app.ui_state.pcb_layer_views.insert(path.clone(), view);
    app.interaction_state.pcb_query.net_highlight = Some(BoardNetHighlight {
        path: path.clone(),
        net: 2,
        name: "2".into(),
    });
    let viewed = render(&mut app, &path);
    assert!(plain == viewed, "the window's view changed the render");
}

/// The view's own paint (a transparency set in the window) and a board
/// seen from below change nothing either: the default view is pinned
/// beyond what is shown.
#[test]
fn a_board_render_ignores_the_windows_paint_and_a_flipped_view() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = board();
    let pour: Zone = serde_json::from_value(json!({
        "uuid": Uuid::now_v7(),
        "net": 1,
        "layer": "TopCopper",
        "fill_type": "pour",
        "clearance": 0.3,
        "outline": [
            { "x": 3.0, "y": -6.0 }, { "x": 6.0, "y": -6.0 },
            { "x": 6.0, "y": 6.0 }, { "x": 3.0, "y": 6.0 },
        ],
    }))
    .expect("a pour");
    board.zones.push(pour);
    let (mut app, path) = board_app(&dir, board);
    let plain = render(&mut app, &path);

    let mut view = PcbLayerView::default();
    view.set_object_transparency(BoardObject::Polygons, 60);
    view.toggle_flipped();
    app.ui_state.pcb_layer_views.insert(path.clone(), view);
    let viewed = render(&mut app, &path);
    assert!(
        plain == viewed,
        "the window's paint or flip changed the render"
    );
}
