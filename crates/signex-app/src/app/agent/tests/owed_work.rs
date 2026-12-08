//! #3684: owed agent work whose change is made in the finish step meets the
//! permission mode again before it runs. `fix_drc` works its fixes out on a
//! worker and lands them as one undo step when they arrive.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{Pending, app_in, call_pending, settle_pending};
use crate::app::Signex;
use crate::app::command::queries::check_drc_tests::drc_serial;
use crate::app::handlers::pcb_drc_fix::tests::{GND_TRACK, board};
use crate::keymap::permission::AgentPermissionMode as Mode;

/// The fixture's project in `dir` with a board whose GND and VCC tracks are
/// too close, saved as `board.snxpcb` and open in a tab of the project.
fn app_with_clearance_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_in(dir);
    // The built-in rules, whatever the shared test prefs hold.
    app.document_state.machine_rules.drc = Default::default();
    let path = dir.join("board.snxpcb");
    let text = signex_types::format::SnxPcb::new(board(false))
        .write_string()
        .expect("encode");
    std::fs::write(&path, text).expect("write the board");
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board(false));
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let project = app.document_state.projects[0].id;
    for tab in &mut app.document_state.tabs {
        tab.project_id = Some(project);
    }
    (app, path)
}

fn set_mode(app: &mut Signex, dir: &Path, mode: Mode) {
    let project = dir.join("P.snxprj");
    app.agent.permission.project_modes.insert(project, mode);
}

/// `fix_drc` on the board's clearance findings, sent with the project in
/// `mode` and not driven yet.
fn fix_clearance(app: &mut Signex, dir: &Path, path: &Path, mode: Mode) -> Pending {
    set_mode(app, dir, mode);
    let args = json!({"document": path.display().to_string(), "rule": "clearance"});
    call_pending(app, "fix_drc", args)
}

/// The GND track's place and the board's undo depth.
fn board_state(app: &Signex, path: &Path) -> (f64, usize) {
    let engine = app.document_state.board_engine(path).expect("open");
    let track = engine.board().segments.iter().find(|s| s.uuid == GND_TRACK);
    let y = track.expect("the track").start.y;
    (y, engine.undo_len())
}

fn reason(reply: &Value) -> &str {
    reply["reason"].as_str().unwrap_or_default()
}

/// Auto-edit lets `fix_drc` in. Set to Plan while its fixes are worked out,
/// it is refused as a new request is when they land, and the board stays
/// as it was.
#[test]
fn a_drc_fix_is_refused_when_the_mode_became_plan_while_it_was_worked_out() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path) = app_with_clearance_board(dir.path());
    let before = board_state(&app, &path);
    let pending = fix_clearance(&mut app, dir.path(), &path, Mode::AutoEdit);
    set_mode(&mut app, dir.path(), Mode::Plan);

    let reply = settle_pending(&mut app, pending);

    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(board_state(&app, &path), before, "the board is untouched");
    let fresh = fix_clearance(&mut app, dir.path(), &path, Mode::Plan);
    let fresh = settle_pending(&mut app, fresh);
    assert_eq!(fresh["status"], "refused", "{fresh}");
    assert_eq!(reason(&reply), reason(&fresh), "as a new request is");
}

/// Control: with the mode unchanged, the fixes land as one undo step.
#[test]
fn a_drc_fix_lands_when_the_mode_is_unchanged() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path) = app_with_clearance_board(dir.path());
    let (y, depth) = board_state(&app, &path);
    let pending = fix_clearance(&mut app, dir.path(), &path, Mode::AutoEdit);

    let reply = settle_pending(&mut app, pending);

    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["changed"], true, "{reply}");
    let (moved, steps) = board_state(&app, &path);
    assert_ne!(moved, y, "the GND track moved clear");
    assert_eq!(steps, depth + 1, "one undo step");
}
