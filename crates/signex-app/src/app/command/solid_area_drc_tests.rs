//! #4155: a Fill or a Solid Region placed with the area commands over
//! another net's track is solid copper the design rule check reports as a
//! short with that track, as the Gerbers write both.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use signex_drc::{DrcRules, ViolationKind};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

const VCC_TRACK: u128 = 2;

/// A two-layer board with nets GND (3) and VCC (4) and a VCC track along
/// y = 0 from x = 0 to 10 mm on the top layer, open in its tab.
fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"clearance": 0.2},
        "nets": [{"number": 3, "name": "GND"}, {"number": 4, "name": "VCC"}],
        "segments": [{"uuid": Uuid::from_u128(VCC_TRACK), "start": {"x": 0.0, "y": 0.0},
                      "end": {"x": 10.0, "y": 0.0}, "width": 0.5,
                      "layer": "TopCopper", "net": 4}]
    }))
    .unwrap();
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

/// Run the area command `id` with `operands` on the board at `path`, and
/// return the id of the zone it placed.
fn place(app: &mut Signex, path: &Path, id: &str, operands: &[&str]) -> Uuid {
    let command = AppCommandId::new(id).unwrap();
    let document = format!("document={}", path.display());
    let mut all = vec![document.as_str()];
    all.extend(operands);
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    match app.run_headless_command_in_test(&command, args).0 {
        CommandOutcome::Answered(answer) => {
            Uuid::parse_str(answer["id"].as_str().expect("an id")).expect("a uuid")
        }
        other => panic!("{id} not answered: {other:?}"),
    }
}

/// The shorts the check finds on the board at `path` that name the zone
/// `zone`.
fn shorts_of(app: &Signex, path: &Path, zone: Uuid) -> Vec<Vec<ItemRef>> {
    let board = app.document_state.pcb_board(path).expect("board");
    let rules = DrcRules::for_board(board, &[]).expect("rules");
    signex_drc::run(board, &rules)
        .violations
        .into_iter()
        .filter(|v| v.kind == ViolationKind::Short)
        .map(|v| v.items)
        .filter(|items| {
            items
                .iter()
                .any(|i| matches!(i, ItemRef::Zone { zone: id, .. } if *id == zone))
        })
        .collect()
}

#[test]
fn a_fill_placed_over_another_nets_track_is_a_short() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let fill = place(
        &mut app,
        &path,
        "place_board_fill",
        &["layer=TopCopper", "start=1,-1", "end=3,1", "net=GND"],
    );
    let shorts = shorts_of(&app, &path, fill);
    assert_eq!(shorts.len(), 1, "{shorts:?}");
    assert!(shorts[0].contains(&ItemRef::Track(Uuid::from_u128(VCC_TRACK))));
}

#[test]
fn a_solid_region_placed_over_another_nets_track_is_a_short() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let region = place(
        &mut app,
        &path,
        "place_board_region",
        &["layer=TopCopper", "corners=5,-1;7,-1;7,1;5,1", "net=GND"],
    );
    let shorts = shorts_of(&app, &path, region);
    assert_eq!(shorts.len(), 1, "{shorts:?}");
    assert!(shorts[0].contains(&ItemRef::Track(Uuid::from_u128(VCC_TRACK))));
}
