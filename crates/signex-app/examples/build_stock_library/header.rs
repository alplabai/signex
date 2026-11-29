//! Through-hole 2.54 mm pin headers, 1xN and 2xN, authored from one table.
//!
//! Held (#3285): unverified against the standards, so the ids are in
//! `HELD_IDS` and the generator writes no file for these lands.
//!
//! Pad 1 is square, the rest round. A single row runs down the Y axis with
//! pin 1 on top; a dual row numbers 1, 2 on the top row (odd left, even
//! right), the numbering of the stock `Conn_2xN` symbols.
//!
//! Copper and hole, in mm, from the IPC-7251 through-hole land rules at
//! level B (nominal); the inputs and the derivation are tabulated in
//! `docs/STOCK_LIBRARY.md`:
//! - pin 0.64 square, diagonal 0.64 x sqrt(2) = 0.905;
//! - hole = diagonal + 0.20 = 1.105, drilled 1.10 (rounded down, so the
//!   clearance is 0.195, under the 0.20 allowance: the land stays held for
//!   the #3285 check);
//! - pad = hole + 2 x 0.30 annular ring = 1.70.
//!
//! The housing outline (2.54 per row, 2.5 high) is an envelope for the
//! courtyard and 3D view, not copper.

use signex_library::primitive::footprint::Footprint;
use signex_sketch::SketchData;
use signex_sketch::attr::{DrillSpec, PadKind, PadShape, PadSide};
use signex_sketch::plane::{Plane, PlaneKind};

use super::ids::{StockIds, StockKind};
use super::land::{finish, mm};
use super::{next_id, smd_pad, stock_timestamp};

const PITCH: f64 = 2.54;
const PAD: f64 = 1.7;
const HOLE: f64 = 1.1;
const HOUSING_HEIGHT: f64 = 2.5;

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

    let top = (spec.rows as f64 - 1.0) / 2.0;
    for row in 0..spec.rows {
        let idx = top - row as f64;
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
