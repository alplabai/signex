//! #3983: the ratsnest is drawn a fixed width on screen, the Preferences
//! width, not a width on the board.

use super::*;

fn ratsnest_lines(paint: BoardPaint) -> Vec<LineSegment> {
    let snapshot = PcbSnapshot {
        ratsnest_lines: vec![RatsnestInput {
            p0: [0.0, 0.0],
            p1: [10.0, 0.0],
            net: 3,
        }],
        paint,
        ..PcbSnapshot::default()
    };
    let mut scene = Scene::default();
    PcbRenderer::build_scene(
        &snapshot,
        &ResolvedTheme::builtin_default(),
        DirtyFlags::OVERLAY,
        &mut scene,
    );
    scene
        .overlay_lines
        .iter()
        .filter(|l| l.style & RATSNEST_STYLE_DASHED != 0)
        .copied()
        .collect()
}

#[test]
fn the_ratsnest_is_one_screen_pixel_wide_by_default() {
    let lines = ratsnest_lines(BoardPaint::default());
    assert_eq!(lines.len(), 1);
    assert!(lines[0].is_screen_width(), "a width on screen");
    assert_eq!(lines[0].width, 1.0);
    assert_eq!(lines[0].style >> 8, 3, "the net stays in the style");
}

#[test]
fn the_ratsnest_width_follows_the_preference_within_its_range() {
    for (tenths, px) in [(5, 0.5), (15, 1.5), (30, 3.0), (1, 0.5), (90, 3.0)] {
        let lines = ratsnest_lines(BoardPaint::default().with_ratsnest_width(tenths));
        assert_eq!(lines[0].width, px, "{tenths} tenths");
        assert!(lines[0].is_screen_width());
    }
}
