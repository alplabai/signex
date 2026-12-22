//! An installed extension's overlays reach the sheet and board canvases
//! through the update loop, stay view state (the document, its history and
//! its revision never move), follow a rename, and are gone once the
//! extension clears them, stops, or the document's last tab closes.

use std::sync::{Arc, Mutex};

use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path};
use crate::extension::points::{
    CanvasOverlay, CanvasOverlayLayer, MarkTone, OverlayPoint, OverlayShape, OverlayStroke,
};
use crate::extension::{Extension, ExtensionHost, ExtensionId, ExtensionPoints};

/// An extension with one overlay layer.
struct Painter {
    layer: Arc<Mutex<Option<CanvasOverlayLayer>>>,
}

impl Extension for Painter {
    fn name(&self) -> &str {
        "painter"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let layer = points
            .canvas_overlays
            .add("ext.painter.guide")
            .expect("the layer");
        *self.layer.lock().expect("layer") = Some(layer);
    }
}

struct Fixture {
    app: Signex,
    layer: CanvasOverlayLayer,
}

fn fixture() -> Fixture {
    let layer = Arc::new(Mutex::new(None));
    let painter = Painter {
        layer: Arc::clone(&layer),
    };
    let host = ExtensionHost::install(vec![Box::new(painter)]).expect("installs");
    let app = app_with(&[("a.snxsch", 100)]).with_extensions(host);
    let layer = layer.lock().expect("layer").clone().expect("registered");
    Fixture { app, layer }
}

fn overlays() -> Vec<CanvasOverlay> {
    vec![
        CanvasOverlay::new(
            OverlayShape::Pointer {
                at: OverlayPoint::new(5.0, 5.0),
                label: None,
            },
            OverlayStroke::Solid,
            MarkTone::Accent,
        ),
        CanvasOverlay::new(
            OverlayShape::ObjectGhost {
                object: crate::app::command::queries::tests::uid(
                    crate::app::command::queries::tests::WIRE_A,
                ),
                offset_mm: OverlayPoint::new(2.0, 0.0),
            },
            OverlayStroke::Dashed,
            MarkTone::Info,
        ),
    ]
}

#[test]
fn overlays_reach_the_sheet_canvas_and_never_the_document() {
    let mut f = fixture();
    let sheet = path("a.snxsch");
    let engine = &f.app.document_state.engines[&sheet];
    let (revision, document) = (engine.revision(), format!("{:?}", engine.document()));

    let _ = f.app.update(f.layer.set(&sheet, overlays()));

    let layer = f
        .app
        .canvas_overlay_layer(Some(&sheet))
        .expect("the sheet's overlays");
    assert_eq!(layer.inputs.len(), 2);
    if let Some(main) = f.app.ui_state.main_window_id {
        assert_eq!(f.app.sheet_overlay_layer(main), Some(layer));
    }
    let engine = &f.app.document_state.engines[&sheet];
    assert_eq!(engine.revision(), revision, "an overlay is not an edit");
    assert_eq!(format!("{:?}", engine.document()), document);
    assert!(!engine.can_undo(), "nor an undo step");

    let _ = f.app.update(f.layer.clear(&sheet));
    assert_eq!(f.app.canvas_overlay_layer(Some(&sheet)), None, "cleared");
}

#[test]
fn overlays_reach_the_board_canvas_and_clear_all_removes_them() {
    let mut f = fixture();
    let board = path("main.snxpcb");
    let _ = f.app.update(f.layer.set(&board, overlays()));
    let layer = f
        .app
        .canvas_overlay_layer(Some(&board))
        .expect("the board's overlays");
    let canvas = crate::pcb_canvas::PcbCanvas::new();
    // No board loaded: the ghost has nothing to sit on, the pointer is drawn.
    let drawn = crate::pcb_canvas::BoardOverlaysLayer::new(&canvas, None, Some(layer)).placed();
    assert_eq!(drawn.len(), 1);

    let _ = f.app.update(f.layer.clear_all());
    assert_eq!(f.app.canvas_overlay_layer(Some(&board)), None);
}

#[test]
fn an_extension_that_stops_loses_the_overlays_its_canvases_draw() {
    let mut f = fixture();
    let sheet = path("a.snxsch");
    let _ = f.app.update(f.layer.set(&sheet, overlays()));
    assert!(f.app.canvas_overlay_layer(Some(&sheet)).is_some());

    let painter = ExtensionId::new("painter").expect("a name");
    assert!(f.app.extension_stopped(&painter));
    assert_eq!(f.app.canvas_overlay_layer(Some(&sheet)), None);
}

#[test]
fn the_community_build_draws_no_overlays() {
    let app = app_with(&[("a.snxsch", 100)]);
    assert_eq!(app.canvas_overlay_layer(Some(&path("a.snxsch"))), None);
}

/// A rename moves the overlays to the document's new path; closing its last
/// tab drops them.
#[test]
fn overlays_follow_a_rename_and_go_when_the_last_tab_closes() {
    let mut f = fixture();
    let (sheet, renamed) = (path("a.snxsch"), path("b.snxsch"));
    let _ = f.app.update(f.layer.set(&sheet, overlays()));
    f.app.rekey_document(&sheet, &renamed);
    assert_eq!(f.app.canvas_overlay_layer(Some(&sheet)), None);
    assert!(f.app.canvas_overlay_layer(Some(&renamed)).is_some());

    let tab = f
        .app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.path == renamed)
        .expect("the renamed tab");
    let _ = f.app.close_tab_now(tab);
    assert_eq!(f.app.canvas_overlay_layer(Some(&renamed)), None);
}
