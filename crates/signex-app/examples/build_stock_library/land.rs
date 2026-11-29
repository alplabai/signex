//! Outline pieces every stock land shares: the courtyard, the fab body
//! rectangle and the 3D body height.
//!
//! The courtyard holds the larger of the body and the copper land plus
//! `COURTYARD_EXCESS` per side, then rounds the full extent up to a whole
//! 0.1 mm, the rule the chip lands follow.

use signex_library::primitive::footprint::{Footprint, FpGraphic, FpGraphicKind, Polygon};

/// Courtyard margin past the larger of body and land, per side, in mm.
pub const COURTYARD_EXCESS: f64 = 0.25;

/// Round a half extent up so the full extent is a whole 0.1 mm.
pub fn round_up_tenth(half: f64) -> f64 {
    ((2.0 * half * 10.0 - 1e-6).ceil() / 10.0) / 2.0
}

/// Set the courtyard, the fab body outline and the body height of `fp`.
/// `body` is the full body extent and `land_half` the half extent of the
/// pad copper, both `[x, y]` in mm.
pub fn finish(fp: &mut Footprint, body: [f64; 2], land_half: [f64; 2], height: f64) {
    let (bx, by) = (body[0] / 2.0, body[1] / 2.0);
    let hx = round_up_tenth(bx.max(land_half[0]) + COURTYARD_EXCESS);
    let hy = round_up_tenth(by.max(land_half[1]) + COURTYARD_EXCESS);
    fp.body_3d.height_mm = height as f32;
    fp.courtyard = Polygon::new(vec![[-hx, -hy], [hx, -hy], [hx, hy], [-hx, hy]]);
    fp.fab_f = vec![FpGraphic {
        kind: FpGraphicKind::Rectangle {
            from: [-bx, -by],
            to: [bx, by],
        },
        stroke_width: 0.1,
        filled: false,
        sketch_entity: None,
    }];
}

/// A dimension as a sketch parameter value: `1.27` becomes `1.27mm`.
pub fn mm(v: f64) -> String {
    format!("{v:?}mm")
}
