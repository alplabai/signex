//! #3848: on a board made from each project setup profile, with its fab
//! tier's rules seeded as New PCB seeds them, a click on a pad of a net
//! starts Interactive Routing, and a click on another pad of the net lands
//! the route.

use serde_json::json;
use signex_types::pcb::PcbBoard;
use signex_types::project::SetupProfile;
use uuid::Uuid;

use super::tests::{board_of, click, escape, hover, run};
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;

/// A footprint `P{n}` with one round 0.5 mm top pad at (`x`, 0) on net A.
fn pad(n: u128, x: f64) -> serde_json::Value {
    json!({
        "uuid": Uuid::from_u128(0x100 + n), "reference": format!("P{n}"), "value": "",
        "footprint_id": "Pad", "layer": "TopCopper", "rotation": 0.0,
        "position": {"x": x, "y": 0.0},
        "pads": [{
            "uuid": Uuid::from_u128(0x200 + n), "number": "1", "pad_type": "smd",
            "shape": "circle", "position": {"x": 0.0, "y": 0.0}, "size": {"x": 0.5, "y": 0.5},
            "drill": null, "layers": ["TopCopper"],
            "net": {"number": 1, "name": "A"}
        }]
    })
}

/// A project whose board is `profile`'s new board with two pads of net A,
/// 5 mm apart, and the profile's fab tier rules in the project.
fn app_on(dir: &std::path::Path, profile: SetupProfile) -> (Signex, std::path::PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let id = app.document_state.projects[0].id;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let mut board: PcbBoard = profile.pcb(profile.default_layers()).new_board();
    let parts: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 1, "name": "A"}],
        "footprints": [pad(1, 0.0), pad(2, 5.0)]
    }))
    .unwrap();
    board.nets = parts.nets;
    board.footprints = parts.footprints;
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    if let Some(tier) = profile.fab_template() {
        app.seed_tier_rules(id, tier);
    }
    (app, path)
}

fn routing(app: &Signex) -> bool {
    app.own_board_tool()
        .is_some_and(|session| session.router.is_some())
}

#[test]
fn a_click_on_a_pad_starts_a_route_on_a_board_of_every_setup_profile() {
    for profile in SetupProfile::ALL {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = app_on(dir.path(), profile);
        run(&mut app, "place_board_route");
        click(&mut app, 0.0, 0.0);
        let status = app.board_tool_status().unwrap_or_default();
        assert!(
            routing(&app),
            "{profile:?}: no route started; status: {status}"
        );
        hover(&mut app, 5.0, 0.0);
        click(&mut app, 5.0, 0.0);
        escape(&mut app);
        let board = board_of(&app, &path);
        assert!(
            !board.segments.is_empty() && board.segments.iter().all(|s| s.net == 1),
            "{profile:?}: the route did not land on net A: {:?}; status: {:?}",
            board.segments,
            app.board_tool_status()
        );
    }
}
