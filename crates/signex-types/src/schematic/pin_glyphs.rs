//! Strokes of the glyph kinds a pin can carry inside the body (#3229): the
//! analog and digital waves, the shift arrows, pi, sigma, the open-collector
//! and open-emitter diamonds and the Hi-Z triangle. Each is a few open
//! polylines in a square of half-side [`PIN_GLYPH_HALF_MM`], upright in
//! library space (Y up) so a glyph reads the same on every pin side.

use super::{PinInsideMark, Point, SymbolTransform};

/// Half the side of the square one glyph is drawn in, mm.
pub const PIN_GLYPH_HALF_MM: f64 = 0.4;

type Unit = (f64, f64);

/// The mark's strokes in a square from -1 to 1 on both axes, Y up. The
/// Schmitt loop is not a glyph (it has its own mark) and returns none.
fn unit_strokes(mark: PinInsideMark) -> Vec<Vec<Unit>> {
    let diamond = |y: f64| {
        vec![
            (0.0, y + 0.6),
            (0.6, y),
            (0.0, y - 0.6),
            (-0.6, y),
            (0.0, y + 0.6),
        ]
    };
    match mark {
        PinInsideMark::Schmitt => Vec::new(),
        PinInsideMark::Analog => vec![
            (0..=12)
                .map(|i| {
                    let x = -1.0 + f64::from(i) / 6.0;
                    (x, 0.6 * (std::f64::consts::PI * (x + 1.0)).sin())
                })
                .collect(),
        ],
        PinInsideMark::Digital => vec![vec![
            (-1.0, -0.6),
            (-0.5, -0.6),
            (-0.5, 0.6),
            (0.0, 0.6),
            (0.0, -0.6),
            (0.5, -0.6),
            (0.5, 0.6),
            (1.0, 0.6),
        ]],
        PinInsideMark::ShiftRight => vec![
            vec![(-1.0, 0.0), (1.0, 0.0)],
            vec![(0.25, 0.6), (1.0, 0.0), (0.25, -0.6)],
        ],
        PinInsideMark::ShiftLeft => vec![
            vec![(1.0, 0.0), (-1.0, 0.0)],
            vec![(-0.25, 0.6), (-1.0, 0.0), (-0.25, -0.6)],
        ],
        PinInsideMark::Pi => vec![
            vec![(-0.9, 0.75), (0.9, 0.75)],
            vec![(-0.4, 0.75), (-0.4, -0.75)],
            vec![(0.4, 0.75), (0.4, -0.75)],
        ],
        PinInsideMark::Sigma => vec![vec![
            (0.75, 0.75),
            (-0.75, 0.75),
            (0.1, 0.0),
            (-0.75, -0.75),
            (0.75, -0.75),
        ]],
        PinInsideMark::OpenCollector => vec![diamond(0.15), vec![(-0.8, -0.9), (0.8, -0.9)]],
        PinInsideMark::OpenEmitter => vec![diamond(-0.15), vec![(-0.8, 0.9), (0.8, 0.9)]],
        PinInsideMark::HiZ => vec![vec![(-0.7, 0.6), (0.7, 0.6), (0.0, -0.7), (-0.7, 0.6)]],
    }
}

/// The world-space strokes of `mark` drawn about `center`, a library-space
/// point; `t` takes them to world space. Empty for the Schmitt loop.
pub(super) fn glyph_strokes(
    mark: PinInsideMark,
    center: Point,
    t: &SymbolTransform,
) -> Vec<Vec<Point>> {
    unit_strokes(mark)
        .into_iter()
        .map(|stroke| {
            stroke
                .into_iter()
                .map(|(gx, gy)| {
                    t.apply(Point::new(
                        center.x + gx * PIN_GLYPH_HALF_MM,
                        center.y + gy * PIN_GLYPH_HALF_MM,
                    ))
                })
                .collect()
        })
        .collect()
}
