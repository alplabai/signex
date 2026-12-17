//! #3549: a footprint is refused by a paste onto a board without a copper
//! layer it, a pad of it or a copper drawing of it is on, as tracks, vias
//! and the other items are (#3508).

use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::*;
use crate::pcb::BoardEngine;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

const PART: u128 = 10;
const INNER: &str = "Inner1Copper";

/// J1 at (10, 10) on the top copper: a through-hole pad on the top and
/// bottom copper, a pad of the library's all-copper form, and a line on
/// the top silkscreen. The board lists no layers, so it has two copper
/// layers.
fn two_layer_board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": id(1),
        "setup": {"grid_size": 1.0},
        "footprints": [{
            "uuid": id(PART), "reference": "J1", "position": {"x": 10.0, "y": 10.0},
            "layer": "TopCopper",
            "pads": [{
                "uuid": id(11), "number": "1", "pad_type": "thru", "shape": "circle",
                "position": {"x": 0.0, "y": 0.0}, "size": {"x": 1.6, "y": 1.6},
                "drill": {"diameter": 0.9}, "layers": ["TopCopper", "BottomCopper"],
                "net": null
            }, {
                "uuid": id(12), "number": "2", "pad_type": "thru", "shape": "circle",
                "position": {"x": 2.54, "y": 0.0}, "size": {"x": 1.6, "y": 1.6},
                "drill": {"diameter": 0.9}, "layers": ["*.Cu", "*.Mask"], "net": null
            }],
            "graphics": [{
                "graphic_type": "line", "layer": "TopSilkscreen", "width": 0.15,
                "start": {"x": -1.0, "y": -1.0}, "end": {"x": 3.5, "y": -1.0}
            }]
        }]
    }))
    .unwrap()
}

/// [`two_layer_board`] with four copper layers.
fn four_layer_board() -> PcbBoard {
    let mut board = two_layer_board();
    board.layers = serde_json::from_value(serde_json::json!([
        {"id": 0, "name": "TopCopper", "layer_type": "signal"},
        {"id": 1, "name": INNER, "layer_type": "signal"},
        {"id": 2, "name": "Inner2Copper", "layer_type": "signal"},
        {"id": 31, "name": "BottomCopper", "layer_type": "signal"}
    ]))
    .unwrap();
    board
}

fn ids_from(start: u128) -> impl FnMut() -> Uuid {
    let mut next = start;
    move || {
        next += 1;
        id(next)
    }
}

fn keep(_: &str) -> Option<String> {
    None
}

fn copy_of_the_part(source: &PcbBoard) -> BoardClipboard {
    BoardClipboard::copy(source, &[BoardItemId::Footprint(id(PART))], 1.0)
        .unwrap()
        .unwrap()
}

fn paste(copy: &BoardClipboard, target: &PcbBoard) -> Result<PcbBoard, BoardCommandError> {
    let at = Point::new(copy.origin().x + 20.0, copy.origin().y);
    let (command, _) = copy.paste_command(target, at, &mut ids_from(100), &mut keep)?;
    let mut engine = BoardEngine::new(target.clone(), 1);
    engine.execute(command).expect("the paste applies");
    Ok(engine.board().clone())
}

/// A through-hole part of a two-layer board names only the outer copper (or
/// all copper in the library's form): it pastes onto a two-layer board.
#[test]
fn a_two_layer_through_hole_part_pastes_onto_a_two_layer_board() {
    let source = two_layer_board();
    let pasted = paste(&copy_of_the_part(&source), &source).expect("it fits");
    assert_eq!(pasted.footprints.len(), 2);
    let mut on_bottom = source;
    on_bottom.footprints[0].layer = "BottomCopper".into();
    let target = four_layer_board();
    let pasted = paste(&copy_of_the_part(&on_bottom), &target).expect("it fits");
    assert_eq!(pasted.footprints.len(), 2);
}

/// A pad on an inner copper layer refuses the paste onto a board without
/// it, naming the layer; a board with it takes the part.
#[test]
fn a_part_with_a_pad_on_a_missing_inner_layer_is_refused() {
    let mut source = four_layer_board();
    let pad = &mut source.footprints[0].pads[0];
    pad.layers = vec!["TopCopper".into(), INNER.into(), "BottomCopper".into()];
    let copy = copy_of_the_part(&source);
    assert_eq!(
        paste(&copy, &two_layer_board()).err(),
        Some(BoardCommandError::LayerNotOnBoard(INNER.to_owned()))
    );
    let pasted = paste(&copy, &source).expect("the board has the layer");
    assert!(
        pasted.footprints[1].pads[0]
            .layers
            .iter()
            .any(|l| l == INNER)
    );
}

/// A copper drawing of the part on an inner layer refuses the paste too; a
/// drawing on a layer that is not copper is not checked.
#[test]
fn a_part_with_a_copper_drawing_on_a_missing_layer_is_refused() {
    let mut source = four_layer_board();
    source.footprints[0].graphics[0].layer = INNER.into();
    let copy = copy_of_the_part(&source);
    assert_eq!(
        paste(&copy, &two_layer_board()).err(),
        Some(BoardCommandError::LayerNotOnBoard(INNER.to_owned()))
    );
    source.footprints[0].graphics[0].layer = "Mechanical7".into();
    assert!(paste(&copy_of_the_part(&source), &two_layer_board()).is_ok());
}

/// A part on a copper layer the board lacks (its own layer) is refused.
#[test]
fn a_part_on_a_missing_layer_is_refused() {
    let mut source = four_layer_board();
    source.footprints[0].layer = INNER.into();
    let copy = copy_of_the_part(&source);
    assert_eq!(
        paste(&copy, &two_layer_board()).err(),
        Some(BoardCommandError::LayerNotOnBoard(INNER.to_owned()))
    );
}
