//! #2727 (Caner, 2026-12-16) through `Signex::update`: the "+" in the Guides
//! header opens Vertical and Horizontal; a pick arms the next canvas click, which
//! places that guide through it (x for vertical, y for horizontal); Esc
//! drops the armed guide and adds nothing; one placement, then the +
//! releases. On a footprint and on a board sketch alike.

use super::tests::{footprint_sketching, near, send, sketch_edit, sketching_off_grid};
use crate::app::{FootprintDocument, InputMsg, Message, Signex};
use crate::library::messages::FootprintEditorMsg;
use crate::panels::{FpGuideMsg, PanelMsg};

pub(super) fn guide(app: &mut Signex, msg: FpGuideMsg) {
    let panel = PanelMsg::FpEditorGuide(msg);
    send(app, Message::Dock(crate::dock::DockMessage::Panel(panel)));
}

fn click(app: &mut Signex, path: &std::path::Path, x_mm: f64, y_mm: f64) {
    sketch_edit(app, path, FootprintEditorMsg::GuidePlaced { x_mm, y_mm });
}

fn escape(app: &mut Signex) {
    send(
        app,
        Message::Input(InputMsg::EscapePressed { window: None }),
    );
}

pub(super) fn footprint<'a>(app: &'a Signex, path: &std::path::Path) -> &'a FootprintDocument {
    let editor = app.document_state.footprint_editors.get(path);
    editor.expect("the footprint editor")
}

pub(super) fn board_sketch(app: &Signex) -> &FootprintDocument {
    let session = app.interaction_state.board_sketch.as_ref();
    &session.expect("sketch mode is on").editor
}

/// Each guide as `(vertical, position, shown)`, in the model.
pub(super) fn stored(editor: &FootprintDocument) -> Vec<(bool, f64, bool)> {
    // The vertical direction, as a Vertical pick arms it.
    let mut probe = editor.gui.state.guide_add;
    probe.apply(FpGuideMsg::VerticalPicked);
    let vertical = probe.armed;
    let guides = editor.gui.state.guides.iter();
    guides
        .map(|g| (Some(g.axis) == vertical, g.position_mm, g.enabled))
        .collect()
}

/// The guides' positions as Properties lists them.
fn listed(app: &Signex) -> Vec<f64> {
    let ctx = app.document_view.panel_ctx.footprint_editor.as_ref();
    let guides = ctx.expect("the panel").guides.iter();
    guides.map(|g| g.position_mm).collect()
}

#[test]
fn vertical_then_a_click_adds_a_vertical_guide_at_the_click_x() {
    let (mut app, path) = footprint_sketching();
    guide(&mut app, FpGuideMsg::MenuToggled);
    assert!(footprint(&app, &path).gui.state.guide_add.menu_open);
    assert!(listed(&app).is_empty(), "opening the menu adds nothing");

    guide(&mut app, FpGuideMsg::VerticalPicked);
    let add = footprint(&app, &path).gui.state.guide_add;
    assert!(!add.menu_open, "a pick closes the menu");
    assert!(add.armed.is_some());
    assert!(listed(&app).is_empty(), "a pick only arms");

    click(&mut app, &path, 3.5, -2.25);
    assert_eq!(stored(footprint(&app, &path)), vec![(true, 3.5, true)]);
    assert_eq!(listed(&app), vec![3.5]);
    assert!(footprint(&app, &path).gui.state.guide_add.is_idle());
}

#[test]
fn horizontal_then_a_click_adds_a_horizontal_guide_at_the_click_y() {
    let (mut app, path) = footprint_sketching();
    guide(&mut app, FpGuideMsg::MenuToggled);
    guide(&mut app, FpGuideMsg::HorizontalPicked);
    click(&mut app, &path, 3.5, -2.25);
    assert_eq!(stored(footprint(&app, &path)), vec![(false, -2.25, true)]);
}

#[test]
fn a_second_click_after_the_placement_adds_nothing() {
    let (mut app, path) = footprint_sketching();
    guide(&mut app, FpGuideMsg::MenuToggled);
    guide(&mut app, FpGuideMsg::VerticalPicked);
    click(&mut app, &path, 1.0, 1.0);
    click(&mut app, &path, 4.0, 4.0);
    assert_eq!(
        stored(footprint(&app, &path)),
        vec![(true, 1.0, true)],
        "the + released after one placement"
    );
}

#[test]
fn esc_after_arming_disarms_and_adds_nothing() {
    let (mut app, path) = footprint_sketching();
    guide(&mut app, FpGuideMsg::MenuToggled);
    guide(&mut app, FpGuideMsg::HorizontalPicked);
    escape(&mut app);
    assert!(footprint(&app, &path).gui.state.guide_add.is_idle());
    click(&mut app, &path, 2.0, 2.0);
    assert!(stored(footprint(&app, &path)).is_empty());
    assert!(listed(&app).is_empty());
}

#[test]
fn esc_closes_an_open_menu() {
    let (mut app, path) = footprint_sketching();
    guide(&mut app, FpGuideMsg::MenuToggled);
    escape(&mut app);
    assert!(footprint(&app, &path).gui.state.guide_add.is_idle());
}

/// On a board sketch the guide goes through the click as stored, and
/// Properties reads it from the board origin (5.3, 30.7), Y up.
#[test]
fn a_board_sketch_places_each_direction_through_the_click() {
    let (mut app, _tmp) = sketching_off_grid();
    let path = app.active_tab_path().expect("the board tab");
    guide(&mut app, FpGuideMsg::MenuToggled);
    guide(&mut app, FpGuideMsg::VerticalPicked);
    click(&mut app, &path, 12.0, 20.0);
    guide(&mut app, FpGuideMsg::MenuToggled);
    guide(&mut app, FpGuideMsg::HorizontalPicked);
    click(&mut app, &path, 12.0, 20.0);
    click(&mut app, &path, 18.0, 24.0);

    assert_eq!(
        stored(board_sketch(&app)),
        vec![(true, 12.0, true), (false, 20.0, true)]
    );
    let shown = listed(&app);
    assert_eq!(shown.len(), 2, "{shown:?}");
    assert!(near(shown[0], 12.0 - 5.3), "{shown:?}");
    assert!(near(shown[1], 30.7 - 20.0), "Y up: {shown:?}");
}

#[test]
fn esc_on_a_board_sketch_disarms_and_keeps_sketch_mode() {
    let (mut app, _tmp) = sketching_off_grid();
    let path = app.active_tab_path().expect("the board tab");
    guide(&mut app, FpGuideMsg::MenuToggled);
    guide(&mut app, FpGuideMsg::VerticalPicked);
    escape(&mut app);
    assert!(board_sketch(&app).gui.state.guide_add.is_idle());
    click(&mut app, &path, 12.0, 20.0);
    assert!(stored(board_sketch(&app)).is_empty());
    assert!(
        app.interaction_state.board_sketch.is_some(),
        "the Esc that disarms does not leave sketch mode"
    );
}
