//! Filled shapes with and without antialiasing, rendered and read back (#199).

use std::collections::HashSet;

use wgpu::naga;

use super::on_gpu;
use crate::debug_pass::{GOLDEN_SIZE_PX, GoldenScene, render_golden_scene};

struct Pixels(Vec<u8>);

impl Pixels {
    fn of(scene: GoldenScene) -> Self {
        let frame = on_gpu(render_golden_scene(scene, &[]));
        Self(frame.expect("a frame").rgba)
    }

    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let offset = ((y * GOLDEN_SIZE_PX + x) * 4) as usize;
        [0, 1, 2].map(|c| self.0[offset + c])
    }

    fn colours(&self) -> HashSet<&[u8]> {
        self.0.chunks(4).collect()
    }
}

#[track_caller]
fn assert_near(got: [u8; 3], want: [u8; 3], what: &str) {
    let near = got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2);
    assert!(near, "{what}: {got:?}, not {want:?}");
}

#[test]
fn several_samples_smooth_the_edges_and_leave_the_inside() {
    let plain = Pixels::of(GoldenScene::Fills);
    let smooth = Pixels::of(GoldenScene::FillsMsaa);
    // Black, the colours of five fills and an outline, one of them white like
    // the other outline, and a sixth for the translucent fill over another.
    assert!(plain.colours().len() <= 8, "{:?}", plain.colours());
    assert!(smooth.colours().len() > 8);
    for (what, frame) in [("plain", &plain), ("smooth", &smooth)] {
        assert_near(frame.at(19, 24), [51, 179, 230], what);
        assert_near(frame.at(96, 62), [230, 51, 51], what);
        // Half of one over the other, once.
        for (x, y) in [(36, 36), (37, 36), (36, 37)] {
            assert_near(frame.at(x, y), [140, 191, 140], what);
        }
        assert_near(frame.at(64, 120), [0, 0, 0], what);
    }
}

/// The top edge is at pixel 76.92 and 1.44 pixels wide.
#[test]
fn several_samples_leave_a_rectangle_outline_on_whole_pixels() {
    let smooth = Pixels::of(GoldenScene::FillsMsaa);
    for x in [20, 32, 45] {
        assert_near(smooth.at(x, 75), [0, 0, 0], "above");
        assert_near(smooth.at(x, 76), [0, 255, 0], "the outline");
        assert_near(smooth.at(x, 77), [51, 51, 51], "below");
    }
}

/// The ring is 40 by 20 pixels with a step under a pixel at its bottom-left
/// corner, and its outline is 0.8 pixels wide. The CPU canvas (`snap_outline`)
/// snaps the whole ring, so every edge lies on one whole pixel row; the left
/// edge on column 8, the bottom edge on row 28 (#3714). Snapping each corner
/// on its own left the corners at the step where they were, which slanted
/// the left and bottom edges across two pixels.
#[test]
fn several_samples_snap_a_ring_with_a_step_under_a_pixel_as_one() {
    let smooth = Pixels::of(GoldenScene::OutlineMsaa);
    let (black, white) = ([0, 0, 0], [255, 255, 255]);
    for y in [12, 18, 24] {
        assert_near(smooth.at(7, y), black, "left of the left edge");
        assert_near(smooth.at(8, y), white, "the left edge");
        assert_near(smooth.at(9, y), black, "right of the left edge");
    }
    for x in [12, 28, 44] {
        assert_near(smooth.at(x, 27), black, "above the bottom edge");
        assert_near(smooth.at(x, 28), white, "the bottom edge");
        assert_near(smooth.at(x, 29), black, "below the bottom edge");
    }
}

/// On a view turned a quarter turn, the flat ring runs down the screen at
/// x = 55.6, rows 8.4 to 28.4, and its outline is 0.8 pixels wide. The CPU
/// canvas decides on the ring as it is on screen: 20 pixels high, so it snaps
/// to column 55. The snap measured the exact extent along the world axes and
/// the snapped one along the screen axes, so it took the ring for one that
/// collapses and left it soft over two columns (#3714 review).
#[test]
fn several_samples_snap_a_ring_on_a_view_turned_a_quarter_turn() {
    let smooth = Pixels::of(GoldenScene::OutlineMsaaTurned);
    let (black, white) = ([0, 0, 0], [255, 255, 255]);
    for y in [12, 18, 24] {
        assert_near(smooth.at(54, y), black, "left of the outline");
        assert_near(smooth.at(55, y), white, "the outline");
        assert_near(smooth.at(56, y), black, "right of the outline");
    }
}

#[test]
fn the_shaders_parse_and_validate() {
    use crate::shader::{ARC_WGSL, CIRCLE_WGSL, LINE_WGSL, POLYGON_WGSL};
    for source in [ARC_WGSL, CIRCLE_WGSL, LINE_WGSL, POLYGON_WGSL] {
        let module =
            naga::front::wgsl::parse_str(source).unwrap_or_else(|err| panic!("{err:?}\n{source}"));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|err| panic!("{err:?}\n{source}"));
    }
}
