//! #4299: on a board whose project sets a board outline clearance, the
//! canvas holds each pour kept that clearance from the edge, and Run DRC
//! finds no edge breach in it: what is drawn is what the check measures.
//! Driven through `Signex::update`.

use serde_json::json;
use signex_drc::ViolationKind;
use signex_types::pcb::PcbBoard;
use signex_types::project::{DrcRuleSet, ProjectRules};
use uuid::Uuid;

use super::pcb_board_job_tests::{active_key, app, land_board_work, open};
use crate::app::Message;
use crate::app::handlers::menu::export::settle;
use crate::menu_bar::MenuMessage;

/// A 50 x 40 mm board with one GND pour drawn past its outline.
fn poured() -> PcbBoard {
    let corner = |x: f64, y: f64| json!({ "x": x, "y": y });
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "outline": [corner(0.0, 0.0), corner(50.0, 0.0), corner(50.0, 40.0), corner(0.0, 40.0)],
        "layers": [{ "id": 0, "name": "TopCopper", "layer_type": "signal" }],
        "nets": [{ "number": 1, "name": "GND" }],
        "footprints": [],
        "zones": [{
            "uuid": Uuid::from_u128(4299),
            "net": 1,
            "net_name": "GND",
            "layer": "TopCopper",
            "fill_type": "pour",
            "outline": [
                corner(-5.0, -5.0), corner(55.0, -5.0), corner(55.0, 45.0), corner(-5.0, 45.0)
            ],
        }],
    }))
    .expect("the fixture board")
}

#[test]
fn run_drc_finds_no_edge_breach_in_the_pour_the_canvas_holds() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app(dir.path());
    app.ui_state.first_run_tour_open = false;
    let project = &mut app.document_state.projects[0].data;
    project.pcb_file = Some("board.snxpcb".into());
    project.rules = Some(ProjectRules {
        drc: DrcRuleSet {
            dsl: Some("rule edge on edge require clearance >= 0.5mm then error\n".into()),
            ..DrcRuleSet::default()
        },
        ..ProjectRules::default()
    });
    let path = dir.path().join("board.snxpcb");
    let _held = open(&mut app, &path, poured());
    land_board_work(&mut app);

    // The canvas holds the fill the check's rules keep.
    let board = app.document_state.pcb_board(&path).expect("open").clone();
    let (rules, _) = app
        .board_design_rules(&path, &board)
        .expect("the rules compile");
    let gaps = rules.pour_edge_gaps(&board);
    assert!(!gaps.is_empty(), "the pour keeps the rule's gap");
    let key = active_key(&app);
    let held = (app.interaction_state.pcb_ratsnest)
        .fills_for(&key)
        .expect("the canvas holds the fills")
        .clone();
    assert_eq!(held, pcb_geom::zone_fills_keeping_edges(&board, &gaps));
    assert_ne!(held, pcb_geom::zone_fills(&board), "not filled to the edge");

    let task = app.update(Message::Menu(MenuMessage::command("run_drc")));
    settle(&mut app, task);
    let done = app.document_state.pcb_drc.last().expect("the run landed");
    let edge: Vec<_> = (done.report.violations.iter())
        .filter(|v| v.kind == ViolationKind::EdgeClearance)
        .collect();
    assert_eq!(edge, Vec::<&signex_drc::Violation>::new());
}
