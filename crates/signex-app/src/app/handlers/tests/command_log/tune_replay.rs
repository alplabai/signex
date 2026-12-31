//! The Command Log rows of the Tune rows (#2389): each holds the tracks it
//! ran on, and Replay refuses it, as neither command is on the safe list.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::fixtures::*;
use crate::app::Signex;
use crate::panels::command_log::RecordedTargets;

/// USB_P has a 20 mm track, USB_N a 15 mm one 10 mm away.
fn app_with_a_pair(dir: &Path) -> (Signex, PathBuf) {
    let track = |id: u128, y: f64, length: f64, net: u32| {
        json!({
            "uuid": Uuid::from_u128(id), "start": {"x": 0.0, "y": y},
            "end": {"x": length, "y": y}, "width": 0.25, "layer": "TopCopper", "net": net
        })
    };
    let board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "USB_P"}, {"number": 2, "name": "USB_N"}],
        "segments": [track(11, 0.0, 20.0, 1), track(12, 10.0, 15.0, 2)]
    }))
    .expect("a board");
    let mut app =
        crate::app::handlers::menu::export::tests::app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn board_text(app: &Signex, path: &Path) -> String {
    serde_json::to_string(app.document_state.pcb_board(path).expect("the board")).expect("json")
}

#[test]
fn a_tune_row_holds_its_tracks_and_replay_refuses_it() {
    for id in ["tune_net_length", "tune_diff_pair"] {
        let dir = tempfile::tempdir().expect("a folder");
        let (mut app, path) = app_with_a_pair(dir.path());
        let tracks = [11, 12].map(|n| pcb_geom::ItemRef::Track(Uuid::from_u128(n)));
        app.with_pcb_selection(|state, board| state.select_items(board, &tracks))
            .expect("a board in view");
        let rows = app.ui_state.command_log.log.rows().len();
        let before = board_text(&app, &path);

        run(&mut app, id);

        let tuned = board_text(&app, &path);
        assert_ne!(tuned, before, "{id}");
        let log = &app.ui_state.command_log.log;
        assert_eq!(log.rows().len(), rows + 1, "{id}: one row");
        let row = newest(&app);
        assert_eq!(row.command, id);
        assert!(!row.outcome.is_failed(), "{:?}", row.outcome);
        assert_eq!(row.document.as_ref(), Some(&path));
        let Some(RecordedTargets::Board(targets)) = log.targets_of(row.seq) else {
            panic!("{id}: the row holds no tracks");
        };
        let held = tracks.iter().all(|track| targets.contains(track));
        assert!(held && targets.len() == 2, "{id}: {targets:?}");

        replay(&mut app, row.seq);

        assert_not_replayable(&app);
        assert_eq!(board_text(&app, &path), tuned, "{id}");
    }
}
