//! #3845 (Caner, 2026-12-11): auto-pan on a sheet stops one paper width
//! beyond the inner border on the left and right and one paper height
//! above and below it; inside that it pans as before (#3496), and a hand
//! pan is not limited.

use iced::widget::canvas::Program as _;
use iced::{Event, Point, Rectangle, mouse};
use signex_types::schematic::Aabb;

use super::sheet_limit::{limit_sheet_pan, pan_limit};
use super::tests::{RIGHT_BAND, SIZE, sheet_point, sheet_with_pointer, tick};
use crate::app::{Signex, Tool};
use crate::canvas::{CanvasState, SchematicCanvas, WheelMode};

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: SIZE.width,
    height: SIZE.height,
};

/// `event` with the pointer at `at`, through the sheet canvas as the
/// widget delivers it, and what it publishes through `Signex::update`.
fn canvas_event(app: &mut Signex, state: &mut CanvasState, event: Event, at: Point) {
    let window = iced::window::Id::unique();
    let message = {
        let prefs = app.canvas_view_prefs(window);
        let view = SchematicCanvas::new(app.interaction_state.active_canvas(), prefs);
        view.update(state, &event, BOUNDS, mouse::Cursor::Available(at))
            .and_then(|action| action.into_inner().0)
    };
    if let Some(message) = message {
        let _task = app.update(message);
    }
}

/// A right-button drag from `from_x` to `to_x`, halfway down the canvas.
fn right_drag(app: &mut Signex, state: &mut CanvasState, from_x: f32, to_x: f32) {
    let (from, to) = (Point::new(from_x, 300.0), Point::new(to_x, 300.0));
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right));
    canvas_event(app, state, press, from);
    let step = Event::Mouse(mouse::Event::CursorMoved { position: to });
    canvas_event(app, state, step, to);
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right));
    canvas_event(app, state, release, to);
}

#[test]
fn a_wheel_zoom_far_out_is_not_limited() {
    let mut app = sheet_with_pointer(Tool::Wire, Some(RIGHT_BAND));
    app.ui_state.wheel_mode = WheelMode::Zoom;
    let limit = expected_limit(&app);
    let mut state = CanvasState::default();
    let middle = Point::new(SIZE.width / 2.0, SIZE.height / 2.0);
    let out = Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 },
    });

    for _ in 0..60 {
        canvas_event(&mut app, &mut state, out.clone(), middle);
    }

    let left = f64::from(sheet_point(&app, Point::new(0.0, middle.y)).x);
    let right = f64::from(view_right(&app));
    assert!(
        left < limit.min_x && right > limit.max_x,
        "the zoom stopped at {left}..{right}, inside the limit {}..{}",
        limit.min_x,
        limit.max_x
    );
}

/// The limit the pure tests pan against, in sheet mm.
const LIMIT: Aabb = Aabb {
    min_x: -300.0,
    min_y: -200.0,
    max_x: 600.0,
    max_y: 400.0,
};
/// Pixels per mm in the pure tests.
const SCALE: f32 = 2.0;

/// A 100 × 80 mm view with its top-left corner at `(x, y)`.
fn view_at(x: f64, y: f64) -> Aabb {
    Aabb::new(x, y, x + 100.0, y + 80.0)
}

#[test]
fn the_limit_is_the_border_grown_by_one_paper_width_and_one_paper_height() {
    let border = Aabb::new(10.0, 10.0, 287.0, 200.0);

    let limit = pan_limit(&border, (297.0, 210.0));

    assert_eq!(limit, Aabb::new(-287.0, -200.0, 584.0, 410.0));
}

#[test]
fn inside_the_limit_auto_pan_pans_as_before() {
    let view = view_at(0.0, 0.0);
    for step in [(-10.0, 5.0), (10.0, -5.0), (0.0, 0.0), (-40.0, -40.0)] {
        assert_eq!(limit_sheet_pan(&view, &LIMIT, SCALE, step), step);
    }
}

/// At the right edge the sheet moves left on screen (a negative step): a
/// 40 px step is 20 mm, and 10 mm are left before the limit.
#[test]
fn auto_pan_right_stops_one_paper_width_beyond_the_border() {
    let near = view_at(490.0, 0.0);
    assert_eq!(
        limit_sheet_pan(&near, &LIMIT, SCALE, (-40.0, 0.0)),
        (-20.0, 0.0)
    );
    let at = view_at(500.0, 0.0);
    assert_eq!(
        limit_sheet_pan(&at, &LIMIT, SCALE, (-40.0, 0.0)),
        (0.0, 0.0)
    );
}

#[test]
fn auto_pan_left_stops_one_paper_width_beyond_the_border() {
    let near = view_at(-290.0, 0.0);
    assert_eq!(
        limit_sheet_pan(&near, &LIMIT, SCALE, (40.0, 0.0)),
        (20.0, 0.0)
    );
    let at = view_at(-300.0, 0.0);
    assert_eq!(limit_sheet_pan(&at, &LIMIT, SCALE, (40.0, 0.0)), (0.0, 0.0));
}

#[test]
fn auto_pan_up_stops_one_paper_height_beyond_the_border() {
    let near = view_at(0.0, -190.0);
    assert_eq!(
        limit_sheet_pan(&near, &LIMIT, SCALE, (0.0, 40.0)),
        (0.0, 20.0)
    );
    let at = view_at(0.0, -200.0);
    assert_eq!(limit_sheet_pan(&at, &LIMIT, SCALE, (0.0, 40.0)), (0.0, 0.0));
}

#[test]
fn auto_pan_down_stops_one_paper_height_beyond_the_border() {
    let near = view_at(0.0, 310.0);
    assert_eq!(
        limit_sheet_pan(&near, &LIMIT, SCALE, (0.0, -40.0)),
        (0.0, -20.0)
    );
    let at = view_at(0.0, 320.0);
    assert_eq!(
        limit_sheet_pan(&at, &LIMIT, SCALE, (0.0, -40.0)),
        (0.0, 0.0)
    );
}

#[test]
fn at_the_limit_of_one_axis_the_other_axis_keeps_panning() {
    let at_right = view_at(500.0, 0.0);
    assert_eq!(
        limit_sheet_pan(&at_right, &LIMIT, SCALE, (-40.0, -10.0)),
        (0.0, -10.0)
    );
}

#[test]
fn a_view_past_the_limit_auto_pans_only_back_toward_the_sheet() {
    let past_right = view_at(800.0, 0.0);
    assert_eq!(
        limit_sheet_pan(&past_right, &LIMIT, SCALE, (-40.0, 0.0)),
        (0.0, 0.0)
    );
    assert_eq!(
        limit_sheet_pan(&past_right, &LIMIT, SCALE, (40.0, 0.0)),
        (40.0, 0.0)
    );
}

/// The right edge of the sheet view, in sheet mm.
fn view_right(app: &Signex) -> f32 {
    sheet_point(app, Point::new(SIZE.width, RIGHT_BAND.y)).x
}

/// The active sheet's auto-pan limit, worked out from its border and paper.
fn expected_limit(app: &Signex) -> Aabb {
    let path = app.document_state.active_path.as_deref().expect("a sheet");
    let border = app.sheet_inner_border(path).expect("a border");
    let paper = app.document_state.engines[path].document().paper_mm();
    Aabb::new(
        border.min_x - paper.0,
        border.min_y - paper.1,
        border.max_x + paper.0,
        border.max_y + paper.1,
    )
}

#[test]
fn ticking_auto_pan_to_the_right_stops_one_paper_width_beyond_the_border() {
    let mut app = sheet_with_pointer(Tool::Wire, Some(RIGHT_BAND));
    let limit = expected_limit(&app);
    assert!(
        f64::from(view_right(&app)) < limit.max_x,
        "precondition: the view starts inside the limit"
    );

    let mut stopped = false;
    for _ in 0..1000 {
        let before = view_right(&app);
        tick(&mut app);
        if view_right(&app) == before {
            stopped = true;
            break;
        }
    }

    assert!(stopped, "auto-pan never stopped: {}", view_right(&app));
    let right = f64::from(view_right(&app));
    assert!(
        (right - limit.max_x).abs() < 0.01,
        "stopped at {right}, not at the limit {}",
        limit.max_x
    );
}

/// #3859: at the limit no tick would pan, so the step is gone and the
/// 16 ms timer stops (the subscription reads the same step).
#[test]
fn at_the_limit_the_edge_pan_timer_stops() {
    let mut app = sheet_with_pointer(Tool::Wire, Some(RIGHT_BAND));
    assert!(app.edge_pan_motion().is_some(), "precondition: it pans");

    ticks_until_still(&mut app, view_right);

    assert!(
        app.edge_pan_motion().is_none(),
        "the timer still ticks at the limit"
    );
}

/// Tick until the view stops moving, as `view_edge` reads it; at most
/// 1000 ticks.
fn ticks_until_still(app: &mut Signex, view_edge: fn(&Signex) -> f32) {
    for _ in 0..1000 {
        let before = view_edge(app);
        tick(app);
        if view_edge(app) == before {
            return;
        }
    }
    panic!("auto-pan never stopped: {}", view_edge(app));
}

/// The left edge of the sheet view, in sheet mm.
fn view_left(app: &Signex) -> f32 {
    sheet_point(app, Point::new(0.0, RIGHT_BAND.y)).x
}

/// The bottom edge of the sheet view, in sheet mm.
fn view_bottom(app: &Signex) -> f32 {
    sheet_point(app, Point::new(RIGHT_BAND.x, SIZE.height)).y
}

/// #3859: the pointer 120 px past the canvas's left edge (over a dock
/// panel) pans left until one paper width beyond the border.
#[test]
fn the_pointer_past_the_left_edge_auto_pans_to_the_left_limit() {
    let past_left = Point::new(-120.0, RIGHT_BAND.y);
    let mut app = sheet_with_pointer(Tool::Wire, Some(past_left));
    let limit = expected_limit(&app);
    let start = view_left(&app);

    ticks_until_still(&mut app, view_left);

    let left = f64::from(view_left(&app));
    assert!(left < f64::from(start), "it never panned left: {left}");
    assert!(
        (left - limit.min_x).abs() < 0.01,
        "stopped at {left}, not at the limit {}",
        limit.min_x
    );
}

/// #3859: the pointer 120 px past the canvas's bottom edge (over the
/// status bar) pans down until one paper height beyond the border.
#[test]
fn the_pointer_past_the_bottom_edge_auto_pans_to_the_bottom_limit() {
    let past_bottom = Point::new(SIZE.width / 2.0, SIZE.height + 120.0);
    let mut app = sheet_with_pointer(Tool::Wire, Some(past_bottom));
    let limit = expected_limit(&app);
    let start = view_bottom(&app);

    ticks_until_still(&mut app, view_bottom);

    let bottom = f64::from(view_bottom(&app));
    assert!(bottom > f64::from(start), "it never panned down: {bottom}");
    assert!(
        (bottom - limit.max_y).abs() < 0.01,
        "stopped at {bottom}, not at the limit {}",
        limit.max_y
    );
}

/// #3859: a view zoomed out wider than the limit does not auto-pan left
/// or right, and no timer runs for it.
#[test]
fn a_view_zoomed_out_wider_than_the_limit_does_not_auto_pan_sideways() {
    let mut app = sheet_with_pointer(Tool::Wire, Some(RIGHT_BAND));
    app.ui_state.wheel_mode = WheelMode::Zoom;
    let limit = expected_limit(&app);
    let mut state = CanvasState::default();
    let middle = Point::new(SIZE.width / 2.0, SIZE.height / 2.0);
    let out = Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 },
    });
    for _ in 0..60 {
        canvas_event(&mut app, &mut state, out.clone(), middle);
    }
    let (left, right) = (view_left(&app), view_right(&app));
    assert!(
        f64::from(left) < limit.min_x && f64::from(right) > limit.max_x,
        "precondition: the view {left}..{right} is wider than the limit"
    );
    // The wheel moved the pointer to the middle; put it back in the band.
    app.interaction_state
        .active_canvas()
        .edge_pan
        .observe(Some(RIGHT_BAND), SIZE);

    assert!(app.edge_pan_motion().is_none(), "the timer runs");
    tick(&mut app);

    assert_eq!((view_left(&app), view_right(&app)), (left, right));
}

#[test]
fn a_hand_pan_is_not_limited_and_auto_pan_from_there_only_pans_back() {
    let mut app = sheet_with_pointer(Tool::Wire, Some(RIGHT_BAND));
    let limit = expected_limit(&app);
    // Right-button drags across the canvas, through the canvas's own pan
    // and the app's update: the view lands well past the right limit.
    let mut state = CanvasState::default();
    for _ in 0..4 {
        right_drag(&mut app, &mut state, 790.0, 10.0);
    }
    app.interaction_state
        .active_canvas()
        .edge_pan
        .observe(Some(RIGHT_BAND), SIZE);
    let past = view_right(&app);
    assert!(
        f64::from(past) > limit.max_x + 100.0,
        "the hand pan: {past}"
    );

    tick(&mut app);
    assert_eq!(view_right(&app), past, "no further out");

    let left_band = Point::new(1.0, RIGHT_BAND.y);
    app.interaction_state
        .active_canvas()
        .edge_pan
        .observe(Some(left_band), SIZE);
    tick(&mut app);
    assert!(view_right(&app) < past, "back toward the sheet");
}
