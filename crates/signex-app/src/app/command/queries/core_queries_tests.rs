//! #2326 slice 8: the queries that answer from the core keep the JSON and the
//! refusals they had before they moved, whole objects and `null`s included.
//! What the three surfaces agree on is in `agent/tests/query_surfaces.rs`.

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_i18n_ids::{Translatable, ids};
use signex_types::pcb::{NetDef, PcbBoard, Point as BoardPoint, Segment};

use super::pins_tests::pin_sheet;
use super::tests::{SHEET, WIRE_A, answer, app_with, path, refusal, uid};
use super::{ShellQueryHandler, query_command_ids};
use crate::app::Signex;
use crate::app::agent::tests::app_at_work;
use crate::app::command::core_route::{RunBy, run_route};
use crate::app::command::operand_handlers::asked_right;
use crate::app::command::{CommandArgs, CommandOutcome, Ran};
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::OperandValues;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::state::command_registry::{CommandRegistryBuilder, CommandRoute, ShellQuery};
use crate::app::state::queries::{
    CORE_QUERIES, CORE_REPORTS, CoreQuery, QueryAnswer, QueryData, QueryRefusal,
};
use crate::app::state::{DocumentState, WindowKind};
use crate::command::catalog::built_in_catalog;
use crate::keymap::AppCommandId;

fn doc(file: &str) -> String {
    format!("document={}", path(file).display())
}

/// The document of an element's answer: the sheet `a`.
fn sheet_a() -> Value {
    json!({
        "id": uid(SHEET).to_string(),
        "path": path("a.snxsch").display().to_string(),
        "name": "a",
    })
}

/// The queries of the core that run as commands.
const RUN_AS_COMMANDS: [&str; 5] = [
    "board_report_bom",
    "board_report_netlist",
    "board_report_net_length",
    "board_report_components",
    "length_matching",
];

/// One id has one path: a read of the core is registered once and `run_query`
/// names no id, of the core or of the shell. Each is a query but the five
/// above.
#[test]
fn no_query_has_an_arm_in_the_router() {
    let source = include_str!("mod.rs");
    let start = source.find("\nfn run_query(").expect("the router");
    let end = source[start..]
        .find("\n}\n")
        .map(|len| start + len)
        .expect("the router's end");
    let router = &source[start..end];
    // The slice read is the router's: it hands a query to its route.
    assert!(router.contains("QueryRoute::Shell(query) =>"));
    for id in query_command_ids() {
        assert!(!router.contains(&format!("\"{id}\"")), "`{id}` has an arm");
    }
    let mut seen = Vec::new();
    for (id, _) in CORE_QUERIES.iter().chain(CORE_REPORTS) {
        assert!(!seen.contains(id), "`{id}` is in the table twice");
        seen.push(*id);
        assert_eq!(
            query_command_ids().any(|query| query == *id),
            !RUN_AS_COMMANDS.contains(id),
            "`{id}`"
        );
        assert!(!router.contains(&format!("\"{id}\"")), "`{id}` has an arm");
    }
}

/// How many background jobs `id`, asked with `operands`, starts.
fn jobs_started(app: &mut Signex, id: &str, operands: &[&str]) -> usize {
    let command = AppCommandId::new(id).expect("a valid id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    let (outcome, task) = app.run_query(&command, &args).expect("a query");
    if let CommandOutcome::Disabled { reason } = &outcome {
        // Refused before it was asked, every query starts nothing.
        let reason = reason.render_en_us();
        assert!(!reason.contains("needs the operand"), "{id}: {reason}");
    }
    task.units()
}

/// With a referenced board whose head was never read: these queries start
/// its read, also when they refuse, and the others start nothing.
#[test]
fn only_some_queries_read_the_missing_heads() {
    let mut app = app_at_work();
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let sheet = &*doc("a.snxsch");
    let wire = &*format!("id={}", uid(WIRE_A));
    let reading: [(&str, &[&str]); 15] = [
        ("measure_board", &[sheet, "start=0,0", "end=1,1"]),
        ("describe", &["command=undo"]),
        ("list_documents", &["kind=pcb"]),
        ("resolve", &[wire]),
        ("find_items", &["name=a"]),
        ("query_pins", &[sheet, "designator=U3"]),
        ("query_net_ties", &[sheet]),
        ("query_board_nets", &[sheet]),
        ("find_similar_items", &[sheet, wire]),
        ("board_panel", &[sheet]),
        ("layout_plan_get", &[sheet]),
        ("layout_plan_status", &[sheet]),
        ("query_timing_diagrams", &[sheet]),
        ("document_info", &[sheet]),
        ("query_provenance", &[sheet]),
    ];
    for (id, operands) in reading {
        assert!(jobs_started(&mut app, id, operands) > 0, "{id}");
    }
    let quiet: [(&str, &[&str]); 12] = [
        ("rules_list", &[sheet]),
        ("rules_get", &[sheet, "id=none"]),
        ("rules_effective", &[sheet, "net=GND"]),
        ("rules_explain", &[sheet, "violation=0"]),
        ("rules_conflicts", &[sheet]),
        ("rules_matrix_get", &[sheet]),
        ("rules_preset_diff", &[sheet, "preset=tier:hdi"]),
        ("get_schematic_layout_rules", &[sheet]),
        ("list_modules", &[sheet]),
        ("project_checklist", &[sheet]),
        ("project_checklist_link_choices", &[sheet]),
        ("query_block_diagram", &[sheet]),
    ];
    for (id, operands) in quiet {
        assert_eq!(jobs_started(&mut app, id, operands), 0, "{id}");
    }
}

#[test]
fn each_query_of_the_core_refuses_in_the_words_it_had() {
    let mut app = app_with_board();
    let (sheet, project) = (&*doc("a.snxsch"), &*doc("P.snxprj"));
    let gone = &*doc("gone.snxsch");
    let not_listed = &*format!(
        "not an open or referenced document: {}",
        path("gone.snxsch").display()
    );
    let refusals: [(&str, &[&str], &str); 10] = [
        (
            "describe",
            &["command=qqqqqqqqqqqq"],
            "unknown command `qqqqqqqqqqqq`",
        ),
        (
            "list_documents",
            &["kind=sheet"],
            "`sheet` is not a document kind \
             (schematic, pcb, symbol, footprint, project, component, block_diagram)",
        ),
        (
            "resolve",
            &["id=U3"],
            "`U3` is not an id (a hyphenated uuid)",
        ),
        ("find_items", &["designator=U3", gone], not_listed),
        (
            "query_pins",
            &[project, "designator=U3"],
            "`query_pins` reads a schematic sheet; this document is not one",
        ),
        ("query_net_ties", &[gone], not_listed),
        ("query_board_nets", &[sheet], "a is not an open board"),
        (
            "find_similar_items",
            &[sheet, "id=U3"],
            "`U3` is not an id (a hyphenated uuid)",
        ),
        ("board_panel", &[sheet], "a is a schematic, not a board"),
        ("layout_plan_get", &[sheet], "a is a schematic, not a board"),
    ];
    for (id, operands, reason) in refusals {
        assert_eq!(refusal(&mut app, id, operands), reason, "{id}");
    }
    for (id, missing) in [
        ("describe", "command"),
        ("resolve", "id"),
        ("query_pins", "document"),
        ("query_net_ties", "document"),
        ("query_board_nets", "document"),
        ("find_similar_items", "document"),
        ("board_panel", "document"),
        ("layout_plan_get", "document"),
    ] {
        assert_eq!(
            refusal(&mut app, id, &[]),
            format!("`{id}` needs the operand `{missing}`")
        );
    }
}

fn catalog_line() -> Translatable {
    Translatable::new(ids::NOTICE_EDIT_COMMAND_FAILED).arg("error", "why")
}

fn answers_with_a_text(_: &DocumentState, _: &CallContext<()>, _: &OperandValues) -> QueryAnswer {
    Ok(QueryData {
        data: json!({ "lanes": [{ "why": null }, { "why": null }] }),
        texts: vec![("/lanes/1/why".into(), catalog_line())],
    })
}

fn refuses_by_name(_: &DocumentState, _: &CallContext<()>, _: &OperandValues) -> QueryAnswer {
    Err(QueryRefusal::Named(catalog_line()))
}

fn finds_no_diagram(_: &DocumentState, _: &CallContext<()>, _: &OperandValues) -> QueryAnswer {
    Err(QueryRefusal::DiagramNotOpen(catalog_line()))
}

/// The router writes the catalog texts of an answer where the query says, and
/// refuses with the message a query names.
#[test]
fn the_router_puts_a_querys_catalog_texts_into_words() {
    let mut app = app_at_work();
    let command = AppCommandId::new("describe").expect("a valid id");
    let right = asked_right(&app, &command).expect("the person may ask it");
    let mut ask = |query: CoreQuery| {
        let route = CommandRoute::Report(query);
        let by = (&command, RunBy::Right(&right));
        let (outcome, task) = run_route(&mut app, by, route, &CommandArgs::none());
        assert_eq!(task.units(), 0);
        outcome
    };
    let line = catalog_line().render_en_us();
    assert_eq!(
        ask(CoreQuery::new(answers_with_a_text)),
        CommandOutcome::Answered(json!({ "lanes": [{ "why": null }, { "why": line }] }))
    );
    let named = CommandOutcome::Disabled {
        reason: catalog_line(),
    };
    assert_eq!(ask(CoreQuery::new(refuses_by_name)), named);
    // No diagram is named, so there is none to read first.
    assert_eq!(ask(CoreQuery::new(finds_no_diagram)), named);
}

fn names_the_registry(_: &DocumentState, _: &CallContext<()>, _: &OperandValues) -> QueryAnswer {
    Ok(json!({ "answered_by": "the registry" }).into())
}

/// A query is asked in the registry the app holds: one registered only while
/// it was made answers, and no table of built-in queries is read beside it.
#[test]
fn a_query_registered_only_at_construction_answers() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    app.commands = CommandRegistryBuilder::new(built_in_catalog())
        .queries([("document_info", CoreQuery::new(names_the_registry))])
        .build()
        .expect("one id");
    assert_eq!(
        answer(&mut app, "document_info", &[&doc("a.snxsch")]),
        json!({ "answered_by": "the registry" })
    );
}

fn names_the_shell(_: &mut Signex, _: &AppCommandId, _: &CommandArgs) -> Ran {
    let answer = json!({ "answered_by": "the shell" });
    (CommandOutcome::Answered(answer), Task::none())
}

/// Ids no list in the repository names are queries once registered: they
/// answer in both entries and are refused in a window. A built-in query left
/// out of the registry is none, and nothing answers in its place.
#[test]
fn the_registry_alone_says_which_ids_are_queries() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    let shell_query = ShellQuery {
        answer: names_the_shell as ShellQueryHandler,
        is_check: false,
        reads: None,
    };
    app.commands = CommandRegistryBuilder::new(built_in_catalog())
        .queries([("ask_the_core", CoreQuery::new(names_the_registry))])
        .shell_queries([("ask_the_shell", shell_query)])
        .build()
        .expect("each id once");
    let none = CommandArgs::none();
    for (id, by) in [
        ("ask_the_core", "the registry"),
        ("ask_the_shell", "the shell"),
    ] {
        let command = AppCommandId::new(id).expect("a valid id");
        let answered = CommandOutcome::Answered(json!({ "answered_by": by }));
        let ran = app.run_query(&command, &none).expect("a query").0;
        assert_eq!(ran, answered, "{id}");
        let headless = app.run_query_headless(&command, &none).expect("a query").0;
        assert_eq!(headless, answered, "{id}");
        let (in_a_window, _) = app.dispatch_command_reporting(&command, none.clone(), None);
        assert_eq!(
            in_a_window,
            CommandOutcome::disabled(format!(
                "`{id}` is for agents and the CLI: it answers with data"
            )),
            "{id}"
        );
    }
    let left_out = AppCommandId::new("read_document").expect("a valid id");
    assert!(app.run_query(&left_out, &none).is_none());
    assert!(app.run_query_headless(&left_out, &none).is_none());
}

/// A board's reports and its length-matching groups run as commands: were
/// they query commands, the agent channel and the window would route them
/// another way.
#[test]
fn a_boards_reports_are_no_query_commands() {
    for id in RUN_AS_COMMANDS {
        assert!(query_command_ids().all(|query| query != id), "{id}");
    }
}

#[test]
fn list_documents_says_which_document_has_a_window_of_its_own() {
    let mut app = app_with(&[("a.snxsch", SHEET), ("b.snxsch", SHEET + 1)]);
    app.ui_state.windows.insert(
        iced::window::Id::unique(),
        WindowKind::UndockedTab {
            path: path("b.snxsch"),
            title: "b".into(),
        },
    );
    let listed = answer(&mut app, "list_documents", &[]);
    let shown: Vec<(&str, bool)> = listed["documents"]
        .as_array()
        .expect("documents")
        .iter()
        .map(|d| {
            (
                d["name"].as_str().expect("a name"),
                d["open_in_window"].as_bool().expect("a flag"),
            )
        })
        .collect();
    assert_eq!(shown, [("a", false), ("b", true)]);
}

/// A request of an agent sees the documents of an open project only; the
/// project's own file is not listed, but may be named.
#[test]
fn an_agents_queries_leave_a_loose_sheet_out() {
    let mut app = app_at_work();
    let loose = std::env::temp_dir().join("snx-loose").join("loose.snxsch");
    add_sheet_with(&mut app, &loose, pin_sheet());
    let names = |listed: &Value| -> Vec<String> {
        let documents = listed["documents"].as_array().expect("documents");
        documents.iter().map(|d| d["name"].to_string()).collect()
    };
    let all = answer(&mut app, "list_documents", &[]);
    assert_eq!(names(&all), ["\"a\"", "\"b\"", "\"loose\"", "\"P\""]);

    app.agent.serving = true;
    let served = answer(&mut app, "list_documents", &[]);
    assert_eq!(names(&served), ["\"a\"", "\"b\""]);
    let document = format!("document={}", loose.display());
    assert_eq!(
        refusal(&mut app, "query_pins", &[&document, "designator=R1"]),
        format!("not an open or referenced document: {}", loose.display())
    );
    let named = refusal(&mut app, "query_net_ties", &[&doc("P.snxprj")]);
    assert_eq!(
        named,
        "`query_net_ties` reads a schematic sheet or a board; this document is neither"
    );
    app.agent.serving = false;
}

#[test]
fn resolve_answers_a_wire_with_its_net_and_its_document() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    let found = answer(&mut app, "resolve", &[&format!("id={}", uid(WIRE_A))]);
    assert_eq!(
        found,
        json!({
            "found": true,
            "what": "element",
            "element": {
                "id": uid(WIRE_A).to_string(),
                "kind": "wire",
                "position": [0.0, 0.0],
                "end": [10.0, 0.0],
                "net": "GND",
                "document": sheet_a(),
                "placements": [],
            },
        })
    );
    let unknown = answer(&mut app, "resolve", &[&format!("id={}", uid(999))]);
    assert_eq!(
        unknown,
        json!({"found": false, "what": "unknown", "id": uid(999).to_string()})
    );
    assert_eq!(
        refusal(&mut app, "resolve", &["id=U3"]),
        "`U3` is not an id (a hyphenated uuid)"
    );
}

#[test]
fn find_items_answers_a_part_with_its_document() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    let found = answer(&mut app, "find_items", &["designator=U3"]);
    assert_eq!(
        found,
        json!({
            "count": 1,
            "elements": [{
                "id": uid(7).to_string(),
                "kind": "symbol",
                "designator": "U3",
                "value": "LM358",
                "position": [20.0, 20.0],
                "lib_id": "Amp:LM358",
                "footprint": "SOIC-8",
                "document": sheet_a(),
                "placements": [],
            }],
            "not_loaded": [],
        })
    );
}

#[test]
fn query_pins_answers_every_key_of_a_pin() {
    let mut app = app_with(&[]);
    add_sheet_with(&mut app, &path("pins.snxsch"), pin_sheet());
    let mut answered = answer(
        &mut app,
        "query_pins",
        &[&doc("pins.snxsch"), "designator=Q1"],
    );
    // The tip is `pins_tests`' matter; only that it is one is asked here.
    let tip = answered["pins"][0]["position"].take();
    assert_eq!(tip.as_array().map(Vec::len), Some(2), "{tip}");
    assert_eq!(
        answered,
        json!({
            "designator": "Q1",
            "count": 1,
            "pins": [{
                "number": "CLK",
                "name": "CLK",
                "electrical_type": "passive",
                "hidden": false,
                "unit": 1,
                "shared": false,
                "position": null,
                "net": null,
            }],
        })
    );
    assert_eq!(
        refusal(
            &mut app,
            "query_pins",
            &[&doc("pins.snxsch"), "designator=R?"]
        ),
        "`R?` is not annotated, so it names no single part"
    );
}

fn track(id: u128, net: u32, y: f64) -> Segment {
    Segment {
        uuid: uid(id),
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

/// [`app_at_work`] with a board of its project open: one GND track.
fn app_with_board() -> Signex {
    let mut board: PcbBoard = signex_types::project::SetupProfile::Custom
        .pcb(2)
        .new_board();
    board.nets = vec![NetDef {
        number: 1,
        name: "GND".into(),
    }];
    board.segments = vec![track(0x2001, 1, 0.0)];
    let mut app = app_at_work();
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    app.open_pcb_tab(path("board.snxpcb"), "board".into(), board);
    app
}

#[test]
fn query_board_nets_answers_every_key_of_a_net_and_names_an_unknown_one() {
    let mut app = app_with_board();
    let board = doc("board.snxpcb");
    assert_eq!(
        answer(&mut app, "query_board_nets", &[&board]),
        json!({
            "document": "board",
            "count": 1,
            "nets": [{
                "net": 1,
                "name": "GND",
                "routed_length_mm": 10.0,
                "tracks": 1,
                "vias": 0,
                "pads": 0,
                "unrouted": 0,
                "routed": true,
            }],
        })
    );
    assert_eq!(
        refusal(&mut app, "query_board_nets", &[&board, "net=VCC"]),
        "board has no net named VCC"
    );
    assert_eq!(
        refusal(&mut app, "query_board_nets", &[&doc("a.snxsch")]),
        "a is not an open board"
    );
}

#[test]
fn the_board_panel_and_the_layout_plan_of_a_new_board_answer_empty() {
    let mut app = app_with_board();
    let board = doc("board.snxpcb");
    let file = path("board.snxpcb");
    let revision = app
        .document_state
        .board_engine(&file)
        .expect("the board is open")
        .revision();
    assert_eq!(
        answer(&mut app, "board_panel", &[&board]),
        json!({
            "document": file.display().to_string(),
            "revision": revision,
            "panel": null,
        })
    );
    assert_eq!(
        answer(&mut app, "layout_plan_get", &[&board]),
        json!({
            "document": file.display().to_string(),
            "revision": revision,
            "empty": true,
            "stages": [
                {
                    "stage": "placement",
                    "set": false,
                    "settings": {"weights": {}, "rooms": [], "keep": []},
                },
                {"stage": "routing", "set": false, "settings": {"nets": [], "skip": []}},
                {"stage": "pours", "set": false, "settings": {"pours": []}},
                {
                    "stage": "checks",
                    "set": false,
                    "settings": {"rules": [], "requirements": []},
                },
            ],
            "warnings": [],
        })
    );
    for id in ["board_panel", "layout_plan_get", "layout_plan_status"] {
        assert_eq!(
            refusal(&mut app, id, &[&doc("a.snxsch")]),
            "a is a schematic, not a board",
            "{id}"
        );
    }
}
