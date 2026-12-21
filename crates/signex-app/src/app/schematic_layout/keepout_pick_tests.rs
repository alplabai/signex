//! #4142: a shown sheet keepout is picked by a Select-tool click inside it,
//! drawn in the picked tone, takes the shared resize grips and is removed by
//! Delete. A grip drop places it anew in its rule, the opposite side kept,
//! snapped, at least one grid step; each edit is one step of the project's
//! rule history. Esc and a box select drop the pick. Driven like
//! `harness_grip_tests`: the real canvas program, with the marks the view
//! gives it, turns pointer events into messages and `Signex::update`
//! handles them.

use std::path::PathBuf;

use iced::widget::canvas::Program as _;
use iced::{Event, Rectangle, mouse};
use signex_types::project::{Keepout, SheetRuleScope};
use signex_types::schematic::{Aabb, Point};

use super::fixture_tests::{layout_rules, sheet_app, sheet_path};
use super::keepout::keepout_place;
use super::{KeepoutPick, PICKED_KEEPOUT_TONE};
use crate::app::{EditMsg, InputMsg, Message, Signex, Tool};
use crate::canvas::{BoxDirection, CanvasEvent, CanvasState, GripDrop, SchematicCanvas};
use crate::extension::points::MarkTone;

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 1200.0,
    height: 900.0,
};

/// The keepout's area on the sheet: the A4 frame's inner border starts at
/// 10 mm, so x 30..70, y 20..40.
const INSIDE: Point = Point { x: 50.0, y: 30.0 };
const FAR_CORNER: Point = Point { x: 70.0, y: 40.0 };
const BOTTOM_MIDDLE: Point = Point { x: 50.0, y: 40.0 };

fn a4() -> SheetRuleScope {
    SheetRuleScope::Size("A4".into())
}

/// A snapping app with keepout "Logo" in the A4 rule, the keepouts shown.
fn app_with_keepout(dir: &tempfile::TempDir) -> (Signex, PathBuf) {
    let mut app = sheet_app(dir);
    app.ui_state.snap_enabled = true;
    let id = app.document_state.projects[0].id;
    let keepout = Keepout {
        name: "Logo".into(),
        x: 20.0,
        y: 10.0,
        w: 40.0,
        h: 20.0,
        unknown: Default::default(),
    };
    app.edit_layout_rules_from_ui(id, |rules| rules.add_keepout(&a4(), keepout))
        .expect("added");
    let row = crate::menu_bar::MenuMessage::ToggleSheetKeepouts;
    let _ = app.update(Message::Menu(row));
    let path = sheet_path(&app);
    (app, path)
}

fn screen(app: &Signex, at: Point) -> iced::Point {
    let (ox, oy, scale) = app.interaction_state.active_canvas().live_camera();
    iced::Point::new(at.x as f32 * scale + ox, at.y as f32 * scale + oy)
}

/// One pointer event at `at` to the canvas program drawn with the sheet's
/// marks, as the view builds it; its message handed to `Signex::update`.
fn deliver(app: &mut Signex, state: &mut CanvasState, event: Event, at: Point) -> Option<Message> {
    let window = iced::window::Id::unique();
    let cursor = mouse::Cursor::Available(screen(app, at));
    let path = sheet_path(app);
    let message = {
        let view = SchematicCanvas::new(
            app.interaction_state.active_canvas(),
            app.canvas_view_prefs(window),
        )
        .with_marks(app.canvas_mark_layer(Some(path.as_path())));
        view.update(state, &event, BOUNDS, cursor)
            .and_then(|action| action.into_inner().0)
    };
    if let Some(message) = &message {
        let _ = app.update(message.clone());
    }
    message
}

fn moved(app: &Signex, at: Point) -> Event {
    Event::Mouse(mouse::Event::CursorMoved {
        position: screen(app, at),
    })
}

fn left(pressed: bool) -> Event {
    let button = mouse::Button::Left;
    Event::Mouse(if pressed {
        mouse::Event::ButtonPressed(button)
    } else {
        mouse::Event::ButtonReleased(button)
    })
}

/// Press at `from`, drag to `to` in four steps, release; the last message.
fn drag(app: &mut Signex, from: Point, to: Point) -> Option<Message> {
    let mut state = CanvasState::default();
    let hover = moved(app, from);
    let _ = deliver(app, &mut state, hover, from);
    let _ = deliver(app, &mut state, left(true), from);
    for step in 1..=4 {
        let f = f64::from(step) / 4.0;
        let at = Point::new(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f);
        let event = moved(app, at);
        let _ = deliver(app, &mut state, event, at);
    }
    deliver(app, &mut state, left(false), to)
}

fn click(app: &mut Signex, at: Point) {
    let _ = drag(app, at, at);
}

fn picked(app: &Signex) -> Option<KeepoutPick> {
    app.ui_state.schematic_layout.picked_keepout.clone()
}

fn stored(app: &Signex) -> Keepout {
    layout_rules(app).expect("rules").sheet[0].keepouts[0].clone()
}

/// What a drop of the far corner leaves when the near corner stays.
fn placed_with_far_corner(app: &Signex, far: Point) -> [f64; 4] {
    let path = sheet_path(app);
    let border: Aabb = app.sheet_inner_border(&path).expect("a border");
    keepout_place(&border, Point::new(30.0, 20.0), far)
}

fn assert_dropped(message: Option<Message>) {
    assert!(
        matches!(
            message,
            Some(Message::Edit(EditMsg::GripDropped(GripDrop::Keepout(_))))
        ),
        "the release drops the keepout's grip: {message:?}"
    );
}

#[test]
fn a_click_inside_a_shown_keepout_picks_it_and_a_click_elsewhere_drops_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_keepout(&dir);
    click(&mut app, INSIDE);
    let expected = KeepoutPick {
        path: path.clone(),
        scope: a4(),
        name: "Logo".into(),
    };
    assert_eq!(picked(&app), Some(expected));
    let marks = app.sheet_keepout_marks(&path);
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].tone, PICKED_KEEPOUT_TONE, "drawn picked");

    click(&mut app, Point::new(150.0, 150.0));
    assert_eq!(picked(&app), None);
    let marks = app.sheet_keepout_marks(&path);
    assert_eq!(marks[0].tone, MarkTone::Warning, "drawn as before");
}

#[test]
fn a_corner_drag_commits_the_snapped_keepout_and_one_undo_restores_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_keepout(&dir);
    let before = layout_rules(&app);
    click(&mut app, INSIDE);
    let to = Point::new(80.0, 49.9);
    assert_dropped(drag(&mut app, FAR_CORNER, to));
    let (sx, sy) = app.snap_to_grid(to.x, to.y);
    let k = stored(&app);
    assert_eq!(k.name, "Logo");
    assert_eq!(
        [k.x, k.y, k.w, k.h],
        placed_with_far_corner(&app, Point::new(sx, sy)),
        "the near corner stays, the far one on the grid"
    );
    assert!(app.undo_project_rules(), "one step");
    assert_eq!(layout_rules(&app), before, "one undo puts the keepout back");
}

#[test]
fn an_edge_drag_moves_that_edge_and_a_side_never_goes_below_one_grid_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_keepout(&dir);
    click(&mut app, INSIDE);
    let to = Point::new(50.0, 45.0);
    assert_dropped(drag(&mut app, BOTTOM_MIDDLE, to));
    let (_, sy) = app.snap_to_grid(to.x, to.y);
    let k = stored(&app);
    let [x, y, w, h] = placed_with_far_corner(&app, Point::new(70.0, sy));
    assert_eq!([k.x, k.y, k.w, k.h], [x, y, w, h], "only the bottom edge");

    let far = Point::new(30.0 + k.w, 20.0 + k.h);
    assert_dropped(drag(&mut app, far, Point::new(25.0, 15.0)));
    let step = crate::canvas::grid::pitch_mm_exact(app.ui_state.grid_size_mm);
    let k = stored(&app);
    let one_step = placed_with_far_corner(&app, Point::new(30.0 + step, 20.0 + step));
    assert_eq!([k.x, k.y, k.w, k.h], one_step, "one grid step each way");
}

#[test]
fn delete_removes_the_picked_keepout_in_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_keepout(&dir);
    let before = layout_rules(&app);
    click(&mut app, INSIDE);
    let _ = app.update(Message::Edit(EditMsg::DeleteSelected));
    let rest = layout_rules(&app);
    assert!(
        rest.as_ref().is_none_or(|rules| rules.sheet.is_empty()),
        "the keepout and its emptied rule are gone: {rest:?}"
    );
    assert_eq!(picked(&app), None);
    assert!(app.undo_project_rules(), "one step");
    assert_eq!(layout_rules(&app), before);
}

#[test]
fn delete_leaves_a_picked_keepout_alone_once_keepouts_are_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_keepout(&dir);
    let before = layout_rules(&app);
    click(&mut app, INSIDE);
    assert!(picked(&app).is_some());
    let row = crate::menu_bar::MenuMessage::ToggleSheetKeepouts;
    let _ = app.update(Message::Menu(row));
    let _ = app.update(Message::Edit(EditMsg::DeleteSelected));
    assert_eq!(layout_rules(&app), before, "a hidden keepout stays");
    assert_eq!(picked(&app), None, "the hidden pick is dropped");
}

#[test]
fn a_click_that_closes_a_lasso_does_not_pick_a_keepout() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_keepout(&dir);
    assert!(app.keepout_pick_armed());
    app.ui_state.lasso_polygon = Some(Vec::new());
    assert!(!app.keepout_pick_armed(), "a lasso click is not a pick");
}

#[test]
fn the_picked_keepout_is_the_only_area_mark_in_the_picked_tone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_keepout(&dir);
    click(&mut app, INSIDE);
    let layer = app.canvas_mark_layer(Some(path.as_path())).expect("marks");
    let picked_areas = (layer.inputs.iter())
        .filter(|m| matches!(m.kind, crate::canvas_marks::MarkKind::Area { .. }))
        .filter(|m| m.tone == PICKED_KEEPOUT_TONE)
        .count();
    assert_eq!(picked_areas, 1, "the canvas finds the pick by this look");
}

/// #4150: with no extension installed, the host's own marks are inked and
/// sized at the window's text size, as an extension's are.
#[test]
fn host_marks_alone_take_the_group_look_of_the_text_size() {
    use crate::canvas_marks::MarkInk;
    use crate::styles::TextScale;

    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_keepout(&dir);
    assert!(app.extensions.is_empty(), "the host's marks only");
    app.ui_state.text_scale = TextScale::from_base(16.0);
    let layer = app.canvas_mark_layer(Some(path.as_path())).expect("marks");
    let tokens = &app.document_view.panel_ctx.tokens;
    let bare = MarkInk::from_tokens(tokens);
    let sized = bare.at_scale(TextScale::from_base(16.0));
    assert_ne!(sized, bare, "the text size changes the group look");
    assert_eq!(layer.ink, sized);
}

#[test]
fn escape_drops_a_shown_keepout_pick_and_leaves_the_rules_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_keepout(&dir);
    let before = layout_rules(&app);
    click(&mut app, INSIDE);
    assert!(picked(&app).is_some());
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window: None }));
    assert_eq!(picked(&app), None, "Esc drops the pick");
    assert_eq!(app.interaction_state.current_tool, Tool::Select);
    assert_eq!(layout_rules(&app), before, "the keepout stays");
}

#[test]
fn a_box_select_drops_the_keepout_pick() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_keepout(&dir);
    click(&mut app, INSIDE);
    assert!(picked(&app).is_some());
    let boxed = CanvasEvent::BoxSelect {
        x1: 140.0,
        y1: 140.0,
        x2: 160.0,
        y2: 160.0,
        direction: BoxDirection::LeftToRight,
    };
    let _ = app.update(Message::CanvasEvent(boxed));
    assert_eq!(picked(&app), None, "one kind of selection at a time");
}
