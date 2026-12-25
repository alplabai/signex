//! A board pour whose fill fails, for the tests of an edit's DRC coverage
//! (#4141): hatched finer than a fill draws, as `signex-drc`'s
//! `failed_fills_tests` makes one.

use serde_json::{Value, json};
use uuid::Uuid;

/// The id of the pour [`with_failed_pour`] adds.
pub(crate) const POUR: Uuid = Uuid::from_u128(4001);

/// `board` with a net-1 top pour over (2, 2)..(12, 12) mm, 0.5 mm
/// clearance, hatch width and gap 0.000001 mm; `shelved` shelves it, so it
/// is no gap.
pub(crate) fn with_failed_pour(mut board: Value, shelved: bool) -> Value {
    let outline = [(2.0, 2.0), (12.0, 2.0), (12.0, 12.0), (2.0, 12.0)];
    board["zones"] = json!([{
        "uuid": POUR, "net": 1, "layer": "TopCopper", "fill_type": "pour",
        "clearance": 0.5, "fill_mode": "hatched", "hatch_width": 0.000_001,
        "hatch_gap": 0.000_001, "shelved": shelved,
        "outline": outline.map(|(x, y)| json!({"x": x, "y": y})),
    }]);
    board
}
