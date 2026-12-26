//! #2959: `RequestOutcome::Ran` and `Answered` report the undo group the run landed in, and
//! undoing that group takes the whole run back as one step.

use signex_engine::Command;
use signex_engine::pcb::BoardCommand;
use signex_types::pcb::Point;
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::{AgentGatePassed, CommandArgs, CommandRequest, RequestOutcome, RequestSurface};
use crate::app::agent::tests::{app_at_work, end_the_wire};
use crate::app::command::queries::tests::{WIRE_A, app_with, path, uid};
use crate::app::handlers::editing_commands::net_color_driver as colours;
use crate::app::{Signex, UndoGroupKind, UndoGroupSheets};
use crate::keymap::AppCommandId;

const GUI: RequestSurface = RequestSurface::Gui { window: None };

fn request(name: &str) -> CommandRequest {
    let command = AppCommandId::new(name).expect("a valid id");
    CommandRequest::new(command, CommandArgs::none())
}

/// Run `name` as the window runs it, then read what it landed as the
/// headless and agent surfaces do: the window surface leaves plain steps
/// ungrouped, and that rule is pinned on its own below.
fn run_read_as_headless(app: &mut Signex, name: &str) -> RequestOutcome {
    let watch = app.watch_run();
    let (outcome, _task) = app.run_command_request(GUI, app.window_subject(), request(name));
    app.with_landed_group(outcome, watch, RequestSurface::Headless)
}

fn select_the_wire(app: &mut Signex) {
    app.interaction_state.current_tool = crate::app::Tool::Select;
    end_the_wire(app);
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.selected = vec![SelectedItem::new(uid(WIRE_A), SelectedKind::Wire)];
}

fn has_wire_a(app: &Signex) -> bool {
    let engine = &app.document_state.engines[&path("b.snxsch")];
    engine
        .document()
        .wires
        .iter()
        .any(|w| w.uuid == uid(WIRE_A))
}

#[test]
fn a_sheet_edit_reports_its_group_and_undo_takes_the_run_back_in_one_step() {
    let mut app = app_at_work();
    select_the_wire(&mut app);
    assert!(has_wire_a(&app));

    let outcome = run_read_as_headless(&mut app, "delete_selection");

    let group = outcome.undo_group().expect("a delete lands in a group");
    assert!(!has_wire_a(&app), "the wire is gone");
    let engine = &app.document_state.engines[&path("b.snxsch")];
    assert_eq!(engine.next_undo_group(), Some(group));
    app.handle_undo_requested();
    assert!(has_wire_a(&app), "one undo brought the wire back");
}

/// The CLI's and the agent's `undo document=...` is the per-sheet step: a
/// grouped headless run must not make it refuse.
#[test]
fn a_per_sheet_undo_and_redo_still_step_a_headless_runs_edit() {
    let mut app = app_at_work();
    select_the_wire(&mut app);
    let b = path("b.snxsch");
    let outcome = run_read_as_headless(&mut app, "delete_selection");
    assert!(outcome.undo_group().is_some());

    assert_eq!(app.step_sheet_on(&b, true), Ok(true));
    assert!(has_wire_a(&app), "the undo brought the wire back");
    assert_eq!(app.step_sheet_on(&b, false), Ok(true));
    assert!(!has_wire_a(&app), "the redo deleted it again");
}

#[test]
fn the_window_surface_leaves_a_plain_step_ungrouped() {
    let mut app = app_at_work();
    select_the_wire(&mut app);
    let (outcome, _task) =
        app.run_command_request(GUI, app.window_subject(), request("delete_selection"));
    assert_eq!(outcome, RequestOutcome::ran());
    let engine = &app.document_state.engines[&path("b.snxsch")];
    assert_eq!(engine.next_undo_group(), None);
}

#[test]
fn a_run_that_edits_nothing_reports_no_group() {
    let mut app = app_at_work();
    let outcome = run_read_as_headless(&mut app, "cycle_selection_mode");
    assert_eq!(outcome, RequestOutcome::ran());
    assert!(app.document_state.undo_groups.is_empty());
}

#[test]
fn a_read_only_query_reports_no_group() {
    let mut app = app_with(&[("a.snxsch", 100)]);
    let agent = RequestSurface::Agent(AgentGatePassed::after_gate());
    let (outcome, _task) =
        app.run_command_request(agent, app.agent_subject(), request("list_documents"));
    assert!(
        matches!(outcome, RequestOutcome::Answered { .. }),
        "{outcome:?}"
    );
    assert_eq!(outcome.undo_group(), None);
}

/// `color_net` paints through a sheet step (`SetNetColors`), so it is covered
/// by the plain-step group; only `assign_net_class` has a history of its own.
#[test]
fn color_net_reports_its_group_and_undo_takes_the_colour_back() {
    let mut app = app_at_work();
    let b = path("b.snxsch");
    let painted = |app: &Signex| app.document_state.engines[&b].document().net_colors.len();
    let before = painted(&app);
    let command = AppCommandId::new("color_net").expect("a valid id");
    let document = format!("document={}", b.display());
    let operands = ["at=5,0", "color=#336699", document.as_str()];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let agent = RequestSurface::Agent(AgentGatePassed::after_gate());

    let subject = app.agent_subject();
    let (outcome, _task) =
        app.run_command_request(agent, subject, CommandRequest::new(command, args));

    let group = outcome.undo_group().expect("a colour lands in a group");
    assert!(painted(&app) > before, "the net is painted");
    assert_eq!(
        app.document_state.engines[&b].next_undo_group(),
        Some(group)
    );
    app.handle_undo_requested();
    assert_eq!(painted(&app), before, "one undo took the colour back");
}

#[test]
fn a_board_edit_reports_its_group_and_undo_takes_the_run_back_in_one_step() {
    let dir = tempfile::tempdir().expect("temp dir");
    let board_path = dir.path().join("board.snxpcb");
    let (mut app, _task) = Signex::new();
    let empty: signex_types::pcb::PcbBoard =
        serde_json::from_value(serde_json::json!({"uuid": uuid::Uuid::from_u128(1)}))
            .expect("a board");
    app.open_pcb_tab(board_path.clone(), "board".into(), empty);
    let board =
        |app: &Signex| serde_json::to_string(app.document_state.pcb_board(&board_path).unwrap());
    let before = board(&app).unwrap();

    let watch = app.watch_run();
    let outline = BoardCommand::SetBoardOutline {
        outline: vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: 10.0, y: 0.0 },
            Point { x: 10.0, y: 10.0 },
        ],
    };
    app.execute_board_commands(&board_path, vec![outline], None)
        .expect("the board takes the edit");
    let outcome = app.with_landed_group(RequestOutcome::ran(), watch, RequestSurface::Headless);

    let group = outcome.undo_group().expect("a board edit lands in a group");
    assert_ne!(board(&app).unwrap(), before);
    assert!(app.step_board_undo_group(group, true));
    assert_eq!(board(&app).unwrap(), before, "one undo took the run back");
}

/// An empty board open in a tab at `path`.
fn open_empty_board(app: &mut Signex, path: &std::path::Path) {
    let empty: signex_types::pcb::PcbBoard =
        serde_json::from_value(serde_json::json!({"uuid": uuid::Uuid::from_u128(1)}))
            .expect("a board");
    app.open_pcb_tab(path.to_path_buf(), "board".into(), empty);
}

fn outline(size: f64) -> BoardCommand {
    BoardCommand::SetBoardOutline {
        outline: vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: size, y: 0.0 },
            Point { x: size, y: size },
        ],
    }
}

/// #4146: a run that makes two board steps lands them in one group; one
/// board Undo takes both back and one Redo brings both back.
#[test]
fn two_board_steps_of_one_run_undo_and_redo_as_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    let board_path = dir.path().join("board.snxpcb");
    let (mut app, _task) = Signex::new();
    open_empty_board(&mut app, &board_path);
    let board =
        |app: &Signex| serde_json::to_string(app.document_state.pcb_board(&board_path).unwrap());
    let before = board(&app).unwrap();

    let watch = app.watch_run();
    for size in [10.0, 20.0] {
        app.execute_board_commands(&board_path, vec![outline(size)], None)
            .expect("the board takes the edit");
    }
    let outcome = app.with_landed_group(RequestOutcome::ran(), watch, RequestSurface::Headless);
    let group = outcome.undo_group().expect("the run lands in a group");
    let after = board(&app).unwrap();
    let engine = app.document_state.board_engine(&board_path).unwrap();
    assert_eq!(engine.undo_group_top_len(group), 2, "both steps carry it");

    assert!(app.step_board_history(&board_path, true));
    assert_eq!(board(&app).unwrap(), before, "one undo took both back");
    assert!(app.step_board_history(&board_path, false));
    assert_eq!(board(&app).unwrap(), after, "one redo brought both back");
}

/// #4146: a plain board step a run left beside the sheet group it minted
/// joins that group, so one Undo takes the sheet and the board back.
#[test]
fn a_board_step_beside_a_minted_sheet_group_joins_it() {
    let mut app = app_with(&[("a.snxsch", 100)]);
    let a = path("a.snxsch");
    let dir = tempfile::tempdir().expect("temp dir");
    let board_path = dir.path().join("board.snxpcb");
    open_empty_board(&mut app, &board_path);
    let board =
        |app: &Signex| serde_json::to_string(app.document_state.pcb_board(&board_path).unwrap());
    let before = board(&app).unwrap();

    let watch = app.watch_run();
    let group = app.mint_undo_group();
    let mut colors = std::collections::HashMap::new();
    colors.insert(uid(WIRE_A), colours::color(6));
    let engine = app.document_state.engines.get_mut(&a).unwrap();
    engine.begin_transaction().unwrap();
    engine.execute(Command::SetNetColors { colors }).unwrap();
    engine.commit_transaction(Some(group)).unwrap();
    app.execute_board_commands(&board_path, vec![outline(10.0)], None)
        .expect("the board takes the edit");
    let outcome = app.with_landed_group(RequestOutcome::ran(), watch, RequestSurface::Headless);

    assert_eq!(outcome.undo_group(), Some(group));
    let record = &app.document_state.undo_groups[&group];
    assert_eq!(record.live, vec![a.clone()]);
    assert_eq!(record.boards, vec![board_path.clone()]);
    assert!(app.step_board_undo_group(group, true));
    assert_eq!(board(&app).unwrap(), before, "the board step went back");
    assert_eq!(
        app.document_state.engines[&a].next_redo_group(),
        Some(group)
    );
}

/// #2326: an undo and a redo from the board of a group that also changed
/// sheets say `step` for each sheet, the active one and the other.
#[test]
fn a_board_step_with_sheets_says_step_for_each_sheet() {
    use crate::app::root_binding::folder_key;
    use signex_commands::agent::{Event, EventCause, Status};

    let mut app = app_with(&[("a.snxsch", 100), ("b.snxsch", 101)]);
    let sheets = [path("a.snxsch"), path("b.snxsch")];
    let dir = tempfile::tempdir().expect("temp dir");
    let board_path = dir.path().join("board.snxpcb");
    open_empty_board(&mut app, &board_path);
    colours::activate(&mut app, &sheets[0]);

    let watch = app.watch_run();
    for sheet in &sheets {
        let colors = [(uid(WIRE_A), colours::color(6))].into_iter().collect();
        let engine = app.document_state.engines.get_mut(sheet).unwrap();
        engine.execute(Command::SetNetColors { colors }).unwrap();
    }
    app.execute_board_commands(&board_path, vec![outline(10.0)], None)
        .expect("the board takes the edit");
    let outcome = app.with_landed_group(RequestOutcome::ran(), watch, RequestSurface::Headless);
    let group = outcome.undo_group().expect("the run lands in a group");
    assert_eq!(app.document_state.undo_groups[&group].live.len(), 2);

    let changed = sheets.each_ref().map(|sheet| sheet.display().to_string());
    for undo in [true, false] {
        app.begin_request_events();
        assert!(app.step_board_history(&board_path, undo));
        let events = app.take_request_events(Status::Ran, &changed);
        assert_eq!(events.len(), sheets.len(), "{events:?}");
        for sheet in &sheets {
            let wanted = Event::DocumentChanged {
                document: folder_key(sheet).expect("a key"),
                collections: vec!["net_colors".to_string()],
                cause: EventCause::Step,
            };
            assert!(events.contains(&wanted), "undo {undo}: {events:?}");
        }
    }
}

/// #3573: a command group's record stays while a history holds the group,
/// on its redo side too, and goes once none does.
#[test]
fn a_command_group_record_goes_once_no_history_holds_it() {
    let mut app = app_at_work();
    select_the_wire(&mut app);
    let b = path("b.snxsch");
    let outcome = run_read_as_headless(&mut app, "delete_selection");
    let group = outcome.undo_group().expect("a delete lands in a group");
    app.handle_undo_requested();
    assert_eq!(
        app.document_state.engines[&b].next_redo_group(),
        Some(group)
    );

    let now = signex_engine::step_mark();
    assert_eq!(app.document_state.group_steps_after(now), None);
    assert!(
        app.document_state.undo_groups.contains_key(&group),
        "the redo side still holds the group"
    );

    // A new edit cuts the redo branch: no history holds the group now.
    let mut colors = std::collections::HashMap::new();
    colors.insert(uid(WIRE_A), colours::color(6));
    let engine = app.document_state.engines.get_mut(&b).unwrap();
    engine.execute(Command::SetNetColors { colors }).unwrap();
    assert!(!app.document_state.engines[&b].holds_group(group));
    let now = signex_engine::step_mark();
    assert_eq!(app.document_state.group_steps_after(now), None);
    assert!(
        !app.document_state.undo_groups.contains_key(&group),
        "the record outlived every step of its group"
    );
}

#[test]
fn a_project_wide_edit_reports_the_group_it_minted() {
    let mut app = app_with(&[("a.snxsch", 100), ("b.snxsch", 101)]);
    let (a, b) = (path("a.snxsch"), path("b.snxsch"));
    let watch = app.watch_run();
    let group = app.mint_undo_group();
    for sheet in [&a, &b] {
        let mut colors = std::collections::HashMap::new();
        colors.insert(uid(WIRE_A), colours::color(6));
        let engine = app.document_state.engines.get_mut(sheet).unwrap();
        engine.begin_transaction().unwrap();
        engine.execute(Command::SetNetColors { colors }).unwrap();
        engine.commit_transaction(Some(group)).unwrap();
    }
    let record = UndoGroupSheets {
        kind: UndoGroupKind::Replace,
        live: vec![a.clone(), b.clone()],
        ..Default::default()
    };
    app.document_state.undo_groups.insert(group, record);

    // Even on the window surface: the run minted this group itself.
    let outcome = app.with_landed_group(RequestOutcome::ran(), watch, GUI);

    assert_eq!(outcome.undo_group(), Some(group));
    app.handle_undo_requested();
    for sheet in [&a, &b] {
        assert_eq!(app.document_state.engines[sheet].next_undo_group(), None);
        assert_eq!(
            app.document_state.engines[sheet].next_redo_group(),
            Some(group)
        );
    }
}
