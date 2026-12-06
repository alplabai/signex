//! #3499: a stack edit that takes a copper layer off drops that layer's
//! removed-ring token from every via and pad in the same undo step, renames
//! the tokens of the copper that moves up, and one undo brings back the
//! layer and the tokens together.

use signex_types::pcb::PcbBoard;
use signex_types::pcb_stack::LayerStack;
use uuid::Uuid;

use super::tests::{board, copper_row};
use crate::pcb::{BoardCommand, BoardEngine};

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
