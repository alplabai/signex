//! #4357: a dimension attaches to a part by the part's body, pads and texts;
//! a point inside the part's own keepout, off its body, attaches it to
//! nothing.

use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::dimension_follow::object_under;

const PART: Uuid = Uuid::from_u128(0x50);

/// A part at (10, 10) with a 1 mm pad at its origin and a keepout of its
/// own over its local (3, 0)..(6, 3).
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [{
            "uuid": PART, "reference": "ANT1", "footprint_id": "ANT",
            "position": {"x": 10.0, "y": 10.0}, "rotation": 0.0, "layer": "TopCopper",
            "pads": [{
                "uuid": Uuid::from_u128(0x51), "number": "1", "pad_type": "smd",
                "shape": "rect", "position": {"x": 0.0, "y": 0.0},
                "size": {"x": 1.0, "y": 1.0}, "drill": null, "layers": ["TopCopper"]
            }],
            "keepouts": [{
                "uuid": Uuid::from_u128(0x52),
                "boundary": [{"x": 3.0, "y": 0.0}, {"x": 6.0, "y": 0.0},
                             {"x": 6.0, "y": 3.0}, {"x": 3.0, "y": 3.0}],
                "layers": ["TopCopper"],
                "forbids": {"no_vias": true}
            }]
        }]
    }))
    .expect("a board")
}

#[test]
fn a_dimension_inside_a_parts_own_keepout_attaches_to_nothing() {
    let b = board();
    assert_eq!(object_under(&b, Point::new(10.0, 10.0), 0.0), Some(PART));
    assert_eq!(object_under(&b, Point::new(14.5, 11.5), 0.0), None);
}
