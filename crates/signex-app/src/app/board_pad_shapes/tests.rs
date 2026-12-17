use std::collections::BTreeSet;

use signex_engine::pcb::board_tools::{PadShapeCount, PadShapeKinds};
use signex_types::pcb_copper_order::CopperOrder;
use uuid::Uuid;

use super::*;

fn state(preview: usize, problem: Option<PadShapesProblem>) -> PadShapesState {
    let count = |n: usize| PadShapeCount {
        layer: format!("Inner{}Copper", n + 1),
        vias: 1,
        pads: 0,
    };
    PadShapesState {
        mode: PadShapesMode::Remove,
        board: "board.snxpcb".into(),
        board_name: "board".into(),
        scope: PadShapesScopeChoice::WholeBoard,
        kinds: PadShapeKinds::Both,
        include_outer: false,
        selection: BTreeSet::new(),
        nets: Vec::new(),
        chosen_nets: BTreeSet::new(),
        copper: CopperOrder::default(),
        layers: BTreeSet::new(),
        preview: (0..preview).map(count).collect(),
        revision: 1,
        problem,
    }
}

#[test]
fn ok_needs_a_change_and_a_board_that_is_not_read_only() {
    assert!(state(1, None).can_execute());
    assert!(!state(0, None).can_execute(), "nothing to change");
    assert!(!state(1, Some(PadShapesProblem::ReadOnly)).can_execute());
    assert!(
        state(1, Some(PadShapesProblem::Stale)).can_execute(),
        "a remade preview can run"
    );
    assert!(state(1, Some(PadShapesProblem::Refused("x".into()))).can_execute());
}

#[test]
fn the_scope_choice_names_the_engine_scope() {
    let id = Uuid::from_u128(7);
    let mut s = state(0, None);
    s.selection.insert(id);
    s.chosen_nets.insert(3);
    s.kinds = PadShapeKinds::Vias;
    let whole = s.scope();
    assert_eq!((whole.ids, whole.nets), (None, None));
    assert_eq!(whole.kinds, PadShapeKinds::Vias);
    s.scope = PadShapesScopeChoice::Selection;
    assert_eq!(s.scope().ids, Some(BTreeSet::from([id])));
    assert_eq!(s.scope().nets, None);
    s.scope = PadShapesScopeChoice::Nets;
    assert_eq!(s.scope().ids, None);
    assert_eq!(s.scope().nets, Some(BTreeSet::from([3])));
}

#[test]
fn restore_takes_every_layer_until_one_is_ticked() {
    use signex_types::pcb_layer::{CopperLayer, InnerCopper};
    let inner_1 = CopperLayer::Inner(InnerCopper::new(1).expect("inner 1"));
    let mut s = state(0, None);
    assert_eq!(s.restore_layers(), None);
    s.layers.insert(inner_1);
    assert_eq!(s.restore_layers(), Some(vec![inner_1]));
}

#[test]
fn only_the_pad_shape_tools_open_the_dialog() {
    use crate::app::BoardToolsMsg;
    assert_eq!(
        PadShapesMode::of(BoardToolsMsg::PadShapesRemoveRequested),
        Some(PadShapesMode::Remove)
    );
    assert_eq!(
        PadShapesMode::of(BoardToolsMsg::PadShapesRestoreRequested),
        Some(PadShapesMode::Restore)
    );
    assert_eq!(
        PadShapesMode::of(BoardToolsMsg::TeardropsAddRequested),
        None
    );
    assert_eq!(PadShapesMode::Remove.command(), "remove_unused_pad_shapes");
    assert_eq!(PadShapesMode::Restore.command(), "restore_pad_shapes");
}
