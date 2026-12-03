//! #3494: the Properties Footprint section draws the Components panel's own
//! footprint preview, and that preview follows the footprint the Footprint
//! dropdown names, in Graphite Light and Dark.

use iced::widget::canvas::Program;
use iced::{Event, Point, Rectangle, mouse};
use signex_library::primitive::{Footprint, Pad, PadKind, PadShape, PrimitiveRef};
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};

use super::footprint_scale::{length_label, scale_bar, size_label};
use super::{FootprintPreview, PreviewState, fitted_footprint};
use crate::layout_probe::{headless_renderer, root_size};
use crate::panels::FootprintCardFacts;
use crate::panels::components_panel::details::{
    ComponentDetails, FootprintOption, PREVIEW_HEIGHT, PreviewFootprint,
};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

const BOX: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 240.0,
    height: 160.0,
};

fn chip(name: &str, count: usize, pitch: f64, size: [f64; 2]) -> Footprint {
    let mut fp = Footprint::empty(name);
    fp.pads = (0..count)
        .map(|i| Pad {
            number: (i + 1).to_string(),
            kind: PadKind::Smd,
            shape: PadShape::Rect,
            size,
            position: [(i as f64 - (count as f64 - 1.0) / 2.0) * pitch, 0.0],
            ..Pad::default()
        })
        .collect();
    fp
}

/// The two-pad 0201 land and the three-pad, larger land the dropdown can
/// switch between.
fn small() -> Footprint {
    chip("Chip-0201", 2, 0.66, [0.46, 0.42])
}

fn large() -> Footprint {
    chip("Chip-0805", 3, 1.8, [1.15, 1.45])
}

/// Every text run the preview draws, in the debug dump of the renderer.
fn drawn_text(model: &PreviewFootprint, tokens: &ThemeTokens) -> (String, PreviewState) {
    let program = FootprintPreview::new(model).with_theme_tokens(tokens);
    let mut state = PreviewState::default();
    let moved = Event::Mouse(mouse::Event::CursorMoved {
        position: Point::new(10.0, 10.0),
    });
    let _ = Program::<()>::update(
        &program,
        &mut state,
        &moved,
        BOX,
        mouse::Cursor::Unavailable,
    );
    let renderer = headless_renderer();
    let layers = Program::<()>::draw(
        &program,
        &state,
        &renderer,
        &iced::Theme::Dark,
        BOX,
        mouse::Cursor::Unavailable,
    );
    (layers.iter().map(|l| format!("{l:?}")).collect(), state)
}

fn has_text(dump: &str, content: &str) -> bool {
    dump.contains(&format!("content: {content:?}"))
}

/// The drawing carries every pad's number and the size of the footprint.
fn assert_reads_as(dump: &str, state: &PreviewState, model: &PreviewFootprint, pads: usize) {
    let size = size_label(model.bbox_mm().expect("a footprint with pads has a bbox"));
    assert!(has_text(dump, &size), "size {size}");
    let (mm, _) = scale_bar(state.scale(), BOX.width).expect("a scale bar");
    assert!(has_text(dump, &length_label(mm)), "scale bar");
    for n in 1..=pads {
        assert!(has_text(dump, &n.to_string()), "pad {n}");
    }
    assert!(
        !has_text(dump, &(pads + 1).to_string()),
        "no pad {}",
        pads + 1
    );
}

/// The section's preview is the Components panel's drawing of the same
/// footprint: the same pad numbers, size text and scale bar.
#[test]
fn the_properties_preview_draws_what_the_components_panel_draws() {
    for id in THEMES {
        let tokens = theme_tokens(id);
        let fp = large();
        let facts = FootprintCardFacts::of(&fp);
        let components_model = PreviewFootprint::build(&fp);
        let (properties, p_state) = drawn_text(&facts.preview, &tokens);
        let (components, c_state) = drawn_text(&components_model, &tokens);
        assert_eq!(properties, components, "{id:?}");
        assert_eq!(facts.pad_count, 3, "{id:?}");
        assert_reads_as(&properties, &p_state, &facts.preview, facts.pad_count);
        assert_reads_as(&components, &c_state, &components_model, facts.pad_count);
    }
}

/// The widget the section builds fills the section's width and is as tall
/// as the Components panel's preview.
#[test]
fn the_properties_preview_is_the_components_preview_height() {
    for id in THEMES {
        let tokens = theme_tokens(id);
        let model = PreviewFootprint::build(&small());
        let size = root_size(
            fitted_footprint::<()>(&model, &tokens, PREVIEW_HEIGHT),
            iced::Size::new(240.0, 400.0),
        );
        assert!(
            (size.height - PREVIEW_HEIGHT).abs() < 0.5,
            "{id:?} {size:?}"
        );
        assert!((size.width - 240.0).abs() < 0.5, "{id:?} {size:?}");
    }
}

fn details() -> (ComponentDetails, PrimitiveRef, PrimitiveRef) {
    let library = uuid::Uuid::from_u128(1);
    let default = PrimitiveRef::new(library, uuid::Uuid::from_u128(2));
    let alternate = PrimitiveRef::new(library, uuid::Uuid::from_u128(3));
    let details = ComponentDetails {
        internal_pn: "STOCK-R".into(),
        class: String::new(),
        lifecycle: String::new(),
        state: signex_library::LifecycleState::Draft,
        manufacturer: String::new(),
        mpn: String::new(),
        description: String::new(),
        has_footprint_ref: true,
        symbol_unbound: false,
        footprint_unbound: false,
        symbol: None,
        footprint: Some(PreviewFootprint::build(&large())),
        default_footprint: Some(default),
        alternate_footprints: vec![FootprintOption {
            reference: alternate,
            name: "Chip-0201".into(),
            preview: Some(PreviewFootprint::build(&small())),
        }],
        parameters: Vec::new(),
        notes: Vec::new(),
    };
    (details, default, alternate)
}

/// Picking another footprint in the dropdown changes the preview, its pad
/// numbers and its size text to the picked footprint, and the dropdown's
/// name is the previewed footprint's name.
#[test]
fn the_dropdown_pick_changes_the_preview_and_its_size_text() {
    let (d, default, alternate) = details();
    let i18n = signex_i18n::I18n::en_us();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let shown_default = d.shown_footprint(None, &i18n).expect("the default");
        assert_eq!(shown_default.reference, default);
        let before = d
            .footprint_preview(Some(&shown_default.reference))
            .expect("default");
        assert_eq!(before.name, "Chip-0805", "{id:?}");
        let (dump, state) = drawn_text(before, &tokens);
        assert_reads_as(&dump, &state, before, 3);

        let shown_pick = d
            .shown_footprint(Some(&alternate), &i18n)
            .expect("the pick");
        assert_eq!(shown_pick.reference, alternate);
        let after = d
            .footprint_preview(Some(&shown_pick.reference))
            .expect("pick");
        assert_eq!(
            after.name, shown_pick.label,
            "{id:?}: the dropdown names the preview"
        );
        let (picked, picked_state) = drawn_text(after, &tokens);
        assert_reads_as(&picked, &picked_state, after, 2);
        assert_ne!(
            size_label(before.bbox_mm().expect("bbox")),
            size_label(after.bbox_mm().expect("bbox")),
            "{id:?}: the size text follows the pick"
        );
        assert_ne!(dump, picked, "{id:?}");
    }
}
