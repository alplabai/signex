//! #3498 — loop removal through the app: a clicked route that duplicates a
//! connection takes the old run off as it lands (on Esc or when another
//! tool is armed), in the route's undo step, with a Messages line naming
//! the board; the person's switches are read when the route lands, a saved
//! OFF wins; Track never removes a loop; the operand forms remove only
//! when asked, and `route_options` does not set the switch.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable as _;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::tests::{board_of, click, escape, live, run, undo};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{RouteToggle, RoutingPrefs};
use crate::keymap::AppCommandId;

/// A footprint holding one round 1 mm top pad at (`x`, `y`) on net A.
fn pad(n: u128, x: f64, y: f64) -> Value {
    json!({
        "uuid": Uuid::from_u128(0x100 + n), "reference": format!("P{n}"), "value": "",
        "footprint_id": "Pad", "layer": "TopCopper", "rotation": 0.0,
        "position": {"x": x, "y": y},
        "pads": [{
            "uuid": Uuid::from_u128(0x200 + n), "number": "1", "pad_type": "smd",
            "shape": "circle", "position": {"x": 0.0, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
            "drill": null, "layers": ["TopCopper"], "net": {"number": 1, "name": "A"}
        }]
    })
}

fn track(n: u128, a: (f64, f64), b: (f64, f64)) -> Value {
    json!({
        "uuid": Uuid::from_u128(n), "start": {"x": a.0, "y": a.1}, "end": {"x": b.0, "y": b.1},
        "width": 0.25, "layer": "TopCopper", "net": 1
    })
}

/// Net A's pads at (0, 0) and (10, 0), already joined by the old run up,
/// across and down; the board file is named `name` (so a test's Messages
/// line is its own). The routes here end with Esc.
fn app_with(dir: &Path, name: &str) -> (Signex, PathBuf) {
    let board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}],
        "footprints": [pad(1, 0.0, 0.0), pad(2, 10.0, 0.0)],
        "segments": [
            track(11, (0.0, 0.0), (0.0, 5.0)),
            track(12, (0.0, 5.0), (10.0, 5.0)),
            track(13, (10.0, 5.0), (10.0, 0.0))
        ]
    }))
    .unwrap();
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some(name.into());
    let path = dir.join(name);
    app.open_pcb_tab(path.clone(), "board".into(), board);
    app.interaction_state.route_page.toggles.terminate_at_pad = false;
    (app, path)
}

/// Whether the old run is still on the board.
fn old_run_kept(app: &Signex, path: &Path) -> bool {
    let ids: Vec<u128> = (board_of(app, path).segments.iter())
        .map(|s| s.uuid.as_u128())
        .collect();
    [11, 12, 13].iter().all(|n| ids.contains(n))
}

fn old_run_gone(app: &Signex, path: &Path) -> bool {
    let board = board_of(app, path);
    let old = |s: &&signex_types::pcb::Segment| [11, 12, 13].contains(&s.uuid.as_u128());
    !board.segments.is_empty() && !board.segments.iter().any(|s| old(&s))
}

/// Route straight from pad 1 to pad 2 with `command`, not ended yet.
fn route_across(app: &mut Signex, command: &str) {
    run(app, command);
    click(app, 0.0, 0.0);
    click(app, 10.0, 0.0);
}

#[test]
fn a_clicked_route_removes_the_old_path_in_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "loops-a.snxpcb");
    let before = live(&app, &path);
    route_across(&mut app, "place_board_route");
    assert!(old_run_kept(&app, &path), "nothing lands mid-route");
    escape(&mut app);
    assert!(
        old_run_gone(&app, &path),
        "Esc lands the route without the old run"
    );
    undo(&mut app);
    assert_eq!(live(&app, &path), before, "one undo puts the old run back");
}

#[test]
fn arming_another_tool_lands_and_removes_the_old_path() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "loops-b.snxpcb");
    route_across(&mut app, "place_board_route");
    run(&mut app, "place_board_via");
    assert!(old_run_gone(&app, &path));
}

#[test]
fn the_messages_line_names_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let name = "loops-3498-messages.snxpcb";
    let (mut app, _path) = app_with(dir.path(), name);
    let said = |needle: &str| {
        crate::diagnostics::recent_entries()
            .into_iter()
            .map(|e| e.message.replace(['\u{2068}', '\u{2069}'], ""))
            .filter(|m| m.contains(needle))
            .count()
    };
    let _ = crate::diagnostics::init_logging();
    let line = format!("{name}: Removed 3 segments of the old path");
    let before = said(&line);
    route_across(&mut app, "place_board_route");
    escape(&mut app);
    assert_eq!(said(&line), before + 1);
}

/// A saved OFF wins over the default ON.
#[test]
fn a_saved_off_keeps_the_old_path() {
    let saved_off = json!({"interactive_routing": {"remove_loops": false}});
    let (next, _boot) = Signex::new_boxed_from(
        Some(&saved_off),
        signex_commands::admission::ConfineRule::desktop(),
    );
    assert!(!next.interaction_state.route_page.toggles.remove_loops);
    let fresh = RoutingPrefs::from_json(None).toggles;
    assert!(fresh.remove_loops && !fresh.remove_loops_with_vias && fresh.remove_net_antennas);

    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "loops-c.snxpcb");
    app.interaction_state.route_page.toggles.remove_loops = false;
    route_across(&mut app, "place_board_route");
    escape(&mut app);
    assert!(old_run_kept(&app, &path));
}

/// The switches are read when the route lands, not when it started.
#[test]
fn a_toggle_switched_off_mid_route_applies_at_land() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "loops-d.snxpcb");
    route_across(&mut app, "place_board_route");
    app.set_route_toggle(RouteToggle::RemoveLoops, false);
    escape(&mut app);
    assert!(old_run_kept(&app, &path));
}

/// Quick Route removes loops as Interactive Routing does.
#[test]
fn a_quick_route_removes_the_old_path() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "loops-e.snxpcb");
    route_across(&mut app, "place_board_quick_route");
    escape(&mut app);
    assert!(old_run_gone(&app, &path));
}

/// Track never removes a loop (Caner, 2026-12-04, D1).
#[test]
fn a_clicked_track_duplicating_a_path_removes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "loops-f.snxpcb");
    route_across(&mut app, "place_board_track");
    escape(&mut app);
    assert!(old_run_kept(&app, &path));
    assert!(board_of(&app, &path).segments.len() > 3, "the track landed");
}

fn headless(app: &mut Signex, id: &str, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new(id).unwrap();
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

/// The operands of a straight route from pad 1 to pad 2.
fn across(path: &Path, extra: &[&str]) -> Vec<String> {
    let mut operands = vec![
        format!("document={}", path.display()),
        "start=P1.1".to_string(),
        "end=P2.1".to_string(),
    ];
    operands.extend(extra.iter().map(|s| s.to_string()));
    operands
}

/// The operand form never reads the person's switches: off unless asked,
/// and a dry run lists what would go.
#[test]
fn an_operand_route_removes_only_with_remove_loops_on() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "loops-g.snxpcb");
    assert!(app.interaction_state.route_page.toggles.remove_loops);
    let plain = answered(headless(&mut app, "place_board_route", &across(&path, &[])));
    assert_eq!(plain["removed"], json!([]));
    assert!(old_run_kept(&app, &path), "the person's ON is not read");
    undo(&mut app);

    let ask = ["remove_loops=true", "dry_run=true"];
    let dry = answered(headless(
        &mut app,
        "place_board_route",
        &across(&path, &ask),
    ));
    let removed = dry["removed"].as_array().expect("removed").len();
    assert_eq!(removed, 3, "{dry}");
    assert!(old_run_kept(&app, &path), "a dry run changes nothing");

    let landed = answered(headless(
        &mut app,
        "place_board_route",
        &across(&path, &["remove_loops=true"]),
    ));
    assert_eq!(landed["removed"].as_array().map(Vec::len), Some(3));
    assert!(old_run_gone(&app, &path));
}

/// Track's operand form refuses a loop operand with the reason, and
/// removes nothing without one.
#[test]
fn place_board_track_duplicating_a_path_removes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "loops-h.snxpcb");
    let before = live(&app, &path);
    for asked in ["remove_loops=on", "loop_vias=false", "net_antennas=true"] {
        let refused = headless(&mut app, "place_board_track", &across(&path, &[asked]));
        match refused {
            CommandOutcome::Disabled { reason } => {
                let why = reason.render_en_us();
                assert!(
                    why.contains("Track does not remove loops"),
                    "{asked}: {why}"
                );
            }
            other => panic!("{asked}: not refused: {other:?}"),
        }
        assert_eq!(live(&app, &path), before, "{asked}: nothing changed");
    }
    let answer = answered(headless(&mut app, "place_board_track", &across(&path, &[])));
    assert_eq!(answer["removed"], json!([]));
    assert!(old_run_kept(&app, &path));
}

/// A loop operand takes `on`/`true` and `off`/`false`, as docs/CLI.md says;
/// anything else is refused with the reason.
#[test]
fn the_loop_operands_take_on_off_and_true_false() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "loops-k.snxpcb");
    for (value, removes) in [("on", 3), ("true", 3), ("off", 0), ("false", 0)] {
        let ask = [format!("remove_loops={value}"), "dry_run=true".to_string()];
        let ask: Vec<&str> = ask.iter().map(String::as_str).collect();
        let dry = answered(headless(
            &mut app,
            "place_board_route",
            &across(&path, &ask),
        ));
        let removed = dry["removed"].as_array().map(Vec::len);
        assert_eq!(removed, Some(removes), "{value}: {dry}");
    }
    let junk = headless(
        &mut app,
        "place_board_route",
        &across(&path, &["remove_loops=yes"]),
    );
    assert!(matches!(junk, CommandOutcome::Disabled { .. }), "{junk:?}");
    assert!(old_run_kept(&app, &path));
}

/// `route_options` cannot turn loop removal on: refused with the reason,
/// nothing changed; its answer reports the person's switches.
#[test]
fn route_options_refuses_loop_removal_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "loops-i.snxpcb");
    app.interaction_state.route_page.toggles.remove_loops = false;
    let document = format!("document={}", path.display());
    let refused = headless(
        &mut app,
        "route_options",
        &[document.clone(), "remove_loops=true".into()],
    );
    match refused {
        CommandOutcome::Disabled { reason } => {
            assert!(reason.render_en_us().contains("Properties setting"));
        }
        other => panic!("not refused: {other:?}"),
    }
    assert!(!app.interaction_state.route_page.toggles.remove_loops);
    let answer = answered(headless(&mut app, "route_options", &[document]));
    assert_eq!(answer["loop_removal"]["remove_loops"], json!(false));
}

/// Opening a board with a loop on it changes nothing.
#[test]
fn a_board_with_a_loop_is_unchanged_on_open() {
    let dir = tempfile::tempdir().unwrap();
    let (app, path) = app_with(dir.path(), "loops-j.snxpcb");
    assert!(old_run_kept(&app, &path));
    assert_eq!(board_of(&app, &path).segments.len(), 3);
}
