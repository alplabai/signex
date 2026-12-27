//! Narrow-body SOIC-14 and SOIC-16, the 74HC logic packages. Seen from the
//! top, pin 1 is top left, pins run down the left side and back up the
//! right, as in the stock SOIC-8.
//!
//! Datasheet-derived (#3285, #2479): each land is the maker's recommended
//! land from one concrete part's public data sheet, in mm:
//!
//! - SOIC-14: Texas Instruments SN74HC00, SCLS181H, package D0014A
//!   ("Example board layout"): pad 1.55 x 0.6, 1.27 pitch, rows 5.4 apart
//!   centre to centre. Body 8.55 to 8.75 x 3.8 to 4.0 (8.65 x 3.9 drawn),
//!   1.75 high maximum.
//! - SOIC-16: onsemi MC74HC595A, Rev. 27, case 751B issue M ("Recommended
//!   mounting footprint"): pad 1.12 x 0.58, 1.27 pitch, 6.40 across the
//!   outer pad edges, so rows 5.28 apart centre to centre. Body 9.90 x 3.90
//!   (basic), 1.75 high maximum.
//!
//! The mask opening is 0.05 per side, inside the 0.07 maximum the TI
//! example gives for a non-solder-mask-defined pad. Courtyard: see `land`.

use signex_library::primitive::footprint::Footprint;
use signex_sketch::SketchData;
use signex_sketch::attr::{PadShape, PadSide};
use signex_sketch::plane::{Plane, PlaneKind};

use super::ids::{StockIds, StockKind};
use super::land::{LandSource, finish, mm};
use super::{next_id, smd_pad, stock_timestamp};

const PITCH: f64 = 1.27;
const BODY_W: f64 = 3.9;
const HEIGHT: f64 = 1.75;

/// Source of the SOIC-14 land.
pub static SOURCE_14: LandSource = LandSource {
    part: "SN74HC00 (D package, SOIC-14)",
    maker: "Texas Instruments",
    document: "SCLS181H, package drawing D0014A (4220718/A)",
    revision: "Rev. H, August 2021",
    url: "https://www.ti.com/lit/ds/symlink/sn74hc00.pdf",
    recommended: true,
};

/// Source of the SOIC-16 land.
pub static SOURCE_16: LandSource = LandSource {
    part: "MC74HC595A (SOIC-16)",
    maker: "onsemi",
    document: "MC74HC595A/D, case 751B issue M (98ASB42566B)",
    revision: "Rev. 27, February 2025",
    url: "https://www.onsemi.com/download/data-sheet/pdf/mc74hc595a-d.pdf",
    recommended: true,
};

/// One SOIC land, in mm.
pub struct Spec {
    pub pins: usize,
    /// Body length along the pin rows.
    pub body_len: f64,
    /// Half the row-to-row centre distance.
    row_half: f64,
    /// Pad length along the lead.
    pad_w: f64,
    /// Pad width across the lead.
    pad_h: f64,
}

/// The land of a SOIC kind; `None` for other footprints.
pub fn lookup(kind: StockKind) -> Option<Spec> {
    match kind {
        StockKind::Soic14 => Some(Spec {
            pins: 14,
            body_len: 8.65,
            row_half: 2.7,
            pad_w: 1.55,
            pad_h: 0.6,
        }),
        StockKind::Soic16 => Some(Spec {
            pins: 16,
            body_len: 9.9,
            row_half: 2.64,
            pad_w: 1.12,
            pad_h: 0.58,
        }),
        _ => None,
    }
}

pub fn build(ids: &StockIds, spec: &Spec) -> Footprint {
    let pins = spec.pins;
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
    sketch.parameters.insert("row_half", mm(spec.row_half));
    sketch.parameters.insert("pad_w", mm(spec.pad_w));
    sketch.parameters.insert("pad_h", mm(spec.pad_h));
    sketch.parameters.insert("body_w", mm(BODY_W));
    sketch.parameters.insert("body_h", mm(spec.body_len));

    // Pad `k` of the left column is pin k + 1, running down from the top
    // (the footprint frame's +y is down, docs/LIBRARY_FORMAT.md §4); the
    // right column continues upward, so the numbers turn counter-clockwise
    // seen from the top.
    let half = pins / 2;
    let top = (half as f64 - 1.0) / 2.0;
    for k in 0..pins {
        let (label, x, idx) = if k < half {
            (k + 1, "-row_half", k as f64 - top)
        } else {
            (k + 1, "row_half", top - (k - half) as f64)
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
        [BODY_W, spec.body_len],
        [
            spec.row_half + spec.pad_w / 2.0,
            top * PITCH + spec.pad_h / 2.0,
        ],
        HEIGHT,
    );
    fp.sketch = Some(sketch);
    fp
}
