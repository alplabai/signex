//! Dashes laid for a view: the same dashes, minus those that cannot show.

use super::*;
use iced::Size;

const PATTERN: (f32, f32) = (8.0, 5.0);

/// Whether the stroke of a dash from `a` to `b`, `width` wide, can reach
/// `view` (its bounding box grown by half the width and a pixel).
fn can_show(a: Point, b: Point, width: f32, view: Rectangle) -> bool {
    let pad = width * 0.5 + 1.0;
    a.x.min(b.x) - pad <= view.x + view.width
        && a.x.max(b.x) + pad >= view.x
        && a.y.min(b.y) - pad <= view.y + view.height
        && a.y.max(b.y) + pad >= view.y
}

fn lines() -> Vec<(Point, Point)> {
    vec![
        // Far past the view on both sides: a zoomed-in ratsnest line.
        (Point::new(-20_000.0, 300.0), Point::new(25_000.0, 310.0)),
        (Point::new(400.0, -9_000.0), Point::new(410.0, 9_000.0)),
        (Point::new(-5_000.0, -4_000.0), Point::new(6_000.0, 5_200.0)),
        // Starts inside, leaves the view.
        (Point::new(100.0, 100.0), Point::new(3_000.0, 1_700.0)),
        // Wholly inside.
        (Point::new(10.0, 20.0), Point::new(600.0, 500.0)),
        // Wholly outside.
        (Point::new(-900.0, -900.0), Point::new(-100.0, -300.0)),
        (Point::new(2_000.0, 50.0), Point::new(2_000.0, 700.0)),
        // Shorter than one dash.
        (Point::new(50.0, 50.0), Point::new(53.0, 54.0)),
    ]
}

/// Unclipped, the dashes are the pattern from `p0` to `p1`, as before.
#[test]
fn without_a_view_every_dash_is_laid() {
    let dashes = dash_segments(
        Point::new(0.0, 0.0),
        Point::new(30.0, 0.0),
        PATTERN,
        1.0,
        None,
    );
    let starts: Vec<f32> = dashes.iter().map(|(a, _)| a.x).collect();
    let ends: Vec<f32> = dashes.iter().map(|(_, b)| b.x).collect();
    assert_eq!(starts, [0.0, 13.0, 26.0]);
    assert_eq!(ends, [8.0, 21.0, 30.0]);
}

/// With a view, the dashes are exactly those of the unclipped line that can
/// show in it, at the same positions: what is drawn does not change.
#[test]
fn a_view_keeps_exactly_the_dashes_that_can_show() {
    let view = Rectangle::new(Point::new(-40.0, -40.0), Size::new(900.0, 640.0));
    for width in [1.0, 3.0] {
        for (p0, p1) in lines() {
            let all = dash_segments(p0, p1, PATTERN, width, None);
            let kept = dash_segments(p0, p1, PATTERN, width, Some(view));
            for dash in &kept {
                assert!(
                    all.contains(dash),
                    "{p0:?}->{p1:?}: {dash:?} is not a dash of the line"
                );
            }
            for &(a, b) in &all {
                if can_show(a, b, width, view) {
                    assert!(
                        kept.contains(&(a, b)),
                        "{p0:?}->{p1:?} w{width}: dash {a:?}->{b:?} shows but was dropped"
                    );
                }
            }
        }
    }
}

/// A dash that ends just outside the view still shows through its stroke's
/// half width and smoothing, so the view is grown before the dashes are laid.
/// Here one dash ends 1 px left of the view: it is kept. The dash before it
/// ends 14 px left, past the margin, and is dropped.
#[test]
fn a_dash_ending_just_outside_the_view_is_kept() {
    let view = Rectangle::new(Point::new(0.0, 0.0), Size::new(800.0, 600.0));
    let (p0, p1) = (Point::new(-139.0, 300.0), Point::new(500.0, 300.0));
    let kept = dash_segments(p0, p1, PATTERN, 1.0, Some(view));
    assert!(
        kept.contains(&(Point::new(-9.0, 300.0), Point::new(-1.0, 300.0))),
        "the dash ending 1 px left of the view was dropped: {:?}",
        kept.first()
    );
    assert!(
        !kept.contains(&(Point::new(-22.0, 300.0), Point::new(-14.0, 300.0))),
        "a dash ending 14 px left of the view was kept"
    );
}

/// A line many times the view's length lays about the view's share of dashes.
#[test]
fn a_long_line_lays_only_the_dashes_in_view() {
    let view = Rectangle::new(Point::new(0.0, 0.0), Size::new(800.0, 600.0));
    let (p0, p1) = (Point::new(-50_000.0, 300.0), Point::new(50_000.0, 300.0));
    let all = dash_segments(p0, p1, PATTERN, 1.0, None).len();
    let kept = dash_segments(p0, p1, PATTERN, 1.0, Some(view)).len();
    assert!(all > 7_000, "{all}");
    assert!(
        (61..=64).contains(&kept),
        "{kept} dashes for an 800 px view"
    );
}

#[test]
fn a_line_outside_the_view_lays_nothing() {
    let view = Rectangle::new(Point::new(0.0, 0.0), Size::new(800.0, 600.0));
    let kept = dash_segments(
        Point::new(-500.0, 900.0),
        Point::new(1_500.0, 950.0),
        PATTERN,
        1.0,
        Some(view),
    );
    assert!(kept.is_empty());
}
