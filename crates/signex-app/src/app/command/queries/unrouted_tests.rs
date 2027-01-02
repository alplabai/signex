//! `query_unrouted_connections`: the ratsnest's lines as data. The lines are
//! the ones the canvas draws, the net filter narrows them, and a board whose
//! nets are all routed lists none. See `docs/CLI.md`, "Board queries".

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_types::pcb::{PcbBoard, Point, Zone};
use signex_types::pcb_origin::BoardOrigin;
use signex_types::zone_pour::POUR_FILL;
use signex_types::zone_pour_shape::PourFillMode;
use uuid::Uuid;

use iced::Task;
use signex_engine::pcb::BoardCommand;
use signex_i18n::{RenderTranslatable, ids};

use crate::app::agent::Origin;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::handlers::pcb_board_job_tests::land_jobs;
use crate::app::state::{JobTicket, RatsnestKey};
use crate::app::{Message, PcbMsg, Signex, UiMsg};
use crate::keymap::AppCommandId;

/// A pad of footprint `fp` at `(0, y)` of its origin, on a net.
fn pad(n: u128, number: &str, y: f64, net: u32, name: &str) -> Value {
    json!({
        "uuid": Uuid::from_u128(n), "number": number, "pad_type": "smd",
        "shape": "rect", "position": {"x": 0.0, "y": y}, "size": {"x": 1.0, "y": 1.0},
        "drill": null, "layers": ["TopCopper"], "net": {"number": net, "name": name}
    })
}

fn footprint(n: u128, reference: &str, x: f64, pads: Vec<Value>) -> Value {
    json!({
        "uuid": Uuid::from_u128(n), "reference": reference, "value": "10k",
        "footprint_id": "R_0603", "position": {"x": x, "y": 10.0}, "rotation": 0.0,
        "layer": "TopCopper", "pads": pads
    })
}

/// R1 at (10, 10), R2 at (20, 10) and C1 at (30, 10), origin (0, 80).
/// GND (pad 1 of R1 and R2) is joined by a track; VCC (pad 2 of R1 and R2)
/// is one unrouted connection; SIG (pad 3 of all three) is two.
pub(super) fn board(with_unrouted: bool) -> PcbBoard {
    let mut r1 = vec![pad(0x11, "1", -1.0, 1, "GND")];
    let mut r2 = vec![pad(0x21, "1", -1.0, 1, "GND")];
    let mut c1 = Vec::new();
    if with_unrouted {
        r1.extend([pad(0x12, "2", 1.0, 2, "VCC"), pad(0x13, "3", 3.0, 3, "SIG")]);
        r2.extend([pad(0x22, "2", 1.0, 2, "VCC"), pad(0x23, "3", 3.0, 3, "SIG")]);
        c1.push(pad(0x31, "1", 3.0, 3, "SIG"));
    }
    let mut board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 0, "name": ""}, {"number": 1, "name": "GND"},
                 {"number": 2, "name": "VCC"}, {"number": 3, "name": "SIG"}],
        "footprints": [
            footprint(0x10, "R1", 10.0, r1),
            footprint(0x20, "R2", 20.0, r2),
            footprint(0x30, "C1", 30.0, c1)
        ],
        "segments": [{"uuid": Uuid::from_u128(0x40), "start": {"x": 10.0, "y": 9.0},
                      "end": {"x": 20.0, "y": 9.0}, "width": 0.25,
                      "layer": "TopCopper", "net": 1}]
    }))
    .expect("the fixture board");
    board.options.origin = BoardOrigin::new(Point::new(0.0, 80.0));
    board
}

pub(super) fn open_board(dir: &tempfile::TempDir, board: PcbBoard) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    (app, path)
}

/// The query run as a command client's query runs, and the task it leaves
/// (the board job it waits for, when its counts are not kept), not run.
/// Not through the headless entry: that one settles a waiting command
/// before it returns (#2285), so it never hands back `Deferred`.
pub(super) fn run_held(
    app: &mut Signex,
    path: &Path,
    extra: &[&str],
) -> (CommandOutcome, Task<Message>) {
    let id = AppCommandId::new("query_unrouted_connections").expect("a catalog id");
    let document = format!("document={}", path.display());
    let mut operands = vec![document.as_str()];
    operands.extend(extra);
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands parse");
    let origin = Origin::agent(Some(std::process::id()));
    app.with_origin(origin, |app| app.run_query_headless(&id, &args))
        .expect("a query")
}

/// [`run_held`] driven to its outcome: a query that waits for the board
/// job is answered once the job lands.
fn run(app: &mut Signex, path: &Path, extra: &[&str]) -> CommandOutcome {
    match run_held(app, path, extra) {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    }
}

pub(super) fn answered(app: &mut Signex, path: &Path, extra: &[&str]) -> Value {
    match run(app, path, extra) {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

const STRIP_EDGE_RULE: &str = "rule e on edge require clearance >= 0.8mm then error\n";

/// Two GND pads joined only by a pour strip 0.7 mm wide along the board
/// edge, which an edge gap of 0.8 mm removes.
fn strip_board() -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 0, "name": ""}, {"number": 1, "name": "GND"}],
        "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
        "footprints": [
            footprint(0x10, "R1", 0.0, vec![pad(0x11, "1", 0.0, 1, "GND")]),
            footprint(0x20, "R2", 10.0, vec![pad(0x21, "1", 0.0, 1, "GND")])
        ],
        "zones": [{
            "uuid": Uuid::from_u128(0x50), "net": 1, "net_name": "GND",
            "layer": "TopCopper", "fill_type": POUR_FILL, "clearance": 0.2,
            "outline": [{"x": -1.0, "y": 9.0}, {"x": 11.0, "y": 9.0},
                        {"x": 11.0, "y": 9.7}, {"x": -1.0, "y": 9.7}]
        }]
    }))
    .expect("the strip board");
    board.outline = [(-1.0, 9.0), (11.0, 9.0), (11.0, 15.0), (-1.0, 15.0)]
        .map(|(x, y)| Point::new(x, y))
        .to_vec();
    board
}

fn open_strip_board(dir: &tempfile::TempDir) -> (Signex, PathBuf) {
    let (mut app, path) = open_board(dir, strip_board());
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    (app, path)
}

fn store_strip_edge_rule(app: &mut Signex) {
    let id = app.document_state.projects[0].id;
    app.commit_rules_text(id, STRIP_EDGE_RULE.into(), &[])
        .expect("the rule is stored");
}

/// GND's `unrouted` as `query_board_nets` answers it.
fn gnd_unrouted_of_board_nets(app: &mut Signex, path: &Path) -> Value {
    let id = AppCommandId::new("query_board_nets").expect("a catalog id");
    let document = format!("document={}", path.display());
    let args =
        CommandArgs::parse_operands(&id, &[document.as_str(), "net=GND"]).expect("operands parse");
    match app.run_query_headless(&id, &args).expect("a query").0 {
        CommandOutcome::Answered(answer) => answer["nets"][0]["unrouted"].clone(),
        other => panic!("not answered: {other:?}"),
    }
}

/// Review of #4389, control: with no edge rule both queries read the strip
/// as the connection; with the rule set before the first fill the
/// connection query reads it as open.
#[test]
fn the_strip_joins_the_pads_until_the_edge_rule_cuts_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_strip_board(&dir);
    assert_eq!(answered(&mut app, &path, &[])["count"], 0);
    assert_eq!(gnd_unrouted_of_board_nets(&mut app, &path), 0);

    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_strip_board(&dir);
    store_strip_edge_rule(&mut app);
    assert_eq!(answered(&mut app, &path, &[])["count"], 1);
}

/// Review of #4389: the net query counts the same open connection.
#[test]
fn the_net_query_agrees_with_the_unrouted_query_under_an_edge_rule() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_strip_board(&dir);
    store_strip_edge_rule(&mut app);
    let count = answered(&mut app, &path, &[])["count"].clone();
    assert_eq!(gnd_unrouted_of_board_nets(&mut app, &path), count);
}

/// Review of #4389: an edge rule stored after the first answer changes the
/// next one.
#[test]
fn the_unrouted_query_follows_an_edge_rule_stored_after_the_first_answer() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_strip_board(&dir);
    assert_eq!(answered(&mut app, &path, &[])["count"], 0, "control");
    store_strip_edge_rule(&mut app);
    let board = app.document_state.pcb_board(&path).unwrap().clone();
    assert!(
        !app.board_pour_edge_gaps(&path, &board).is_empty(),
        "control: the rule applies to the board"
    );
    assert_eq!(answered(&mut app, &path, &[])["count"], 1);
}

/// The unrouted count the board job kept for `key`.
fn kept_unrouted(app: &Signex, key: &RatsnestKey) -> Option<usize> {
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    ratsnest.counts_for(&key.0, key.1).map(|c| c.unrouted)
}

/// #4389: a rule edit does not move the board's revision, yet the board in
/// view starts a new fill job with the rule's gap, and its counts follow.
#[test]
fn a_stored_edge_rule_starts_a_new_fill_job_at_the_same_revision() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_strip_board(&dir);
    app.interaction_state.pcb_ratsnest.run_jobs();
    crate::app::handlers::pcb_board_job_tests::land_board_work(&mut app);
    let key = key_of(&app, &path);
    let control = kept_unrouted(&app, &key);
    assert_eq!(control, Some(0), "control: the strip joins");
    let started = app.interaction_state.pcb_ratsnest.jobs_started();
    store_strip_edge_rule(&mut app);
    assert_eq!(key_of(&app, &path), key, "the rule edit keeps the revision");
    assert_eq!(kept_unrouted(&app, &key), Some(0), "not yet followed");
    let _ = app.sync_board_work();
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.job_in_flight(&path), "a new fill job");
    assert_eq!(ratsnest.jobs_started(), started + 1);
    assert_eq!(kept_unrouted(&app, &key), None, "the old counts are owed");
    land_jobs(&mut app);
    assert_eq!(kept_unrouted(&app, &key), Some(1));
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.fills_for(&key).is_some(), "the new fill is held");
}

/// #4389: a board whose fill job failed starts no job by itself, but a
/// rule edit that changes its edge gaps lets the job run again.
#[test]
fn a_rule_edit_lets_a_failed_fill_job_run_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_strip_board(&dir);
    app.interaction_state.pcb_ratsnest.run_jobs();
    let _ = app.sync_board_work();
    let key = key_of(&app, &path);
    let (_, job) = (app.interaction_state.pcb_ratsnest)
        .job_of(&path)
        .expect("a job runs");
    let _ = app.update(Message::Pcb(PcbMsg::BoardWorkDone {
        key: key.clone(),
        job,
        result: Err("the fill panicked".into()),
        ticket: JobTicket::default(),
    }));
    let _ = app.sync_board_work();
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.job_failed(&key), "control: the job failed");
    assert!(!ratsnest.job_in_flight(&path), "control: none starts again");
    store_strip_edge_rule(&mut app);
    let _ = app.sync_board_work();
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(!ratsnest.job_failed(&key), "the failure is forgotten");
    assert!(ratsnest.job_in_flight(&path), "the job runs again");
    land_jobs(&mut app);
    assert_eq!(kept_unrouted(&app, &key), Some(1));
}

/// GND's row in the Net Inspector's board list.
fn inspector_gnd_unrouted(app: &Signex) -> usize {
    let view = app.document_view.panel_ctx.net_inspector.board.clone();
    let view = view.expect("the board's nets");
    let gnd = view.nets.iter().find(|row| row.name == "GND").expect("GND");
    gnd.unrouted
}

/// #4389: the Net Inspector reads the pours with the edge rule's gap, and
/// lists the board again when a rule is stored with the panel open.
#[test]
fn the_net_inspector_reads_the_pours_with_the_edge_rules_gap() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = open_strip_board(&dir);
    let open = || {
        let panel = crate::panels::PanelKind::NetInspector;
        Message::Overlay(crate::app::OverlayMsg::OpenPanel(panel))
    };
    let _ = app.update(open());
    assert_eq!(inspector_gnd_unrouted(&app), 0, "control: the strip joins");
    store_strip_edge_rule(&mut app);
    // Any update that ends with the panel syncs reads the board again.
    let _ = app.update(open());
    assert_eq!(inspector_gnd_unrouted(&app), 1);
}

/// The Routing stage's `routed` count as `layout_plan_status` answers it.
fn routing_stage_routed(app: &mut Signex, path: &Path) -> Value {
    let id = AppCommandId::new("layout_plan_status").expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&id, &[document.as_str()]).expect("operands parse");
    match app.run_headless_command_in_test(&id, args).0 {
        CommandOutcome::Answered(answer) => {
            let routing = &answer["stages"][1];
            assert_eq!(routing["stage"], "routing", "{answer}");
            routing["routed"].clone()
        }
        other => panic!("not answered: {other:?}"),
    }
}

/// #4389: the Routing stage of `layout_plan_status` reads the pours with
/// the edge rule's gap, so the net the gap opens is not routed.
#[test]
fn the_routing_stage_reads_the_pours_with_the_edge_rules_gap() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_strip_board(&dir);
    let control = routing_stage_routed(&mut app, &path);
    assert_eq!(control, 1, "control: GND joins");
    store_strip_edge_rule(&mut app);
    assert_eq!(routing_stage_routed(&mut app, &path), 0);
}

#[test]
fn the_endpoints_are_the_lines_the_canvas_draws() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, board(true));
    let held = app.document_state.pcb_board(&path).unwrap().clone();
    app.interaction_state.pcb_ratsnest.refresh(None, &held);
    let drawn = app.interaction_state.pcb_ratsnest.lines().to_vec();
    assert_eq!(drawn.len(), 3, "VCC once, SIG twice");

    let answer = answered(&mut app, &path, &[]);
    let listed = answer["connections"].as_array().expect("a list");
    assert_eq!((answer["count"].as_u64(), listed.len()), (Some(3), 3));
    let origin = held.options.origin;
    let at = |end: &Value| end["at_mm"].clone();
    for (line, row) in drawn.iter().zip(listed) {
        let (from, to) = (
            origin.to_user(line.from.to_mm()),
            origin.to_user(line.to.to_mm()),
        );
        assert_eq!(at(&row["from"]), json!([from.x, from.y]), "{row}");
        assert_eq!(at(&row["to"]), json!([to.x, to.y]), "{row}");
    }
    let vcc = &listed[0];
    assert_eq!(vcc["net"], "VCC");
    assert_eq!(
        vcc["from"],
        json!({"designator": "R1", "pad": "2", "at_mm": [10.0, 69.0]})
    );
    assert_eq!(
        vcc["to"],
        json!({"designator": "R2", "pad": "2", "at_mm": [20.0, 69.0]})
    );
    assert_eq!(vcc["length_mm"], 10.0);
    assert_eq!(listed[1]["to"]["designator"], "R2");
    assert_eq!(listed[2]["to"]["designator"], "C1");
}

#[test]
fn net_narrows_the_list_to_one_net() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, board(true));
    let sig = answered(&mut app, &path, &["net=sig"]);
    assert_eq!(sig["count"], 2, "{sig}");
    assert!(
        sig["connections"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["net"] == "SIG")
    );
    let vcc = answered(&mut app, &path, &["net=VCC"]);
    assert_eq!(vcc["count"], 1, "{vcc}");
    let gnd = answered(&mut app, &path, &["net=GND"]);
    assert_eq!(gnd["count"], 0, "the routed net lists none: {gnd}");
    match run(&mut app, &path, &["net=NOPE"]) {
        CommandOutcome::Disabled { .. } => {}
        other => panic!("an unknown net must be refused: {other:?}"),
    }
}

/// How the VCC pour of [`with_vcc_pour`] is set.
#[derive(Clone, Copy)]
enum Pour {
    /// It fills and covers R1.2 only.
    Fills,
    /// It is shelved: it holds no copper by choice.
    Shelved,
    /// Its hatch is finer than the fill draws: the fill fails.
    FillFails,
}

const VCC_POUR: u128 = 0x50;

/// [`board`] with a VCC pour on the top copper over R1.2 alone.
fn with_vcc_pour(pour: Pour) -> PcbBoard {
    let mut board = board(true);
    let mut zone: Zone = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(VCC_POUR), "net": 2, "net_name": "VCC",
        "layer": "TopCopper", "fill_type": POUR_FILL, "clearance": 0.2,
        "outline": [{"x": 8.0, "y": 10.2}, {"x": 12.0, "y": 10.2},
                    {"x": 12.0, "y": 11.8}, {"x": 8.0, "y": 11.8}]
    }))
    .expect("the fixture pour");
    match pour {
        Pour::Fills => {}
        Pour::Shelved => zone.shelved = true,
        Pour::FillFails => {
            zone.fill_mode = PourFillMode::Hatched;
            zone.hatch_width = 0.000_001;
            zone.hatch_gap = 0.000_001;
        }
    }
    board.zones.push(zone);
    board
}

/// The VCC answer of [`with_vcc_pour`]`(pour)`, from the cached counts when
/// `cached`, else with none cached for the board's revision.
fn vcc_answer(pour: Pour, cached: bool) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, with_vcc_pour(pour));
    if cached {
        let held = app.document_state.pcb_board(&path).unwrap().clone();
        let key = (path.clone(), app.board_revision(&path));
        app.interaction_state.pcb_ratsnest.refresh(Some(key), &held);
    }
    let before = app.document_state.pcb_board(&path).cloned();
    let answer = answered(&mut app, &path, &["net=VCC"]);
    assert_eq!(app.document_state.pcb_board(&path).cloned(), before);
    answer
}

/// PR #4148 review: a pour whose copper fill failed is no connection the
/// pour will make. The line stays, its prediction is off, and the reply
/// says its coverage is incomplete, naming the pour and why; from the
/// cached counts and without them alike.
#[test]
fn a_failed_pour_fill_predicts_no_connection_and_says_coverage_is_incomplete() {
    for cached in [true, false] {
        let answer = vcc_answer(Pour::FillFails, cached);
        assert_eq!(answer["count"], 1, "the line stays: {answer}");
        let row = &answer["connections"][0];
        assert_eq!(row["pour_will_connect"], false, "{answer}");
        let pour = json!({"zone": Uuid::from_u128(VCC_POUR).to_string(), "reason": "hatch"});
        assert_eq!(row["failed_pours"], json!([pour]), "{answer}");
        assert_eq!(answer["coverage_complete"], false, "{answer}");
        let mut named = pour;
        named["net"] = json!("VCC");
        assert_eq!(answer["failed_pours"], json!([named]), "{answer}");
    }
}

/// The controls: a shelved pour predicts nothing and failed nothing; a pour
/// that fills predicts its connection. Both leave the coverage complete.
#[test]
fn a_shelved_or_filled_pour_leaves_the_coverage_complete() {
    for cached in [true, false] {
        for (pour, will_connect) in [(Pour::Shelved, false), (Pour::Fills, true)] {
            let answer = vcc_answer(pour, cached);
            assert_eq!(answer["count"], 1, "{answer}");
            let row = &answer["connections"][0];
            assert_eq!(row["pour_will_connect"], will_connect, "{answer}");
            assert_eq!(row["failed_pours"], json!([]), "{answer}");
            assert_eq!(answer["coverage_complete"], true, "{answer}");
            assert_eq!(answer["failed_pours"], json!([]), "{answer}");
        }
    }
}

/// PR #4148 review: a failed fill on a net with no unrouted line still
/// leaves the coverage incomplete, for the fully routed net asked by
/// `net=` and for the whole board; a net without one reads complete.
#[test]
fn a_failed_pour_of_a_routed_net_says_coverage_is_incomplete() {
    let mut board = with_vcc_pour(Pour::FillFails);
    let zone = board.zones.last_mut().expect("the pour");
    (zone.net, zone.net_name) = (1, "GND".into());
    let pour = json!({"zone": Uuid::from_u128(VCC_POUR).to_string(),
                      "reason": "hatch", "net": "GND"});
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, board);
    let gnd = answered(&mut app, &path, &["net=GND"]);
    assert_eq!(gnd["count"], 0, "GND is routed: {gnd}");
    assert_eq!(gnd["coverage_complete"], false, "{gnd}");
    assert_eq!(gnd["failed_pours"], json!([pour]), "{gnd}");
    let all = answered(&mut app, &path, &[]);
    assert_eq!(all["count"], 3, "{all}");
    assert_eq!(all["coverage_complete"], false, "{all}");
    assert_eq!(all["failed_pours"], json!([pour]), "{all}");
    let sig = answered(&mut app, &path, &["net=SIG"]);
    assert_eq!(sig["coverage_complete"], true, "{sig}");
    assert_eq!(sig["failed_pours"], json!([]), "{sig}");
}

#[test]
fn a_fully_routed_board_lists_none() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, board(false));
    let answer = answered(&mut app, &path, &[]);
    assert_eq!(answer["count"], 0, "{answer}");
    assert_eq!(answer["connections"], json!([]));
}

/// The board's key now: its path and revision.
fn key_of(app: &Signex, path: &Path) -> RatsnestKey {
    (path.to_path_buf(), app.board_revision(path))
}

/// What a refused wait must leave as it was: the board, its revision and
/// its undo depth.
fn board_and_history(app: &Signex, path: &Path) -> (Option<PcbBoard>, u64, Option<usize>) {
    let board = app.document_state.pcb_board(path).cloned();
    let undo = (app.document_state.board_engine(path)).map(|engine| engine.undo_len());
    (board, app.board_revision(path), undo)
}

/// The query run with its board job held back (a delayed worker): its
/// ticket, and the task the caller holds unrun, which keeps the job in
/// flight (a task dropped unlanded frees the board's job slot).
pub(super) fn deferred(app: &mut Signex, path: &Path, extra: &[&str]) -> (u64, Task<Message>) {
    match run_held(app, path, extra) {
        (CommandOutcome::Deferred { ticket }, held) => (ticket, held),
        (other, _) => panic!("the query must wait for the board job: {other:?}"),
    }
}

fn finished(app: &mut Signex, ticket: u64) -> CommandOutcome {
    app.take_finished_edit(ticket)
        .unwrap_or_else(|| panic!("query {ticket} was not settled"))
}

/// PR #4148 review: on a cache miss the query computes nothing in
/// `update`. It waits for the board job of the board's revision (a second
/// query joins the same job), the UI goes on processing events meanwhile,
/// and both are answered when the job lands; the canvas and the next query
/// then read the same kept counts.
#[test]
fn a_cache_miss_waits_for_the_board_job_while_the_ui_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, board(true));
    let key = key_of(&app, &path);
    assert!(
        app.interaction_state
            .pcb_ratsnest
            .counts_for(&key.0, key.1)
            .is_none()
    );
    let started = app.interaction_state.pcb_ratsnest.jobs_started();

    let (all, _held) = deferred(&mut app, &path, &[]);
    let (sig, _joined) = deferred(&mut app, &path, &["net=SIG"]);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert_eq!(ratsnest.jobs_started(), started + 1, "one job, joined");
    assert!(ratsnest.job_runs_for(&key));
    assert_eq!(ratsnest.waiting_counts(), 2);

    // The UI processes another event while both wait.
    let _ = app.update(Message::Ui(UiMsg::Noop));
    assert!(app.take_finished_edit(all).is_none(), "not before the job");
    assert_eq!(app.interaction_state.pcb_ratsnest.waiting_counts(), 2);

    land_jobs(&mut app);
    let CommandOutcome::Answered(answer) = finished(&mut app, all) else {
        panic!("the query is answered once its job lands");
    };
    assert_eq!(answer["count"], 3, "{answer}");
    let CommandOutcome::Answered(sig) = finished(&mut app, sig) else {
        panic!("the joined query is answered too");
    };
    assert_eq!(sig["count"], 2, "{sig}");
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert_eq!(ratsnest.waiting_counts(), 0);
    assert!(
        ratsnest.counts_for(&key.0, key.1).is_some(),
        "kept by revision"
    );
    match run_held(&mut app, &path, &[]).0 {
        CommandOutcome::Answered(again) => assert_eq!(again, answer),
        other => panic!("a cache hit answers at once: {other:?}"),
    }
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert_eq!(
        ratsnest.jobs_started(),
        started + 1,
        "nothing computed again"
    );
}

/// A board edited while the query waits: the job of the revision it asked
/// about lands, and the query is refused (its answer would be of another
/// board), settled once; the query itself changes no document or history.
#[test]
fn an_edit_while_the_query_waits_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, board(true));
    let (ticket, _held) = deferred(&mut app, &path, &[]);
    let r1 = BoardCommand::MoveFootprint {
        footprint: Uuid::from_u128(0x10),
        to: Point::new(11.0, 10.0),
    };
    app.execute_board_commands(&path, vec![r1], None)
        .expect("the move runs");
    let edited = board_and_history(&app, &path);

    land_jobs(&mut app);
    match finished(&mut app, ticket) {
        CommandOutcome::Disabled { reason } => {
            assert_eq!(reason.id(), Some(ids::BOARD_STATUS_UNROUTED_WAIT_ENDED));
        }
        other => panic!("a query of an edited board must be refused: {other:?}"),
    }
    assert_eq!(board_and_history(&app, &path), edited);
    assert_eq!(app.interaction_state.pcb_ratsnest.waiting_counts(), 0);
    assert!(app.take_finished_edit(ticket).is_none(), "settled once");
}

/// The board's tab closed while the query waits: it is refused at once,
/// and the job landing later settles nothing a second time.
#[test]
fn closing_the_board_while_the_query_waits_refuses_it_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, board(true));
    let (ticket, _held) = deferred(&mut app, &path, &[]);
    let tab = (app.document_state.tabs.iter())
        .position(|tab| tab.path == path)
        .expect("the board's tab");
    let _ = app.close_tab_now(tab);
    match finished(&mut app, ticket) {
        CommandOutcome::Disabled { reason } => {
            assert_eq!(reason.id(), Some(ids::BOARD_STATUS_UNROUTED_WAIT_ENDED));
        }
        other => panic!("a query of a closed board must be refused: {other:?}"),
    }
    assert_eq!(app.interaction_state.pcb_ratsnest.waiting_counts(), 0);
    land_jobs(&mut app);
    assert!(app.take_finished_edit(ticket).is_none(), "settled once");
}

/// The job the query waits for fails: the query is refused with the job's
/// reason, and nothing of the board or its history changes.
#[test]
fn a_failed_board_job_refuses_the_waiting_query_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, board(true));
    let before = board_and_history(&app, &path);
    let (ticket, _held) = deferred(&mut app, &path, &[]);
    let (board, revision, job) = (app.interaction_state.pcb_ratsnest.jobs_in_flight())
        .into_iter()
        .find(|(board, ..)| *board == path)
        .expect("the job the query waits for");
    let _ = app.update(Message::Pcb(PcbMsg::BoardWorkDone {
        key: (board, revision),
        job,
        result: Err("the worker stopped".into()),
        ticket: JobTicket::default(),
    }));
    match finished(&mut app, ticket) {
        CommandOutcome::Disabled { reason } => {
            assert_eq!(reason.id(), Some(ids::BOARD_STATUS_UPDATE_FAILED));
            assert!(reason.render_en_us().contains("the worker stopped"));
        }
        other => panic!("a failed job must refuse the query: {other:?}"),
    }
    assert_eq!(board_and_history(&app, &path), before);
    assert_eq!(app.interaction_state.pcb_ratsnest.waiting_counts(), 0);
}
