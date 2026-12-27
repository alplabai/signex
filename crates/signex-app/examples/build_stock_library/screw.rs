//! Through-hole 5.08 mm PCB screw terminals, 2 and 3 ways.
//!
//! Datasheet-derived (#3285, #2479), in mm, from the Same Sky (formerly
//! CUI Devices) TB007-508 terminal block data sheet, rev. 1.04, 09/12/2024,
//! "PCB layout" and "Section A-A":
//! - pitch 5.08; hole 1.60, the maker's PCB layout hole (no tolerance given);
//! - pin 1.00 x 0.80 (diagonal 1.28, inside the 1.60 hole);
//! - pad: derived, as the layout gives none: hole 1.60 plus a 0.30 annular
//!   ring per side = 2.20; pad 1 square, the rest round;
//! - body 5.08 per way long, 10.25 deep, 14.00 high; the pin row sits 4.90
//!   from the rear face and 5.35 from the wire-entry face.
//!
//! The origin is the body centre. Pads run along the X axis with pin 1 at
//! -X, the left seen from the top. The footprint frame's +Y is down
//! (docs/LIBRARY_FORMAT.md §4): the wire entry faces -Y, and the pin row
//! sits 0.225 toward +Y, the rear face (10.25 / 2 - 4.90). The courtyard
//! holds the body (the interlock tab on one end, 0.60, is left out) plus
//! 0.25 per side.

use signex_library::primitive::footprint::Footprint;
use signex_sketch::SketchData;
use signex_sketch::attr::{DrillSpec, PadKind, PadShape, PadSide};
use signex_sketch::plane::{Plane, PlaneKind};

use super::ids::{StockIds, StockKind};
use super::land::{LandSource, finish, mm};
use super::{next_id, smd_pad, stock_timestamp};

const PITCH: f64 = 5.08;
const PAD: f64 = 2.2;
const HOLE: f64 = 1.6;
const BODY_DEPTH: f64 = 10.25;
/// Pin row offset from the body centre toward the rear face (+Y):
/// 10.25 / 2 - 4.90 (pin row to rear face).
const ROW_Y: f64 = 0.225;
const HEIGHT: f64 = 14.0;

/// Source of the screw terminal lands.
pub static SOURCE: LandSource = LandSource {
    part: "TB007-508 series (5.08 mm screw terminal block)",
    maker: "Same Sky (formerly CUI Devices)",
    document: "TB007-508 data sheet",
    revision: "rev. 1.04, 09/12/2024",
    url: "https://www.sameskydevices.com/product/resource/tb007-508.pdf",
    recommended: false,
};

/// Number of ways of a screw terminal kind; `None` for the others.
pub fn lookup(kind: StockKind) -> Option<usize> {
    match kind {
        StockKind::Screw1x02 => Some(2),
        StockKind::Screw1x03 => Some(3),
        _ => None,
    }
}

pub fn build(ids: &StockIds, ways: usize) -> Footprint {
    let mut fp = Footprint::with_identity(
        format!("TerminalBlock-1x{ways:02}-P5.08mm"),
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
    sketch.parameters.insert("pad_dia", mm(PAD));
    sketch.parameters.insert("drill_dia", mm(HOLE));
    sketch.parameters.insert("row_y", mm(ROW_Y));

    let left = (ways as f64 - 1.0) / 2.0;
    for k in 0..ways {
        let number = k + 1;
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
            Some(&format!("{} * pad_pitch", k as f64 - left)),
            Some("row_y"),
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

    finish(
        &mut fp,
        [PITCH * ways as f64, BODY_DEPTH],
        [left * PITCH + PAD / 2.0, ROW_Y + PAD / 2.0],
        HEIGHT,
    );
    fp.sketch = Some(sketch);
    fp
}
