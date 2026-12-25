//! The library cases of the viewer (#4127): a symbol and a footprint draw
//! as the Components panel previews draw them, the fit frames a symbol's
//! body with its pins and a footprint with its pads, and nothing on the
//! viewer's public surface can change a document. Each check has a negative
//! copy that shows it can fail.

use iced::widget::canvas::{Cache, Program};
use iced::{Point, Rectangle, mouse};
use signex_types::schematic::LibSymbol;
use signex_types::theme::{ThemeId, canvas_colors, theme_tokens};
use uuid::Uuid;

use super::program::{DocumentViewer, ViewCamera, ViewerInput, fit};
use super::{
    PreviewFootprint, SheetStyle, ViewedDocument, ViewerState, footprints_from_file_text,
    highlight_boxes, symbols_from_file_text,
};
use crate::canvas::{Camera, WheelMode};
use crate::layout_probe::headless_renderer;
use crate::library::editor::footprint::FootprintCanvasState;
use crate::panels::components_panel::details::footprint_canvas::{board_look, paint_footprint};
use crate::panels::components_panel::details::symbol_canvas::{paint_symbol, symbol_paper_look};

const SYMBOL_FILE: &str =
    include_str!("../../../../assets/stock-library/symbols/IC_Generic.snxsym");
const OTHER_SYMBOL_FILE: &str = include_str!("../../../../assets/stock-library/symbols/C.snxsym");
/// SOIC-8.
const FOOTPRINT_FILE: &str = include_str!(
    "../../../../assets/stock-library/footprints/019df45d-af5f-7bb0-914a-26b538180e51.snxfpt"
);
/// QFN-16.
const OTHER_FOOTPRINT_FILE: &str = include_str!(
    "../../../../assets/stock-library/footprints/019df45d-af61-7612-8d18-c7f4c67e4b0e.snxfpt"
);

/// Tall and narrow: a fit to the symbol's body alone would leave its side
/// pins out past the box's left and right edges.
const BOX: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 300.0,
    height: 600.0,
};

/// How far past the box a point may land and still count as inside, px.
const EDGE_PX: f32 = 0.5;

fn first_symbol(text: &str) -> LibSymbol {
    symbols_from_file_text(text)
        .expect("a stock symbol file reads")
        .remove(0)
}

fn first_footprint(text: &str) -> PreviewFootprint {
    footprints_from_file_text(text)
        .expect("a stock footprint file reads")
        .remove(0)
}

fn viewer<'a>(document: ViewedDocument<'a>, state: &'a ViewerState) -> DocumentViewer<'a> {
    DocumentViewer {
        document,
        state,
        colors: canvas_colors(ThemeId::GraphiteLight),
        wheel_mode: WheelMode::Zoom,
        revision: 0,
    }
}

/// A drawing as the renderer's debug dump: every path and text run in paint
/// order, at its place on the screen.
fn dump<G: std::fmt::Debug>(layers: &[G]) -> String {
    layers.iter().map(|layer| format!("{layer:?}")).collect()
}

fn paths(dump: &str) -> usize {
    dump.matches("Fill { path").count() + dump.matches("Stroke { path").count()
}

/// What the viewer draws in [`BOX`], and the camera it draws through.
fn viewer_drawing(document: ViewedDocument<'_>) -> (String, ViewCamera) {
    let state = ViewerState::new();
    let viewer = viewer(document, &state);
    let renderer = headless_renderer();
    let geometry = <DocumentViewer<'_> as Program<super::ViewerMsg>>::draw(
        &viewer,
        &ViewerInput::default(),
        &renderer,
        &iced::Theme::Dark,
        BOX,
        mouse::Cursor::Unavailable,
    );
    (dump(&geometry), viewer.camera(BOX.size(), &[]))
}

/// What the Symbol preview draws of `lib` in [`BOX`] through `camera`.
fn symbol_preview_drawing(lib: &LibSymbol, camera: ViewCamera) -> String {
    let colors = canvas_colors(ThemeId::GraphiteLight);
    let grid = super::parts::symbol_grid(SheetStyle::default());
    let look = symbol_paper_look(&colors, grid, 1.0);
    let camera = Camera {
        offset: camera.offset,
        scale: camera.scale,
    };
    let renderer = headless_renderer();
    let cache = Cache::default();
    let geometry = cache.draw(&renderer, BOX.size(), |frame| {
        paint_symbol(frame, lib, &colors, &look, &camera, BOX.size());
    });
    dump(&[geometry])
}

/// What the footprint preview draws of `model` in [`BOX`] through `camera`,
/// without its readouts.
fn footprint_preview_drawing(model: &PreviewFootprint, camera: ViewCamera) -> String {
    let ground = board_look(&theme_tokens(ThemeId::GraphiteLight));
    let camera = FootprintCanvasState::with_view(camera.scale, camera.offset);
    let renderer = headless_renderer();
    let cache = Cache::default();
    let geometry = cache.draw(&renderer, BOX.size(), |frame| {
        paint_footprint(
            frame,
            model,
            &camera,
            Rectangle::with_size(BOX.size()),
            Some(ground),
        );
    });
    dump(&[geometry])
}

#[test]
fn a_symbol_draws_in_the_viewer_as_in_the_components_panel_preview() {
    let lib = first_symbol(SYMBOL_FILE);
    let (drawn, camera) = viewer_drawing(ViewedDocument::Symbol(&lib));
    assert!(paths(&drawn) > 0, "the viewer draws the symbol");
    assert_eq!(
        drawn,
        symbol_preview_drawing(&lib, camera),
        "the same primitives at the same places as the preview"
    );
    // Negative copy: the comparison tells another symbol apart.
    let other = first_symbol(OTHER_SYMBOL_FILE);
    assert_ne!(drawn, symbol_preview_drawing(&other, camera));
}

#[test]
fn a_footprint_draws_in_the_viewer_as_in_the_components_panel_preview() {
    let model = first_footprint(FOOTPRINT_FILE);
    let (drawn, camera) = viewer_drawing(ViewedDocument::Footprint(&model));
    assert!(paths(&drawn) > 0, "the viewer draws the footprint");
    assert_eq!(
        drawn,
        footprint_preview_drawing(&model, camera),
        "the same primitives at the same places as the preview"
    );
    // Negative copy: the comparison tells another footprint apart.
    let other = first_footprint(OTHER_FOOTPRINT_FILE);
    assert_ne!(drawn, footprint_preview_drawing(&other, camera));
}

/// Whether every point (mm) lands in [`BOX`] under `camera`, and the share
/// of the box the points span along the axis they fill most.
fn framing(camera: ViewCamera, points: &[[f64; 2]]) -> (bool, f32) {
    let screen: Vec<Point> = points
        .iter()
        .map(|p| camera.to_screen(p[0], p[1]))
        .collect();
    let inside = screen.iter().all(|p| {
        p.x >= BOX.x - EDGE_PX
            && p.y >= BOX.y - EDGE_PX
            && p.x <= BOX.x + BOX.width + EDGE_PX
            && p.y <= BOX.y + BOX.height + EDGE_PX
    });
    let span = |axis: fn(&Point) -> f32| {
        let lo = screen.iter().map(axis).fold(f32::INFINITY, f32::min);
        let hi = screen.iter().map(axis).fold(f32::NEG_INFINITY, f32::max);
        hi - lo
    };
    let filled = (span(|p| p.x) / BOX.width).max(span(|p| p.y) / BOX.height);
    (inside, filled)
}

/// The ends of every stroke of `lib` as the preview places it, mm: its body
/// outline and its pins.
fn symbol_stroke_ends(lib: &LibSymbol) -> Vec<[f64; 2]> {
    let colors = canvas_colors(ThemeId::GraphiteLight);
    let scene =
        crate::library::primitive_scene::symbol_scene(lib, &colors).expect("the symbol draws");
    scene
        .lines
        .iter()
        .flat_map(|line| [line.p0, line.p1])
        .map(|p| [f64::from(p[0]), f64::from(p[1])])
        .collect()
}

#[test]
fn zoom_to_fit_frames_the_symbol_body_with_its_pins() {
    let lib = first_symbol(SYMBOL_FILE);
    let ends = symbol_stroke_ends(&lib);
    assert!(!ends.is_empty(), "the symbol has strokes");
    let state = ViewerState::new();
    let camera = viewer(ViewedDocument::Symbol(&lib), &state).camera(BOX.size(), &[]);
    let (inside, filled) = framing(camera, &ends);
    assert!(inside, "every pin and the body are in the box");
    assert!(filled > 0.5, "the symbol fills the box: {filled}");
    // Negative copy: a fit to the body without its pins leaves the side
    // pins out of the box.
    let mut body = lib.clone();
    body.pins.clear();
    let body_camera = viewer(ViewedDocument::Symbol(&body), &state).camera(BOX.size(), &[]);
    assert!(
        !framing(body_camera, &ends).0,
        "the check sees a pin cut off"
    );
}

/// The corners of every pad of `model`, mm.
fn pad_corners(model: &PreviewFootprint) -> Vec<[f64; 2]> {
    model
        .pads()
        .iter()
        .flat_map(|pad| {
            let (x, y) = pad.position_mm;
            let (w, h) = (pad.size_mm.0 / 2.0, pad.size_mm.1 / 2.0);
            [[x - w, y - h], [x + w, y + h]]
        })
        .collect()
}

#[test]
fn zoom_to_fit_frames_the_footprint_with_its_pads() {
    let model = first_footprint(FOOTPRINT_FILE);
    let corners = pad_corners(&model);
    assert!(!corners.is_empty(), "the footprint has pads");
    let state = ViewerState::new();
    let camera = viewer(ViewedDocument::Footprint(&model), &state).camera(BOX.size(), &[]);
    let (inside, filled) = framing(camera, &corners);
    assert!(inside, "every pad is in the box");
    assert!(filled > 0.5, "the footprint fills the box: {filled}");
    // Negative copy: a fit to the middle half of the pads cuts the outer
    // pads off.
    let (lo_x, hi_x) = corners
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[0]), hi.max(p[0]))
        });
    let half = [lo_x / 2.0, -0.5, hi_x / 2.0, 0.5];
    assert!(!framing(fit(half, BOX.size()), &corners).0);
}

#[test]
fn a_footprints_own_uuid_highlights_it_and_a_symbol_holds_no_uuid() {
    let model = first_footprint(FOOTPRINT_FILE);
    let own = model.key().0;
    let boxes = highlight_boxes(ViewedDocument::Footprint(&model), &[own]);
    assert_eq!(boxes.len(), 1, "the footprint is highlighted whole");
    let stranger = Uuid::from_u128(0xfeed);
    assert!(highlight_boxes(ViewedDocument::Footprint(&model), &[stranger]).is_empty());
    let lib = first_symbol(SYMBOL_FILE);
    assert!(highlight_boxes(ViewedDocument::Symbol(&lib), &[own, Uuid::nil()]).is_empty());
}

#[test]
fn a_file_the_library_refuses_gives_its_error() {
    assert_eq!(first_symbol(SYMBOL_FILE).pins.len(), 8, "IC_Generic's pins");
    assert_eq!(
        first_footprint(FOOTPRINT_FILE).pads().len(),
        8,
        "SOIC-8's pads"
    );
    assert!(symbols_from_file_text("not a symbol file").is_err());
    assert!(footprints_from_file_text("not a footprint file").is_err());
}

/// The viewer's public source: every file whose `pub` items an extension
/// reaches.
const PUBLIC_SOURCES: &[(&str, &str)] = &[
    ("mod.rs", include_str!("mod.rs")),
    ("parts.rs", include_str!("parts.rs")),
    ("highlight.rs", include_str!("highlight.rs")),
    ("style.rs", include_str!("style.rs")),
];

/// The `pub fn` signatures of `source` that can change something other than
/// the viewer's own state: one that takes or returns a mutable borrow
/// beyond `&mut self`.
fn mutating_signatures(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find("pub fn ") {
        let tail = &rest[at..];
        let end = tail.find(['{', ';']).unwrap_or(tail.len());
        let signature = &tail[..end];
        if signature.replace("&mut self", "").contains("mut") {
            found.push(signature.split_whitespace().collect::<Vec<_>>().join(" "));
        }
        rest = &tail[end..];
    }
    found
}

/// The body of `pub enum ViewedDocument`.
fn viewed_document_enum(source: &str) -> &str {
    let at = source
        .find("pub enum ViewedDocument")
        .expect("the enum is in mod.rs");
    let end = source[at..].find("\n}").expect("the enum ends");
    &source[at..at + end]
}

#[test]
fn the_viewers_public_surface_has_no_mutating_method() {
    for (file, source) in PUBLIC_SOURCES {
        assert_eq!(mutating_signatures(source), Vec::<String>::new(), "{file}");
    }
    let document = viewed_document_enum(PUBLIC_SOURCES[0].1);
    assert!(document.contains("Symbol(&'a LibSymbol)"), "{document}");
    assert!(
        document.contains("Footprint(&'a PreviewFootprint)"),
        "{document}"
    );
    assert!(!document.contains("mut"), "every case is a shared borrow");
    // Negative copy: the scan finds a method that hands out or takes a
    // mutable document.
    let planted = "pub fn symbol_mut(&self) -> &mut LibSymbol {\npub fn edit(lib: &mut LibSymbol);";
    assert_eq!(mutating_signatures(planted).len(), 2);
}
