//! #2326 slice 8: the queries that answer from the core keep the JSON and the
//! refusals they had before they moved, whole objects and `null`s included.
//! What the three surfaces agree on is in `agent/tests/query_surfaces.rs`.

use serde_json::{Value, json};
use signex_types::pcb::{NetDef, PcbBoard, Point as BoardPoint, Segment};

use super::pins_tests::pin_sheet;
use super::query_command_ids;
use super::tests::{SHEET, WIRE_A, answer, app_with, path, refusal, uid};
use crate::app::Signex;
use crate::app::agent::tests::app_at_work;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::state::WindowKind;
use crate::app::state::queries::CORE_QUERIES;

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

/// One id has one path: a query of the core is in the catalog once and has no
/// arm of its own in `run_query`.
#[test]
fn a_query_of_the_core_has_no_arm_in_the_router() {
    let source = include_str!("mod.rs");
    let start = source.find("\nfn run_query(").expect("the router");
    let end = source[start..]
        .find("\n}\n")
        .map(|len| start + len)
        .expect("the router's end");
    let router = &source[start..end];
    // The slice read is the router's: it holds the arm of a query that stays.
    assert!(router.contains("\"document_info\" =>"));
    let mut seen = Vec::new();
    for (id, _) in CORE_QUERIES {
        assert!(!seen.contains(id), "`{id}` is in the table twice");
        seen.push(*id);
        assert!(query_command_ids().any(|query| query == *id), "`{id}`");
        assert!(!router.contains(&format!("\"{id}\"")), "`{id}` has an arm");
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
