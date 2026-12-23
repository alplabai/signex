//! Board footprints that still carry a stock land drawn mirrored before
//! 0.0.2 (#4244). Eight stock lands had their pads drawn with +Y up, so they
//! reached the board mirrored; 0.0.2 redrew them with the same names. A
//! board keeps the pads it placed, so a run names each footprint whose pads
//! are still an old land. See `docs/STOCK_LIBRARY.md`, "Multi-pad lands are
//! drawn as seen from the top (0.0.2)".
//!
//! A footprint placed without a library reference keeps only its name and
//! its pads, so the match is by name and pads. The pads are compared in the
//! footprint's own frame, as the board stores them (`pcb_geom::transform`:
//! the turn and the bottom-side mirror are applied when placed, never
//! written into the pads), so the part's rotation and side do not matter.

use signex_types::pcb::{Footprint, Pad, PcbBoard, Point};
use uuid::Uuid;

/// A footprint whose pads are one of the old mirrored stock lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleStockLand {
    pub footprint: Uuid,
    /// The footprint's designator; its id when it has none.
    pub designator: String,
    /// The stock land's name, the footprint's `footprint_id`.
    pub land: &'static str,
}

/// One pad of an old land, in mm, in the column order of the 0.0.1 file's
/// pad table: size x, size y, position x, position y.
pub(crate) struct OldPad {
    pub(crate) number: &'static str,
    pub(crate) size: (f64, f64),
    pub(crate) at: (f64, f64),
}

const fn pad(number: &'static str, size_x: f64, size_y: f64, x: f64, y: f64) -> OldPad {
    OldPad {
        number,
        size: (size_x, size_y),
        at: (x, y),
    }
}

/// A stock land as its 0.0.1 file drew it.
pub(crate) struct OldLand {
    pub(crate) name: &'static str,
    pub(crate) pads: &'static [OldPad],
}

/// The eight lands at 0.0.1, copied from the committed files before the
/// redraw; every pad's rotation was 0 and the anchor (0, 0).
pub(crate) static OLD_LANDS: [OldLand; 8] = [
    OldLand {
        name: "SOIC-8",
        pads: &[
            pad("1", 1.55, 0.6, -2.7, 1.905),
            pad("2", 1.55, 0.6, -2.7, 0.635),
            pad("3", 1.55, 0.6, -2.7, -0.635),
            pad("4", 1.55, 0.6, -2.7, -1.905),
            pad("5", 1.55, 0.6, 2.7, -1.905),
            pad("6", 1.55, 0.6, 2.7, -0.635),
            pad("7", 1.55, 0.6, 2.7, 0.635),
            pad("8", 1.55, 0.6, 2.7, 1.905),
        ],
    },
    OldLand {
        name: "SOIC-14",
        pads: &[
            pad("1", 1.55, 0.6, -2.7, 3.81),
            pad("2", 1.55, 0.6, -2.7, 2.54),
            pad("3", 1.55, 0.6, -2.7, 1.27),
            pad("4", 1.55, 0.6, -2.7, 0.0),
            pad("5", 1.55, 0.6, -2.7, -1.27),
            pad("6", 1.55, 0.6, -2.7, -2.54),
            pad("7", 1.55, 0.6, -2.7, -3.81),
            pad("8", 1.55, 0.6, 2.7, -3.81),
            pad("9", 1.55, 0.6, 2.7, -2.54),
            pad("10", 1.55, 0.6, 2.7, -1.27),
            pad("11", 1.55, 0.6, 2.7, 0.0),
            pad("12", 1.55, 0.6, 2.7, 1.27),
            pad("13", 1.55, 0.6, 2.7, 2.54),
            pad("14", 1.55, 0.6, 2.7, 3.81),
        ],
    },
    OldLand {
        name: "SOIC-16",
        pads: &[
            pad("1", 1.12, 0.58, -2.64, 4.445),
            pad("2", 1.12, 0.58, -2.64, 3.175),
            pad("3", 1.12, 0.58, -2.64, 1.905),
            pad("4", 1.12, 0.58, -2.64, 0.635),
            pad("5", 1.12, 0.58, -2.64, -0.635),
            pad("6", 1.12, 0.58, -2.64, -1.905),
            pad("7", 1.12, 0.58, -2.64, -3.175),
            pad("8", 1.12, 0.58, -2.64, -4.445),
            pad("9", 1.12, 0.58, 2.64, -4.445),
            pad("10", 1.12, 0.58, 2.64, -3.175),
            pad("11", 1.12, 0.58, 2.64, -1.905),
            pad("12", 1.12, 0.58, 2.64, -0.635),
            pad("13", 1.12, 0.58, 2.64, 0.635),
            pad("14", 1.12, 0.58, 2.64, 1.905),
            pad("15", 1.12, 0.58, 2.64, 3.175),
            pad("16", 1.12, 0.58, 2.64, 4.445),
        ],
    },
    OldLand {
        name: "QFN-16",
        pads: &[
            pad("1", 0.6, 0.3, -1.6, 0.75),
            pad("2", 0.6, 0.3, -1.6, 0.25),
            pad("3", 0.6, 0.3, -1.6, -0.25),
            pad("4", 0.6, 0.3, -1.6, -0.75),
            pad("5", 0.3, 0.6, -0.75, -1.6),
            pad("6", 0.3, 0.6, -0.25, -1.6),
            pad("7", 0.3, 0.6, 0.25, -1.6),
            pad("8", 0.3, 0.6, 0.75, -1.6),
            pad("9", 0.6, 0.3, 1.6, -0.75),
            pad("10", 0.6, 0.3, 1.6, -0.25),
            pad("11", 0.6, 0.3, 1.6, 0.25),
            pad("12", 0.6, 0.3, 1.6, 0.75),
            pad("13", 0.3, 0.6, 0.75, 1.6),
            pad("14", 0.3, 0.6, 0.25, 1.6),
            pad("15", 0.3, 0.6, -0.25, 1.6),
            pad("16", 0.3, 0.6, -0.75, 1.6),
        ],
    },
    OldLand {
        name: "SOT-23",
        pads: &[
            pad("1", 0.8, 0.9, -0.95, -1.0),
            pad("2", 0.8, 0.9, 0.95, -1.0),
            pad("3", 0.8, 0.9, 0.0, 1.0),
        ],
    },
    OldLand {
        name: "Crystal-3225-4Pad",
        pads: &[
            pad("1", 1.3, 1.05, -1.15, -0.875),
            pad("2", 1.3, 1.05, 1.15, -0.875),
            pad("3", 1.3, 1.05, 1.15, 0.875),
            pad("4", 1.3, 1.05, -1.15, 0.875),
        ],
    },
    OldLand {
        name: "PinHeader-2x05-P2.54mm",
        pads: &[
            pad("1", 1.7, 1.7, -1.27, 5.08),
            pad("2", 1.7, 1.7, 1.27, 5.08),
            pad("3", 1.7, 1.7, -1.27, 2.54),
            pad("4", 1.7, 1.7, 1.27, 2.54),
            pad("5", 1.7, 1.7, -1.27, 0.0),
            pad("6", 1.7, 1.7, 1.27, 0.0),
            pad("7", 1.7, 1.7, -1.27, -2.54),
            pad("8", 1.7, 1.7, 1.27, -2.54),
            pad("9", 1.7, 1.7, -1.27, -5.08),
            pad("10", 1.7, 1.7, 1.27, -5.08),
        ],
    },
    OldLand {
        name: "PinHeader-2x10-P2.54mm",
        pads: &[
            pad("1", 1.7, 1.7, -1.27, 11.43),
            pad("2", 1.7, 1.7, 1.27, 11.43),
            pad("3", 1.7, 1.7, -1.27, 8.89),
            pad("4", 1.7, 1.7, 1.27, 8.89),
            pad("5", 1.7, 1.7, -1.27, 6.35),
            pad("6", 1.7, 1.7, 1.27, 6.35),
            pad("7", 1.7, 1.7, -1.27, 3.81),
            pad("8", 1.7, 1.7, 1.27, 3.81),
            pad("9", 1.7, 1.7, -1.27, 1.27),
            pad("10", 1.7, 1.7, 1.27, 1.27),
            pad("11", 1.7, 1.7, -1.27, -1.27),
            pad("12", 1.7, 1.7, 1.27, -1.27),
            pad("13", 1.7, 1.7, -1.27, -3.81),
            pad("14", 1.7, 1.7, 1.27, -3.81),
            pad("15", 1.7, 1.7, -1.27, -6.35),
            pad("16", 1.7, 1.7, 1.27, -6.35),
            pad("17", 1.7, 1.7, -1.27, -8.89),
            pad("18", 1.7, 1.7, 1.27, -8.89),
            pad("19", 1.7, 1.7, -1.27, -11.43),
            pad("20", 1.7, 1.7, 1.27, -11.43),
        ],
    },
];

/// Each footprint of `board` that still has an old mirrored stock land, in
/// board order.
pub fn stale_stock_lands(board: &PcbBoard) -> Vec<StaleStockLand> {
    (board.footprints.iter())
        .filter_map(|footprint| {
            let land = old_stock_land(footprint)?;
            let designator = match footprint.reference.trim() {
                "" => footprint.uuid.to_string(),
                named => named.to_string(),
            };
            Some(StaleStockLand {
                footprint: footprint.uuid,
                designator,
                land,
            })
        })
        .collect()
}

/// The old land `footprint` has: its name is the land's and its pads are
/// the land's pads, each number once, at the same place and size to the
/// micrometre. A land with any pad added, removed, moved, resized or
/// turned is not.
pub fn old_stock_land(footprint: &Footprint) -> Option<&'static str> {
    let land = (OLD_LANDS.iter()).find(|land| land.name == footprint.footprint_id)?;
    let same = footprint.pads.len() == land.pads.len()
        && (land.pads.iter()).all(|old| one_pad_matches(&footprint.pads, old));
    same.then_some(land.name)
}

/// Whether exactly one of `pads` has `old`'s number, and that pad is at
/// `old`'s place with its size, unturned as every old pad was.
fn one_pad_matches(pads: &[Pad], old: &OldPad) -> bool {
    let mut numbered = pads.iter().filter(|pad| pad.number == old.number);
    let (Some(pad), None) = (numbered.next(), numbered.next()) else {
        return false;
    };
    same_point(pad.position, old.at)
        && same_point(pad.size, old.size)
        && pad.rotation.rem_euclid(360.0) == 0.0
}

/// The one "same point" of the model: the 1 µm key (`Point::um_key`).
fn same_point(point: Point, (x, y): (f64, f64)) -> bool {
    point.um_key() == Point::new(x, y).um_key()
}
