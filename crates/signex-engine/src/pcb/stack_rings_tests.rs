//! #3499: a stack edit that takes a copper layer off drops that layer's
//! removed-ring token from every via and pad in the same undo step, renames
//! the tokens of the copper that moves up, and one undo brings back the
//! layer and the tokens together.

use signex_types::pcb::PcbBoard;
use signex_types::pcb_stack::LayerStack;
use uuid::Uuid;

use super::tests::{add_inner_below, board, copper_row};
use crate::pcb::{BoardClipboard, BoardCommand, BoardEngine, BoardItem, BoardItemId};

fn rings(tokens: &[&str]) -> Vec<String> {
    tokens.iter().map(|t| t.to_string()).collect()
}

/// The four-layer board with a through via whose Inner 1 and Inner 2 rings
/// are removed, and a through-hole free pad whose Inner 1 ring is.
fn with_removed_rings() -> PcbBoard {
    let mut b = board(4, "TopCopper");
    b.vias.push(
        serde_json::from_value(serde_json::json!({
            "uuid": Uuid::from_u128(9), "position": {"x": 5.0, "y": 5.0},
            "diameter": 0.6, "drill": 0.3, "layers": ["TopCopper", "BottomCopper"],
            "removed_rings": ["Inner1Copper", "Inner2Copper"]
        }))
        .unwrap(),
    );
    b.free.pads.push(
        serde_json::from_value(serde_json::json!({
            "uuid": Uuid::from_u128(10), "pad_type": "thru", "shape": "circle",
            "position": {"x": 10.0, "y": 5.0}, "size": {"x": 1.6, "y": 1.6},
            "drill": {"diameter": 0.8}, "layers": ["TopCopper", "BottomCopper"],
            "net": null, "removed_rings": ["Inner1Copper"]
        }))
        .unwrap(),
    );
    b
}

fn json(board: &PcbBoard) -> String {
    serde_json::to_string(board).unwrap()
}

#[test]
fn removing_a_copper_layer_drops_its_ring_tokens_and_one_undo_brings_both_back() {
    let mut engine = BoardEngine::new(with_removed_rings(), 1);
    let before = json(engine.board());
    let mut stack = LayerStack::derived(&engine.board().layers, engine.board().thickness);
    stack.layers.remove(copper_row(&stack, 1));
    engine
        .execute(BoardCommand::SetLayerStack {
            stack: Box::new(stack),
        })
        .expect("Inner 1 is empty");
    let after = engine.board();
    assert_eq!(
        after.vias[0].removed_rings,
        rings(&["Inner1Copper"]),
        "Inner 1's token is gone and Inner 2's moved up with its copper"
    );
    assert!(after.free.pads[0].removed_rings.is_empty());
    signex_types::format::SnxPcb::new(after.clone())
        .write_string()
        .expect("the board saves");
    assert_eq!(engine.undo_len(), 1, "one undo step");
    engine.undo().expect("undoes");
    assert_eq!(
        json(engine.board()),
        before,
        "the layer and the tokens are back"
    );
    engine.redo().expect("redoes");
    assert_eq!(
        engine.board().vias[0].removed_rings,
        rings(&["Inner1Copper"])
    );
}

/// A stale token of a layer the board lacks (Inner 3 on four layers) is
/// dropped before the rename: renamed with Inner 2's, it would repeat it, or
/// take effect on the new layer. One undo brings it back.
#[test]
fn inserting_a_copper_layer_drops_an_off_board_token_before_the_rename() {
    let mut start = with_removed_rings();
    start.vias[0].removed_rings = rings(&["Inner2Copper", "Inner3Copper"]);
    let mut engine = BoardEngine::new(start, 1);
    let before = json(engine.board());
    let mut stack = LayerStack::derived(&engine.board().layers, engine.board().thickness);
    add_inner_below(&mut stack, 1);
    engine
        .execute(BoardCommand::SetLayerStack {
            stack: Box::new(stack),
        })
        .expect("a layer is added");
    assert_eq!(
        engine.board().vias[0].removed_rings,
        rings(&["Inner3Copper"]),
        "Inner 2 moved down to Inner 3; the stale Inner 3 is gone"
    );
    signex_types::format::SnxPcb::new(engine.board().clone())
        .write_string()
        .expect("the board saves");
    engine.undo().expect("undoes");
    assert_eq!(json(engine.board()), before, "the stale token is back");
}

/// A paste onto a board without the inner layers drops their tokens.
#[test]
fn a_paste_onto_another_board_drops_tokens_of_layers_it_lacks() {
    let source = with_removed_rings();
    let copy = BoardClipboard::copy(&source, &[BoardItemId::Via(Uuid::from_u128(9))], 1.0)
        .expect("copies")
        .expect("a via is carried");
    let target = board(2, "TopCopper");
    let mut next = 100u128;
    let mut new_id = || {
        next += 1;
        Uuid::from_u128(next)
    };
    let (command, _) = copy
        .paste_command(
            &target,
            signex_types::pcb::Point::new(20.0, 20.0),
            &mut new_id,
            &mut |_| None,
        )
        .expect("pastes");
    let BoardCommand::AddItems { items } = command else {
        panic!("a paste adds items");
    };
    let via = items
        .iter()
        .find_map(|item| match item {
            BoardItem::Via(via) => Some(via),
            _ => None,
        })
        .expect("the via");
    assert!(via.removed_rings.is_empty(), "{:?}", via.removed_rings);
    let same = copy
        .paste_command(
            &source,
            signex_types::pcb::Point::new(20.0, 20.0),
            &mut new_id,
            &mut |_| None,
        )
        .expect("pastes");
    let BoardCommand::AddItems { items } = same.0 else {
        panic!("a paste adds items");
    };
    assert!(items.iter().any(|item| matches!(
        item,
        BoardItem::Via(via) if via.removed_rings == rings(&["Inner1Copper", "Inner2Copper"])
    )));
}
