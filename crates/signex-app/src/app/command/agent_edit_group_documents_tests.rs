//! #4167: a command client's `change_footprint` that changes the board and
//! the linked parts on two sheets, one of them unsaved before the run,
//! answers `group_documents` naming all three, and a `revert` with that
//! list takes back all of them. The socket forms are in
//! `agent/tests/group_documents.rs`; the Compare Board apply in
//! `compare_board/job_tests.rs`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_types::pcb::{PcbBoard, SymbolLink};
use signex_types::schematic::{InstancePath, SchematicSheet, Symbol};
use uuid::Uuid;

use super::{
    AgentGatePassed, CommandArgs, CommandOutcome, CommandRequest, RequestOutcome, RequestSurface,
};
use crate::app::agent::{Origin, Status};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Signex, TabInfo, TabKind};
use crate::keymap::AppCommandId;

/// The bundled Stock library's id (`assets/stock-library/Stock.snxlib`).
const STOCK: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae";
/// The parts: R1 on sheet `a`, R2 on sheet `b`.
const PART_A: Uuid = Uuid::from_u128(0x4167_000a);
const PART_B: Uuid = Uuid::from_u128(0x4167_000b);
/// Their footprints on the board.
const FP_A: Uuid = Uuid::from_u128(0x4167_00fa);
const FP_B: Uuid = Uuid::from_u128(0x4167_00fb);

fn stock_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/stock-library/Stock.snxlib")
}

fn part(uuid: Uuid, reference: &str) -> Symbol {
    Symbol {
        uuid,
        lib_id: "R".to_string(),
        reference: reference.to_string(),
        value: "10k".to_string(),
        in_bom: true,
        on_board: true,
        ..Default::default()
    }
}

/// The sheet at `path` with `symbol` on it, open in a tab of the project.
fn open_sheet(app: &mut Signex, path: &Path, symbol: Symbol) {
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![symbol],
        ..Default::default()
    };
    let engine = signex_engine::Engine::new_with_path(sheet, Some(path.to_path_buf()))
        .expect("the sheet's engine");
    app.document_state
        .engines
        .insert(path.to_path_buf(), engine);
    let project = app.document_state.projects[0].id;
    app.document_state.tabs.push(TabInfo {
        title: file_stem(path),
        path: path.to_path_buf(),
        project_id: Some(project),
        kind: TabKind::Schematic,
    });
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// R1 and R2 on the board, pads 1 and 2 each, linked to the parts on the
/// two sheets.
fn board() -> PcbBoard {
    let pad = |n: u128, number: &str, x: f64| {
        json!({
            "uuid": Uuid::from_u128(n), "number": number, "pad_type": "smd", "shape": "rect",
            "position": {"x": x, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
            "drill": null, "layers": ["TopCopper"]
        })
    };
    let footprint = |uuid: Uuid, reference: &str, x: f64, n: u128| {
        json!({
            "uuid": uuid, "reference": reference, "position": {"x": x, "y": 10.0},
            "rotation": 0.0, "layer": "TopCopper", "locked": false,
            "pads": [pad(n, "1", -1.0), pad(n + 1, "2", 1.0)]
        })
    };
    let mut board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [footprint(FP_A, "R1", 10.0, 70), footprint(FP_B, "R2", 20.0, 80)]
    }))
    .expect("a board");
    for (footprint, unit) in board.footprints.iter_mut().zip([PART_A, PART_B]) {
        footprint.schematic_link = Some(SymbolLink::new(InstancePath::root(), [unit]));
    }
    board
}

struct Rig {
    app: Signex,
    a: PathBuf,
    b: PathBuf,
    board: PathBuf,
    _dir: tempfile::TempDir,
}

/// The project with sheets `a` and `b` open, the Stock library mounted and
/// the board open, `a` in view.
fn rig() -> Rig {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = dir.path().to_string_lossy().into_owned();
    let mut app = app_workspace(&root, &["a.snxsch", "b.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    let stock = stock_path();
    app.library.stock_library_root = Some(stock.clone());
    app.library
        .open_library_read_only(stock)
        .expect("mount stock");
    let project = app.document_state.projects[0].id;
    app.document_state.active_project = Some(project);
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    open_sheet(&mut app, &a, part(PART_A, "R1"));
    open_sheet(&mut app, &b, part(PART_B, "R2"));
    app.document_state.active_tab = app.document_state.tabs.len() - 2;
    app.document_state.active_path = Some(a.clone());
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let board_path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(board_path.clone(), "board".into(), board());
    Rig {
        app,
        a,
        b,
        board: board_path,
        _dir: dir,
    }
}

fn footprint_of(app: &Signex, sheet: &Path) -> String {
    app.document_state.engines[sheet].document().symbols[0]
        .footprint
        .clone()
}

fn board_of(app: &Signex, board: &Path) -> String {
    format!("{:?}", app.document_state.pcb_board(board))
}

/// `change_footprint` of both footprints, run and read as the socket reads a
/// command client's request that waited for its reads: the group its run
/// made is recorded as the client's step.
fn change_both(app: &mut Signex, board: &Path) -> RequestOutcome {
    let command = AppCommandId::new("change_footprint").expect("a catalog id");
    let operands = [
        format!("document={}", board.display()),
        format!("ids={FP_A},{FP_B}"),
        format!("footprint={STOCK}:Chip-0603"),
    ];
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    let watch = app.watch_run();
    let label = "Command client: change_footprint on board.snxpcb".to_string();
    let (ran, _) = app.run_headless_command_in_test(&command, args);
    assert!(matches!(ran, CommandOutcome::Answered(_)), "{ran:?}");
    let origin = Origin::agent(Some(42));
    app.land_waited_client_run(&command, ran, (watch, label), &origin)
}

/// `revert` of `group` on `board`, naming `documents`, as a command client
/// sends it.
fn revert(app: &mut Signex, board: &Path, group: u64, documents: &Value) -> RequestOutcome {
    let command = AppCommandId::new("revert").expect("a catalog id");
    let operands = [
        format!("document={}", board.display()),
        format!("group={group}"),
        format!("documents={documents}"),
    ];
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    let surface = RequestSurface::Agent(AgentGatePassed::after_gate());
    app.with_origin(Origin::agent(Some(42)), |app| {
        let subject = app.agent_subject();
        let request = CommandRequest::new(command, args);
        app.run_command_request(surface, subject, request).0
    })
}

/// The paths a `group_documents` list names, sorted.
fn listed(documents: &Value) -> Vec<String> {
    let mut paths: Vec<String> = (documents.as_array())
        .unwrap_or_else(|| panic!("a list: {documents}"))
        .iter()
        .map(|path| path.as_str().expect("a path").to_string())
        .collect();
    paths.sort();
    paths
}

/// Fails on the code before #4167: the answer names no `group_documents`,
/// so the client cannot learn that sheet `a`, already unsaved, is in the
/// group, and its `revert` is refused.
#[test]
fn a_footprint_change_names_the_board_and_both_sheets_and_reverts_with_them() {
    let mut rig = rig();
    let board_before = board_of(&rig.app, &rig.board);
    let (a_before, b_before) = (
        footprint_of(&rig.app, &rig.a),
        footprint_of(&rig.app, &rig.b),
    );
    // Sheet `a` has unsaved changes before the run.
    rig.app.document_state.mark_document_dirty(&rig.a);

    let outcome = change_both(&mut rig.app, &rig.board);
    let group = outcome.undo_group().expect("the change names its group");
    let (status, _, data) = rig.app.channel_verdict(outcome);
    assert_eq!(status, Status::Answered);
    let data = data.expect("an answer");
    assert_eq!(data["group"], json!(group.get()), "{data}");
    assert_ne!(footprint_of(&rig.app, &rig.a), a_before, "R1 follows");
    assert_ne!(footprint_of(&rig.app, &rig.b), b_before, "R2 follows");
    let mut expected: Vec<String> = [&rig.a, &rig.b, &rig.board]
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    expected.sort();
    assert_eq!(listed(&data["group_documents"]), expected, "{data}");

    let documents = data["group_documents"].clone();
    let reverted = revert(&mut rig.app, &rig.board, group.get(), &documents);
    assert!(
        matches!(&reverted, RequestOutcome::Answered { data, .. } if data["reverted"] == true),
        "{reverted:?}"
    );
    assert_eq!(board_of(&rig.app, &rig.board), board_before, "the board");
    assert_eq!(footprint_of(&rig.app, &rig.a), a_before, "sheet a");
    assert_eq!(footprint_of(&rig.app, &rig.b), b_before, "sheet b");
    assert!(!rig.app.document_state.undo_groups.contains_key(&group));
}
