//! The commands of the sheet's click tools (#4418): each makes what the
//! tool's clicks make, as one undo step of the sheet it names, with ids from
//! the call, and refuses in words where a click does nothing.

use signex_engine::Engine;
use signex_i18n::RenderTranslatable;
use signex_types::corner::CornerRule;
use signex_types::object_id::{IdSource, SequentialIds};
use signex_types::schematic::{Bus, Point, SchematicSheet, Wire};
use uuid::Uuid;

use super::document_operands::named;
use super::queries::tests::{app_with, path};
use super::*;
use crate::app::Tool;
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::core::call_context::CallIds;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::canvas::placement_tests::{click, grid, sheet_shape};
use crate::app::handlers::editing_commands::net_color_driver::{add_sheet_with, set_sheet_grid};
use crate::app::state::commands::harness::connector_from_clicks;
use crate::app::state::commands::wires::corner_token;
use crate::app::state::commands::{CORE_COMMANDS, CommandPlan};
use crate::keymap::AppCommandId;

const WIRE: Uuid = Uuid::from_u128(0x4418_0001);
const BUS: Uuid = Uuid::from_u128(0x4418_0002);
const CONNECTOR: Uuid = Uuid::from_u128(0x4418_0003);
const FILE: &str = "edited.snxsch";

/// A wire, a bus half a grid step off the grid, and an empty connector.
fn seeded(id: u128) -> SchematicSheet {
    let mut sheet = SchematicSheet {
        uuid: Uuid::from_u128(id),
        paper_size: "A4".into(),
        wires: vec![Wire {
            uuid: WIRE,
            start: grid(4.0, 4.0),
            end: grid(20.0, 4.0),
            ..Default::default()
        }],
        buses: vec![Bus {
            uuid: BUS,
            start: grid(8.5, 20.0),
            end: grid(8.5, 40.0),
            stroke_width: 0.0,
            color: None,
        }],
        ..Default::default()
    };
    sheet.harness.connectors.push(connector_from_clicks(
        CONNECTOR,
        grid(40.0, 8.0),
        grid(48.0, 8.0),
        "HARNESS".into(),
        Vec::new(),
    ));
    sheet
}

/// One command: the clicks of its tool, the operands of the same edit and
/// the kind its answer names.
struct Case {
    command: &'static str,
    tool: Tool,
    clicks: Vec<Point>,
    operands: Vec<String>,
    kind: &'static str,
}

fn at(name: &str, p: Point) -> String {
    format!("{name}={},{}", p.x, p.y)
}

fn cases() -> Vec<Case> {
    let [a, b, c, d] = [
        grid(20.0, 20.0),
        grid(24.0, 26.0),
        grid(30.0, 20.0),
        grid(36.0, 26.0),
    ];
    let drawing = |tool, clicks: Vec<Point>, kind: &'static str, operands: Vec<String>| Case {
        command: "add_sheet_drawing",
        tool,
        clicks,
        operands: [vec![format!("kind={kind}")], operands].concat(),
        kind,
    };
    let points = [a, b, c].map(|p| format!("{},{}", p.x, p.y)).join(";");
    let radius = (b.x - a.x).hypot(b.y - a.y);
    vec![
        Case {
            command: "split_wire",
            tool: Tool::BreakWire,
            clicks: vec![grid(12.0, 4.0)],
            operands: vec![format!("id={WIRE}"), at("at", grid(12.0, 4.0))],
            kind: "wire",
        },
        Case {
            command: "add_bus_entry",
            tool: Tool::BusEntry,
            clicks: vec![grid(8.0, 30.0)],
            operands: vec![at("at", grid(8.0, 30.0))],
            kind: "bus_entry",
        },
        drawing(
            Tool::Arc,
            vec![a, b, c],
            "arc",
            vec![at("start", a), at("middle", b), at("end", c)],
        ),
        drawing(
            Tool::Circle,
            vec![a, b],
            "circle",
            vec![at("center", a), format!("radius={radius}")],
        ),
        drawing(
            Tool::Polyline,
            vec![a, b, c],
            "polygon",
            vec![format!("points={points}")],
        ),
        drawing(
            Tool::Bezier,
            vec![a, b, c, d],
            "bezier",
            vec![
                at("start", a),
                at("control_1", b),
                at("control_2", c),
                at("end", d),
            ],
        ),
        Case {
            command: "add_harness_wire",
            tool: Tool::HarnessWire,
            clicks: vec![a, d],
            operands: vec![
                at("start", a),
                at("end", d),
                // The draw mode `in_view` clicks with.
                format!("corner={}", corner_token(CornerRule::default().flipped())),
            ],
            kind: "harness_wire",
        },
        Case {
            command: "add_sheet_table",
            tool: Tool::Table,
            clicks: vec![a],
            operands: vec![at("at", a)],
            kind: "table",
        },
        Case {
            command: "add_harness_connector",
            tool: Tool::HarnessConnector,
            clicks: vec![c, a],
            operands: vec![at("start", c), at("end", a)],
            kind: "harness_connector",
        },
        Case {
            command: "add_harness_entry",
            tool: Tool::HarnessEntry,
            clicks: vec![grid(40.0, 10.0)],
            operands: vec![format!("connector={CONNECTOR}"), at("at", grid(40.0, 10.0))],
            kind: "harness_entry",
        },
    ]
}

/// [`seeded`] as [`FILE`] in view with `tool`, its form on the project
/// defaults and the draw mode bending the other way than the built-in one.
fn in_view(tool: Tool) -> Signex {
    let mut app = app_with(&[]);
    add_sheet_with(&mut app, &path(FILE), seeded(1));
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 1.27;
    app.interaction_state.current_tool = tool;
    let form = app.document_state.new_pre_placement(
        "tool".into(),
        crate::panels::PrePlacementKind::Other,
        String::new(),
        (0.0, 0.0),
    );
    app.document_view.panel_ctx.pre_placement = Some(form);
    app.interaction_state.corner_rule = CornerRule::default().flipped();
    app
}

fn id(command: &str) -> AppCommandId {
    AppCommandId::new(command).expect("a catalog id")
}

fn run(app: &mut Signex, command: &str, operands: &[String]) -> CommandOutcome {
    let command = id(command);
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

fn answered(outcome: CommandOutcome) -> serde_json::Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn on(file: &str, operands: &[String]) -> Vec<String> {
    let document = format!("document={}", path(file).display());
    operands.iter().cloned().chain([document]).collect()
}

fn written(app: &Signex, file: &str) -> serde_json::Value {
    let engine = &app.document_state.engines[&path(file)];
    serde_json::to_value(engine.document()).expect("a sheet serialises")
}

#[test]
fn a_command_makes_what_the_clicks_of_its_tool_make() {
    for case in cases() {
        let mut clicked = in_view(case.tool);
        let before = sheet_shape(&clicked);
        for p in &case.clicks {
            click(&mut clicked, (p.x, p.y));
        }
        if case.tool == Tool::Polyline {
            let last = case.clicks[case.clicks.len() - 1];
            let _ = clicked.update(crate::app::Message::CanvasEvent(
                crate::canvas::CanvasEvent::DoubleClicked {
                    world_x: last.x,
                    world_y: last.y,
                    screen_x: 0.0,
                    screen_y: 0.0,
                },
            ));
        }
        let mut app = in_view(Tool::Select);

        let answer = answered(run(&mut app, case.command, &on(FILE, &case.operands)));

        assert_ne!(sheet_shape(&app), before, "{}", case.kind);
        assert_eq!(sheet_shape(&app), sheet_shape(&clicked), "{}", case.kind);
        assert_eq!(answer["kind"], case.kind);
        let sheet = written(&app, FILE).to_string();
        let ids = answer["ids"].as_array().expect("ids");
        assert!(!ids.is_empty(), "{}", case.kind);
        for made in ids {
            assert!(sheet.contains(made.as_str().expect("an id")), "{answer}");
        }
    }
}

/// The window's draw mode runs vertical first; a call without `corner` runs
/// horizontal first all the same.
#[test]
fn a_harness_wire_without_a_corner_does_not_follow_the_window() {
    let mut app = in_view(Tool::Select);
    let (start, end) = (grid(20.0, 20.0), grid(36.0, 26.0));
    let operands = [at("start", start), at("end", end)];

    answered(run(&mut app, "add_harness_wire", &on(FILE, &operands)));

    let sheet = app.document_state.engines[&path(FILE)].document();
    let legs: Vec<(Point, Point)> = (sheet.harness.wires.iter())
        .map(|wire| (wire.start, wire.end))
        .collect();
    let bend = Point::new(end.x, start.y);
    assert_eq!(legs, [(start, bend), (bend, end)]);
}

/// The named sheet takes the edit in one step; the one in view keeps what it
/// has.
#[test]
fn a_named_sheet_behind_the_view_takes_the_edit_in_one_exact_step() {
    let seen = "seen.snxsch";
    for case in cases() {
        let mut app = app_with(&[]);
        add_sheet_with(&mut app, &path(FILE), seeded(1));
        add_sheet_with(&mut app, &path(seen), seeded(2));
        let (before, in_view) = (written(&app, FILE), written(&app, seen));

        let answer = answered(run(&mut app, case.command, &on(FILE, &case.operands)));

        assert_eq!(answer["document"], path(FILE).display().to_string());
        assert_ne!(written(&app, FILE), before, "{}", case.kind);
        assert_eq!(written(&app, seen), in_view, "{}", case.kind);
        assert_eq!(app.document_state.active_path, Some(path(seen)));
        let edited = (app.document_state.engines.get_mut(&path(FILE))).expect("an open sheet");
        assert!(edited.undo().expect("it undoes").is_some(), "{}", case.kind);
        assert!(!edited.can_undo(), "{}: one step", case.kind);
        assert_eq!(written(&app, FILE), before, "{} undone", case.kind);
    }
}

/// A call that names no sheet is refused; it never falls back to the one in
/// view.
#[test]
fn a_call_without_a_document_is_refused() {
    for case in cases() {
        let operands: Vec<&str> = case.operands.iter().map(String::as_str).collect();

        let parsed = CommandArgs::parse_operands(&id(case.command), &operands);

        let missing = OperandError::Missing {
            command: case.command.to_string(),
            operand: "document".to_string(),
        };
        assert_eq!(parsed.err(), Some(missing), "{}", case.kind);
    }
}

/// An edit of an `apply_edits` list that names no sheet takes the list's.
#[test]
fn an_edit_of_a_list_takes_the_document_of_the_list() {
    let seen = "seen.snxsch";
    for case in cases() {
        if case.command == "add_sheet_table" {
            continue; // Not open to agents.
        }
        let mut app = app_with(&[]);
        add_sheet_with(&mut app, &path(FILE), seeded(1));
        add_sheet_with(&mut app, &path(seen), seeded(2));
        let (before, in_view) = (written(&app, FILE), written(&app, seen));
        let args: serde_json::Map<String, serde_json::Value> = (case.operands.iter())
            .filter_map(|operand| operand.split_once('='))
            .map(|(name, value)| (name.to_string(), value.into()))
            .collect();
        let edits = serde_json::json!([{"id": case.command, "args": args}]);
        let revision = app.document_state.engines[&path(FILE)].revision();
        let list = [
            format!("expect_revision={revision}"),
            format!("edits={edits}"),
        ];

        answered(run(&mut app, "apply_edits", &on(FILE, &list)));

        assert_ne!(written(&app, FILE), before, "{}", case.kind);
        assert_eq!(written(&app, seen), in_view, "{}", case.kind);
    }
}

/// Ids in order, from past the one [`seeded`] gives the sheet of [`in_view`].
fn unused_ids() -> SequentialIds {
    let mut ids = SequentialIds::default();
    assert_eq!(ids.next_id(), Uuid::from_u128(1));
    ids
}

#[test]
fn what_a_command_makes_takes_its_id_from_the_call() {
    let expected = unused_ids().next_id().to_string();
    for case in cases() {
        let app = in_view(Tool::Select);
        let operands = on(FILE, &case.operands);
        let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
        let args = CommandArgs::parse_operands(&id(case.command), &operands).expect("operands");
        let mut call = app.call_context(named(&app, &args));
        call.ids = CallIds::new(unused_ids());
        let (_, handler) = (CORE_COMMANDS.iter())
            .find(|(name, _)| *name == case.command)
            .expect("a command of the core");

        let plan = handler(&app.document_state, &call, &args.operands.values);

        let Ok(CommandPlan::Sheet(plan)) = plan else {
            panic!("{} is not planned: {plan:?}", case.kind);
        };
        let commands = format!("{:?}", plan.commands);
        assert!(commands.contains(&expected), "{}: {commands}", case.kind);
    }
}

/// What stands in the way of an edit of the sheet.
#[derive(Clone, Copy, Debug)]
struct Bars {
    read_only: bool,
    leased: bool,
    channel: bool,
}

/// [`seeded`] open as [`FILE`] behind `bars`.
fn barred(bars: Bars) -> Signex {
    let (host, book) = holder_host();
    let mut app = app_with(&[]).with_extensions(host);
    add_sheet_with(&mut app, &path(FILE), seeded(1));
    if bars.read_only {
        let mut newer = seeded(1);
        newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
        let engine = Engine::new(newer).expect("engine");
        app.document_state.engines.insert(path(FILE), engine);
    }
    if bars.channel {
        place_as_repeat(&mut app, &path(FILE));
        app.set_shown_channel(path(FILE), Some(1));
    }
    if bars.leased {
        hold(&book, &path(FILE));
    }
    app
}

/// Read-only, then the lease, then the operands, then the channel view, as
/// the other placements.
#[test]
fn a_barred_sheet_is_refused_in_the_order_of_the_other_placements() {
    let all = Bars {
        read_only: true,
        leased: true,
        channel: true,
    };
    let leased = Bars {
        read_only: false,
        ..all
    };
    let channel = Bars {
        leased: false,
        ..leased
    };
    for case in cases() {
        for (bars, expected) in [
            (all, "is read-only"),
            (leased, HELD_REASON),
            (channel, "is a compiled view"),
        ] {
            let mut app = barred(bars);
            let before = written(&app, FILE);

            let reason = refusal(run(&mut app, case.command, &on(FILE, &case.operands)));

            assert!(reason.contains(expected), "{}: {reason}", case.kind);
            assert_eq!(written(&app, FILE), before, "{}", case.kind);
            assert!(!app.document_state.engines[&path(FILE)].can_undo());
        }
    }
    let off_grid = ["at=1.3,1.3".to_string()];
    let mut app = barred(channel);
    let reason = refusal(run(&mut app, "add_sheet_table", &on(FILE, &off_grid)));
    assert!(reason.contains("is not where a click lands"), "{reason}");
}

/// Where a click does nothing the command says why, and changes nothing.
#[test]
fn a_command_that_can_do_nothing_says_why() {
    let nobody = Uuid::from_u128(9);
    let (a, b) = (grid(20.0, 20.0), grid(24.0, 26.0));
    let split = |wire: Uuid, p: Point| vec![format!("id={wire}"), at("at", p)];
    let drawing = |kind: &str, operands: &[String]| {
        [vec![format!("kind={kind}")], operands.to_vec()].concat()
    };
    let cases: Vec<(&str, Vec<String>, &str)> = vec![
        ("split_wire", split(nobody, grid(12.0, 4.0)), "no wire"),
        (
            "split_wire",
            split(WIRE, grid(4.0, 4.0)),
            "is not on the wire",
        ),
        (
            "split_wire",
            split(WIRE, grid(12.0, 9.0)),
            "is not on the wire",
        ),
        (
            "add_bus_entry",
            vec![at("at", a), "size=0,2.54".into()],
            "neither of them 0",
        ),
        (
            "add_sheet_drawing",
            drawing("star", &[]),
            "`kind` is one of",
        ),
        (
            "add_sheet_drawing",
            drawing("circle", &[at("center", a), "radius=0.005".into()]),
            "too small to see",
        ),
        (
            "add_sheet_drawing",
            drawing("circle", &[at("start", a), "radius=2.54".into()]),
            "does not take `start`",
        ),
        (
            "add_sheet_drawing",
            drawing("polygon", &["points=2.54,2.54".into()]),
            "at least two points",
        ),
        (
            "add_sheet_drawing",
            drawing("polygon", &["points=2.54,2.54;3.3,2.54".into()]),
            "`points[1]` is not where a click lands",
        ),
        (
            "add_sheet_drawing",
            drawing("arc", &[at("start", a), at("middle", b)]),
            "operand `end` is missing",
        ),
        (
            "add_harness_wire",
            vec![at("start", a), at("end", a)],
            "are the same point",
        ),
        (
            "add_harness_connector",
            vec![at("start", a), at("end", b), "harness_type= ".into()],
            "`harness_type` is empty",
        ),
        (
            "add_harness_entry",
            vec![format!("connector={nobody}")],
            "no harness connector",
        ),
        (
            "add_harness_entry",
            vec![format!("connector={CONNECTOR}"), at("at", a)],
            "is not on the harness connector",
        ),
    ];
    for (command, operands, expected) in cases {
        let mut app = in_view(Tool::Select);
        let before = sheet_shape(&app);

        let reason = refusal(run(&mut app, command, &on(FILE, &operands)));

        assert!(reason.contains(expected), "{operands:?}: {reason}");
        assert_eq!(sheet_shape(&app), before, "{operands:?}");
        assert!(!app.apply_engine_undo(true), "{operands:?}: no undo step");
    }
}

#[test]
fn a_locked_wire_and_a_locked_connector_are_refused() {
    for (command, operands) in [
        (
            "split_wire",
            vec![format!("id={WIRE}"), at("at", grid(12.0, 4.0))],
        ),
        ("add_harness_entry", vec![format!("connector={CONNECTOR}")]),
    ] {
        let mut app = app_with(&[]);
        let mut sheet = seeded(1);
        sheet.wires[0].locked = true;
        sheet.harness.connectors[0].locked = true;
        add_sheet_with(&mut app, &path(FILE), sheet);
        let before = written(&app, FILE);

        let reason = refusal(run(&mut app, command, &on(FILE, &operands)));

        assert!(reason.contains("is locked"), "{command}: {reason}");
        assert_eq!(written(&app, FILE), before, "{command}");
    }
}

/// 3,4 is on a 1 mm grid and off the 1.27 mm one.
#[test]
fn a_named_sheets_own_grid_judges_the_point() {
    let mut app = app_with(&[]);
    add_sheet_with(&mut app, &path("fine.snxsch"), seeded(1));
    add_sheet_with(&mut app, &path(FILE), seeded(2));
    set_sheet_grid(&mut app, &path("fine.snxsch"), 1.0);
    let point = ["at=3,4".to_string()];
    for command in ["add_bus_entry", "add_sheet_table"] {
        answered(run(&mut app, command, &on("fine.snxsch", &point)));
        let reason = refusal(run(&mut app, command, &on(FILE, &point)));
        assert!(reason.contains("is not where a click lands"), "{reason}");
    }
}

/// Without `at` an entry goes after the last one, with the name given.
#[test]
fn a_harness_entry_without_a_point_goes_last() {
    let mut app = in_view(Tool::Select);
    let connector = format!("connector={CONNECTOR}");
    for name in ["SCK", "MOSI"] {
        let operands = [connector.clone(), format!("name={name}")];
        let answer = answered(run(&mut app, "add_harness_entry", &on(FILE, &operands)));
        assert_eq!(answer["name"], name);
    }
    let sheet = app.document_state.engines[&path(FILE)].document();
    let names: Vec<&str> = (sheet.harness.connectors[0].entries.iter())
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(names, ["SCK", "MOSI"]);
}
