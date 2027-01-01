//! #99 — schematic/PCB file-open read+parse is async.
//!
//! `open_schematic_file` / `open_pcb_file` used to `fs::read_to_string`
//! + parse synchronously inside `update()`. They now return a
//!   `Task::perform` (`spawn_blocking` body) that completes with
//!   `FileMsg::SchematicOpenFinished` / `FileMsg::PcbOpenFinished` —
//!   mirrors the `HistoryLoaded` pattern. These tests pin both halves:
//!   `update()` must not synchronously open the tab, and the completion
//!   message must apply exactly like the old inline path did (success
//!   opens the tab, failure logs and opens nothing).

use signex_app::app::{CaseProbeOutcome, FileMsg, Message, Signex};
use signex_app::test_adapter::BoardEngines;

use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

// The general "exercise dispatchers without the iced runtime" methodology
// this whole regression suite follows lives in the parent module doc at
// `tests/regression.rs`.

/// Minimal but valid `SchematicSheet` fixture — same shape as
/// `signex_types::format::tests::empty_sheet`.
fn empty_schematic_sheet() -> signex_types::schematic::SchematicSheet {
    signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        version: 1,
        generator: "signex-test".into(),
        generator_version: "0.9".into(),
        paper_size: "A4".into(),
        ..Default::default()
    }
}

#[test]
fn opening_a_schematic_does_not_synchronously_create_a_tab() {
    let tmp = TempDir::new().expect("tempdir");
    let sch_path = tmp.path().join("Async.snxsch");
    let sheet = empty_schematic_sheet();
    let serialised = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .expect("serialise schematic");
    fs::write(&sch_path, serialised).expect("write .snxsch");

    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::File(FileMsg::Opened(Some(sch_path))));

    assert!(
        app.document_state.tabs.is_empty(),
        "the read+parse is now a Task::perform off the UI thread — update() \
         must return before a tab exists, not open it inline"
    );
}

/// Answer the identity probe of `dir`, so an open does not also start one:
/// the task counts below are then exactly the read+parse tasks.
fn answer_dir_probe(app: &mut Signex, dir: &std::path::Path) {
    let _ = app.update(Message::File(FileMsg::DirCaseProbed {
        dir: dir.to_path_buf(),
        answer: CaseProbeOutcome::Decided(false),
    }));
}

#[test]
fn opening_the_same_schematic_twice_before_it_completes_spawns_only_one_task() {
    // #478 review — the read+parse is a `Task::perform` round-trip, so
    // firing `Opened(path)` twice for the same path before the first
    // completes used to spawn two independent Tasks; both completions
    // would each push a tab aliasing one `document_state.engines`
    // entry, and closing one orphaned the other. The in-flight guard
    // (`document_state.pending_opens`) must make the second call a
    // no-op instead.
    //
    // `iced::Task::units()` counts the concurrent actions a `Task`
    // carries — `Task::none()` is 0, a single `Task::perform` is 1 —
    // so it's a reliable, executor-free way to tell whether the
    // second call actually spawned another read+parse.
    let tmp = TempDir::new().expect("tempdir");
    let sch_path = tmp.path().join("Dup.snxsch");
    let serialised = signex_types::format::SnxSchematic::new(empty_schematic_sheet())
        .write_string()
        .expect("serialise schematic");
    fs::write(&sch_path, serialised).expect("write .snxsch");

    let (mut app, _t) = Signex::new();
    answer_dir_probe(&mut app, tmp.path());
    let first = app.update(Message::File(FileMsg::Opened(Some(sch_path.clone()))));
    let second = app.update(Message::File(FileMsg::Opened(Some(sch_path.clone()))));

    assert!(
        first.units() > 0,
        "the first Opened(path) call must spawn the async read+parse Task"
    );
    assert_eq!(
        second.units(),
        first.units() - 1,
        "a second Opened(path) for the same path fired before the first \
         completes must be exactly one Task unit lighter than the first — \
         i.e. it must not spawn a duplicate read+parse Task"
    );
    assert!(
        app.document_state.tabs.is_empty(),
        "still async — neither call may synchronously open a tab"
    );

    // Only one real Task was ever spawned, so only one completion ever
    // arrives in production. Simulate it and confirm exactly one tab
    // results for the path.
    let _ = app.update(Message::File(FileMsg::SchematicOpenFinished {
        path: sch_path.clone(),
        title: "Dup".to_string(),
        result: Ok(Box::new(empty_schematic_sheet())),
        disk: None,
    }));

    assert_eq!(
        app.document_state
            .tabs
            .iter()
            .filter(|t| t.path == sch_path)
            .count(),
        1,
        "exactly one tab must exist for the path once the sole in-flight \
         open completes"
    );
    assert!(
        !app.document_state.pending_opens.contains(&sch_path),
        "the in-flight guard must be cleared once the completion arrives"
    );
}

#[test]
fn schematic_open_finished_ok_opens_the_tab_like_the_old_sync_path_did() {
    let path = PathBuf::from("/tmp/does-not-matter/board.snxsch");
    let sheet = empty_schematic_sheet();
    let sheet_uuid = sheet.uuid;

    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::File(FileMsg::SchematicOpenFinished {
        path: path.clone(),
        title: "board".to_string(),
        result: Ok(Box::new(sheet)),
        disk: None,
    }));

    let tab = app
        .document_state
        .tabs
        .iter()
        .find(|t| t.path == path)
        .expect("SchematicOpenFinished(Ok) must open a tab for the completed path");
    assert_eq!(tab.title, "board");
    assert_eq!(
        app.document_state
            .engines
            .get(&path)
            .map(|engine| engine.document().uuid),
        Some(sheet_uuid),
        "the engine keyed by the opened path must hold the schematic carried \
         by the completion message"
    );
}

#[test]
fn schematic_open_finished_err_opens_no_tab_and_does_not_panic() {
    let path = PathBuf::from("/tmp/does-not-matter/broken.snxsch");

    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::File(FileMsg::SchematicOpenFinished {
        path: path.clone(),
        title: "broken".to_string(),
        result: Err("parse broken.snxsch: TSV block malformed".to_string()),
        disk: None,
    }));

    assert!(
        app.document_state.tabs.is_empty(),
        "a failed async parse must not open a tab, matching the old \
         open_document_path Err early-return"
    );
}

#[test]
fn reopening_an_already_open_schematic_tab_activates_it_instead_of_duplicating() {
    // #478 review — mirrors `handle_open_primitive`'s activate-existing
    // convention: opening a path that already has a tab must switch to
    // that tab, not push a second one aliasing the same engine.
    let first_path = PathBuf::from("/tmp/does-not-matter/first.snxsch");
    let second_path = PathBuf::from("/tmp/does-not-matter/second.snxsch");

    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::File(FileMsg::SchematicOpenFinished {
        path: first_path.clone(),
        title: "first".to_string(),
        result: Ok(Box::new(empty_schematic_sheet())),
        disk: None,
    }));
    let _ = app.update(Message::File(FileMsg::SchematicOpenFinished {
        path: second_path.clone(),
        title: "second".to_string(),
        result: Ok(Box::new(empty_schematic_sheet())),
        disk: None,
    }));
    assert_eq!(app.document_state.tabs.len(), 2);
    assert_eq!(app.document_state.active_tab, 1);

    // Re-open the first path — it already has a tab.
    let _ = app.update(Message::File(FileMsg::Opened(Some(first_path))));

    assert_eq!(
        app.document_state.tabs.len(),
        2,
        "reopening an already-open path must not push a duplicate tab"
    );
    assert_eq!(
        app.document_state.active_tab, 0,
        "reopening an already-open path must activate its existing tab"
    );
}

/// Minimal but valid `PcbBoard` fixture — same shape as
/// `signex_types::format::tests::empty_board`.
fn empty_pcb_board() -> signex_types::pcb::PcbBoard {
    signex_types::pcb::PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        unknown: Default::default(),
        uuid: uuid::Uuid::now_v7(),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: vec![],
        layers: vec![],
        setup: None,
        nets: vec![],
        footprints: vec![],
        segments: vec![],
        vias: vec![],
        zones: vec![],
        graphics: vec![],
        texts: vec![],
        free: Default::default(),
    }
}

#[test]
fn opening_the_same_pcb_twice_before_it_completes_spawns_only_one_task() {
    // #478 review — same in-flight race as the schematic case above,
    // for `open_pcb_file`.
    let pcb_path = PathBuf::from("/tmp/does-not-matter/Dup.snxpcb");

    let (mut app, _t) = Signex::new();
    answer_dir_probe(&mut app, pcb_path.parent().expect("parent"));
    let first = app.update(Message::File(FileMsg::Opened(Some(pcb_path.clone()))));
    let second = app.update(Message::File(FileMsg::Opened(Some(pcb_path.clone()))));

    assert!(
        first.units() > 0,
        "the first Opened(path) call must spawn the async read+parse Task"
    );
    assert_eq!(
        second.units(),
        first.units() - 1,
        "a second Opened(path) for the same PCB path fired before the first \
         completes must not spawn a duplicate read+parse Task"
    );

    // Only one real Task was ever spawned — simulate that sole
    // completion and confirm exactly one tab results.
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: pcb_path.clone(),
        title: "Dup".to_string(),
        result: Ok(Box::new(empty_pcb_board())),
    }));

    assert_eq!(
        app.document_state
            .tabs
            .iter()
            .filter(|t| t.path == pcb_path)
            .count(),
        1,
        "exactly one tab must exist for the PCB path once the sole \
         in-flight open completes"
    );
    assert!(
        !app.document_state.pending_opens.contains(&pcb_path),
        "the in-flight guard must be cleared once the completion arrives"
    );
}

#[test]
fn pcb_open_finished_ok_opens_the_tab_like_the_old_sync_path_did() {
    let path = PathBuf::from("/tmp/does-not-matter/board.snxpcb");
    let board = empty_pcb_board();
    let board_uuid = board.uuid;

    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: path.clone(),
        title: "board".to_string(),
        result: Ok(Box::new(board)),
    }));

    let tab = app
        .document_state
        .tabs
        .iter()
        .find(|t| t.path == path)
        .expect("PcbOpenFinished(Ok) must open a tab for the completed path");
    assert_eq!(tab.title, "board");
    assert_eq!(
        app.document_state
            .first_tab_board_engine(&path)
            .map(|engine| engine.board().uuid),
        Some(board_uuid),
        "the tab's cached document must hold the board carried by the completion message"
    );
}

#[test]
fn pcb_open_finished_err_opens_no_tab_and_does_not_panic() {
    let path = PathBuf::from("/tmp/does-not-matter/broken.snxpcb");

    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: path.clone(),
        title: "broken".to_string(),
        result: Err("parse broken.snxpcb: TSV block malformed".to_string()),
    }));

    assert!(
        app.document_state.tabs.is_empty(),
        "a failed async PCB parse must not open a tab either"
    );
}

/// #897: opening a board whose zone has a hole that will be drawn as solid
/// copper (here one lying outside the zone outline) says so once in the
/// Messages panel, instead of the cut-out silently not appearing.
#[test]
fn opening_a_board_with_an_unusable_zone_hole_warns_once() {
    use signex_types::pcb::{Point, Zone};
    drop(signex_app::diagnostics::init_logging());
    let dir = TempDir::with_prefix("zone-hole-warning-").unwrap();
    let path = dir.path().join("board.snxpcb");
    let marker = dir.path().display().to_string();
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| {
        vec![
            Point { x: x0, y: y0 },
            Point { x: x1, y: y0 },
            Point { x: x1, y: y1 },
            Point { x: x0, y: y1 },
        ]
    };
    let mut board = empty_pcb_board();
    board.zones.push(Zone {
        uuid: uuid::Uuid::now_v7(),
        net: 0,
        net_name: String::new(),
        layer: "TopCopper".into(),
        outline: rect(0.0, 0.0, 10.0, 10.0),
        holes: vec![rect(1.0, 1.0, 2.0, 2.0), rect(20.0, 20.0, 22.0, 22.0)],
        priority: 0,
        fill_type: String::new(),
        thermal_relief: false,
        thermal_gap: 0.0,
        thermal_width: 0.0,
        clearance: 0.0,
        min_thickness: 0.0,
        min_island_area: 0.0,
        neck_width: 0.0,
        remove_dead_islands: false,
        edge_clearance: None,
        shelved: false,
        unfilled: false,
        corners: Default::default(),
        corner_size: 0.0,
        fill_mode: Default::default(),
        hatch_width: 0.0,
        hatch_gap: 0.0,
        blanket: None,
        keepout_forbids: None,
        source_fill: None,
        unknown: Default::default(),
        locked: false,
    });
    let warnings = || {
        signex_app::diagnostics::recent_entries()
            .iter()
            .filter(|e| {
                e.message.contains(&marker)
                    && e.message
                        .contains("hole 1 is not strictly inside the outline")
            })
            .count()
    };

    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path,
        title: "board".to_string(),
        result: Ok(Box::new(board)),
    }));

    assert_eq!(warnings(), 1);
}

/// #4540: opening a board whose pours hold the fill their source file
/// stored says once how many there are and that Repour replaces it; the
/// open pours nothing, so the stored fill stays and no edit is made.
#[test]
fn opening_a_board_with_source_fills_says_how_many_and_pours_nothing() {
    use signex_types::pcb::Point;
    use signex_types::zone_source_fill::SourceFillPiece;
    drop(signex_app::diagnostics::init_logging());
    let dir = TempDir::with_prefix("source-fill-note-").unwrap();
    let path = dir.path().join("board.snxpcb");
    let marker = dir.path().display().to_string();
    let square = |x: f64| {
        vec![
            Point { x, y: 0.0 },
            Point { x: x + 4.0, y: 0.0 },
            Point { x: x + 4.0, y: 4.0 },
            Point { x, y: 4.0 },
        ]
    };
    let marked = |n: u128, x: f64| -> signex_types::pcb::Zone {
        let mut zone: signex_types::pcb::Zone = serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::from_u128(n), "net": 0, "layer": "TopCopper",
            "fill_type": "pour", "outline": square(x),
        }))
        .expect("a pour");
        zone.source_fill = Some(vec![SourceFillPiece {
            outline: square(x + 1.0)[..3].to_vec(),
            holes: Vec::new(),
        }]);
        zone
    };
    let mut board = empty_pcb_board();
    board.zones = vec![marked(1, 0.0), marked(2, 10.0)];
    let said = || {
        signex_app::diagnostics::recent_entries()
            .iter()
            .filter(|e| {
                e.message.contains(&marker)
                    && e.message
                        .contains("2 pours hold the fill their source file stored")
                    && e.message.contains("Repour")
            })
            .count()
    };

    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: path.clone(),
        title: "board".to_string(),
        result: Ok(Box::new(board)),
    }));

    assert_eq!(said(), 1);
    let engine = app
        .document_state
        .first_tab_board_engine(&path)
        .expect("the board opened");
    assert!(engine.board().zones.iter().all(|z| z.has_source_fill()));
    assert!(!engine.can_undo(), "the open made no edit");
}
