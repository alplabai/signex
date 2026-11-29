//! Narrow-body SOIC-14 and SOIC-16 (JEDEC MS-012), the 74HC logic
//! packages. Pin 1 is top left, pins run down the left side and back up
//! the right, as in the stock SOIC-8.
//!
//! Held (#3285): unverified against the standards, so the ids are in
//! `HELD_IDS` and the generator writes no file for this land.
//!
//! Outline from JEDEC MS-012 (variation AB, 14 leads; AC, 16 leads). Land
//! from the IPC-7351B gull-wing formula at level B (nominal), in mm; the
//! inputs and the arithmetic are tabulated in `docs/STOCK_LIBRARY.md`:
//!
//! ```text
//! Z = Lmin + 2 Jt + sqrt(CL^2 + F^2 + P^2)          = 6.92  (outer)
//! G = Smax - 2 Jh - sqrt(CS^2 + F^2 + P^2)          = 2.56  (inner)
//! X = Wmin + 2 Js + sqrt(CW^2 + F^2 + P^2)          = 0.61  (width)
//! pad length (Z - G) / 2 = 2.18, centre (Z + G) / 2 = 4.74 (rows 4.74 apart)
//! ```
//!
//! The stock SOIC-8 keeps its older 1.55 x 0.6 pads on rows 5.4 apart; the
//! formula gives a longer pad for MS-012 because the lead foot tolerance
//! (0.40 to 1.27) is wide. Courtyard: see `land`.

use signex_library::primitive::footprint::Footprint;
use signex_sketch::SketchData;
use signex_sketch::attr::{PadShape, PadSide};
use signex_sketch::plane::{Plane, PlaneKind};

use super::ids::{StockIds, StockKind};
use super::land::{finish, mm};
use super::{next_id, smd_pad, stock_timestamp};

const PITCH: f64 = 1.27;
const ROW_HALF: f64 = 2.37;
const PAD_W: f64 = 2.18;
const PAD_H: f64 = 0.61;
const BODY_W: f64 = 3.9;
const HEIGHT: f64 = 1.75;

/// Pin count and body length of a SOIC kind; `None` for other footprints.
pub fn lookup(kind: StockKind) -> Option<(usize, f64)> {
    match kind {
        StockKind::Soic14 => Some((14, 8.65)),
        StockKind::Soic16 => Some((16, 9.9)),
        _ => None,
    }
}

pub fn build(ids: &StockIds, pins: usize, body_len: f64) -> Footprint {
    let mut fp = Footprint::with_identity(
        format!("SOIC-{pins}"),
        ids.footprint_uuid(),
        stock_timestamp(),
    );
    let plane = ids.plane_id();
    let mut eids = ids.entity_ids();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };
    sketch.parameters.insert("pad_pitch", mm(PITCH));
    sketch.parameters.insert("row_half", mm(ROW_HALF));
    sketch.parameters.insert("pad_w", mm(PAD_W));
    sketch.parameters.insert("pad_h", mm(PAD_H));
    sketch.parameters.insert("body_w", mm(BODY_W));
    sketch.parameters.insert("body_h", mm(body_len));

    // Pad `k` of the left column is pin k + 1; the right column continues
    // upward, so pin `half + 1 + k` sits at the mirrored height.
    let half = pins / 2;
    let top = (half as f64 - 1.0) / 2.0;
    for k in 0..pins {
        let (label, x, idx) = if k < half {
            (k + 1, "-row_half", top - k as f64)
        } else {
            (k + 1, "row_half", (k - half) as f64 - top)
        };
        let e = smd_pad(
            next_id(&mut eids),
            plane,
            0.0,
            0.0,
            &label.to_string(),
            "pad_w",
            "pad_h",
            Some(x),
            Some(&format!("{idx} * pad_pitch")),
            None,
            PadSide::Top,
            PadShape::Rect,
            Some("0.05mm"),
            Some("0mm"),
        );
        sketch.entities.push(e);
    }

    finish(
        &mut fp,
        [BODY_W, body_len],
        [ROW_HALF + PAD_W / 2.0, top * PITCH + PAD_H / 2.0],
        HEIGHT,
    );
    fp.sketch = Some(sketch);
    fp
}
