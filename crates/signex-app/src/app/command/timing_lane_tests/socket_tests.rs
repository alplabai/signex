//! `bind_timing_lane` on the command client's socket (`agent.serving`, #2704,
//! inventory row 8): its own step, what refuses it, what Messages says, and
//! what becomes of a drawing the person is typing into.

use signex_commands::agent::Status;
use signex_engine::{Command, DocumentPatch};
use signex_types::schematic::FillType;

use super::*;
use crate::app::agent::Origin;
use crate::app::command::placement_operands::{RunShown, show_run};
use crate::app::command::translator;
use crate::app::core::event::{ChangeCause, DocumentChanged};
use crate::app::core::mutation_outcome::MutationOutcome;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::WindowKind;
use crate::app::state::sheet_change::{CommandsRun, StepEnd, StepRefused};
use crate::panels::paper_dimensions;

const FILE: &str = "socket.snxsch";
const RECT: Uuid = Uuid::from_u128(0x2704_0008);

/// [`barred_sheet`] listed in an open project: the socket reaches no other.
fn barred_in_project(sheet: SchematicSheet, bars: Bars) -> Signex {
    let mut app = barred_sheet(FILE, sheet, bars);
    let folder = path(FILE).with_file_name("");
    let listing = app_workspace(&folder.to_string_lossy(), &[FILE]);
    app.document_state.projects = listing.document_state.projects;
    app
}

/// What `act` answers on the socket, and the Messages lines it adds. Every
/// line counts, as in [`lines_of`].
fn on_socket(
    app: &mut Signex,
    act: impl FnOnce(&mut Signex) -> CommandOutcome,
) -> (CommandOutcome, Vec<String>) {
    let last = recent_entries().last().map(|entry| entry.id);
    app.agent.serving = true;
    let outcome = act(app);
    app.agent.serving = false;
    let lines = (recent_entries().into_iter())
        .filter(|entry| last.is_none_or(|last| entry.id > last))
        .map(|entry| entry.message)
        .collect();
    (outcome, lines)
}

fn bind_lane(app: &mut Signex, lane: &str, net: &str) -> CommandOutcome {
    let (id, lane, net) = (
        format!("id={ID}"),
        format!("lane={lane}"),
        format!("net={net}"),
    );
    bind(app, FILE, &[&id, &lane, &net])
}

fn engine(app: &Signex) -> &Engine {
    &app.document_state.engines[&path(FILE)]
}

fn assert_no_step_is_left(app: &Signex) {
    let edits = &app.document_state.agent_edits;
    assert!(edits.target.is_none() && edits.joined.is_empty());
    assert!(!engine(app).in_transaction());
}

/// The step's line is the only one, the sheet is dirty, and one undo takes
/// the step back.
#[test]
fn a_landed_bind_says_its_label_once_and_undoes_in_one() {
    let mut app = barred_in_project(lanes_sheet(1), Bars::default());
    let before = document(&app, FILE);

    let (outcome, lines) = on_socket(&mut app, |app| bind_lane(app, "0", "CLK"));

    assert_eq!(answered(outcome)["changed"], true);
    let group = engine(&app).next_undo_group().expect("a grouped step");
    let label = format!(
        "Command client: bind_timing_lane on {FILE} (undo group {})",
        group.get()
    );
    assert_eq!(lines, [label]);
    assert!(app.document_state.is_document_dirty(&path(FILE)));
    assert_no_step_is_left(&app);
    let sheet = (app.document_state.engines.get_mut(&path(FILE))).expect("open");
    assert!(sheet.undo().expect("it undoes").is_some());
    assert!(!sheet.can_undo(), "one step");
    assert_eq!(document(&app, FILE), before);
}

/// The change reaches the request's reply once, for the whole step.
#[test]
fn a_landed_bind_shows_its_sheet_once() {
    let mut app = barred_in_project(lanes_sheet(1), Bars::default());
    app.begin_request_events();

    let (outcome, _) = on_socket(&mut app, |app| bind_lane(app, "0", "CLK"));

    answered(outcome);
    let changed = [path(FILE).display().to_string()];
    let events = app.take_request_events(Status::Answered, &changed);
    assert_eq!(events.len(), 1, "{events:?}");
}

/// Nothing to change: answered, with no step, no label and no line; the group
/// it was given is spent all the same.
#[test]
fn a_bind_that_changes_nothing_leaves_no_step() {
    let mut app = barred_in_project(kept_sheet(), Bars::default());
    let next = app.document_state.next_undo_group;

    let (outcome, lines) = on_socket(&mut app, |app| bind_lane(app, "1", "D2"));

    assert_eq!(answered(outcome)["changed"], false);
    assert_eq!(lines, [""; 0]);
    assert!(!engine(&app).can_undo());
    assert!(!app.document_state.is_document_dirty(&path(FILE)));
    assert!(app.document_state.agent_edits.labels.is_empty());
    assert_eq!(app.document_state.next_undo_group, next + 1);
    assert_no_step_is_left(&app);
}

/// The same reasons in the same order as off the socket, one line for a
/// barred sheet, and nothing applied.
#[test]
fn a_refused_bind_applies_nothing_and_names_the_first_reason() {
    let leased = Bars {
        read_only: false,
        ..ALL
    };
    let locked = Bars {
        locked: true,
        channel: true,
        ..Bars::default()
    };
    let channel = Bars {
        channel: true,
        ..Bars::default()
    };
    let cases = [
        (ALL, "9", "NOPE", READ_ONLY, 1),
        (leased, "9", "NOPE", HELD_REASON, 1),
        (locked, "9", "NOPE", UNKNOWN_NET, 0),
        (locked, "9", "CLK", NO_LANE, 0),
        (locked, "0", "CLK", LOCK, 0),
        (channel, "0", "CLK", CHANNEL, 1),
    ];
    for (bars, lane, net, expected, said) in cases {
        let mut app = barred_in_project(lanes_sheet(1), bars);
        let before = document(&app, FILE);
        let next = app.document_state.next_undo_group;
        let connectivity = engine(&app).connectivity_revision();

        let (outcome, lines) = on_socket(&mut app, |app| bind_lane(app, lane, net));

        assert_eq!(engine(&app).connectivity_revision(), connectivity);
        let reason = refusal(outcome);
        assert!(reason.contains(expected), "{expected}: {reason}");
        assert_eq!(lines.len(), said, "{expected}: {lines:?}");
        assert!(lines.iter().all(|line| line.contains(expected)));
        assert_eq!(document(&app, FILE), before, "{expected}");
        assert!(!engine(&app).can_undo(), "{expected}");
        assert_eq!(app.document_state.next_undo_group, next, "{expected}");
        assert_no_step_is_left(&app);
    }
}

/// What a refused landing took back is repainted where its sheet is shown: an
/// undocked window, with another sheet active. The end is made by hand,
/// because a step of one sheet has nothing landed to take back.
#[test]
fn a_refused_landing_repaints_its_background_sheet_in_an_undocked_window() {
    let mut app = barred_in_project(lanes_sheet(1), Bars::default());
    add_lanes_sheet(&mut app, "front.snxsch", 2);
    let sheet = path(FILE);
    assert_ne!(app.document_state.active_path.as_ref(), Some(&sheet));
    let window = iced::window::Id::unique();
    let shown = WindowKind::UndockedTab {
        path: sheet.clone(),
        title: FILE.to_string(),
    };
    app.ui_state.windows.insert(window, shown);
    let slot = app.seeded_canvas_slot(&sheet, paper_dimensions("A4"));
    app.interaction_state.canvases.insert(window, slot);
    let paper_size = "A3".to_string();
    let moved = (app.document_state.engines.get_mut(&sheet)).expect("open");
    (moved.execute(Command::SetPaperSize { paper_size })).expect("the sheet moves on");
    let taken_back = DocumentChanged {
        path: sheet,
        patch: DocumentPatch::FULL,
        cause: ChangeCause::Edit,
    };
    let run = CommandsRun {
        outcome: MutationOutcome::Failed,
        refusal: Some("not landed".to_string()),
        notices: Vec::new(),
        events: Vec::new(),
    };
    let end = StepEnd::Refused(StepRefused {
        reason: "not landed".to_string(),
        events: vec![taken_back.into()],
        after_ready: true,
    });

    let refused = show_run(&mut app, RunShown::COMMAND, run, Some(end)).err();

    assert_eq!(refused.as_deref(), Some("not landed"));
    let slot = &app.interaction_state.canvases[&window];
    let drawn = (slot.paper_width_mm, slot.paper_height_mm);
    assert_eq!(drawn, paper_dimensions("A3"));
}

fn rect(width: f64) -> SchDrawing {
    SchDrawing::Rect {
        uuid: RECT,
        start: Point::new(10.0, 10.0),
        end: Point::new(10.0 + width, 20.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    }
}

/// `FILE` behind `bars`, with a rectangle the person is typing a width into.
fn typed_into(bars: Bars) -> Signex {
    let mut sheet = lanes_sheet(1);
    sheet.drawings.push(rect(20.0));
    let mut app = barred_in_project(sheet, bars);
    let sheet = (app.document_state.engines.get_mut(&path(FILE))).expect("open");
    assert!(sheet.preview_drawing(rect(35.0)).expect("shown").changed);
    assert!(sheet.live_edit_drawing().is_some() && !sheet.can_undo());
    app
}

/// What the person is typing into a drawing becomes their own undo step,
/// under the client's when the bind lands and on its own when it is refused.
#[test]
fn a_bind_ends_a_typed_drawing_as_the_persons_own_step() {
    let leased = Bars {
        leased: true,
        ..Bars::default()
    };
    for (bars, lane, lands) in [
        (Bars::default(), "0", true),
        (Bars::default(), "9", false),
        (leased, "0", false),
    ] {
        let mut app = typed_into(bars);

        let (outcome, _) = on_socket(&mut app, |app| bind_lane(app, lane, "CLK"));

        assert_eq!(matches!(outcome, CommandOutcome::Answered(_)), lands);
        let sheet = (app.document_state.engines.get_mut(&path(FILE))).expect("open");
        assert_eq!(sheet.live_edit_drawing(), None, "lane {lane}");
        if lands {
            assert!(sheet.next_undo_group().is_some());
            assert!(sheet.undo().expect("the client's step").is_some());
        }
        assert_eq!(sheet.next_undo_group(), None, "lane {lane}");
        assert!(sheet.document().drawings.contains(&rect(35.0)));
        assert!(sheet.undo().expect("the person's step").is_some());
        assert!(sheet.document().drawings.contains(&rect(20.0)));
        assert!(!sheet.can_undo(), "lane {lane}");
    }
}

/// In a list on the socket the bind makes no step of its own: one group with
/// the list's label, and only the list's line.
#[test]
fn a_bind_in_a_list_is_part_of_the_lists_step() {
    let mut app = barred_in_project(lanes_sheet(1), Bars::default());
    let revision = engine(&app).revision();
    let bind = |lane: &str| {
        serde_json::json!({
            "id": "bind_timing_lane",
            "args": { "id": ID.to_string(), "lane": lane, "net": "CLK" },
        })
    };
    let operands = [
        format!("document={}", path(FILE).display()),
        format!("expect_revision={revision}"),
        format!("edits={}", serde_json::json!([bind("0"), bind("1")])),
        "summary=two lanes".to_string(),
    ];

    let (outcome, lines) = on_socket(&mut app, |app| run(app, "apply_edits", &operands));

    let answer = answered(outcome);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("two lanes: 2 edit(s)"), "{lines:?}");
    let group = engine(&app).next_undo_group().expect("one group");
    assert_eq!(answer["group"], group.get());
    assert_eq!(app.document_state.agent_edits.labels.len(), 1);
    let sheet = (app.document_state.engines.get_mut(&path(FILE))).expect("open");
    assert!(sheet.undo().expect("it undoes").is_some());
    assert!(!sheet.can_undo(), "one step");
    assert_no_step_is_left(&app);
}

/// Off the socket there is no step of the client's: a headless run, and a
/// person's press that runs the id while a request is served, whose origin
/// is still the client's.
#[test]
fn a_headless_bind_and_a_translated_one_stay_ungrouped() {
    let mut app = barred_in_project(lanes_sheet(1), Bars::default());
    let headless = app.with_origin(Origin::agent(None), |app| bind_lane(app, "0", "CLK"));
    assert_eq!(answered(headless)["changed"], true);
    assert!(engine(&app).can_undo());
    assert_eq!(engine(&app).next_undo_group(), None);

    let mut app = barred_in_project(lanes_sheet(1), Bars::default());
    let text = |value: &str| OperandValue::Text(value.to_string());
    let operands = vec![
        ("id", text(&ID.to_string())),
        ("lane", text("0")),
        ("net", text("CLK")),
    ];
    let (outcome, lines) = on_socket(&mut app, |app| {
        app.with_origin(Origin::agent(None), |app| {
            translator::run(app, "bind_timing_lane", &path(FILE), operands).0
        })
    });
    assert_eq!(answered(outcome)["changed"], true);
    assert_eq!(lines, [""; 0]);
    assert!(engine(&app).can_undo());
    assert_eq!(engine(&app).next_undo_group(), None);
    assert!(app.document_state.agent_edits.labels.is_empty());
}
