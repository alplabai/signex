//! #4188: a plain sheet's grid covers the whole canvas, keeping the paper
//! origin's pitch; a framed sheet's grid stays on its paper (#1940).

use iced::{Point, Rectangle, Size};

use super::{
    axis_stops, canvas_grid_area, min_grid_pitch_px, paper_clip, paper_grid_area, visible_pitch_mm,
};
use crate::canvas::camera::Camera;

/// An A4 sheet, 297 x 210 mm.
const PAGE: (f32, f32) = (297.0, 210.0);

/// A 1024 px square canvas at 2 px/mm with the A4 paper in its middle, so
/// there is canvas above, below, left and right of the paper.
fn framed_in_middle() -> (Camera, Rectangle) {
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(1024.0, 1024.0));
    let scale = 2.0;
    let offset = Point::new(
        (1024.0 - PAGE.0 * scale) / 2.0,
        (1024.0 - PAGE.1 * scale) / 2.0,
    );
    (Camera { offset, scale }, bounds)
}

/// A plain sheet's grid reaches every side of the canvas past the paper:
/// its stops run before 0 and past the paper's width and height, and its
/// glyphs stay inside the canvas, not the paper.
#[test]
fn a_plain_grid_has_stops_on_every_side_outside_the_paper() {
    let (camera, bounds) = framed_in_middle();
    let area = canvas_grid_area(&camera, bounds, 1.0).expect("a canvas");
    assert_eq!(area.screen, bounds, "the whole canvas");
    let [x0, y0, x1, y1] = area.world;
    let step = 2.54;
    let xs: Vec<f32> = axis_stops(x0, x1, step).collect();
    let ys: Vec<f32> = axis_stops(y0, y1, step).collect();
    assert!(xs.iter().any(|&x| x < 0.0), "left of the paper");
    assert!(xs.iter().any(|&x| x > PAGE.0), "right of the paper");
    assert!(ys.iter().any(|&y| y < 0.0), "above the paper");
    assert!(ys.iter().any(|&y| y > PAGE.1), "below the paper");
}

/// Every stop of the plain grid that lies on the paper is a stop of the
/// paper-clipped grid, at the same place, and none is missing: the grid
/// keeps the paper origin's pitch.
#[test]
fn a_plain_grids_stops_on_the_paper_are_the_framed_grids() {
    let (camera, bounds) = framed_in_middle();
    let canvas = canvas_grid_area(&camera, bounds, 1.0).expect("a canvas");
    let paper = paper_grid_area(&camera, bounds, PAGE.0, PAGE.1, 1.0).expect("a paper");
    for step in [1.27_f32, 2.54, 12.7] {
        let on_paper = |lo: f32, hi: f32, limit: f32| -> Vec<f32> {
            axis_stops(lo, hi, step)
                .filter(|v| (0.0..=limit).contains(v))
                .collect()
        };
        let framed_x: Vec<f32> = axis_stops(paper.world[0], paper.world[2], step).collect();
        let framed_y: Vec<f32> = axis_stops(paper.world[1], paper.world[3], step).collect();
        assert_eq!(on_paper(canvas.world[0], canvas.world[2], PAGE.0), framed_x);
        assert_eq!(on_paper(canvas.world[1], canvas.world[3], PAGE.1), framed_y);
    }
}

/// A framed sheet's grid is the paper's, as #1940 made it: stops on the
/// paper alone, glyphs inside the paper clip.
#[test]
fn a_framed_grid_stays_on_the_paper() {
    let (camera, bounds) = framed_in_middle();
    let paper = paper_grid_area(&camera, bounds, PAGE.0, PAGE.1, 1.0).expect("a paper");
    let clip = paper_clip(&camera, bounds, PAGE.0, PAGE.1, 1.0).expect("a paper");
    assert_eq!(paper.screen, clip);
    assert_eq!(paper.world, [0.0, 0.0, PAGE.0, PAGE.1]);
}

/// A canvas grid at a fractional display scale ends on whole device
/// pixels, inside the canvas.
#[test]
fn a_plain_grid_ends_on_whole_device_pixels() {
    let camera = Camera {
        offset: Point::new(13.3, 9.7),
        scale: 2.37,
    };
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(1000.3, 700.6));
    for dpr in [1.0_f32, 1.25, 1.5] {
        let area = canvas_grid_area(&camera, bounds, dpr).expect("a canvas");
        let on_device = |v: f32| ((v * dpr).round() - v * dpr).abs() < 1e-3;
        assert!(on_device(area.screen.width) && on_device(area.screen.height));
        assert!(area.screen.width <= bounds.width && area.screen.height <= bounds.height);
    }
}

/// #4188 review: where the paper fills the canvas, the plain grid's span is
/// the framed grid's, so both pick the same pitch. (Zoomed out past the
/// paper, the plain grid's span is the larger canvas, and its pass limit
/// can pick a coarser pitch; the changelog says so.)
#[test]
fn a_plain_grid_picks_the_framed_pitch_where_the_paper_fills_the_canvas() {
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(1024.0, 1024.0));
    let camera = Camera {
        offset: Point::new(-100.0, -100.0),
        scale: 6.0,
    };
    let canvas = canvas_grid_area(&camera, bounds, 1.0).expect("a canvas");
    let paper = paper_grid_area(&camera, bounds, PAGE.0, PAGE.1, 1.0).expect("a paper");
    assert_eq!(canvas.world, paper.world, "the paper covers the canvas");
    let pitch = |world: [f32; 4], grid: f32| {
        let span = (world[2] - world[0], world[3] - world[1]);
        visible_pitch_mm(grid, camera.scale, min_grid_pitch_px(1.0), span.0, span.1)
    };
    for grid in [0.635_f32, 1.27, 2.54, 5.08] {
        assert_eq!(
            pitch(canvas.world, grid),
            pitch(paper.world, grid),
            "{grid}"
        );
    }
}
