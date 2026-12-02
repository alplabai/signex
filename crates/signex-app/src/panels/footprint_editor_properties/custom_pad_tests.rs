//! Mockup row 219: a custom pad's Properties name the sketch profile that
//! outlines it (Source), read its bounding box instead of a size to type
//! (Bounds … from sketch), carry a Custom pill in the header and draw the
//! outline itself, in Graphite Light and Graphite Dark.

use std::path::PathBuf;

use iced::Widget as _;
use signex_i18n::I18n;
use signex_library::{Footprint, FootprintFile, Pad, PadShape, Polygon};
use signex_types::theme::{ThemeId, theme_tokens};

use super::body::view_body;
use crate::app::{FootprintDocument, Message, Signex, TabInfo, TabKind};
use crate::layout_probe::{LaidOutText, lay_out_texts};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::panels::{PadSketchSource, PanelPalette};

const PATH: &str = "custom-pad.snxfpt";
const DOCK: iced::Size = iced::Size::new(300.0, 4000.0);
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

/// An L-shaped outline about the pad centre, 1.6 by 0.95 mm.
fn l_shape() -> Vec<[f64; 2]> {
    vec![
        [-0.8, -0.475],
        [0.8, -0.475],
        [0.8, 0.0],
        [0.0, 0.0],
        [0.0, 0.475],
        [-0.8, 0.475],
    ]
}

/// An app with one custom pad, selected.
fn app_with_custom_pad() -> Signex {
    let path = PathBuf::from(PATH);
    let mut footprint = Footprint::empty("L-PAD");
    footprint.pads = vec![Pad {
        number: "1".into(),
        size: [1.6, 0.95],
        shape: PadShape::Custom(Polygon::new(l_shape())),
        ..Pad::default()
    }];
    let editor = FootprintDocument::new(path.clone(), FootprintFile::from_footprint(footprint));
    let (mut app, _task) = Signex::new();
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "L-PAD".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.clone()),
    });
    app.document_state.active_tab = 0;
    let _ = app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path,
        msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SelectPad(Some(0))),
    }));
    app
}

fn texts(app: &Signex, edges: Option<usize>, theme: ThemeId) -> Vec<LaidOutText> {
    let mut fp = app
        .document_view
        .panel_ctx
        .footprint_editor
        .as_deref()
        .cloned()
        .expect("the footprint editor panel context is built");
    let pad = fp
        .selected_pad
        .as_mut()
        .expect("the custom pad is selected");
    pad.sketch_source = edges.map(|edges| PadSketchSource {
        edges,
        instance: None,
    });
    let tokens = theme_tokens(theme);
    let i18n = I18n::en_us();
    let body = view_body(
        &fp,
        PanelPalette::from_tokens(&tokens),
        &tokens,
        &app.document_view.panel_ctx.collapsed_sections,
        signex_types::coord::Unit::Mm,
        &i18n,
    );
    // The header (and its Custom pill) is a sibling of the body in the dock.
    let header = super::pad::view_pad_header(
        &fp,
        super::pad::PadEditTarget::Selected(0),
        &tokens,
        &i18n,
    );
    let header_texts = lay_out_texts(header, DOCK);
    lay_out_texts(body.boxed(), DOCK)
        .into_iter()
        .chain(header_texts)
        .map(|mut t| {
            t.text = t.text.replace(['\u{2068}', '\u{2069}'], "");
            t
        })
        .collect()
}

fn has(texts: &[LaidOutText], label: &str) -> bool {
    texts.iter().any(|t| t.text == label)
}

#[test]
fn a_custom_pad_names_its_profile_and_reads_its_bounds() {
    let app = app_with_custom_pad();
    for theme in THEMES {
        let shown = texts(&app, Some(6), theme);
        for label in [
            "Custom",
            "Custom (from sketch)",
            "Source",
            "Pad 1 profile · 6 edges",
            "Bounds",
            "1.600 × 0.950 mm",
            "from sketch",
        ] {
            assert!(
                has(&shown, label),
                "{theme:?}: {label:?} missing: {shown:#?}"
            );
        }
        assert!(!has(&shown, "Size X / Y"), "{theme:?}: {shown:#?}");
        // The tag and the value stay inside the dock.
        for label in ["1.600 × 0.950 mm", "from sketch", "Pad 1 profile · 6 edges"] {
            let at = shown.iter().find(|t| t.text == label).expect(label).bounds;
            assert!(at.x + at.width <= DOCK.width, "{theme:?}: {label:?} {at:?}");
        }
    }
}

/// The Source row is left out for a pad no sketch profile backs.
#[test]
fn a_custom_pad_without_a_profile_has_no_source_row() {
    let app = app_with_custom_pad();
    let shown = texts(&app, None, ThemeId::GraphiteLight);
    assert!(!has(&shown, "Source"), "{shown:#?}");
    assert!(has(&shown, "Bounds"), "{shown:#?}");
}

/// The illustration draws the polygon, flipped to the drawing's y-down
/// axis, not a four-cornered box.
#[test]
fn the_illustration_draws_the_outline_not_a_rectangle() {
    let polygon = Polygon::new(l_shape());
    let drawn = super::pad::custom_outline(&polygon, 10.0).expect("a closed outline");
    assert_eq!(drawn.len(), 6);
    assert_eq!((drawn[0].x, drawn[0].y), (-8.0, 4.75));
    assert_eq!((drawn[4].x, drawn[4].y), (0.0, -4.75));
    assert!(
        super::pad::custom_outline(&Polygon::new(vec![[0.0, 0.0], [1.0, 0.0]]), 10.0).is_none()
    );
}
