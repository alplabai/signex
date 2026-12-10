//! #2569: Properties names a board's copper by stack place, L1 the top.

use pcb_geom::ItemRef;
use serde_json::json;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::panels::pcb_primitive_properties::{PcbPrimitiveFacts, TrackFacts};

/// Four copper layers and a track on the second inner one.
pub(super) fn board() -> PcbBoard {
    let layer = |id: u8, name: &str| json!({"id": id, "name": name, "layer_type": "signal"});
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "layers": [
            layer(0, "TopCopper"),
            layer(1, "Inner1Copper"),
            layer(2, "Inner2Copper"),
            layer(31, "BottomCopper")
        ],
        "segments": [{
            "uuid": Uuid::from_u128(7), "start": {"x": 0.0, "y": 0.0},
            "end": {"x": 5.0, "y": 0.0}, "width": 0.25, "layer": "Inner2Copper"
        }]
    }))
    .unwrap()
}

pub(super) fn track_facts(app: &mut Signex, path: &std::path::Path) -> TrackFacts {
    app.select_pcb_items(&[ItemRef::Track(Uuid::from_u128(7))]);
    let board = app.document_state.pcb_board(path).expect("board").clone();
    match app.pcb_primitive_facts(path, &board) {
        Some(PcbPrimitiveFacts::Track(facts)) => facts,
        other => panic!("the track panel shows: {other:?}"),
    }
}

#[test]
fn the_track_panel_names_its_layer_and_the_choices_by_stack_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    let facts = track_facts(&mut app, &path);
    assert_eq!(facts.layer.map(|l| l.label).as_deref(), Some("L3"));
    let choices: Vec<String> = facts.layers.into_iter().map(|l| l.label).collect();
    assert_eq!(choices, ["L1 (Top)", "L2", "L3", "L4 (Bottom)"]);
}
