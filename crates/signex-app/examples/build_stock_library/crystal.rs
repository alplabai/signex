//! Crystal lands: HC-49/US SMD (two pads) and 3.2 x 2.5 mm ceramic (four
//! pads).
//!
//! Datasheet-derived (#3285, #2479): both are the maker's recommended land,
//! in mm, from Abracon's public data sheets:
//! - HC-49/US SMD: ABLS series, drawing 450669 rev. AD, issued 7 Sept.
//!   2022, "Recommended land pattern": pad 5.6 x 2.1, 9.5 centre to centre.
//!   Body 11.4 +/- 0.2 x 4.7 +/- 0.15, 4.2 high maximum; the leads span
//!   12.7 +/- 0.6. Pads 1 and 2 left and right.
//! - 3225: ABM8 series, revised 07-29-20, "Recommended land pattern":
//!   pad 1.3 x 1.05, 1.0 apart across X and 0.7 apart across Y, so centres
//!   at +/-1.15 and +/-0.875. Body 3.2 +/- 0.2 x 2.5 +/- 0.2, 0.80 high
//!   maximum. Top view: pad 1 bottom left, 2 bottom right, 3 top right,
//!   4 top left; the crystal is between pads 1 and 3, pads 2 and 4 are the
//!   lid (GND).
//!
//! The stock `Crystal` symbol has pins 1 and 2: on the 3225 land its row
//! maps pin 2 to pad 3 (see `rows`). Courtyard: see `land`.

use signex_library::primitive::footprint::Footprint;
use signex_sketch::SketchData;
use signex_sketch::attr::{PadShape, PadSide};
use signex_sketch::plane::{Plane, PlaneKind};

use super::ids::{StockIds, StockKind};
use super::land::{LandSource, finish, mm};
use super::{next_id, smd_pad, stock_timestamp};

/// The shape a crystal land's description starts with; `None` for the
/// other kinds.
pub fn shape(kind: StockKind) -> Option<&'static str> {
    match kind {
        StockKind::CrystalHc49Smd => Some("HC-49/US SMD crystal, two pads."),
        StockKind::Crystal3225 => Some(
            "3.2 x 2.5 mm crystal, four pads; terminals on pads 1 and 3, pads 2 and 4 are the lid.",
        ),
        _ => None,
    }
}

/// Source of the HC-49/US SMD land.
pub static SOURCE_HC49: LandSource = LandSource {
    part: "ABLS (HC-49/US SMD crystal)",
    maker: "Abracon",
    document: "ABLS series data sheet, drawing 450669",
    revision: "rev. AD, issued Sept. 7, 2022",
    url: "https://abracon.com/Resonators/ABLS.pdf",
    recommended: true,
};

/// Source of the 3225 land.
pub static SOURCE_3225: LandSource = LandSource {
    part: "ABM8 (3.2 x 2.5 mm ceramic SMD crystal)",
    maker: "Abracon",
    document: "ABM8 series data sheet",
    revision: "revised 07-29-20",
    url: "https://abracon.com/Resonators/ABM8.pdf",
    recommended: true,
};

/// A fresh sketch on the board-top plane of `ids`.
fn sketch_for(ids: &StockIds) -> SketchData {
    SketchData {
        planes: vec![Plane {
            id: ids.plane_id(),
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    }
}

/// HC-49/US SMD: two pads on the X axis, pad 1 on the left.
pub fn build_hc49_smd(ids: &StockIds) -> Footprint {
    const PAD_W: f64 = 5.6;
    const PAD_H: f64 = 2.1;
    const PAD_HALF: f64 = 4.75;
    let mut fp =
        Footprint::with_identity("Crystal-HC49-SMD", ids.footprint_uuid(), stock_timestamp());
    let plane = ids.plane_id();
    let mut eids = ids.entity_ids();
    let mut sketch = sketch_for(ids);
    sketch.parameters.insert("pad_half", mm(PAD_HALF));
    sketch.parameters.insert("pad_w", mm(PAD_W));
    sketch.parameters.insert("pad_h", mm(PAD_H));
    for (label, x) in [("1", "-pad_half"), ("2", "pad_half")] {
        let e = smd_pad(
            next_id(&mut eids),
            plane,
            0.0,
            0.0,
            label,
            "pad_w",
            "pad_h",
            Some(x),
            None,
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
        [11.4, 4.7],
        [PAD_HALF + PAD_W / 2.0, PAD_H / 2.0],
        4.2,
    );
    fp.sketch = Some(sketch);
    fp
}

/// 3.2 x 2.5 mm, four pads numbered counter-clockwise from bottom left,
/// seen from the top; the crystal pads 1 and 3 are on one diagonal.
pub fn build_3225(ids: &StockIds) -> Footprint {
    const PAD_W: f64 = 1.3;
    const PAD_H: f64 = 1.05;
    const X_HALF: f64 = 1.15;
    const Y_HALF: f64 = 0.875;
    let mut fp =
        Footprint::with_identity("Crystal-3225-4Pad", ids.footprint_uuid(), stock_timestamp());
    let plane = ids.plane_id();
    let mut eids = ids.entity_ids();
    let mut sketch = sketch_for(ids);
    sketch.parameters.insert("x_half", mm(X_HALF));
    sketch.parameters.insert("y_half", mm(Y_HALF));
    sketch.parameters.insert("pad_w", mm(PAD_W));
    sketch.parameters.insert("pad_h", mm(PAD_H));
    // The footprint frame's +y is down (docs/LIBRARY_FORMAT.md §4), so the
    // bottom row is +y_half.
    let pads = [
        ("1", "-x_half", "y_half"),
        ("2", "x_half", "y_half"),
        ("3", "x_half", "-y_half"),
        ("4", "-x_half", "-y_half"),
    ];
    for (label, x, y) in pads {
        let e = smd_pad(
            next_id(&mut eids),
            plane,
            0.0,
            0.0,
            label,
            "pad_w",
            "pad_h",
            Some(x),
            Some(y),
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
        [3.2, 2.5],
        [X_HALF + PAD_W / 2.0, Y_HALF + PAD_H / 2.0],
        0.8,
    );
    fp.sketch = Some(sketch);
    fp
}
