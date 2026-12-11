//! #3845 (Caner, 2026-12-11): auto-pan on a sheet stops one paper width
//! beyond the inner border on the left and right and one paper height
//! above and below it; inside that it pans as before (#3496), and a hand
//! pan is not limited.

use iced::Point;
use signex_types::schematic::Aabb;

use super::sheet_limit::{limit_sheet_pan, pan_limit};
use super::tests::{RIGHT_BAND, SIZE, sheet_point, sheet_with_pointer, tick};
use crate::app::{Signex, Tool};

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

#[test]
fn a_hand_pan_is_not_limited_and_auto_pan_from_there_only_pans_back() {
    let mut app = sheet_with_pointer(Tool::Wire, Some(RIGHT_BAND));
    let limit = expected_limit(&app);
    let canvas = app.interaction_state.active_canvas();
    let (_, _, scale) = canvas.live_camera();
    // A right-button drag far to the left: the view lands well past the
    // right limit.
    let far = (limit.max_x as f32 + 200.0) * scale;
    canvas.pan_view(-far, 0.0);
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
