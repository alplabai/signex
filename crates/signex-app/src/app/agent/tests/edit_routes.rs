//! #2326: a sheet edit gives the same sheet whoever asks for it (the window,
//! the socket's single command, its edit list, the command line), as one undo
//! step that undo takes back and redo brings again exactly. The commands are
//! rows of a table, so one that moves into the core is held to the same. What
//! a refusal does on each route is in `edit_routes/refusals.rs`; that a click
//! places what the operands do is in `command/placement_operand_tests.rs` and
//! its neighbours.

mod boards;
mod refusals;

use serde_json::{Map, Value, json};
use signex_engine::Engine;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{SchematicSheet, SelectedItem, SelectedKind};

use super::admission_journal::{Fixture, fixture};
use super::{SHEET_B, WIRE_A, call_pending, end_the_wire, settle_pending, uid};
use crate::app::command::{
    CommandArgs, CommandOutcome, CommandRequest, RequestOutcome, RequestSurface,
};
use crate::app::handlers::canvas::placement_tests::shape_of;
use crate::app::{CommandPaletteMsg, Message, Tool};
use crate::keymap::AppCommandId;

/// The sheet in view, which every route edits.
const SHEET: &str = "b.snxsch";

/// Objects of the fixture's sheet (`command/queries/tests.rs`): a part at
/// (20, 20), a note at (5, 30) and a power port at (40, 0).
const PART: SelectedItem = SelectedItem {
    uuid: uuid::Uuid::from_u128(7),
    kind: SelectedKind::Symbol,
};
const NOTE: SelectedItem = SelectedItem {
    uuid: uuid::Uuid::from_u128(9),
    kind: SelectedKind::TextNote,
};
const PORT: SelectedItem = SelectedItem {
    uuid: uuid::Uuid::from_u128(11),
    kind: SelectedKind::Symbol,
};

/// Who asks for the edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    /// The person's command on their selection.
    Window,
    /// One command on the agent socket.
    Socket,
    /// One edit of an `apply_edits` list on the agent socket.
    EditList,
    /// The command as `signex-cli` runs it once admitted; its admission is in
    /// `admission_paths.rs`.
    CommandLine,
}

/// One command and the texts of its operands besides `document`.
struct Case {
    id: &'static str,
    operands: Vec<(&'static str, String)>,
    /// What the person has selected for the same edit.
    selected: Vec<SelectedItem>,
}

/// The commands on objects named by `ids`, or by the person's selection.
const ARRANGED: &[(&str, &[SelectedItem])] = &[
    ("align_left", &[PART, NOTE]),
    ("align_right", &[PART, NOTE]),
    ("align_top", &[PART, NOTE]),
    ("align_bottom", &[PART, NOTE]),
    ("align_horizontal_centers", &[PART, NOTE]),
    ("align_vertical_centers", &[PART, NOTE]),
    ("distribute_horizontally", &[PART, NOTE, PORT]),
    ("distribute_vertically", &[PART, NOTE, PORT]),
    ("align_to_grid", &[PART]),
    ("rotate_clockwise", &[PART]),
    ("rotate_counterclockwise", &[PART]),
    ("rotate_selection", &[PART]),
    ("rotate_selection_cw", &[PART]),
    ("mirror_x", &[PART]),
    ("mirror_y", &[PART]),
    ("flip_selected_x", &[PART]),
    ("flip_selected_y", &[PART]),
    ("bring_to_front", &[PART]),
    ("move_to_front", &[PART]),
    ("send_to_back", &[PORT]),
    ("delete_selection", &[NOTE]),
];

/// The grid `align_to_grid` uses, in mm: the part does not lie on it.
const GRID_MM: f32 = 3.0;

fn arranged() -> Vec<Case> {
    (ARRANGED.iter())
        .map(|&(id, items)| {
            let ids: Vec<String> = items.iter().map(|item| item.uuid.to_string()).collect();
            let mut operands = vec![("ids", ids.join(","))];
            if id == "align_to_grid" {
                operands.push(("grid_spacing", GRID_MM.to_string()));
            }
            Case {
                id,
                operands,
                selected: items.to_vec(),
            }
        })
        .collect()
}

fn unselected(id: &'static str, operands: &[(&'static str, &str)]) -> Case {
    let operands = (operands.iter())
        .map(|(name, text)| (*name, (*text).to_string()))
        .collect();
    Case {
        id,
        operands,
        selected: Vec::new(),
    }
}

/// The edits that must name their sheet: the pen and the click tools.
fn tool_edits() -> Vec<Case> {
    let wire = uid(WIRE_A).to_string();
    vec![
        unselected("color_net", &[("at", "5,0"), ("color", "#336699")]),
        unselected("split_wire", &[("id", wire.as_str()), ("at", "5,0")]),
        unselected("add_bus_entry", &[("at", "2.54,2.54")]),
        unselected(
            "add_sheet_drawing",
            &[("kind", "circle"), ("center", "80,20"), ("radius", "5")],
        ),
        unselected("add_harness_wire", &[("start", "80,40"), ("end", "90,50")]),
        unselected(
            "add_harness_connector",
            &[("start", "80,60"), ("end", "90,60")],
        ),
    ]
}

/// The placements, whose `document` is optional: an agent on the socket
/// reaches them through an edit list only.
fn placements() -> Vec<Case> {
    let span = [("start", "80,20"), ("end", "90,30")];
    vec![
        unselected("place_junction", &[("at", "20,20")]),
        unselected("place_no_connect", &[("at", "22,22")]),
        unselected("place_no_erc", &[("at", "50,50")]),
        unselected("place_net_label", &[("at", "24,24"), ("text", "AGENT")]),
        unselected(
            "place_local_net_label",
            &[("at", "24,24"), ("text", "AGENT")],
        ),
        unselected("place_global_label", &[("at", "24,24"), ("text", "AGENT")]),
        unselected(
            "place_hierarchical_label",
            &[("at", "24,24"), ("text", "AGENT")],
        ),
        unselected("place_text", &[("at", "80,20"), ("text", "Note")]),
        unselected("place_text_string", &[("at", "80,20"), ("text", "Note")]),
        unselected(
            "place_power_symbol",
            &[
                ("at", "80,20"),
                ("net_name", "GND"),
                ("lib_id", "power:GND"),
            ],
        ),
        unselected("place_diff_pair", &[("at", "80,20")]),
        unselected("place_parameter_set", &[("at", "5,0")]),
        unselected("place_compile_mask", &span),
        unselected("draw_line", &span),
        unselected("draw_graphic_line", &span),
        unselected("draw_rectangle", &span),
        unselected("draw_round_rectangle", &span),
        unselected(
            "draw_ellipse",
            &[("center", "80,20"), ("radius_x", "5"), ("radius_y", "3")],
        ),
        unselected(
            "place_linear_dimension",
            &[("start", "80,20"), ("end", "90,20"), ("at", "90,30")],
        ),
        unselected(
            "place_wire",
            &[("start", "80,20"), ("end", "90,30"), ("allow_open", "true")],
        ),
        unselected(
            "place_bus",
            &[("start", "80,20"), ("end", "90,30"), ("allow_open", "true")],
        ),
    ]
}

/// The empty child sheet that the fixture's sheets place, in memory: a name
/// that reaches other sheets is judged on the whole project.
fn load_the_child(f: &mut Fixture) {
    let child = SchematicSheet {
        uuid: uid(SHEET_B + 50),
        ..Default::default()
    };
    let engine = Engine::new(child).expect("engine");
    let path = f.dir.path().join("power.snxsch");
    f.app.document_state.engines.insert(path, engine);
}

/// The person in front of `b.snxsch`, nothing half drawn, typed or selected.
fn person_at_the_sheet() -> Fixture {
    let mut f = fixture();
    load_the_child(&mut f);
    end_the_wire(&mut f.app);
    f.app.interaction_state.current_tool = Tool::Select;
    f.app.interaction_state.active_canvas_mut().selected.clear();
    let _task = f
        .app
        .update(Message::CommandPalette(CommandPaletteMsg::Close));
    f
}

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a valid id")
}

/// The sheet as it would be written.
fn written(f: &Fixture) -> Value {
    let engine = &f.app.document_state.engines[&f.dir.path().join(SHEET)];
    serde_json::to_value(engine.document()).expect("a sheet serialises")
}

/// The sheet without the ids that each run makes anew.
fn shape(f: &Fixture) -> Value {
    shape_of(f.app.document_state.engines[&f.dir.path().join(SHEET)].document())
}

/// Whether the sheet has a step to undo, and one to redo.
fn history(f: &Fixture) -> (bool, bool) {
    let engine = &f.app.document_state.engines[&f.dir.path().join(SHEET)];
    (engine.can_undo(), engine.can_redo())
}

/// The person's command `name` from the window, driven to its end.
fn in_the_window(f: &mut Fixture, name: &str) -> RequestOutcome {
    let person = f.app.window_subject();
    let surface = RequestSurface::Gui { window: None };
    let request = CommandRequest::new(id(name), CommandArgs::none());
    let (outcome, task) = f.app.run_command_request(surface, person, request);
    f.driver
        .settle(&mut f.app, task)
        .expect("the command settles");
    outcome
}

/// Send `name` on the socket. Its refusal reason when it did not run.
fn on_the_socket(f: &mut Fixture, name: &str, args: Value) -> Result<(), String> {
    let pending = call_pending(&mut f.app, name, args);
    let reply = settle_pending(&mut f.app, pending);
    match reply["status"].as_str() {
        Some("ran" | "answered") => Ok(()),
        Some("refused") => Err(reply["reason"].as_str().unwrap_or_default().to_string()),
        _ => panic!("{name}: neither run nor refused: {reply}"),
    }
}

/// Send `edits` as one list on the sheet.
fn as_a_list(f: &mut Fixture, edits: &Value) -> Result<(), String> {
    let revision = f.app.document_state.engines[&f.dir.path().join(SHEET)].revision();
    let args = json!({"document": f.doc(SHEET), "expect_revision": revision, "edits": edits});
    on_the_socket(f, "apply_edits", args)
}

fn on_the_command_line(f: &mut Fixture, case: &Case) -> Result<(), String> {
    let document = ("document", f.doc(SHEET));
    let texts: Vec<String> = (case.operands.iter().chain([&document]))
        .map(|(name, text)| format!("{name}={text}"))
        .collect();
    by_command_line(f, case.id, &texts)
}

/// Run `name` with `texts`, its `document` among them, as `signex-cli` does.
fn by_command_line(f: &mut Fixture, name: &str, texts: &[String]) -> Result<(), String> {
    let command = id(name);
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    let (outcome, task) = f.app.run_headless_command_in_test(&command, args);
    f.driver
        .settle(&mut f.app, task)
        .expect("the command settles");
    match outcome {
        CommandOutcome::Ran | CommandOutcome::Answered(_) => Ok(()),
        CommandOutcome::Disabled { reason } => Err(reason.render_en_us()),
        other => panic!("{name}: neither run nor refused: {other:?}"),
    }
}

/// The operands of `case` as the socket's JSON object.
fn json_args(case: &Case) -> Map<String, Value> {
    (case.operands.iter())
        .map(|(name, text)| ((*name).to_string(), Value::from(text.as_str())))
        .collect()
}

/// Ask for `case` by `route`; the reason when it is refused.
fn ask(f: &mut Fixture, route: Route, case: &Case) -> Result<(), String> {
    match route {
        Route::Window => {
            if case.id == "align_to_grid" {
                f.app.ui_state.grid_size_mm = GRID_MM;
            }
            f.app.interaction_state.active_canvas_mut().selected = case.selected.clone();
            match in_the_window(f, case.id) {
                RequestOutcome::Refused { reason, .. } => Err(reason),
                _ => Ok(()),
            }
        }
        Route::Socket => {
            let mut args = json_args(case);
            args.insert("document".into(), f.doc(SHEET).into());
            on_the_socket(f, case.id, args.into())
        }
        Route::EditList => as_a_list(f, &json!([{"id": case.id, "args": json_args(case)}])),
        Route::CommandLine => on_the_command_line(f, case),
    }
}

/// The edit just made is the sheet's only step: one undo gives back `before`,
/// one redo the edited sheet, ids included.
fn assert_one_step_undone_and_redone(f: &mut Fixture, before: &Value, what: &str) {
    let edited = written(f);
    assert_ne!(edited, *before, "{what}: nothing changed");
    assert_eq!(history(f), (true, false), "{what}");

    assert_eq!(in_the_window(f, "undo"), RequestOutcome::ran(), "{what}");
    assert_eq!(written(f), *before, "{what}: undone");
    assert_eq!(history(f), (false, true), "{what}: one step");

    assert_eq!(in_the_window(f, "redo"), RequestOutcome::ran(), "{what}");
    assert_eq!(written(f), edited, "{what}: redone");
    assert_eq!(history(f), (true, false), "{what}: redone");
}

/// The edit an agent asked for on the socket was decided on its own id, as
/// the agent, alone or in a list.
fn assert_allowed_as_the_agent(f: &Fixture, id: &str, what: &str) {
    let lines: Vec<(String, String)> = (f.admission().entries.into_iter())
        .filter(|entry| entry.command == id)
        .map(|entry| (entry.subject, entry.verdict))
        .collect();
    assert!(!lines.is_empty(), "{what}: no decision");
    let allowed = ("agent".to_string(), "allow".to_string());
    assert!(
        lines.iter().all(|line| *line == allowed),
        "{what}: {lines:?}"
    );
}

/// Every route in `routes` leaves the same sheet, as `read` gives it, for
/// every case, as one step: [`written`] for edits that make no object, and
/// [`shape`] where each run gives a new object its own id.
fn assert_the_routes_agree(cases: &[Case], routes: &[Route], read: fn(&Fixture) -> Value) {
    for case in cases {
        let mut first: Option<(Route, Value)> = None;
        for route in routes.iter().copied() {
            let what = format!("{} by {route:?}", case.id);
            let mut f = person_at_the_sheet();
            let before = written(&f);

            assert_eq!(ask(&mut f, route, case), Ok(()), "{what}");

            if matches!(route, Route::Socket | Route::EditList) {
                assert_allowed_as_the_agent(&f, case.id, &what);
            }
            let made = read(&f);
            match &first {
                Some((other, same)) => assert_eq!(made, *same, "{what} and by {other:?}"),
                None => first = Some((route, made)),
            }
            assert_one_step_undone_and_redone(&mut f, &before, &what);
        }
    }
}

#[test]
fn an_arrangement_is_the_same_step_by_every_route() {
    use Route::{CommandLine, EditList, Socket, Window};
    let routes = [Window, Socket, EditList, CommandLine];
    assert_the_routes_agree(&arranged(), &routes, written);
}

#[test]
fn a_tool_edit_is_the_same_step_by_every_client_route() {
    use Route::{CommandLine, EditList, Socket};
    assert_the_routes_agree(&tool_edits(), &[Socket, EditList, CommandLine], shape);
}

#[test]
fn a_placement_is_the_same_step_in_a_list_and_on_the_command_line() {
    let routes = [Route::EditList, Route::CommandLine];
    assert_the_routes_agree(&placements(), &routes, shape);
}

/// A list that places, moves, colours and draws is still one step.
#[test]
fn a_list_of_several_kinds_of_edit_is_one_step_undone_and_redone() {
    let mut f = person_at_the_sheet();
    let before = written(&f);
    let ids = format!("{},{}", PART.uuid, NOTE.uuid);
    let edits = json!([
        {"id": "place_junction", "args": {"at": "50,50"}},
        {"id": "align_left", "args": {"ids": ids}},
        {"id": "color_net", "args": {"at": "5,0", "color": "#336699"}},
        {"id": "draw_line", "args": {"start": "80,20", "end": "90,30"}},
    ]);

    assert_eq!(as_a_list(&mut f, &edits), Ok(()));

    assert_one_step_undone_and_redone(&mut f, &before, "the list");
}
