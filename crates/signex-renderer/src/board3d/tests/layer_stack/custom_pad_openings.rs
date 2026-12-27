//! #4311: the 3D view's mask opens a custom pad at its outline offset by
//! its expansion, as the mask Gerber flashes it.

use signex_types::pcb_pad_mask::MaskValue;

use super::*;

/// U1's pad made a custom pad of `corners` (pad-local mm) with its own
/// solder expansion `mm`.
fn custom_of(corners: &[(f64, f64)], mm: f64) -> impl FnOnce(&mut Pad) {
    let outline: Vec<Point> = corners.iter().map(|&(x, y)| Point::new(x, y)).collect();
    move |pad: &mut Pad| {
        pad.shape = PadShape::Custom;
        pad.custom_outline = outline;
        pad.mask.solder = Some(MaskValue::Length { mm });
    }
}

/// Whether `silk` inks the silk line across U1 (y 10) at `x` mm.
fn inked_at(silk: &[pcb_geom::Polygon], x: f64) -> bool {
    let at = PointNm::new((x * 1e6).round() as i64, -10_000_000);
    silk.iter().any(|piece| piece.contains_point(at))
}

const SQUARE: [(f64, f64); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];

/// An L of 0.2 mm arms in the 2 x 2 mm box: -0.15 mm leaves U1's box
/// open and shrinks the arms to nothing.
const THIN_L: [(f64, f64); 6] = [
    (-1.0, -1.0),
    (1.0, -1.0),
    (1.0, -0.8),
    (-0.8, -0.8),
    (-0.8, 1.0),
    (-1.0, 1.0),
];

/// The square's edge is at x 11; grown 0.5 mm, its opening clears the
/// silk at 11.3 that the drawn outline leaves inked.
#[test]
fn a_grown_custom_pad_opens_the_mask_past_its_outline() {
    let (drawn, _) = silk_across_u1(custom_of(&SQUARE, 0.0));
    assert!(inked_at(&drawn, 11.3), "outside the drawn outline");
    let (grown, _) = silk_across_u1(custom_of(&SQUARE, 0.5));
    assert!(!inked_at(&grown, 11.3), "inside the grown opening");
}

/// The L's arm crosses the silk line at x 9 to 9.2: drawn, it clears the
/// silk there; shrunk to nothing, there is no opening and the silk stays.
#[test]
fn a_custom_pad_shrunk_to_nothing_opens_no_mask() {
    let (drawn, _) = silk_across_u1(custom_of(&THIN_L, 0.0));
    assert!(!inked_at(&drawn, 9.1), "the drawn arm clears the silk");
    let (vanished, _) = silk_across_u1(custom_of(&THIN_L, -0.15));
    assert!(inked_at(&vanished, 9.1), "no opening to clear the silk");
}
