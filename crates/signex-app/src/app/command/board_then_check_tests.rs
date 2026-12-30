//! The seven board commands whose answer waits for a DRC check (#2326): the
//! six route commands and `set_footprint_position`. Pinned here: what refuses
//! them and in which order, the undo step each leaves, that a refusal owes no
//! check, and what an answer says when its check cannot run or lands late.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::net_class::NetClass;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::drc_answer_tests::{open, pad, track};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::diagnostics::Capture;
use crate::keymap::AppCommandId;

/// The footprint P1 of [`test_board`].
const P1: Uuid = Uuid::from_u128(0x101);
const READ_ONLY: &str = "This board opened read-only (a newer format), so it cannot be edited.";
const NOT_CHANGED: &str = "Footprint not changed: ";

/// One command with operands it takes on [`test_board`].
struct Case {
    id: &'static str,
    /// The name of its undo step, and for a route the start of its refusals.
    label: &'static str,
    operands: Vec<String>,
}

impl Case {
    fn is_move(&self) -> bool {
        self.id == "set_footprint_position"
    }

    /// The refusal the command says when the board does not take its edit.
    fn refused_edit(&self, why: &str) -> String {
        if self.is_move() {
            format!("{NOT_CHANGED}{why}")
        } else {
            format!("{}: the board refused the edit: {why}", self.label)
        }
    }

    fn with(&self, extra: &str) -> Vec<String> {
        let mut operands = self.operands.clone();
        operands.push(extra.to_string());
        operands
    }
}

/// The pair USB_P / USB_N with a stub each at the left, and net A's pads P1
/// at (0, 30) and P2 at (10, 30), with net A's track from P1 up to (0, 36).
fn test_board() -> Value {
    json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [
            {"number": 1, "name": "USB_P"}, {"number": 2, "name": "USB_N"},
            {"number": 3, "name": "A"}
        ],
        "footprints": [pad(1, 0.0, 30.0, (3, "A")), pad(2, 10.0, 30.0, (3, "A"))],
        "segments": [
            track(21, (0.0, 0.5), (1.0, 0.5), 1),
            track(22, (0.0, -0.5), (1.0, -0.5), 2),
            track(23, (0.0, 30.0), (0.0, 36.0), 3)
        ]
    })
}

/// The operand `name` at the board point (`x`, `y`).
fn at(app: &Signex, path: &Path, name: &str, (x, y): (f64, f64)) -> String {
    let origin = app.document_state.pcb_board(path).unwrap().options.origin;
    let shown = origin.to_user(Point::new(x, y));
    format!("{name}={},{}", shown.x, shown.y)
}

/// Every command, the move last.
fn cases(app: &Signex, path: &Path) -> Vec<Case> {
    let document = format!("document={}", path.display());
    let case = |id, label, operands: &[String]| Case {
        id,
        label,
        operands: [document.clone()]
            .into_iter()
            .chain(operands.iter().cloned())
            .collect(),
    };
    let text = |operand: &str| operand.to_string();
    let across = [text("start=P1.1"), text("end=P2.1")];
    let end = at(app, path, "end", (11.0, 0.0));
    let pair = [
        text("net=USB_N"),
        at(app, path, "start", (1.0, 0.5)),
        end.clone(),
    ];
    let several = [
        text("nets=USB_P,USB_N"),
        text("layer=TopCopper"),
        at(app, path, "start", (1.0, 0.0)),
        end,
    ];
    vec![
        case("place_board_track", "Track", &across),
        case("place_board_quick_route", "Quick Route", &across),
        case("place_board_route", "Interactive Routing", &across),
        case("place_board_diff_pair", "Differential Pair Routing", &pair),
        case("place_board_multi_route", "Multi-Route", &several),
        case(
            "place_board_via",
            "Via",
            &[at(app, path, "at", (20.0, 20.0)), text("net=A")],
        ),
        case(
            "set_footprint_position",
            "Position",
            &[format!("id={P1}"), at(app, path, "at", (0.0, 28.0))],
        ),
    ]
}

fn opened(dir: &Path) -> (Signex, PathBuf, Vec<Case>) {
    let (app, path) = open(dir, test_board());
    let cases = cases(&app, &path);
    (app, path, cases)
}

fn run(app: &mut Signex, id: &str, operands: &[String]) -> CommandOutcome {
    let (command, args) = parsed(id, operands);
    app.run_headless_command_in_test(&command, args).0
}

fn parsed(id: &str, operands: &[String]) -> (AppCommandId, CommandArgs) {
    let command = AppCommandId::new(id).unwrap();
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    (command, args)
}

fn answer_of(app: &mut Signex, id: &str, operands: &[String]) -> Value {
    match run(app, id, operands) {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("{id} is not answered: {other:?}"),
    }
}

fn refusal_of(app: &mut Signex, id: &str, operands: &[String]) -> String {
    match run(app, id, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{id} is not refused: {other:?}"),
    }
}

/// The board, its revision, its undo steps, and the checks asked for so far.
fn state(app: &Signex, path: &Path) -> (PcbBoard, u64, usize, u64, usize) {
    let engine = app.document_state.board_engine(path).expect("the board");
    let edits = &app.document_state.agent_edits;
    (
        engine.board().clone(),
        engine.revision(),
        engine.undo_len(),
        edits.tickets,
        edits.in_flight,
    )
}

#[test]
fn a_held_board_refuses_each_edit_and_owes_no_check() {
    let dir = tempfile::tempdir().unwrap();
    let (app, path, cases) = opened(dir.path());
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &path);
    let before = state(&app, &path);
    let held = format!("Not changed: board.snxpcb cannot be edited now. {HELD_REASON}");

    for case in &cases {
        let refusal = refusal_of(&mut app, case.id, &case.operands);
        assert_eq!(refusal, case.refused_edit(&held), "{}", case.id);
        assert!(state(&app, &path) == before, "{}: nothing changed", case.id);
    }
}

/// A dry run edits nothing, so who holds the board does not matter to it.
#[test]
fn a_dry_run_on_a_held_board_is_answered() {
    let dir = tempfile::tempdir().unwrap();
    let (app, path, cases) = opened(dir.path());
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &path);
    let before = app.document_state.pcb_board(&path).unwrap().clone();
    let revision = app.document_state.board_engine(&path).unwrap().revision();

    for case in cases.iter().filter(|case| !case.is_move()) {
        let answer = answer_of(&mut app, case.id, &case.with("dry_run=true"));
        assert_eq!(answer["dry_run"], true, "{}: {answer}", case.id);
        assert_eq!(answer["revision"], revision, "{}: {answer}", case.id);
        assert!(answer["drc_summary"].is_string(), "{}: {answer}", case.id);
    }
    assert_eq!(app.document_state.pcb_board(&path), Some(&before));
}

/// A read-only board refuses a route before any operand of it is read, a dry
/// run too; a move reads `corner` first and the footprints after.
#[test]
fn a_read_only_board_refuses_each_command_first() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, cases) = opened(dir.path());
    let mut board: PcbBoard = serde_json::from_value(test_board()).unwrap();
    board.unknown.newer_minor_source = Some("snxpcb/1.999".into());
    let tab = app.document_state.active_tab;
    let _ = app.close_tab_now(tab);
    app.open_pcb_tab(path.clone(), "board".into(), board);
    let before = state(&app, &path);

    for case in &cases {
        let expected = if case.is_move() {
            format!("{NOT_CHANGED}{READ_ONLY}")
        } else {
            READ_ONLY.to_string()
        };
        let refusal = refusal_of(&mut app, case.id, &case.operands);
        assert_eq!(refusal, expected, "{}", case.id);
        if case.is_move() {
            continue;
        }
        let dry = refusal_of(&mut app, case.id, &case.with("dry_run=true"));
        assert_eq!(dry, expected, "{}: a dry run", case.id);
        let bad = if case.id == "place_board_via" {
            case.with("via_drill=-1")
        } else {
            case.with("corner=round")
        };
        let refusal = refusal_of(&mut app, case.id, &bad);
        assert_eq!(refusal, expected, "{}: a bad operand", case.id);
    }

    let shift = cases.last().expect("the move");
    let refusal = refusal_of(&mut app, shift.id, &shift.with("corner=round"));
    assert!(
        refusal.starts_with("Footprint not changed: `corner` is one of "),
        "{refusal}"
    );
    // Neither `at` nor `points`: said only of a board that can be edited.
    let refusal = refusal_of(&mut app, shift.id, &shift.operands[..2]);
    assert_eq!(refusal, format!("{NOT_CHANGED}{READ_ONLY}"));
    assert!(state(&app, &path) == before, "nothing changed");
}

#[test]
fn each_edit_is_one_undo_step_named_after_its_tool() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, cases) = opened(dir.path());
    let before = app.document_state.pcb_board(&path).unwrap().clone();

    for case in &cases {
        answer_of(&mut app, case.id, &case.operands);
        let engine = app.document_state.board_engine(&path).unwrap();
        assert_eq!(engine.undo_label(), Some(case.label), "{}", case.id);
        assert_eq!(engine.undo_len(), 1, "{}: one step", case.id);
        let undone = app.document_state.undo_board(&path);
        assert_eq!(undone.ok(), Some(true), "{}", case.id);
        let now = app.document_state.pcb_board(&path);
        assert_eq!(now, Some(&before), "{}: undone", case.id);
    }
}

/// The project's one net class asks a clearance no rule can hold.
fn break_the_rules(app: &mut Signex) {
    app.document_state.projects[0].data.net_classes = vec![NetClass {
        patterns: vec!["*".to_string()],
        clearance: f64::INFINITY,
        ..NetClass::named("Unusable")
    }];
}

/// A route needs the rules to plan, after its operands are read; a via and a
/// move only need them for the check, so they land and say it did not run.
#[test]
fn rules_that_do_not_compile_refuse_a_route_and_leave_an_edit_unchecked() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, cases) = opened(dir.path());
    break_the_rules(&mut app);
    let before = state(&app, &path);
    let (routes, edits) = cases.split_at(5);

    for case in routes {
        let refusal = refusal_of(&mut app, case.id, &case.operands);
        let start = "Interactive Routing: the board's rules are not usable: ";
        assert!(refusal.starts_with(start), "{}: {refusal}", case.id);
        let refusal = refusal_of(&mut app, case.id, &case.with("corner=round"));
        let start = format!("{}: `corner` is one of ", case.label);
        assert!(refusal.starts_with(&start), "{}: {refusal}", case.id);
        assert!(state(&app, &path) == before, "{}: nothing changed", case.id);
    }

    for (steps, case) in (1..).zip(edits) {
        let answer = answer_of(&mut app, case.id, &case.operands);
        let coverage = &answer["drc_coverage"];
        assert_eq!(coverage["status"], "failed", "{}: {answer}", case.id);
        let code = &coverage["reasons"][0]["code"];
        assert_eq!(code, "rules_not_compiled", "{}: {answer}", case.id);
        let (_, _, undo, tickets, in_flight) = state(&app, &path);
        assert_eq!(undo, steps, "{}: landed once", case.id);
        // Answered at once: there is no check to wait for.
        assert_eq!((tickets, in_flight), (before.3, before.4), "{}", case.id);
        if case.is_move() {
            assert!(answer["dragged"].is_array(), "{answer}");
            assert!(answer.get("drc").is_none(), "{answer}");
        } else {
            assert_eq!(answer.get("drc"), Some(&Value::Null), "{answer}");
            let summary = answer["drc_summary"].as_str().expect("a summary");
            let start = "DRC was not run on the new copper: ";
            assert!(summary.starts_with(start), "{summary}");
        }
    }
}

/// The board of the answer is the one the edit left: closed and opened again
/// it is another one, also for a dry run, which changed nothing.
#[test]
fn a_board_opened_again_before_the_check_lands_is_not_the_checked_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, cases) = opened(dir.path());
    let route = &cases[1];
    for operands in [route.operands.clone(), route.with("dry_run=true")] {
        let (command, args) = parsed(route.id, &operands);
        let agent = crate::app::agent::Origin::agent(Some(4242));
        let ran = app.with_origin(agent, |app| app.run_operands(&command, &args));
        let (CommandOutcome::Deferred { ticket }, task) = ran else {
            panic!("the route waits for its check: {:?}", ran.0);
        };
        let board = app.document_state.pcb_board(&path).unwrap().clone();
        let tab = app.document_state.active_tab;
        let _ = app.close_tab_now(tab);
        app.open_pcb_tab(path.clone(), "board".into(), board);

        let outcome = app.settle_deferred(ticket, task).0;
        let CommandOutcome::Answered(answer) = outcome else {
            panic!("not answered: {outcome:?}");
        };
        assert_eq!(answer.get("drc"), Some(&Value::Null), "{answer}");
        let why = "the board changed before the check finished";
        assert_eq!(answer["drc_reason"], why, "{answer}");
        assert_eq!(answer["drc_coverage"]["status"], "stale", "{answer}");
    }
}

#[test]
fn a_refused_command_owes_no_check_and_says_nothing_in_messages() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, cases) = opened(dir.path());
    let _ = crate::diagnostics::init_logging();
    let before = state(&app, &path);

    for case in &cases {
        let (operands, expected) = match case.id {
            "set_footprint_position" => (
                case.with("designator=P1"),
                format!("{NOT_CHANGED}name the footprints once: `id`, `designator` or `ids`"),
            ),
            "place_board_via" => (
                case.with("layers=TopCopper"),
                "Via: `layers` names two copper layers of this board".to_string(),
            ),
            _ => (
                case.with("through=1;2"),
                format!("{}: `through` lists the corners", case.label),
            ),
        };
        let caught = Capture::begin();
        let refusal = refusal_of(&mut app, case.id, &operands);
        let lines: Vec<String> = (caught.finish().into_iter())
            .map(|line| line.message)
            .collect();
        assert!(refusal.starts_with(&expected), "{}: {refusal}", case.id);
        assert!(lines.is_empty(), "{}: {lines:?}", case.id);
        assert!(state(&app, &path) == before, "{}: nothing changed", case.id);
    }
}

/// Every operand of a route given wrong: the refusal names the first of them
/// that is still wrong, in this order.
#[test]
fn a_route_names_its_first_bad_operand() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), test_board());
    let wrong = [
        ("start=Q9.1", "start=P1.1", "Q9.1 names no pad"),
        ("through=1;2", "through=1,2", "`through` lists the corners"),
        ("end=Q8.1", "end=P2.1", "Q8.1 names no pad"),
        (
            "layer=Nope",
            "layer=TopCopper",
            "Nope is not a copper layer",
        ),
        ("width=-1", "width=0.3", "`width` takes a length"),
        ("net=NOPE", "net=A", "The board has no net named NOPE"),
        ("corner=round", "corner=90", "`corner` is one of"),
        ("mode=fly", "mode=shove", "`mode` is walkaround or shove"),
        (
            "remove_loops=maybe",
            "remove_loops=off",
            "`remove_loops` is on, off",
        ),
        (
            "gloss_route=max",
            "gloss_route=off",
            "`gloss_route` is off, weak",
        ),
    ];
    for (first, (_, _, why)) in wrong.iter().enumerate() {
        let mut operands = vec![format!("document={}", path.display())];
        operands.extend((wrong.iter().enumerate()).map(|(index, (bad, good, _))| {
            let operand = if index < first { good } else { bad };
            operand.to_string()
        }));
        let refusal = refusal_of(&mut app, "place_board_route", &operands);
        let expected = format!("Interactive Routing: {why}");
        assert!(refusal.starts_with(&expected), "{expected}: {refusal}");
    }
}
