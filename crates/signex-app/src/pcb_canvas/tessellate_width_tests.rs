//! #3983: a screen-width line, the ratsnest, is stroked as wide at every
//! zoom; a board line still scales with the zoom.

use signex_gfx::primitive::line::LineSegment;

use super::tessellate::line_width_px;

fn line(width: f32, style: u32) -> LineSegment {
    LineSegment {
        p0: [0.0, 0.0],
        p1: [10.0, 0.0],
        width,
        color: [1.0; 4],
        style,
        _pad: 0,
    }
}

#[test]
fn a_screen_width_line_keeps_its_width_at_every_zoom() {
    let ratsnest = line(
        1.5,
        LineSegment::STYLE_DASHED | LineSegment::STYLE_SCREEN_WIDTH,
    );
    for scale in [0.5, 4.0, 40.0, 400.0] {
        assert_eq!(line_width_px(&ratsnest, scale), 1.5, "at {scale} px/mm");
    }
}

#[test]
fn a_board_line_scales_with_the_zoom() {
    let track = line(0.25, 0);
    assert_eq!(line_width_px(&track, 4.0), 1.0);
    assert_eq!(line_width_px(&track, 40.0), 10.0);
}
