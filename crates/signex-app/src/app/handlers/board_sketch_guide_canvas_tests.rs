//! #2727 (Caner, 2026-12-16) on the real canvas: a guide armed from the
//! Guides + takes the next left press ahead of the active tool, through
//! `canvas::Program::update`, at the press's snapped place; the + then
//! releases and the next press reaches the tool. A tool pick or a mode
//! switch drops the armed guide, as the board's Place on Board is dropped.
//! On a footprint and on a board sketch alike.

use std::path::Path;

use super::guide_tests::{board_sketch, footprint, guide, stored};
use super::tests::{footprint_sketching, near, pick_line_tool, sketch_edit, sketching_off_grid};
use crate::app::handlers::footprint_canvas_click::{self, PX_PER_MM};
use crate::app::{FootprintDocument, Signex};
use crate::library::editor::footprint::snap::snap_cursor;
use crate::library::messages::FootprintEditorMsg;
use crate::panels::FpGuideMsg;

/// A press off the grid on the footprint, near mid-canvas.
const FOOTPRINT_AT: (f64, f64) = (3.137, -2.071);
/// A press off the grid on the board sketch, inside the outline and clear
/// of its edges, in the canvas's view.
const BOARD_AT: (f64, f64) = (10.137, 7.071);

fn board_editor<'a>(app: &'a Signex, _: &Path) -> &'a FootprintDocument {
    board_sketch(app)
}

/// The view the canvas holds, so the snap's reach is the canvas's.
fn hold_view(doc: &mut FootprintDocument) {
    doc.gui.state.fit_pending = false;
    doc.gui.state.view_px_per_mm = PX_PER_MM;
}

/// A footprint tab in sketch mode under the Line tool.
fn footprint_under_line() -> (Signex, std::path::PathBuf) {
    let (mut app, path) = footprint_sketching();
    pick_line_tool(&mut app, &path);
    let doc = app.document_state.footprint_editors.get_mut(&path);
    hold_view(doc.expect("the footprint editor"));
    (app, path)
}

/// A board sketch under the Line tool; the board tab's path.
fn board_under_line(app: &mut Signex) -> std::path::PathBuf {
    let path = app.active_tab_path().expect("the board tab");
    pick_line_tool(app, &path);
    let session = app.interaction_state.board_sketch.as_mut();
    hold_view(&mut session.expect("sketch mode is on").editor);
    path
}

fn click_footprint(app: &mut Signex, path: &Path, at: (f64, f64)) -> Vec<FootprintEditorMsg> {
    footprint_canvas_click::click_canvas(app, path, footprint, sketch_edit, at)
}

fn click_board(app: &mut Signex, path: &Path, at: (f64, f64)) -> Vec<FootprintEditorMsg> {
    footprint_canvas_click::click_canvas(app, path, board_editor, sketch_edit, at)
}

fn arm(app: &mut Signex, pick: FpGuideMsg) {
    guide(app, FpGuideMsg::MenuToggled);
    guide(app, pick);
}

/// Where the editor's snap puts a press at `at`: on an empty sketch with no
/// tool started, its grid, which steps from the board origin on a board.
fn snapped(doc: &FootprintDocument, at: (f64, f64)) -> (f64, f64) {
    let sketch = doc.primitive().sketch.as_ref();
    let content = &doc.draft.content;
    snap_cursor(at, sketch, &doc.gui.state, content, None).pos
}

/// The sketch's entity count; a Line's first click adds its Point.
fn entities(doc: &FootprintDocument) -> usize {
    let sketch = doc.primitive().sketch.as_ref();
    sketch.map_or(0, |s| s.entities.len())
}

/// The guide placements among the published messages, as points.
fn placed(published: &[FootprintEditorMsg]) -> Vec<(f64, f64)> {
    let placements = published.iter().filter_map(|msg| match msg {
        FootprintEditorMsg::GuidePlaced { x_mm, y_mm } => Some((*x_mm, *y_mm)),
        _ => None,
    });
    placements.collect()
}

/// Whether any published message is a sketch tool's click.
fn reached_a_tool(published: &[FootprintEditorMsg]) -> bool {
    published.iter().any(|msg| {
        matches!(
            msg,
            FootprintEditorMsg::SketchToolClick { .. }
                | FootprintEditorMsg::SketchToolClickInferred { .. }
                | FootprintEditorMsg::SketchPlacePointInferred { .. }
        )
    })
}

#[test]
fn under_line_an_armed_vertical_takes_the_click_at_the_snapped_x() {
    let (mut app, path) = footprint_under_line();
    let before = entities(footprint(&app, &path));
    let expected = snapped(footprint(&app, &path), FOOTPRINT_AT);
    assert!(
        !near(expected.0, FOOTPRINT_AT.0),
        "the press is off the grid"
    );
    arm(&mut app, FpGuideMsg::VerticalPicked);

    let published = click_footprint(&mut app, &path, FOOTPRINT_AT);

    let at = placed(&published);
    assert_eq!(at.len(), 1, "one placement: {published:?}");
    assert!(near(at[0].0, expected.0), "snapped x: {at:?} {expected:?}");
    assert!(near(at[0].1, expected.1), "snapped y: {at:?} {expected:?}");
    let doc = footprint(&app, &path);
    let guides = stored(doc);
    assert_eq!(guides.len(), 1, "{guides:?}");
    assert!(guides[0].0, "vertical: {guides:?}");
    assert!(near(guides[0].1, expected.0), "{guides:?}");
    assert!(!reached_a_tool(&published), "{published:?}");
    assert_eq!(entities(doc), before, "the Line started nothing");
    assert!(doc.gui.state.guide_add.is_idle(), "the + released");
}

#[test]
fn under_line_an_armed_horizontal_takes_the_click_at_the_snapped_y() {
    let (mut app, path) = footprint_under_line();
    let expected = snapped(footprint(&app, &path), FOOTPRINT_AT);
    assert!(
        !near(expected.1, FOOTPRINT_AT.1),
        "the press is off the grid"
    );
    arm(&mut app, FpGuideMsg::HorizontalPicked);

    let published = click_footprint(&mut app, &path, FOOTPRINT_AT);

    let guides = stored(footprint(&app, &path));
    assert_eq!(guides.len(), 1, "{guides:?}");
    assert!(!guides[0].0, "horizontal: {guides:?}");
    assert!(near(guides[0].1, expected.1), "{guides:?}");
    assert!(!reached_a_tool(&published), "{published:?}");
}

#[test]
fn after_the_placement_the_next_click_adds_no_guide() {
    let (mut app, path) = footprint_under_line();
    arm(&mut app, FpGuideMsg::VerticalPicked);
    click_footprint(&mut app, &path, FOOTPRINT_AT);

    let published = click_footprint(&mut app, &path, (5.137, 4.071));

    assert!(placed(&published).is_empty(), "{published:?}");
    assert_eq!(stored(footprint(&app, &path)).len(), 1);
    assert!(
        reached_a_tool(&published),
        "the Line takes it: {published:?}"
    );
}

/// On a board sketch the press takes the guide ahead of the Line too, on
/// the grid that steps from the board origin; the next press starts the
/// Line and adds no guide.
#[test]
fn a_board_sketch_guide_takes_the_click_ahead_of_the_line() {
    let (mut app, _tmp) = sketching_off_grid();
    let path = board_under_line(&mut app);
    let before = entities(board_sketch(&app));
    let expected = snapped(board_sketch(&app), BOARD_AT);
    assert!(!near(expected.1, BOARD_AT.1), "the press is off the grid");
    arm(&mut app, FpGuideMsg::HorizontalPicked);

    let published = click_board(&mut app, &path, BOARD_AT);

    let at = placed(&published);
    assert_eq!(at.len(), 1, "one placement: {published:?}");
    assert!(near(at[0].1, expected.1), "snapped y: {at:?} {expected:?}");
    let guides = stored(board_sketch(&app));
    assert_eq!(guides.len(), 1, "{guides:?}");
    assert!(!guides[0].0, "horizontal: {guides:?}");
    assert!(near(guides[0].1, expected.1), "{guides:?}");
    assert!(!reached_a_tool(&published), "{published:?}");
    assert_eq!(entities(board_sketch(&app)), before, "no Line yet");

    let published = click_board(&mut app, &path, (12.137, 9.071));

    assert!(placed(&published).is_empty(), "{published:?}");
    assert_eq!(stored(board_sketch(&app)).len(), 1, "the + released");
    assert!(entities(board_sketch(&app)) > before, "the Line started");
}

/// Picking a tool drops the armed guide: the next press is the tool's.
#[test]
fn a_tool_pick_drops_the_armed_guide() {
    let (mut app, _tmp) = sketching_off_grid();
    arm(&mut app, FpGuideMsg::VerticalPicked);
    let path = board_under_line(&mut app);
    assert!(board_sketch(&app).gui.state.guide_add.is_idle());
    let before = entities(board_sketch(&app));

    let published = click_board(&mut app, &path, BOARD_AT);

    assert!(placed(&published).is_empty(), "{published:?}");
    assert!(stored(board_sketch(&app)).is_empty());
    assert!(entities(board_sketch(&app)) > before, "the Line started");
}

/// Picking a Pads-mode tool drops the armed guide too: the next press on
/// the footprint adds no guide.
#[test]
fn a_pads_tool_pick_drops_the_armed_guide() {
    let (mut app, path) = footprint_sketching();
    // `EditorMode::default()` is Normal, the Pads mode.
    sketch_edit(
        &mut app,
        &path,
        FootprintEditorMsg::SetMode(Default::default()),
    );
    let doc = app.document_state.footprint_editors.get_mut(&path);
    hold_view(doc.expect("the footprint editor"));
    arm(&mut app, FpGuideMsg::VerticalPicked);
    assert!(footprint(&app, &path).gui.state.guide_add.armed.is_some());

    // `PadsTool::default()` is Select.
    sketch_edit(
        &mut app,
        &path,
        FootprintEditorMsg::SetPadsTool(Default::default()),
    );
    assert!(footprint(&app, &path).gui.state.guide_add.is_idle());

    let published = click_footprint(&mut app, &path, FOOTPRINT_AT);

    assert!(placed(&published).is_empty(), "{published:?}");
    assert!(stored(footprint(&app, &path)).is_empty());
}

/// Leaving sketch mode drops the armed guide and closes the menu.
#[test]
fn a_mode_switch_drops_the_armed_guide() {
    let (mut app, path) = footprint_sketching();
    arm(&mut app, FpGuideMsg::HorizontalPicked);
    guide(&mut app, FpGuideMsg::MenuToggled);
    let add = footprint(&app, &path).gui.state.guide_add;
    assert!(add.menu_open && add.armed.is_some());

    // `EditorMode::default()` is Normal, the Pads mode.
    sketch_edit(
        &mut app,
        &path,
        FootprintEditorMsg::SetMode(Default::default()),
    );

    assert!(footprint(&app, &path).gui.state.guide_add.is_idle());
}
