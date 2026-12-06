//! #2498: Generate's STEP model reports its progress to the dialog, and
//! Stop ends the run with nothing written, so the files of an earlier run
//! in the folder stay as they were.

use std::path::{Path, PathBuf};

use iced::futures::channel::mpsc;
use signex_renderer::board3d::{BuildStage, BuildWatch};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::stop::FabStepWatch;
use super::{FabOutputKinds, FabOutputsMsg, FabOutputsState, FabProblem, StopFlag};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, PcbMsg, Signex};

/// A plain 50 × 30 mm board.
fn plain_board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "outline": [
            {"x": 0.0, "y": 0.0}, {"x": 50.0, "y": 0.0},
            {"x": 50.0, "y": 30.0}, {"x": 0.0, "y": 30.0}
        ]
    }))
    .expect("the fixture board")
}

/// Only the STEP model ticked.
fn step_only() -> FabOutputKinds {
    FabOutputKinds {
        gerber: false,
        drill: false,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: false,
        odb_folder: false,
        assembly_pdf: false,
        assembly_svg: false,
        step: true,
    }
}

/// An app with the plain board open and the dialog on it, writing only the
/// STEP model into `folder`; the board file's path.
fn app_with_dialog(dir: &Path, folder: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let board = dir.join("board.snxpcb");
    app.open_pcb_tab(board.clone(), "board".into(), plain_board());
    let mut state = FabOutputsState::new(board.clone(), "board".into());
    state.kinds = step_only();
    state.folder = folder.display().to_string();
    app.ui_state.fab_outputs = Some(Box::new(state));
    (app, board)
}

fn send(app: &mut Signex, msg: FabOutputsMsg) -> iced::Task<Message> {
    app.update(Message::from(msg))
}

fn shown(app: &Signex) -> &FabOutputsState {
    app.ui_state.fab_outputs.as_deref().expect("the dialog")
}

/// The control: Generate with no Stop writes the model.
#[test]
fn an_unstopped_generate_writes_the_step_model() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("fab");
    let (mut app, _) = app_with_dialog(dir.path(), &folder);
    let task = send(&mut app, FabOutputsMsg::GenerateRequested);
    assert!(shown(&app).stop.is_some(), "a run has its Stop");
    settle(&mut app, task);
    let state = shown(&app);
    assert!(matches!(state.outcome, Some(Ok(_))), "{:?}", state.outcome);
    assert!(state.writing.is_none() && state.stop.is_none());
    let bytes = std::fs::read(folder.join("board-board.step")).expect("written");
    assert!(bytes.starts_with(b"ISO-10303-21;"));
}

/// Stop before the run is done: nothing is written and the dialog says it
/// was stopped, as no error.
#[test]
fn a_stopped_generate_writes_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("fab");
    let (mut app, _) = app_with_dialog(dir.path(), &folder);
    let task = send(&mut app, FabOutputsMsg::GenerateRequested);
    let _ = send(&mut app, FabOutputsMsg::StopRequested);
    assert!(
        shown(&app).stop.as_ref().is_some_and(StopFlag::is_set),
        "Stop reaches the run"
    );
    settle(&mut app, task);
    let state = shown(&app);
    assert_eq!(state.outcome, Some(Err(FabProblem::Stopped)));
    assert!(state.writing.is_none() && state.stop.is_none());
    assert!(!folder.join("board-board.step").exists(), "nothing written");
    assert!(app.document_view.error_notice.is_none(), "no error");
}

/// Stop leaves the file an earlier run wrote exactly as it was.
#[test]
fn a_stopped_generate_leaves_the_older_file_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("fab");
    std::fs::create_dir_all(&folder).unwrap();
    let older = folder.join("board-board.step");
    std::fs::write(&older, b"the earlier run's model").unwrap();
    let (mut app, _) = app_with_dialog(dir.path(), &folder);
    let task = send(&mut app, FabOutputsMsg::GenerateRequested);
    let _ = send(&mut app, FabOutputsMsg::StopRequested);
    settle(&mut app, task);
    assert_eq!(shown(&app).outcome, Some(Err(FabProblem::Stopped)));
    assert_eq!(
        std::fs::read(&older).unwrap(),
        b"the earlier run's model",
        "the older file is untouched"
    );
    let names: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1, "no other file either: {names:?}");
}

/// The watch sends the model's percent for its run when it moves, not
/// twice the same, and stops the kernel once Stop is set.
#[test]
fn the_step_watch_sends_its_runs_percent_and_hears_stop() {
    let (sender, mut receiver) = mpsc::channel(16);
    let stop = StopFlag::default();
    let mut watch = FabStepWatch::new(5, stop.clone(), sender);
    watch.progressed(BuildStage::Body, 0, 10);
    watch.progressed(BuildStage::Body, 0, 10);
    watch.progressed(BuildStage::Body, 10, 10);
    watch.progressed(BuildStage::StepFaces, 40, 40);
    let mut sent = Vec::new();
    while let Ok(Some(message)) = receiver.try_next() {
        sent.push(message);
    }
    let percents: Vec<_> = sent
        .iter()
        .map(|message| match message {
            Message::Pcb(PcbMsg::FabOutputs(FabOutputsMsg::Progressed {
                generation: 5,
                percent,
            })) => *percent,
            other => panic!("not this run's progress: {other:?}"),
        })
        .collect();
    assert_eq!(percents, [0, 50, 100]);
    assert!(!watch.is_cancelled());
    stop.set();
    assert!(watch.is_cancelled(), "Stop stops the kernel");
}

/// The footer's percent follows the run in flight; an older run's progress
/// is dropped, and Stop with no run does nothing.
#[test]
fn progress_reaches_only_the_run_in_flight() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("fab");
    let (mut app, _) = app_with_dialog(dir.path(), &folder);
    let _ = send(&mut app, FabOutputsMsg::StopRequested);
    assert!(shown(&app).stop.is_none(), "no run, nothing to stop");
    if let Some(state) = app.ui_state.fab_outputs.as_mut() {
        state.writing = Some(9);
    }
    let progressed = |generation, percent| FabOutputsMsg::Progressed {
        generation,
        percent,
    };
    let _ = send(&mut app, progressed(8, 30));
    assert_eq!(shown(&app).step_percent, None, "an older run's progress");
    let _ = send(&mut app, progressed(9, 30));
    assert_eq!(shown(&app).step_percent, Some(30));
}
