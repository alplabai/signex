//! The canvas overlay point: a layer is added under its owner's prefix,
//! holds the shapes the messages its handle makes set and clear, keeps them
//! with their document, and is emptied when its extension stops.

use std::path::Path;
use std::sync::{Arc, Mutex};

use super::points::{
    CanvasOverlay, CanvasOverlayLayer, CanvasOverlays, MarkTone, OverlayPoint, OverlayShape,
    OverlayStroke, OverlaysChanged,
};
use super::*;
use crate::app::Message;

fn id(name: &str) -> ExtensionId {
    ExtensionId::new(name).expect("a valid name")
}

fn pointer(x_mm: f64) -> CanvasOverlay {
    CanvasOverlay::new(
        OverlayShape::Pointer {
            at: OverlayPoint::new(x_mm, 0.0),
            label: None,
        },
        OverlayStroke::Solid,
        MarkTone::Info,
    )
}

/// The change a layer's message carries, as the host reads it.
fn change(message: Message) -> (&'static str, OverlaysChanged) {
    let Message::Extension(message) = message else {
        panic!("a layer's message is an extension message");
    };
    let key = message.view().expect("addressed to the layer");
    let change = message
        .payload::<OverlaysChanged>()
        .expect("an overlays change")
        .clone();
    (key, change)
}

#[test]
fn a_layer_is_refused_outside_its_owners_prefix_or_twice_or_on_a_marks_key() {
    let mut points = ExtensionPoints::new(id("sample"));
    assert_eq!(
        points.canvas_overlays.add("ext.other.guide"),
        Err(RegisterError::NotOwned("ext.other.guide".into()))
    );
    let layer = points
        .canvas_overlays
        .add("ext.sample.guide")
        .expect("its own");
    assert_eq!(layer.key(), "ext.sample.guide");
    assert_eq!(
        points.canvas_overlays.add("ext.sample.guide"),
        Err(RegisterError::Duplicate("ext.sample.guide".into()))
    );
    assert!(!points.is_empty());

    let mut points = ExtensionPoints::new(id("sample"));
    points
        .canvas_overlays
        .add("ext.sample.guide")
        .expect("added");
    points.canvas_marks.add("ext.sample.guide").expect("added");
    assert_eq!(
        points.first_error(),
        Some(RegisterError::Duplicate("ext.sample.guide".into()))
    );
}

#[test]
fn overlays_set_replace_clear_and_clear_all_change_only_the_layers_overlays() {
    let mut points = ExtensionPoints::new(id("sample"));
    let layer = points
        .canvas_overlays
        .add("ext.sample.guide")
        .expect("added");
    let overlays: &mut CanvasOverlays = &mut points.canvas_overlays;
    let doc_key = |path: &Path| path.display().to_string();
    let (a, b) = (Path::new("/p/a.snxsch"), Path::new("/p/b.snxpcb"));
    let apply = |overlays: &mut CanvasOverlays, message| {
        let (key, change) = change(message);
        assert!(overlays.apply(key, &change, &doc_key));
    };
    apply(overlays, layer.set(a, vec![pointer(1.0), pointer(2.0)]));
    apply(overlays, layer.set(b, vec![pointer(3.0)]));
    assert_eq!(overlays.on(a, &doc_key).count(), 2);
    apply(overlays, layer.set(a, vec![pointer(4.0)]));
    assert_eq!(
        overlays.on(a, &doc_key).cloned().collect::<Vec<_>>(),
        [pointer(4.0)],
        "replaced"
    );
    apply(overlays, layer.clear(a));
    assert_eq!(overlays.on(a, &doc_key).count(), 0);
    assert_eq!(
        overlays.on(b, &doc_key).count(),
        1,
        "another document keeps its overlays"
    );
    apply(overlays, layer.clear_all());
    assert_eq!(overlays.on(b, &doc_key).count(), 0);
    apply(overlays, layer.set(a, vec![pointer(5.0)]));
    apply(overlays, layer.set(a, Vec::new()));
    assert_eq!(overlays.on(a, &doc_key).count(), 0, "an empty set clears");
    assert!(!overlays.apply("ext.sample.other", &OverlaysChanged::AllCleared, &doc_key));
}

#[test]
fn overlays_follow_a_moved_document_and_go_with_a_dropped_one() {
    let mut points = ExtensionPoints::new(id("sample"));
    let layer = points
        .canvas_overlays
        .add("ext.sample.guide")
        .expect("added");
    let overlays: &mut CanvasOverlays = &mut points.canvas_overlays;
    let doc_key = |path: &Path| path.display().to_string().to_lowercase();
    let (key, set) = change(layer.set(Path::new("/p/A.snxsch"), vec![pointer(1.0)]));
    assert!(overlays.apply(key, &set, &doc_key));
    assert_eq!(
        overlays.on(Path::new("/p/a.snxsch"), &doc_key).count(),
        1,
        "one key for both spellings"
    );
    overlays.move_document(Path::new("/p/a.snxsch"), Path::new("/p/b.snxsch"), &doc_key);
    assert_eq!(overlays.on(Path::new("/p/a.snxsch"), &doc_key).count(), 0);
    assert_eq!(overlays.on(Path::new("/p/b.snxsch"), &doc_key).count(), 1);
    overlays.drop_document(Path::new("/p/b.snxsch"), &doc_key);
    assert_eq!(overlays.on(Path::new("/p/b.snxsch"), &doc_key).count(), 0);
}

/// An extension with one overlay layer; the test keeps the layer's handle.
struct Painter {
    name: &'static str,
    key: &'static str,
    layer: Arc<Mutex<Option<CanvasOverlayLayer>>>,
}

impl Extension for Painter {
    fn name(&self) -> &str {
        self.name
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let layer = points.canvas_overlays.add(self.key).expect("the layer");
        *self.layer.lock().expect("layer") = Some(layer);
    }
}

fn painter(
    name: &'static str,
    key: &'static str,
) -> (Box<dyn Extension>, Arc<Mutex<Option<CanvasOverlayLayer>>>) {
    let layer = Arc::new(Mutex::new(None));
    let extension = Painter {
        name,
        key,
        layer: Arc::clone(&layer),
    };
    (Box::new(extension), layer)
}

#[test]
fn an_extension_turned_off_loses_its_overlays_and_no_other() {
    let (alpha, alpha_layer) = painter("alpha", "ext.alpha.guide");
    let (beta, beta_layer) = painter("beta", "ext.beta.guide");
    let mut host = ExtensionHost::install(vec![alpha, beta]).expect("installs");
    let doc_key = |path: &Path| path.display().to_string();
    let (sheet, board) = (Path::new("/p/a.snxsch"), Path::new("/p/main.snxpcb"));
    for layer in [&alpha_layer, &beta_layer] {
        let layer = layer.lock().expect("layer").clone().expect("registered");
        for document in [sheet, board] {
            let Message::Extension(message) = layer.set(document, vec![pointer(1.0)]) else {
                panic!("an extension message");
            };
            let _ = host.route(message, &doc_key);
        }
    }
    assert_eq!(host.canvas_overlays_on(sheet, &doc_key).count(), 2);
    assert_eq!(host.canvas_overlays_on(board, &doc_key).count(), 2);

    assert!(host.extension_stopped(&id("alpha")));
    assert_eq!(
        host.canvas_overlays_on(sheet, &doc_key).count(),
        1,
        "only the other extension's overlay is left on the sheet"
    );
    assert_eq!(
        host.canvas_overlays_on(board, &doc_key).count(),
        1,
        "and on the board"
    );
    assert!(!host.extension_stopped(&id("gamma")), "not installed");
}
