//! Outline pieces every stock land shares: the courtyard, the fab body
//! rectangle and the 3D body height.
//!
//! The courtyard holds the larger of the body and the copper land plus
//! `COURTYARD_EXCESS` per side, then rounds the full extent up to a whole
//! 0.1 mm, the rule the chip lands follow.
//!
//! Every land added since #3285 names the public maker data sheet it is
//! taken from ([`LandSource`]); the row and the footprint description both
//! carry it.

use signex_library::primitive::footprint::{Footprint, FpGraphic, FpGraphicKind, Polygon};

use super::ids::StockKind;
use super::{crystal, header, screw, soic};

/// Courtyard margin past the larger of body and land, per side, in mm.
pub const COURTYARD_EXCESS: f64 = 0.25;

/// The public maker data sheet a land is taken from (#3285, #2479).
pub struct LandSource {
    /// The concrete part the land was drawn for.
    pub part: &'static str,
    pub maker: &'static str,
    /// Document number or drawing number.
    pub document: &'static str,
    /// Revision and date, as the document states them.
    pub revision: &'static str,
    pub url: &'static str,
    /// True when the copper is the maker's recommended land; false when it
    /// is derived from the maker's drawing (see `docs/STOCK_LIBRARY.md`).
    pub recommended: bool,
}

impl LandSource {
    /// One line naming the source, for a row's document label and the
    /// footprint and row descriptions.
    pub fn label(&self) -> String {
        let how = if self.recommended {
            "maker's recommended land"
        } else {
            "derived from the maker's drawing"
        };
        format!(
            "Land: {} {}, {}, {} ({how})",
            self.maker, self.part, self.document, self.revision
        )
    }
}

/// The data sheet a stock land comes from; `None` for the lands that
/// predate the datasheet rule (chip, SOIC-8, QFN-16, SOT-23, hole, fiducial).
pub fn source(kind: StockKind) -> Option<&'static LandSource> {
    use StockKind::*;
    match kind {
        Soic14 => Some(&soic::SOURCE_14),
        Soic16 => Some(&soic::SOURCE_16),
        Header1x02 | Header1x03 | Header1x04 | Header1x05 | Header1x06 | Header1x07
        | Header1x08 | Header1x09 | Header1x10 => Some(&header::SOURCE_SINGLE),
        Header2x05 | Header2x10 => Some(&header::SOURCE_DUAL),
        Screw1x02 | Screw1x03 => Some(&screw::SOURCE),
        CrystalHc49Smd => Some(&crystal::SOURCE_HC49),
        Crystal3225 => Some(&crystal::SOURCE_3225),
        _ => None,
    }
}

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
