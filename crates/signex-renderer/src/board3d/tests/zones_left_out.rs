//! What the scene says it leaves out: the copper zones it holds no copper
//! of, and a slab made up from the copper extent when the board has no
//! outline.

use pcb_geom::Unfilled;
use serde_json::{Value, json};
use signex_types::pcb::Zone;
use signex_types::pcb_layer::CopperLayer;

use super::*;

/// A zone `n` on `layer` over (5, 5)..(15, 15) mm, net 1, with the fields
/// of `extra` set over it.
fn zone(n: u128, layer: &str, extra: Value) -> Zone {
    let mut zone = json!({
        "uuid": Uuid::from_u128(n).to_string(),
        "net": 1,
        "net_name": "GND",
        "layer": layer,
        "outline": [
            {"x": 5.0, "y": 5.0}, {"x": 15.0, "y": 5.0},
            {"x": 15.0, "y": 15.0}, {"x": 5.0, "y": 15.0}
        ],
    });
    for (key, value) in extra.as_object().expect("an object") {
        zone[key.as_str()] = value.clone();
    }
    serde_json::from_value(zone).expect("a zone")
}

/// A pour that fills, one whose hatch is finer than the fill draws, one
/// unfilled until Repour, a shelved one, a solid zone that holds, and one
/// whose last corner is beyond the 1 km the geometry holds.
fn zoned() -> PcbBoard {
    let mut board = board();
    board.zones = vec![
        zone(40, "TopCopper", json!({ "fill_type": "pour" })),
        zone(
            41,
            "TopCopper",
            json!({
                "fill_type": "pour", "fill_mode": "hatched",
                "hatch_width": 0.000_001, "hatch_gap": 0.000_001
            }),
        ),
        zone(
            42,
            "BottomCopper",
            json!({ "fill_type": "pour", "unfilled": true }),
        ),
        zone(
            43,
            "BottomCopper",
            json!({ "fill_type": "pour", "shelved": true }),
        ),
        zone(44, "BottomCopper", json!({ "fill_type": "solid" })),
        zone(
            45,
            "TopCopper",
            json!({
                "fill_type": "solid",
                "outline": [
                    {"x": 1.0, "y": 1.0}, {"x": 4.0, "y": 1.0},
                    {"x": 2_000_000.0, "y": 4.0}
                ]
            }),
        ),
    ];
    board
}

/// The pour that failed, the pour not filled and the solid zone the
/// geometry cannot hold are each named with its layer; the copper that is
/// drawn and the shelved pour are not.
#[test]
fn the_scene_names_each_copper_zone_it_holds_no_copper_of() {
    let board = zoned();
    let scene = scene_of(&board);
    let order = board.copper_order();
    let missing = |n: u128, copper: CopperLayer, why: CopperLeftOut| MissingCopper {
        zone: Uuid::from_u128(n),
        copper,
        number: order.number(copper),
        why,
    };
    assert_eq!(
        scene.missing_copper,
        vec![
            missing(
                41,
                CopperLayer::Top,
                CopperLeftOut::FillFailed(Unfilled::Hatch)
            ),
            missing(42, CopperLayer::Bottom, CopperLeftOut::NotFilled),
            missing(45, CopperLayer::Top, CopperLeftOut::OutlineNotHeld),
        ]
    );
}

/// #4272: a solid zone whose corners all lie on one line encloses no area,
/// holds no copper in the scene or the Gerber, and is named.
#[test]
fn a_solid_zone_with_no_area_is_named() {
    let mut board = board();
    let flat = json!({
        "fill_type": "solid",
        "outline": [{"x": 5.0, "y": 5.0}, {"x": 10.0, "y": 5.0}, {"x": 15.0, "y": 5.0}]
    });
    board.zones = vec![zone(47, "TopCopper", flat)];
    assert_eq!(
        scene_of(&board).missing_copper,
        vec![MissingCopper {
            zone: Uuid::from_u128(47),
            copper: CopperLayer::Top,
            number: board.copper_order().number(CopperLayer::Top),
            why: CopperLeftOut::NoArea,
        }]
    );
}

#[test]
fn a_board_whose_zones_all_hold_copper_names_none() {
    let mut board = zoned();
    board
        .zones
        .retain(|zone| [40, 43, 44].contains(&zone.uuid.as_u128()));
    assert_eq!(scene_of(&board).missing_copper, Vec::new());
}

/// A zone on a copper layer the board's stack does not hold is not drawn,
/// so not named; once the stack holds that layer, it is named with the
/// layer and its number.
#[test]
fn a_zone_on_a_copper_layer_the_scene_does_not_draw_is_not_named() {
    let mut board = board();
    let unfilled = json!({ "fill_type": "pour", "unfilled": true });
    board.zones = vec![zone(46, "Inner1Copper", unfilled)];
    assert_eq!(
        scene_of(&board).missing_copper,
        Vec::new(),
        "two copper layers: Inner1 is not drawn"
    );
    board.stackup = Some(super::layer_stack::four_layers());
    let copper = (board.zones[0].pcb_layer())
        .and_then(|layer| layer.copper())
        .expect("a copper layer");
    assert_eq!(
        scene_of(&board).missing_copper,
        vec![MissingCopper {
            zone: Uuid::from_u128(46),
            copper,
            number: board.copper_order().number(copper),
            why: CopperLeftOut::NotFilled,
        }]
    );
}

/// The slab is the box round the copper only when the board has no
/// outline and has copper to frame.
#[test]
fn the_scene_says_when_its_slab_is_the_box_round_the_copper() {
    let mut board = board();
    assert!(!scene_of(&board).outline_from_copper, "it has an outline");
    board.outline.clear();
    assert!(scene_of(&board).outline_from_copper, "no outline");
    board.footprints.clear();
    board.vias.clear();
    board.segments.clear();
    assert!(!scene_of(&board).outline_from_copper, "nothing to frame");
}

/// #4382: the 3D scene fills its pours keeping the board-edge gap it is
/// given, as the 2D view and the Gerbers do: a pour drawn past the outline
/// has copper 0.5 mm in from the edge with no gap, none with a 1 mm one.
#[test]
fn the_scene_keeps_the_pours_edge_gap() {
    let mut board = board();
    board.footprints.clear();
    board.vias.clear();
    board.segments.clear();
    let mut pour = zone(40, "TopCopper", json!({ "fill_type": "pour" }));
    pour.outline = vec![
        Point::new(-5.0, -5.0),
        Point::new(55.0, -5.0),
        Point::new(55.0, 35.0),
        Point::new(-5.0, 35.0),
    ];
    board.zones = vec![pour];
    let copper_at = |scene: &BoardScene3d, x: f32, y: f32| {
        let origin = [x, -y, scene.thickness_mm + 1.0];
        (scene.layer_ranges.iter())
            .filter(|(name, _)| name.as_str() == "Top/Copper")
            .any(|(_, range)| scene.scene.ray_hit(range.clone(), origin, DOWN).is_some())
    };
    let plain = scene_of(&board);
    assert!(
        copper_at(&plain, 25.0, 0.5),
        "no gap: copper up to the edge"
    );
    let gaps = pcb_geom::EdgeGaps::of_pours(&board, |_, _| 1_000_000);
    let view = PcbLayerView::default();
    let kept = build_board_scene(&Board3dInput {
        board: &board,
        view: &view,
        models: &HashMap::new(),
        colors: colors(),
        include_vias: true,
        edge_gaps: &gaps,
    });
    assert!(!copper_at(&kept, 25.0, 0.5), "the gap keeps the edge bare");
    assert!(copper_at(&kept, 25.0, 1.5), "and copper past it");
}
