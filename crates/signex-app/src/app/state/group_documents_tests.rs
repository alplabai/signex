//! #4167: the documents of a group that has no record (`group_documents.rs`)
//! are the open sheets and boards whose undo side holds a step of it,
//! sheets first, each in path order.

use std::path::{Path, PathBuf};

use signex_engine::pcb::{BoardCommand, BoardEngine};
use signex_engine::{Command, Engine, UndoGroupId};
use signex_types::pcb::{PcbBoard, Point};
use signex_types::schematic::SchematicSheet;

use crate::app::{DocumentState, Signex};

const GROUP: UndoGroupId = UndoGroupId::new(41);
const OTHER: UndoGroupId = UndoGroupId::new(42);

fn state() -> DocumentState {
    Signex::new().0.document_state
}

/// An open sheet at `path` with one step of `group` (`None`: a plain step).
fn sheet_with_step(d: &mut DocumentState, path: &str, group: Option<UndoGroupId>) {
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    let mut engine = Engine::new(sheet).expect("the sheet's engine");
    let paper = Command::SetPaperSize {
        paper_size: "A3".into(),
    };
    engine
        .execute_batch_grouped([paper], group)
        .expect("the sheet takes the step");
    d.engines.insert(PathBuf::from(path), engine);
}

/// An open board at `path` with one step of `group`.
fn board_with_step(d: &mut DocumentState, path: &str, group: UndoGroupId) {
    let board: PcbBoard =
        serde_json::from_value(serde_json::json!({"uuid": uuid::Uuid::nil()})).expect("a board");
    let mut engine = BoardEngine::new(board, 1);
    let outline = BoardCommand::SetBoardOutline {
        outline: vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: 10.0, y: 0.0 },
            Point { x: 10.0, y: 10.0 },
        ],
    };
    let revision = engine.revision();
    engine
        .execute_grouped(vec![outline], "outline", revision, group)
        .expect("the board takes the step");
    d.boards.insert(PathBuf::from(path), engine);
}

fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(|p| Path::new(p).to_path_buf()).collect()
}

/// Fails if the scan answers nothing, skips a document or loses the order.
#[test]
fn a_group_with_no_record_names_the_open_documents_holding_it_in_path_order() {
    let mut d = state();
    sheet_with_step(&mut d, "/p/c.snxsch", Some(GROUP));
    sheet_with_step(&mut d, "/p/a.snxsch", Some(GROUP));
    sheet_with_step(&mut d, "/p/b.snxsch", Some(OTHER));
    sheet_with_step(&mut d, "/p/d.snxsch", None);
    // The step of `GROUP` on `e` is undone: it sits on the redo side.
    sheet_with_step(&mut d, "/p/e.snxsch", Some(GROUP));
    let undone = d.engines.get_mut(Path::new("/p/e.snxsch")).unwrap();
    assert!(undone.undo().expect("undo").is_some());
    board_with_step(&mut d, "/p/z.snxpcb", GROUP);
    board_with_step(&mut d, "/p/m.snxpcb", GROUP);
    board_with_step(&mut d, "/p/n.snxpcb", OTHER);

    assert_eq!(d.recorded_group_documents(GROUP), None, "no record");
    let expected = paths(&["/p/a.snxsch", "/p/c.snxsch", "/p/m.snxpcb", "/p/z.snxpcb"]);
    assert_eq!(d.group_documents(GROUP), expected);
}
