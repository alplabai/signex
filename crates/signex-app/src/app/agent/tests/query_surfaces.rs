//! #2326 slice 6.P5: today's query answers, pinned on the three surfaces
//! that ask, before slice 6 moves the handlers and slice 8 puts them behind
//! `core.query` (ADR-0006, "Driving ports").
//!
//! The surfaces: the agent socket, the headless entry the CLI runs, and the
//! person port `test_adapter::TestAdapter::query` drives (see [`by_port`]).
//! Pinned here: the document queries (`list_documents`, `document_info`,
//! `read_document`, `resolve`, `find_items`, `query_pins`), `project_settings`
//! and the project-level Rules reads (`rules_list`, `rules_get`,
//! `rules_matrix_get`, `rules_preset_diff`); on a project whose board is
//! open, the board queries (`measure_board`, `query_board_nets`,
//! `find_similar_items`, `board_panel`) and the Rules reads that need a
//! board (`rules_effective`, `rules_explain`, `rules_conflicts`). The checks
//! (`check_erc`, `check_drc`, `check_requirements`) have their own modules
//! beside this one. A palette, key or menu call of any query is refused.

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::pcb::{NetDef, PcbBoard, Point as BoardPoint, Segment};
use signex_types::project::{DrcRuleSet, ProjectRules};
use uuid::Uuid;

use super::{SHEET_A, app_at_work, app_in, call_pending, settle_pending, snapshot};
use crate::app::agent::Origin;
use crate::app::command::queries::tests::{WIRE_A, path, sheet, uid};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

fn doc(file: &str) -> String {
    path(file).display().to_string()
}

/// `args` as the socket sends them, as `name=value` operands.
fn operands(args: &Value) -> Vec<String> {
    let object = args.as_object().expect("operands are an object");
    object
        .iter()
        .map(|(name, value)| match value {
            Value::String(text) => format!("{name}={text}"),
            other => format!("{name}={other}"),
        })
        .collect()
}

fn parsed(id: &str, args: &Value) -> (AppCommandId, CommandArgs) {
    let command = AppCommandId::new(id).expect("a valid id");
    let texts = operands(args);
    if texts.is_empty() {
        return (command, CommandArgs::none());
    }
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    (command, args)
}

/// `outcome` driven to its end: a query that waits (the unrouted
/// connections without counts kept, PR #4148 review) is answered once
/// `task` lands; any other outcome is as given.
fn driven(app: &mut Signex, outcome: CommandOutcome, task: Task<Message>) -> CommandOutcome {
    match outcome {
        CommandOutcome::Deferred { ticket } => app.settle_deferred(ticket, task).0,
        outcome => outcome,
    }
}

/// [`driven`] for a query that must wait: it is answered `Deferred` first.
fn waited(app: &mut Signex, outcome: CommandOutcome, task: Task<Message>) -> CommandOutcome {
    assert!(
        matches!(outcome, CommandOutcome::Deferred { .. }),
        "it waits: {outcome:?}"
    );
    driven(app, outcome, task)
}

/// The headless entry's end for a query that waits: the entry settles a
/// waiting command before it returns (#2285), so it hands back the answer,
/// never `Deferred`.
fn settled_in_the_entry(
    _: &mut Signex,
    outcome: CommandOutcome,
    _: Task<Message>,
) -> CommandOutcome {
    assert!(
        !matches!(outcome, CommandOutcome::Deferred { .. }),
        "the headless entry settles what waits: {outcome:?}"
    );
    outcome
}

/// How a surface's first outcome is taken to its end: [`driven`],
/// [`waited`] or [`settled_in_the_entry`].
type Finish = fn(&mut Signex, CommandOutcome, Task<Message>) -> CommandOutcome;

/// The headless entry `signex-cli` runs.
fn by_cli(app: &mut Signex, id: &str, args: &Value) -> CommandOutcome {
    cli_then(app, id, args, driven)
}

fn cli_then(app: &mut Signex, id: &str, args: &Value, finish: Finish) -> CommandOutcome {
    let (command, args) = parsed(id, args);
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    finish(app, outcome, task)
}

/// The person port. It mirrors `TestAdapter::query` and must follow it: the
/// adapter builds its own app and cannot hold this fixture, whose socket and
/// CLI answers are compared on the same app. When slice 8 changes the
/// adapter's `query`, change this too;
/// `the_test_adapter_and_this_mirror_answer_alike` asks both.
fn by_port(app: &mut Signex, id: &str, args: &Value) -> CommandOutcome {
    port_then(app, id, args, driven)
}

fn port_then(app: &mut Signex, id: &str, args: &Value, finish: Finish) -> CommandOutcome {
    let (command, args) = parsed(id, args);
    app.with_origin(Origin::Person, |app| {
        let (outcome, task) = app.run_query_headless(&command, &args).expect("a query");
        finish(app, outcome, task)
    })
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

/// The en-US reason of a refusal, and whether it carries a catalog id.
fn refused(outcome: CommandOutcome) -> (String, bool) {
    match outcome {
        CommandOutcome::Disabled { reason } => (reason.render_en_us(), reason.id().is_some()),
        other => panic!("not refused: {other:?}"),
    }
}

/// The socket's answer, or its refusal reason, for `id`: the reply sent
/// in `update`, else the one sent once the request's task is driven (a
/// query that waits, as [`driven`]).
fn by_socket(app: &mut Signex, id: &str, args: &Value) -> Result<Value, String> {
    socket_then(app, id, args, false)
}

/// [`by_socket`]; with `waits`, the reply must not be sent in `update`.
fn socket_then(app: &mut Signex, id: &str, args: &Value, waits: bool) -> Result<Value, String> {
    let mut pending = call_pending(app, id, args.clone());
    let reply: Value = match pending.answer.try_recv() {
        Ok(Some(line)) => {
            assert!(!waits, "{id} {args}: answered in `update`: {line}");
            serde_json::from_str(&line).expect("a reply is JSON")
        }
        _ => settle_pending(app, pending),
    };
    assert_eq!(reply["id"], id, "{reply}");
    assert_eq!(
        reply["changed"],
        json!([]),
        "a query changes nothing: {reply}"
    );
    match reply["status"].as_str() {
        Some("answered") => Ok(reply["data"].clone()),
        Some("refused") => Err(reply["reason"].as_str().expect("a reason").to_string()),
        _ => panic!("neither answered nor refused: {reply}"),
    }
}

/// The answer, or the en-US refusal reason, as the socket says it.
fn said(outcome: CommandOutcome) -> Result<Value, String> {
    match outcome {
        CommandOutcome::Answered(value) => Ok(value),
        CommandOutcome::Disabled { reason } => Err(reason.render_en_us()),
        other => panic!("neither answered nor refused: {other:?}"),
    }
}

fn project() -> String {
    path("P.snxprj").display().to_string()
}

/// Two rules stored in the project: the Rules reads have rows to answer.
const RULES: &str = "rule sig_a on clearance when net == \"SIG\" require clearance >= 0.3mm then error\nrule sig_b on clearance when net == \"SIG\" require clearance >= 0.4mm then warning\n";

/// [`app_at_work`] with [`RULES`] stored in its project.
fn app_asked() -> Signex {
    let mut app = app_at_work();
    app.document_state.projects[0].data.rules = Some(ProjectRules {
        drc: DrcRuleSet {
            dsl: Some(RULES.into()),
            ..DrcRuleSet::default()
        },
        ..ProjectRules::default()
    });
    app
}

/// The queries every surface answers alike on [`app_asked`], with their
/// operands. `query_pins` is refused alike: the fixture's hierarchy is not
/// read; every other row is answered. The Rules reads name the project by
/// a sheet, as the socket lists no project document. `list_documents` and
/// `project_settings` differ on the socket (see
/// `the_socket_hides_the_project_document_the_cli_and_the_person_port_read`).
fn asked() -> Vec<(&'static str, Value)> {
    let sheet = || doc("a.snxsch");
    vec![
        ("describe", json!({"command": "list_documents"})),
        ("rules_list", json!({"document": sheet()})),
        ("rules_list", json!({"document": sheet(), "enabled": true})),
        ("rules_get", json!({"document": sheet(), "id": "sig_b"})),
        ("rules_matrix_get", json!({"document": sheet()})),
        (
            "rules_preset_diff",
            json!({"document": sheet(), "preset": "tier:standard"}),
        ),
        ("document_info", json!({"document": doc("a.snxsch")})),
        ("read_document", json!({"document": doc("a.snxsch")})),
        (
            "read_document",
            json!({"document": doc("b.snxsch"), "kinds": "wire"}),
        ),
        ("resolve", json!({"id": uid(WIRE_A).to_string()})),
        ("resolve", json!({"id": uid(SHEET_A).to_string()})),
        ("find_items", json!({"designator": "U3"})),
        (
            "find_items",
            json!({"document": doc("a.snxsch"), "net": "GND"}),
        ),
        (
            "query_pins",
            json!({"document": doc("a.snxsch"), "designator": "U3"}),
        ),
    ]
}

/// The names of the rules a `rules_list` answer lists, in order.
fn rule_names(listed: &Value) -> Vec<&str> {
    let rules = listed["rules"].as_array().expect("a list of rules");
    rules
        .iter()
        .map(|r| r["name"].as_str().expect("a name"))
        .collect()
}

/// #2865: what the Rules rows answer, not only that the surfaces agree: a
/// filter or a parse broken alike on every surface still fails here.
#[test]
fn the_rules_rows_answer_the_rules_the_project_stores() {
    let mut app = app_asked();
    let sheet = doc("a.snxsch");
    let listed = by_socket(&mut app, "rules_list", &json!({"document": sheet})).expect("listed");
    assert_eq!(listed["syntax_errors"], json!([]), "{listed}");
    assert_eq!(rule_names(&listed), ["sig_a", "sig_b"], "{listed}");

    let args = json!({"document": sheet, "enabled": true});
    let enabled = by_socket(&mut app, "rules_list", &args).expect("listed");
    assert_eq!(rule_names(&enabled), ["sig_a", "sig_b"], "both are on");
    let args = json!({"document": sheet, "enabled": false});
    let disabled = by_socket(&mut app, "rules_list", &args).expect("listed");
    assert!(rule_names(&disabled).is_empty(), "none is off: {disabled}");
}

/// The GND track of [`board`]; the SIG track is the next id.
const TRACK_GND: u128 = 0x2001;

fn track(id: u128, net: u32, y: f64) -> Segment {
    Segment {
        uuid: Uuid::from_u128(id),
        start: BoardPoint::new(0.0, y),
        end: BoardPoint::new(10.0, y),
        width: 0.25,
        layer: "TopCopper".into(),
        net,
        unknown_columns: Default::default(),
        attributes: Default::default(),
        locked: false,
    }
}

/// GND and SIG 0.35 mm apart centre to centre (a 0.1 mm gap) on a 2-layer
/// board, so [`RULES`] apply to SIG and a DRC finds the gap.
fn board() -> PcbBoard {
    let mut board = signex_types::project::SetupProfile::Custom
        .pcb(2)
        .new_board();
    board.nets = [(1, "GND"), (2, "SIG")]
        .into_iter()
        .map(|(number, name)| NetDef {
            number,
            name: name.into(),
        })
        .collect();
    board.segments = vec![track(TRACK_GND, 1, 0.0), track(TRACK_GND + 1, 2, 0.35)];
    board
}

/// [`app_asked`] with the project's board open and checked once, and the
/// index of the DRC finding of `sig_b`.
fn app_with_board() -> (Signex, usize) {
    let mut app = app_asked();
    let board_path = path("board.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    app.open_pcb_tab(board_path.clone(), "board.snxpcb".into(), board());
    let task = app.handle_pcb_drc_requested();
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the run lands");
    let done = app.document_state.pcb_drc.done_for(&board_path);
    let report = &done.expect("the board was checked").report;
    let finding = report
        .violations
        .iter()
        .position(|v| v.rule.as_deref() == Some("user::sig_b"))
        .expect("SIG's 0.1 mm gap breaks sig_b");
    (app, finding)
}

/// The board queries and the Rules reads that need a board, on
/// [`app_with_board`]; `finding` is the DRC finding `rules_explain` reads.
fn asked_of_the_board(finding: usize) -> Vec<(&'static str, Value)> {
    let board = || doc("board.snxpcb");
    let sheet = || doc("a.snxsch");
    let seed = Uuid::from_u128(TRACK_GND).to_string();
    vec![
        (
            "measure_board",
            json!({"document": board(), "start": "0,0", "end": "3,4"}),
        ),
        ("query_board_nets", json!({"document": board()})),
        (
            "find_similar_items",
            json!({"document": board(), "id": seed}),
        ),
        ("board_panel", json!({"document": board()})),
        (
            "rules_effective",
            json!({"document": sheet(), "net": "SIG"}),
        ),
        ("rules_conflicts", json!({"document": sheet()})),
        (
            "rules_explain",
            json!({"document": sheet(), "violation": finding.to_string()}),
        ),
        // Last: it is asked with no counts kept (see [`miss_the_kept_counts`]).
        (UNROUTED, json!({"document": board()})),
    ]
}

const UNROUTED: &str = "query_unrouted_connections";

/// PR #4148 review: move the board's revision on with no edit, so no
/// connection counts are kept for it and the next [`UNROUTED`] waits for
/// the board job instead of answering in `update`.
fn miss_the_kept_counts(app: &mut Signex) {
    let board = path("board.snxpcb");
    *app.document_state
        .pcb_revisions
        .entry(board.clone())
        .or_default() += 1;
    let revision = app.board_revision(&board);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(
        ratsnest.counts_for(&board, revision).is_none(),
        "a cache miss"
    );
}

/// What the headless entry leaves behind once it settled [`UNROUTED`] on a
/// cache miss (#2285): the one board job it waited for ran, nothing waits,
/// the job's counts are kept for the board's revision, and the window,
/// asked now, answers at once from those counts as the entry did.
fn the_entry_ran_the_board_job(app: &mut Signex, started: u64, cli: &Result<Value, String>) {
    let board = path("board.snxpcb");
    let revision = app.board_revision(&board);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert_eq!(ratsnest.jobs_started(), started + 1, "one board job ran");
    assert_eq!(ratsnest.waiting_counts(), 0, "nothing waits");
    assert!(
        ratsnest.counts_for(&board, revision).is_some(),
        "the job's counts are kept for the revision"
    );
    let (command, args) = parsed(UNROUTED, &json!({"document": doc("board.snxpcb")}));
    let kept = app.with_origin(Origin::Person, |app| {
        app.run_query_headless(&command, &args).expect("a query").0
    });
    assert!(
        matches!(kept, CommandOutcome::Answered(_)),
        "the kept counts answer at once: {kept:?}"
    );
    assert_eq!(&said(kept), cli, "the window and the CLI");
}

/// #2865 item 3: the board queries and the board-needing Rules reads,
/// pinned before slice 6 moves their handlers: every surface answers alike,
/// and each answer is what the board holds. [`UNROUTED`], asked on a cache
/// miss, is answered `Deferred` on the socket and the person port and
/// driven to its answer; the headless entry settles it before it returns.
#[test]
fn every_surface_gets_the_same_answer_to_each_board_query() {
    let (mut app, finding) = app_with_board();
    let mut answers = std::collections::BTreeMap::new();
    for (id, args) in asked_of_the_board(finding) {
        let waits = id == UNROUTED;
        let finish: Finish = if waits { waited } else { driven };
        let fresh = |app: &mut Signex| {
            if waits {
                miss_the_kept_counts(app);
            }
        };
        fresh(&mut app);
        let socket = socket_then(&mut app, id, &args, waits);
        fresh(&mut app);
        let started = app.interaction_state.pcb_ratsnest.jobs_started();
        let cli_finish: Finish = if waits { settled_in_the_entry } else { driven };
        let cli = said(cli_then(&mut app, id, &args, cli_finish));
        if waits {
            the_entry_ran_the_board_job(&mut app, started, &cli);
        }
        fresh(&mut app);
        let port = said(port_then(&mut app, id, &args, finish));
        assert_eq!(socket, cli, "{id} {args}: socket and CLI");
        assert_eq!(cli, port, "{id} {args}: CLI and the person port");
        let answer = socket.unwrap_or_else(|reason| panic!("{id} {args}: refused: {reason}"));
        answers.insert(id, answer);
    }

    let measured = &answers["measure_board"];
    let distance = measured["distance_mm"].as_f64().expect("a distance");
    assert!((distance - 5.0).abs() < 1e-9, "{measured}");
    let nets = answers["query_board_nets"]["nets"]
        .as_array()
        .expect("nets");
    let names: Vec<&str> = nets.iter().filter_map(|n| n["name"].as_str()).collect();
    assert_eq!(names, ["GND", "SIG"]);
    let similar = &answers["find_similar_items"];
    assert_eq!(similar["count"], 2, "both tracks: {similar}");
    assert_eq!(answers["board_panel"]["panel"], Value::Null);
    let effective = &answers["rules_effective"];
    assert_eq!(effective["source"]["rule"], "sig_b", "{effective}");
    assert_eq!(effective["value_mm"], 0.4, "{effective}");
    let flags = answers["rules_conflicts"]["flags"]
        .as_array()
        .expect("flags");
    assert!(
        flags
            .iter()
            .any(|f| f["rule"] == "sig_a" && f["flag"] == "shadowed"),
        "{flags:?}"
    );
    assert_eq!(answers["rules_explain"]["rule"], "user::sig_b");
    let unrouted = &answers[UNROUTED];
    assert_eq!(unrouted["count"], 0, "no pads, no lines: {unrouted}");
    assert_eq!(unrouted["coverage_complete"], true, "{unrouted}");
}

#[test]
fn every_surface_gets_the_same_answer_to_each_query() {
    let mut app = app_asked();
    for (id, args) in asked() {
        let socket = by_socket(&mut app, id, &args);
        let cli = said(by_cli(&mut app, id, &args));
        let port = said(by_port(&mut app, id, &args));
        assert_eq!(
            socket.is_ok(),
            id != "query_pins",
            "{id} {args}: {socket:?}"
        );
        assert_eq!(socket, cli, "{id} {args}: socket and CLI");
        assert_eq!(cli, port, "{id} {args}: CLI and the person port");
    }
}

/// [`by_port`] against the real `TestAdapter::query`, each on an app with
/// nothing open: an answer and a refusal.
#[test]
fn the_test_adapter_and_this_mirror_answer_alike() {
    let mut adapter = crate::test_adapter::TestAdapter::new();
    let mut app = Signex::new().0;
    let gone = doc("gone.snxsch");
    let listed = adapter.query("list_documents", &[]);
    assert_eq!(
        listed,
        Ok(answered(by_port(&mut app, "list_documents", &json!({}))))
    );
    let args = json!({"document": gone});
    let refusal = adapter
        .query("document_info", &[&format!("document={gone}")])
        .expect_err("refused");
    let crate::test_adapter::Outcome::Refused { reason_en, .. } = refusal else {
        panic!("not refused: {refusal:?}");
    };
    assert_eq!(
        reason_en,
        refused(by_port(&mut app, "document_info", &args)).0
    );
}

/// Today's split, pinned so slice 6 does not move it silently: the socket
/// keeps only documents that belong to a project (`document_entries` under
/// `agent.serving`), which drops the `.snxprj` row itself. So the socket
/// lists no project and refuses `project_settings`, which the CLI and the
/// person port answer.
#[test]
fn the_socket_hides_the_project_document_the_cli_and_the_person_port_read() {
    let mut app = app_at_work();
    let kinds = |listed: &Value| -> Vec<String> {
        let documents = listed["documents"].as_array().expect("documents");
        documents
            .iter()
            .map(|doc| doc["kind"].to_string())
            .collect()
    };
    let socket = by_socket(&mut app, "list_documents", &json!({})).expect("listed");
    let cli = answered(by_cli(&mut app, "list_documents", &json!({})));
    let port = answered(by_port(&mut app, "list_documents", &json!({})));
    assert_eq!(kinds(&socket), ["\"schematic\"", "\"schematic\""]);
    assert_eq!(
        kinds(&cli),
        ["\"schematic\"", "\"schematic\"", "\"project\""]
    );
    assert_eq!(cli, port, "CLI and the person port");

    let args = json!({"document": project()});
    let socket = by_socket(&mut app, "project_settings", &args).expect_err("refused");
    assert_eq!(socket, "P is not part of a project open in this app");
    let cli = answered(by_cli(&mut app, "project_settings", &args));
    let port = answered(by_port(&mut app, "project_settings", &args));
    assert_eq!(cli["project"], project().as_str());
    assert_eq!(cli, port, "CLI and the person port");
}

#[test]
fn asking_on_any_surface_leaves_the_persons_work_and_the_documents_as_they_were() {
    let mut app = app_asked();
    let before = snapshot(&app);
    let revisions = |app: &Signex| {
        ["a.snxsch", "b.snxsch"].map(|file| {
            let engine = &app.document_state.engines[&path(file)];
            (
                engine.revision(),
                app.document_state.is_document_dirty(&path(file)),
            )
        })
    };
    let documents = revisions(&app);
    for (id, args) in asked() {
        let _ = by_socket(&mut app, id, &args);
        let _ = by_cli(&mut app, id, &args);
        let _ = by_port(&mut app, id, &args);
    }
    assert_eq!(snapshot(&app), before, "selection, tool, gesture, palette");
    assert_eq!(revisions(&app), documents, "no edit, no dirty mark");
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(path("b.snxsch").as_path())
    );
}

/// The person's palette, key and menu route: no GUI surface shows a query's
/// data, so each is refused with today's legacy English (no catalog id yet).
#[test]
fn a_palette_key_or_menu_call_of_any_query_is_refused_with_todays_reason() {
    let mut app = app_at_work();
    for id in crate::app::command::queries::query_command_ids() {
        let command = AppCommandId::new(id).expect("a valid id");
        let (outcome, _task) = app.dispatch_command_reporting(&command, CommandArgs::none(), None);
        let (reason, has_id) = refused(outcome);
        assert_eq!(
            reason,
            format!("`{id}` is for agents and the CLI: it answers with data")
        );
        assert!(!has_id, "{id}: legacy English until #2644");
    }
}

#[test]
fn a_document_that_is_not_open_is_refused_with_one_reason_on_every_surface() {
    let mut app = app_at_work();
    let gone = doc("gone.snxsch");
    for id in ["document_info", "read_document"] {
        let args = json!({"document": gone});
        let socket = by_socket(&mut app, id, &args).expect_err("the socket refuses");
        let (cli, cli_has_id) = refused(by_cli(&mut app, id, &args));
        let (port, port_has_id) = refused(by_port(&mut app, id, &args));
        assert_eq!(socket, cli, "{id}: socket and CLI");
        assert_eq!(cli, port, "{id}: CLI and the person port");
        assert!(cli.contains("gone.snxsch"), "{id}: names it: {cli}");
        assert!(
            !cli_has_id && !port_has_id,
            "{id}: legacy English until #2644"
        );
    }
}

/// A missing required operand: the CLI and the person port reach the query,
/// which names the operand; the socket refuses at the operand parse first.
#[test]
fn a_query_missing_its_document_is_refused_on_every_surface() {
    let mut app = app_at_work();
    for id in ["document_info", "read_document", "query_pins"] {
        let want = format!("`{id}` needs the operand `document`");
        let (cli, _) = refused(by_cli(&mut app, id, &json!({})));
        let (port, _) = refused(by_port(&mut app, id, &json!({})));
        assert_eq!(cli, want, "{id}: CLI");
        assert_eq!(port, want, "{id}: the person port");
        let socket = by_socket(&mut app, id, &json!({})).expect_err("the socket refuses");
        assert!(
            socket.contains("document"),
            "{id}: socket names it: {socket}"
        );
    }
}

/// `list_diff_pairs` with a page that is not open: the socket and the CLI
/// answer alike once it is read, and no engine is left behind.
#[test]
fn the_pairs_of_a_closed_page_are_answered_alike_on_the_socket_and_the_cli() {
    use crate::app::diff_pair_classes::list::tests::{nets, pair_names, save};
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    save(dir.path(), "c.snxsch", nets(&["CLK+", "CLK-"]));
    // The child the open sheets place: read too, and it has no pairs.
    save(dir.path(), "power.snxsch", nets(&[]));
    app.document_state.projects[0]
        .data
        .sheets
        .push(super::sheet_entry("c"));
    super::super::journal::tests_support::bound_project(&mut app, dir.path());
    let engines = app.document_state.engines.len();

    // An open sheet names its project: the socket takes no project file here.
    let sheet = dir.path().join("a.snxsch").display().to_string();
    let args = json!({"document": sheet});
    let socket = by_socket(&mut app, "list_diff_pairs", &args).expect("the socket answers");
    let cli = answered(by_cli(&mut app, "list_diff_pairs", &args));

    assert_eq!(socket, cli, "socket and CLI");
    assert!(pair_names(&cli).contains(&"CLK".to_string()), "{cli}");
    assert_eq!(cli["incomplete"], false, "{cli}");
    assert_eq!(app.document_state.engines.len(), engines);
}

/// A project sheet that is not loaded is read for the answer and dropped:
/// no engine, tab or id stays, and every surface reads the same sheet.
#[test]
fn an_unloaded_project_sheet_is_answered_alike_and_leaves_no_engine_behind() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let unloaded = dir.path().join("c.snxsch");
    let text = signex_types::format::SnxSchematic::new(sheet(102))
        .write_string()
        .expect("encode the sheet");
    std::fs::write(&unloaded, text).unwrap();
    app.document_state.projects[0]
        .data
        .sheets
        .push(super::sheet_entry("c"));
    let engines = app.document_state.engines.len();
    let tabs = app.document_state.tabs.len();
    let before = snapshot(&app);

    let args = json!({"document": unloaded.display().to_string()});
    let socket = by_socket(&mut app, "read_document", &args).expect("the socket answers");
    let cli = answered(by_cli(&mut app, "read_document", &args));
    let port = answered(by_port(&mut app, "read_document", &args));

    assert_eq!(socket, cli, "socket and CLI");
    assert_eq!(cli, port, "CLI and the person port");
    assert!(cli.to_string().contains(&uid(WIRE_A).to_string()), "{cli}");
    assert!(!app.document_state.engines.contains_key(&unloaded));
    assert_eq!(app.document_state.engines.len(), engines);
    assert_eq!(app.document_state.tabs.len(), tabs);
    assert_eq!(snapshot(&app), before);
}
