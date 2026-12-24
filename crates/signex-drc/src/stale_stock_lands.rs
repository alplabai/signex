//! Board footprints that still carry a stock land drawn mirrored before
//! 0.0.2 (#4244). Eight stock lands had their pads drawn with +Y up, so they
//! reached the board mirrored; 0.0.2 redrew them with the same names. A
//! board keeps the pads it placed, so a run names each footprint whose pads
//! are still an old land. See `docs/STOCK_LIBRARY.md`, "Multi-pad lands are
//! drawn as seen from the top (0.0.2)".
//!
//! A footprint placed without a library reference keeps only its name and
//! its pads, so the match is by name and pad places. The pads are compared
//! in the footprint's own frame, as the board stores them
//! (`pcb_geom::transform`: the turn and the bottom-side mirror are applied
//! when placed, never written into the pads), so the part's rotation and
//! side do not matter.

use signex_types::pcb::{Footprint, Pad, PcbBoard, Point};
use uuid::Uuid;

/// A footprint whose pads are one of the old mirrored stock lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleStockLand {
    pub footprint: Uuid,
    /// The footprint's designator; its id when it has none.
    pub designator: String,
    /// The stock land's name: the footprint's `footprint_id`, less a copy's
    /// ` (N)` suffix.
    pub land: &'static str,
}

/// One pad of an old land: its number and its place, x and y in mm. The
/// match does not read a pad's size, so the table leaves it out.
pub(crate) struct OldPad {
    pub(crate) number: &'static str,
    pub(crate) at: (f64, f64),
}

const fn pad(number: &'static str, x: f64, y: f64) -> OldPad {
    OldPad { number, at: (x, y) }
}

/// A stock land as its 0.0.1 file drew it.
pub(crate) struct OldLand {
    pub(crate) name: &'static str,
    pub(crate) pads: &'static [OldPad],
}

/// The eight lands at 0.0.1, pad numbers and places copied from the
/// committed files before the redraw (the anchor was (0, 0)).
pub(crate) static OLD_LANDS: [OldLand; 8] = [
    OldLand {
        name: "SOIC-8",
        pads: &[
            pad("1", -2.7, 1.905),
            pad("2", -2.7, 0.635),
            pad("3", -2.7, -0.635),
            pad("4", -2.7, -1.905),
            pad("5", 2.7, -1.905),
            pad("6", 2.7, -0.635),
            pad("7", 2.7, 0.635),
            pad("8", 2.7, 1.905),
        ],
    },
    OldLand {
        name: "SOIC-14",
        pads: &[
            pad("1", -2.7, 3.81),
            pad("2", -2.7, 2.54),
            pad("3", -2.7, 1.27),
            pad("4", -2.7, 0.0),
            pad("5", -2.7, -1.27),
            pad("6", -2.7, -2.54),
            pad("7", -2.7, -3.81),
            pad("8", 2.7, -3.81),
            pad("9", 2.7, -2.54),
            pad("10", 2.7, -1.27),
            pad("11", 2.7, 0.0),
            pad("12", 2.7, 1.27),
            pad("13", 2.7, 2.54),
            pad("14", 2.7, 3.81),
        ],
    },
    OldLand {
        name: "SOIC-16",
        pads: &[
            pad("1", -2.64, 4.445),
            pad("2", -2.64, 3.175),
            pad("3", -2.64, 1.905),
            pad("4", -2.64, 0.635),
            pad("5", -2.64, -0.635),
            pad("6", -2.64, -1.905),
            pad("7", -2.64, -3.175),
            pad("8", -2.64, -4.445),
            pad("9", 2.64, -4.445),
            pad("10", 2.64, -3.175),
            pad("11", 2.64, -1.905),
            pad("12", 2.64, -0.635),
            pad("13", 2.64, 0.635),
            pad("14", 2.64, 1.905),
            pad("15", 2.64, 3.175),
            pad("16", 2.64, 4.445),
        ],
    },
    OldLand {
        name: "QFN-16",
        pads: &[
            pad("1", -1.6, 0.75),
            pad("2", -1.6, 0.25),
            pad("3", -1.6, -0.25),
            pad("4", -1.6, -0.75),
            pad("5", -0.75, -1.6),
            pad("6", -0.25, -1.6),
            pad("7", 0.25, -1.6),
            pad("8", 0.75, -1.6),
            pad("9", 1.6, -0.75),
            pad("10", 1.6, -0.25),
            pad("11", 1.6, 0.25),
            pad("12", 1.6, 0.75),
            pad("13", 0.75, 1.6),
            pad("14", 0.25, 1.6),
            pad("15", -0.25, 1.6),
            pad("16", -0.75, 1.6),
        ],
    },
    OldLand {
        name: "SOT-23",
        pads: &[
            pad("1", -0.95, -1.0),
            pad("2", 0.95, -1.0),
            pad("3", 0.0, 1.0),
        ],
    },
    OldLand {
        name: "Crystal-3225-4Pad",
        pads: &[
            pad("1", -1.15, -0.875),
            pad("2", 1.15, -0.875),
            pad("3", 1.15, 0.875),
            pad("4", -1.15, 0.875),
        ],
    },
    OldLand {
        name: "PinHeader-2x05-P2.54mm",
        pads: &[
            pad("1", -1.27, 5.08),
            pad("2", 1.27, 5.08),
            pad("3", -1.27, 2.54),
            pad("4", 1.27, 2.54),
            pad("5", -1.27, 0.0),
            pad("6", 1.27, 0.0),
            pad("7", -1.27, -2.54),
            pad("8", 1.27, -2.54),
            pad("9", -1.27, -5.08),
            pad("10", 1.27, -5.08),
        ],
    },
    OldLand {
        name: "PinHeader-2x10-P2.54mm",
        pads: &[
            pad("1", -1.27, 11.43),
            pad("2", 1.27, 11.43),
            pad("3", -1.27, 8.89),
            pad("4", 1.27, 8.89),
            pad("5", -1.27, 6.35),
            pad("6", 1.27, 6.35),
            pad("7", -1.27, 3.81),
            pad("8", 1.27, 3.81),
            pad("9", -1.27, 1.27),
            pad("10", 1.27, 1.27),
            pad("11", -1.27, -1.27),
            pad("12", 1.27, -1.27),
            pad("13", -1.27, -3.81),
            pad("14", 1.27, -3.81),
            pad("15", -1.27, -6.35),
            pad("16", 1.27, -6.35),
            pad("17", -1.27, -8.89),
            pad("18", 1.27, -8.89),
            pad("19", -1.27, -11.43),
            pad("20", 1.27, -11.43),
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

/// The old land `footprint` has: its name is the land's, or the land's with
/// a copy's suffix, and its pads are the land's pads, each number once, at
/// the same place to the micrometre. The place of the numbers is what makes
/// a land mirrored, so a pad resized or turned by hand is still the old
/// land; a land with any pad added, removed, moved or renumbered is not.
pub fn old_stock_land(footprint: &Footprint) -> Option<&'static str> {
    let name = without_copy_suffix(&footprint.footprint_id);
    let land = (OLD_LANDS.iter()).find(|land| land.name == name)?;
    let same = footprint.pads.len() == land.pads.len()
        && (land.pads.iter()).all(|old| one_pad_matches(&footprint.pads, old));
    same.then_some(land.name)
}

/// `name` without the ` (2)`, ` (3)`, ... a library copy adds when the name
/// is taken (`signex_library::unique_copy_name`); any other name as it is.
fn without_copy_suffix(name: &str) -> &str {
    let Some((stem, digits)) = name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")) else {
        return name;
    };
    match digits.parse::<u32>() {
        Ok(n) if n >= 2 && n.to_string() == digits => stem,
        _ => name,
    }
}

/// Whether exactly one of `pads` has `old`'s number, and that pad is at
/// `old`'s place.
fn one_pad_matches(pads: &[Pad], old: &OldPad) -> bool {
    let mut numbered = pads.iter().filter(|pad| pad.number == old.number);
    let (Some(pad), None) = (numbered.next(), numbered.next()) else {
        return false;
    };
    same_point(pad.position, old.at)
}

/// The one "same point" of the model: the 1 µm key (`Point::um_key`).
fn same_point(point: Point, (x, y): (f64, f64)) -> bool {
    point.um_key() == Point::new(x, y).um_key()
}
