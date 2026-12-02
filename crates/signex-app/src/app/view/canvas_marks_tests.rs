//! #3068: an installed extension's marks reach the sheet and board canvases
//! through the update loop, stay view state (the document, its history and
//! its revision never move), and are gone once the extension clears them.

use std::sync::{Arc, Mutex};

use iced::Task;

use crate::app::command::queries::tests::{app_with, path};
use crate::app::{Message, Signex};
use crate::extension::points::{CanvasMark, CanvasMarkLayer, MarkAnchor, MarkStyle, MarkTone};
use crate::extension::{Extension, ExtensionHost, ExtensionMsg, ExtensionPoints};

/// An extension with one mark layer; it counts the messages it receives.
struct Marker {
    layer: Arc<Mutex<Option<CanvasMarkLayer>>>,
    received: Arc<Mutex<usize>>,
}

impl Extension for Marker {
    fn name(&self) -> &str {
        "marker"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let layer = points
            .canvas_marks
            .add("ext.marker.review")
            .expect("the layer");
        *self.layer.lock().expect("layer") = Some(layer);
    }

    fn update(&mut self, _message: ExtensionMsg) -> Task<Message> {
        *self.received.lock().expect("received") += 1;
        Task::none()
    }
}

struct Fixture {
    app: Signex,
    layer: CanvasMarkLayer,
    received: Arc<Mutex<usize>>,
}

fn fixture() -> Fixture {
    fixture_with("a.snxsch")
}

/// The marker extension installed over an app with the sheet `name` open.
fn fixture_with(name: &str) -> Fixture {
    let layer = Arc::new(Mutex::new(None));
    let received = Arc::new(Mutex::new(0));
    let marker = Marker {
        layer: Arc::clone(&layer),
        received: Arc::clone(&received),
    };
    let host = ExtensionHost::install(vec![Box::new(marker)]).expect("installs");
    let app = app_with(&[(name, 100)]).with_extensions(host);
    let layer = layer.lock().expect("layer").clone().expect("registered");
    Fixture {
        app,
        layer,
        received,
    }
}

fn marks() -> Vec<CanvasMark> {
    vec![
        CanvasMark::new(
            MarkAnchor::Object(crate::app::command::queries::tests::uid(
                crate::app::command::queries::tests::WIRE_A,
            )),
            MarkStyle::Outline,
            MarkTone::Warning,
        ),
        CanvasMark::new(
            MarkAnchor::Point {
                x_mm: 5.0,
                y_mm: 5.0,
            },
            MarkStyle::Tint,
            MarkTone::Error,
        ),
    ]
}

#[test]
fn marks_reach_the_sheet_canvas_and_never_the_document() {
    let mut f = fixture();
    let sheet = path("a.snxsch");
    let engine = &f.app.document_state.engines[&sheet];
    let (revision, document) = (engine.revision(), format!("{:?}", engine.document()));

    let _ = f.app.update(f.layer.set(&sheet, marks()));

    let layer = f
        .app
        .canvas_mark_layer(Some(&sheet))
        .expect("the sheet's marks");
    assert_eq!(layer.inputs.len(), 2);
    if let Some(main) = f.app.ui_state.main_window_id {
        assert_eq!(f.app.sheet_mark_layer(main), Some(layer));
    }
    let engine = &f.app.document_state.engines[&sheet];
    assert_eq!(engine.revision(), revision, "a mark is not an edit");
    assert_eq!(format!("{:?}", engine.document()), document);
    assert!(!engine.can_undo(), "nor an undo step");
    assert_eq!(
        *f.received.lock().unwrap(),
        0,
        "the host applies the change"
    );

    let _ = f.app.update(f.layer.clear(&sheet));
    assert_eq!(f.app.canvas_mark_layer(Some(&sheet)), None, "cleared");
}

#[test]
fn marks_reach_the_board_canvas_and_clear_all_removes_them() {
    let mut f = fixture();
    let board = path("main.snxpcb");
    let _ = f.app.update(f.layer.set(&board, marks()));
    let layer = f
        .app
        .canvas_mark_layer(Some(&board))
        .expect("the board's marks");
    let canvas = crate::pcb_canvas::PcbCanvas::new();
    // No board loaded: the object mark has nothing to sit on, the point
    // mark is drawn.
    let drawn = crate::pcb_canvas::BoardMarksLayer::new(&canvas, None, Some(layer)).placed();
    assert_eq!(drawn.len(), 1);

    let _ = f.app.update(f.layer.clear_all());
    assert_eq!(f.app.canvas_mark_layer(Some(&board)), None);
    let none = crate::pcb_canvas::BoardMarksLayer::new(&canvas, None, None).placed();
    assert!(none.is_empty(), "nothing is drawn once cleared");
}

#[test]
fn the_community_build_draws_no_marks() {
    let app = app_with(&[("a.snxsch", 100)]);
    assert_eq!(app.canvas_mark_layer(Some(&path("a.snxsch"))), None);
}

/// A rename moves the marks to the document's new path; closing its last tab
/// drops them, so reopening the file shows none.
#[test]
fn marks_follow_a_rename_and_go_when_the_last_tab_closes() {
    let mut f = fixture();
    let (sheet, renamed) = (path("a.snxsch"), path("b.snxsch"));
    let _ = f.app.update(f.layer.set(&sheet, marks()));
    f.app.rekey_document(&sheet, &renamed);
    assert_eq!(
        f.app.canvas_mark_layer(Some(&sheet)),
        None,
        "not at the old path"
    );
    let moved = f.app.canvas_mark_layer(Some(&renamed)).expect("moved");
    assert_eq!(moved.inputs.len(), 2);

    let tab = f
        .app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.path == renamed)
        .expect("the renamed tab");
    let _ = f.app.close_tab_now(tab);
    assert_eq!(
        f.app.canvas_mark_layer(Some(&renamed)),
        None,
        "closed with the tab"
    );
}

/// Marks set before the directory's case probe answers are still drawn once
/// it decides that case counts, and closing the tab drops them.
#[test]
fn marks_set_before_the_case_probe_survive_its_answer_and_go_on_close() {
    let mut f = fixture_with("Mixed.snxsch");
    let sheet = path("Mixed.snxsch");
    let fold_case = |app: &Signex| app.document_state.identity_decision(&sheet).fold.fold_case;
    assert!(fold_case(&f.app), "no probe yet: spellings are one file");
    let _ = f.app.update(f.layer.set(&sheet, marks()));
    let dir = sheet.parent().expect("a directory").to_path_buf();
    let decided = crate::app::state::project_case::CaseProbeOutcome::Decided(false);
    let _ = f.app.handle_dir_case_probed(dir, decided);
    assert!(!fold_case(&f.app), "the probe decided that case counts");
    let drawn = f.app.canvas_mark_layer(Some(&sheet)).expect("still drawn");
    assert_eq!(drawn.inputs.len(), 2);

    let tab = f
        .app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.path == sheet)
        .expect("the tab");
    let _ = f.app.close_tab_now(tab);
    assert_eq!(f.app.canvas_mark_layer(Some(&sheet)), None, "closed");
    let exact = |p: &std::path::Path| p.display().to_string();
    assert_eq!(
        f.app.extensions.canvas_marks_on(&sheet, &exact).count(),
        0,
        "nothing left behind for a reopen"
    );
}
