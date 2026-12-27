//! Through-hole 2.54 mm pin headers, 1xN and 2xN, authored from one table.
//!
//! Pad 1 is square, the rest round. A single row runs along the Y axis with
//! pin 1 at the +Y end, the bottom seen from the top; a dual row numbers
//! 1, 2 on the top row seen from the top (odd left, even right), the
//! numbering of the stock `Conn_2xN` symbols.
//!
//! Datasheet-derived (#3285, #2479), in mm, from the Harwin M20 customer
//! information sheets M20-999XXXX (single row, issue 23) and M20-998XXXX
//! (dual row, issue 24), both dated 17.12.18:
//! - hole: the maker's recommended PCB mounting hole, 1.02 +/- 0.05;
//! - pin 0.64 +/- 0.02 square (diagonal at most 0.66 x sqrt(2) = 0.93, so
//!   the smallest hole, 0.97, still clears it);
//! - pad: derived, as the drawing gives none: largest hole 1.07 plus a
//!   0.30 annular ring per side = 1.67, rounded up to 1.70.
//!
//! The housing (2.54 per contact along the row, 2.54 deep per row, 2.54
//! high) is an envelope for the courtyard and 3D view, not copper.

use signex_library::primitive::footprint::Footprint;
use signex_sketch::SketchData;
use signex_sketch::attr::{DrillSpec, PadKind, PadShape, PadSide};
use signex_sketch::plane::{Plane, PlaneKind};

use super::ids::{StockIds, StockKind};
use super::land::{LandSource, finish, mm};
use super::{next_id, smd_pad, stock_timestamp};

const PITCH: f64 = 2.54;
const PAD: f64 = 1.7;
const HOLE: f64 = 1.02;
const HOUSING_HEIGHT: f64 = 2.54;

/// Source of the single-row header lands.
pub static SOURCE_SINGLE: LandSource = LandSource {
    part: "M20-999 series (2.54 mm single-row vertical pin header)",
    maker: "Harwin",
    document: "customer information sheet M20-999XXXX (DRG-00479)",
    revision: "issue 23, 17.12.18",
    url: "https://content.harwin.com/m/0df15f6e0f9f48e2/original/DRG-00479-Technical-Drawing-Datasheet-M20-999-pdf.pdf",
    recommended: false,
};

/// Source of the dual-row header lands.
pub static SOURCE_DUAL: LandSource = LandSource {
    part: "M20-998 series (2.54 mm dual-row vertical pin header)",
    maker: "Harwin",
    document: "customer information sheet M20-998XXXX (DRG-00478)",
    revision: "issue 24, 17.12.18",
    url: "https://content.harwin.com/asset/1590d228-db5c-4836-ab0c-0f146730b624/DRG-00478-Technical-Drawing-Datasheet-M20-998-pdf.pdf",
    recommended: false,
};

/// One header land: a grid of `rows` x `cols` pads.
pub struct Spec {
    pub name: String,
    /// Pad rows down the Y axis.
    pub rows: usize,
    /// 1 or 2 pads per row.
    pub cols: usize,
}

fn header(rows: usize, cols: usize) -> Spec {
    let kind = if cols == 1 { "1x" } else { "2x" };
    Spec {
        name: format!("PinHeader-{kind}{rows:02}-P2.54mm"),
        rows,
        cols,
    }
}

/// The land of a header kind; `None` for the others.
pub fn lookup(kind: StockKind) -> Option<Spec> {
    use StockKind::*;
    Some(match kind {
        Header1x02 => header(2, 1),
        Header1x03 => header(3, 1),
        Header1x04 => header(4, 1),
        Header1x05 => header(5, 1),
        Header1x06 => header(6, 1),
        Header1x07 => header(7, 1),
        Header1x08 => header(8, 1),
        Header1x09 => header(9, 1),
        Header1x10 => header(10, 1),
        Header2x05 => header(5, 2),
        Header2x10 => header(10, 2),
        _ => return None,
    })
}

pub fn build(ids: &StockIds, spec: &Spec) -> Footprint {
    let mut fp = Footprint::with_identity(&spec.name, ids.footprint_uuid(), stock_timestamp());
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
    sketch.parameters.insert("pad_dia", mm(PAD));
    sketch.parameters.insert("drill_dia", mm(HOLE));

    // The footprint frame's +y is down (docs/LIBRARY_FORMAT.md §4): a dual
    // row starts at the top (-y); a single row has pin 1 at the +y end.
    let top = (spec.rows as f64 - 1.0) / 2.0;
    for row in 0..spec.rows {
        let idx = if spec.cols == 1 {
            top - row as f64
        } else {
            row as f64 - top
        };
        for col in 0..spec.cols {
            let number = row * spec.cols + col + 1;
            let x = match (spec.cols, col) {
                (1, _) => None,
                (_, 0) => Some("-0.5 * pad_pitch"),
                _ => Some("0.5 * pad_pitch"),
            };
            let shape = if number == 1 {
                PadShape::Rect
            } else {
                PadShape::Round
            };
            let mut e = smd_pad(
                next_id(&mut eids),
                plane,
                0.0,
                0.0,
                &number.to_string(),
                "pad_dia",
                "pad_dia",
                x,
                Some(&format!("{idx} * pad_pitch")),
                None,
                PadSide::All,
                shape,
                Some("0.05mm"),
                None,
            );
            if let Some(pad) = e.pad.as_mut() {
                pad.kind = PadKind::Tht;
                pad.drill = Some(DrillSpec {
                    diameter_expr: "drill_dia".into(),
                    slot_length_expr: None,
                    plated: true,
                });
            }
            sketch.entities.push(e);
        }
    }

    let land_half = [
        (spec.cols as f64 - 1.0) * PITCH / 2.0 + PAD / 2.0,
        top * PITCH + PAD / 2.0,
    ];
    finish(
        &mut fp,
        [PITCH * spec.cols as f64, PITCH * spec.rows as f64],
        land_half,
        HOUSING_HEIGHT,
    );
    fp.sketch = Some(sketch);
    fp
}
