//! #3068: the canvas mark point. A layer is added under its owner's prefix,
//! shares the key space of panels and sections, and holds the marks the
//! messages its handle makes set and clear.

use std::path::Path;

use super::points::{CanvasMark, CanvasMarks, MarkAnchor, MarkStyle, MarkTone, MarksChanged};
use super::*;
use crate::app::Message;
use crate::dock::PanelPosition;

fn id(name: &str) -> ExtensionId {
    ExtensionId::new(name).expect("a valid name")
}

fn dot(x_mm: f64) -> CanvasMark {
    CanvasMark::new(
        MarkAnchor::Point { x_mm, y_mm: 0.0 },
        MarkStyle::Tint,
        MarkTone::Info,
    )
}

/// The change a layer's message carries, as the host reads it.
fn change(message: Message) -> (&'static str, MarksChanged) {
    let Message::Extension(message) = message else {
        panic!("a layer's message is an extension message");
    };
    let key = message.view().expect("addressed to the layer");
    let change = message
        .payload::<MarksChanged>()
        .expect("a marks change")
        .clone();
    (key, change)
}

#[test]
fn a_layer_is_refused_outside_its_owners_prefix_or_twice() {
    let mut points = ExtensionPoints::new(id("sample"));
    assert_eq!(
        points.canvas_marks.add("ext.other.review"),
        Err(RegisterError::NotOwned("ext.other.review".into()))
    );
    let layer = points
        .canvas_marks
        .add("ext.sample.review")
        .expect("its own");
    assert_eq!(layer.key(), "ext.sample.review");
    assert_eq!(
        points.canvas_marks.add("ext.sample.review"),
        Err(RegisterError::Duplicate("ext.sample.review".into()))
    );
    assert!(!points.is_empty());
}

struct Clash;

impl ExtensionView for Clash {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> iced::Element<'a, ExtensionMsg> {
        iced::Widget::boxed(iced::widget::Space::new())
    }
}

#[test]
fn a_layer_key_a_panel_uses_is_refused_at_install() {
    let mut points = ExtensionPoints::new(id("sample"));
    let title = super::test_extension::LABEL;
    points
        .panels
        .add("ext.sample.review", title, PanelPosition::Right, Clash)
        .expect("the panel");
    points.canvas_marks.add("ext.sample.review").expect("added");
    assert_eq!(
        points.first_error(),
        Some(RegisterError::Duplicate("ext.sample.review".into()))
    );
}

#[test]
fn set_replace_clear_and_clear_all_change_only_the_layers_marks() {
    let mut points = ExtensionPoints::new(id("sample"));
    let layer = points.canvas_marks.add("ext.sample.review").expect("added");
    let marks: &mut CanvasMarks = &mut points.canvas_marks;
    let doc_key = |path: &Path| path.display().to_string();
    let (a, b) = (Path::new("/p/a.snxsch"), Path::new("/p/b.snxpcb"));
    let apply = |marks: &mut CanvasMarks, message| {
        let (key, change) = change(message);
        assert!(marks.apply(key, &change, &doc_key));
    };
    apply(marks, layer.set(a, vec![dot(1.0), dot(2.0)]));
    apply(marks, layer.set(b, vec![dot(3.0)]));
    assert_eq!(marks.on(a, &doc_key).count(), 2);
    apply(marks, layer.set(a, vec![dot(4.0)]));
    assert_eq!(
        marks.on(a, &doc_key).cloned().collect::<Vec<_>>(),
        [dot(4.0)],
        "replaced"
    );
    apply(marks, layer.clear(a));
    assert_eq!(marks.on(a, &doc_key).count(), 0);
    assert_eq!(
        marks.on(b, &doc_key).count(),
        1,
        "another document keeps its marks"
    );
    apply(marks, layer.clear_all());
    assert_eq!(marks.on(b, &doc_key).count(), 0);
    apply(marks, layer.set(a, vec![dot(5.0)]));
    apply(marks, layer.set(a, Vec::new()));
    assert_eq!(marks.on(a, &doc_key).count(), 0, "an empty set clears");
    assert!(!marks.apply("ext.sample.other", &MarksChanged::AllCleared, &doc_key));
}

#[test]
fn marks_follow_a_moved_document_and_go_with_a_dropped_one() {
    let mut points = ExtensionPoints::new(id("sample"));
    let layer = points.canvas_marks.add("ext.sample.review").expect("added");
    let marks: &mut CanvasMarks = &mut points.canvas_marks;
    // Two spellings of one file share a key, as the app's fold key makes.
    let doc_key = |path: &Path| path.display().to_string().to_lowercase();
    let (key, set) = change(layer.set(Path::new("/p/A.snxsch"), vec![dot(1.0)]));
    assert!(marks.apply(key, &set, &doc_key));
    assert_eq!(
        marks.on(Path::new("/p/a.snxsch"), &doc_key).count(),
        1,
        "one key for both spellings"
    );
    let (key, cleared) = change(layer.clear(Path::new("/p/a.snxsch")));
    assert!(marks.apply(key, &cleared, &doc_key));
    assert_eq!(
        marks.on(Path::new("/p/a.snxsch"), &doc_key).count(),
        0,
        "cleared by the other spelling"
    );

    let (key, set) = change(layer.set(Path::new("/p/a.snxsch"), vec![dot(2.0)]));
    assert!(marks.apply(key, &set, &doc_key));
    marks.move_document(Path::new("/p/a.snxsch"), Path::new("/p/b.snxsch"), &doc_key);
    assert_eq!(
        marks.on(Path::new("/p/a.snxsch"), &doc_key).count(),
        0,
        "nothing left at the old key"
    );
    assert_eq!(
        marks
            .on(Path::new("/p/b.snxsch"), &doc_key)
            .cloned()
            .collect::<Vec<_>>(),
        [dot(2.0)]
    );
    marks.drop_document(Path::new("/p/b.snxsch"), &doc_key);
    assert_eq!(marks.on(Path::new("/p/b.snxsch"), &doc_key).count(), 0);
}

/// The key rule can change after a mark is set (a case probe lands): the
/// marks are still found, and dropped, under the new rule.
#[test]
fn marks_set_under_one_key_rule_are_found_and_dropped_under_the_next() {
    let mut points = ExtensionPoints::new(id("sample"));
    let layer = points.canvas_marks.add("ext.sample.review").expect("added");
    let marks: &mut CanvasMarks = &mut points.canvas_marks;
    let folds = std::cell::Cell::new(true);
    let doc_key = |path: &Path| {
        let key = path.display().to_string();
        if folds.get() { key.to_lowercase() } else { key }
    };
    let sheet = Path::new("/p/Demo.snxsch");
    let (key, set) = change(layer.set(sheet, vec![dot(1.0)]));
    assert!(marks.apply(key, &set, &doc_key));
    folds.set(false);
    assert_eq!(marks.on(sheet, &doc_key).count(), 1, "still drawn");
    assert_eq!(
        marks.on(Path::new("/p/demo.snxsch"), &doc_key).count(),
        0,
        "another file once case counts"
    );
    marks.drop_document(sheet, &doc_key);
    folds.set(true);
    assert_eq!(marks.on(sheet, &doc_key).count(), 0, "dropped on close");
}

/// #3896: a ghost mark is one of the layer's marks: set with the live ones,
/// handed to the canvas with its last outline, and cleared with them.
#[test]
fn a_ghost_mark_is_set_and_drawn_with_the_layer_and_cleared_with_it() {
    let mut points = ExtensionPoints::new(id("sample"));
    let layer = points.canvas_marks.add("ext.sample.review").expect("added");
    let marks: &mut CanvasMarks = &mut points.canvas_marks;
    let doc_key = |path: &Path| path.display().to_string();
    let sheet = Path::new("/p/a.snxsch");
    let gone = MarkAnchor::Ghost {
        min_x_mm: 1.0,
        min_y_mm: 2.0,
        max_x_mm: 3.0,
        max_y_mm: 4.0,
    };
    let ghost = CanvasMark::new(gone.clone(), MarkStyle::Outline, MarkTone::Warning);
    let (key, set) = change(layer.set(sheet, vec![dot(1.0), ghost.clone()]));
    assert!(marks.apply(key, &set, &doc_key));

    let held: Vec<CanvasMark> = marks.on(sheet, &doc_key).cloned().collect();
    assert_eq!(held, [dot(1.0), ghost], "held with the live mark");
    let i18n = signex_i18n::I18n::en_us();
    let drawn = crate::canvas_marks::inputs(&held, &i18n);
    assert_eq!(drawn.len(), 2, "both reach the canvas: {drawn:?}");
    assert_eq!(drawn[1].anchor, gone, "with its last outline");

    let (key, cleared) = change(layer.clear(sheet));
    assert!(marks.apply(key, &cleared, &doc_key));
    assert_eq!(
        marks.on(sheet, &doc_key).count(),
        0,
        "cleared with the rest"
    );
}
