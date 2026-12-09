//! The filled shapes of the pixel goldens (#199), in mm at 12 px/mm, and the
//! outline scene's ring at 4 px/mm.

use crate::primitive::polygon::GpuPolygon;

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

/// A turned rectangle, a thin triangle, a concave polygon with its outline, a
/// translucent triangle over the first, and a rectangle with a thin outline
/// that is on no whole pixel.
pub(super) fn filled_shapes() -> Vec<GpuPolygon> {
    let fill = |vertices: &[[f32; 2]], fill_color| GpuPolygon {
        vertices: vertices.to_vec(),
        fill_color,
        ..GpuPolygon::default()
    };
    vec![
        fill(
            &[[1.2, 0.8], [4.6, 1.9], [3.9, 4.1], [0.5, 3.0]],
            [0.2, 0.7, 0.9, 1.0],
        ),
        fill(&[[5.5, 0.7], [10.0, 2.6], [9.9, 2.9]], WHITE),
        GpuPolygon {
            stroke_color: Some(WHITE),
            stroke_width: 0.2,
            ..fill(
                &[[6.0, 4.0], [10.0, 5.1], [7.6, 6.0], [8.3, 8.1]],
                [0.9, 0.2, 0.2, 1.0],
            )
        },
        fill(&[[2.2, 2.0], [5.2, 3.4], [2.6, 5.4]], [0.9, 0.8, 0.2, 0.5]),
        GpuPolygon {
            stroke_color: Some([0.0, 1.0, 0.0, 1.0]),
            stroke_width: 0.12,
            ..fill(
                &[[0.73, 6.41], [4.61, 6.41], [4.61, 9.87], [0.73, 9.87]],
                [0.2, 0.2, 0.2, 1.0],
            )
        },
    ]
}

/// The scene of [`super::GoldenScene::OutlineMsaa`]: a rectangle with a
/// step under a pixel at one corner, outlined 0.2 mm wide with no fill. The
/// ring is (0,0), (10,0), (10,5), (0.08,5), (0.08,4.9), (0,4.9) mm, moved
/// 2.1 mm in from the edges of the target, so that no edge is on a pixel
/// boundary and the snap has no tie to break.
pub(super) fn stepped_outline() -> Vec<GpuPolygon> {
    outline(&[
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 5.0],
        [0.08, 5.0],
        [0.08, 4.9],
        [0.0, 4.9],
    ])
}

/// The scene of [`super::GoldenScene::OutlineMsaaTurned`]: the ring (0,0),
/// (5,0), (0,0) mm, a 5 mm outline with no height, moved 2.1 mm in like
/// [`stepped_outline`].
pub(super) fn flat_outline() -> Vec<GpuPolygon> {
    outline(&[[0.0, 0.0], [5.0, 0.0], [0.0, 0.0]])
}

/// A white outline 0.2 mm wide with no fill.
fn outline(ring: &[[f32; 2]]) -> Vec<GpuPolygon> {
    vec![GpuPolygon {
        vertices: ring.iter().map(|[x, y]| [x + 2.1, y + 2.1]).collect(),
        stroke_color: Some(WHITE),
        stroke_width: 0.2,
        ..GpuPolygon::default()
    }]
}
