//! The viewer's highlight style and sheet style: each option reaches the
//! geometry drawn, and the default draws as before.

use iced::advanced::graphics::Mesh;
use iced::{Color, Point, Size};
use signex_types::schematic::SchematicSheet;
use signex_types::theme::{CanvasColors, ThemeId, canvas_colors};

use super::program::{DocumentViewer, ViewCamera, fit, paint_sheet_backdrop};
use super::style::{HighlightMark, HighlightStyle, SheetStyle, highlight_marks, paint_highlights};
use super::{ViewedDocument, ViewerMsg, ViewerState};
use crate::canvas::WheelMode;
use crate::canvas::grid_order_tests::MeshOnly;
use crate::canvas_marks::{DASH_PX, TINT_ALPHA};
use crate::render_config::GridStyle;

const BOX: Size = Size {
    width: 400.0,
    height: 300.0,
};

fn ink() -> Color {
    crate::styles::ti(canvas_colors(ThemeId::GraphiteLight).selection)
}

fn camera() -> ViewCamera {
    ViewCamera {
        scale: 4.0,
        offset: Point::ORIGIN,
    }
}

fn marks(style: HighlightStyle) -> Vec<HighlightMark> {
    highlight_marks(&[[10.0, 10.0, 60.0, 40.0]], camera(), style, ink())
}

fn packed(c: Color) -> [f32; 4] {
    iced::advanced::graphics::color::pack(c).components()
}

/// The solid vertex colours a bare wgpu frame recorded, and whether it
/// emitted any text.
fn recorded(frame: iced::widget::canvas::Frame<MeshOnly>) -> (Vec<[f32; 4]>, bool) {
    let iced_wgpu::Geometry::Live { sections } = frame.into_geometry() else {
        panic!("a fresh frame is live geometry");
    };
    let text = sections.iter().any(|s| !s.text.is_empty());
    let colors = sections
        .iter()
        .flat_map(|s| s.meshes.iter())
        .filter_map(|mesh| match mesh {
            Mesh::Solid { buffers, .. } => Some(buffers.vertices.iter()),
            Mesh::Gradient { .. } => None,
        })
        .flatten()
        .map(|v| v.color.components())
        .collect();
    (colors, text)
}

fn highlights_drawn(style: HighlightStyle) -> Vec<[f32; 4]> {
    let mut frame = iced::widget::canvas::Frame::<MeshOnly>::new(&MeshOnly, BOX);
    paint_highlights(&mut frame, &marks(style));
    recorded(frame).0
}

fn backdrop_drawn(colors: &CanvasColors, style: SheetStyle) -> (Vec<[f32; 4]>, bool) {
    let sheet = SchematicSheet {
        paper_size: "A4".to_string(),
        ..SchematicSheet::default()
    };
    let size = Size::new(1600.0, 1200.0);
    let (w, h) = sheet.paper_mm();
    let mut frame = iced::widget::canvas::Frame::<MeshOnly>::new(&MeshOnly, size);
    paint_sheet_backdrop(
        &mut frame,
        &sheet,
        None,
        fit([0.0, 0.0, w, h], size),
        colors,
        style,
    );
    recorded(frame)
}

#[test]
fn a_review_highlight_is_a_dashed_outline_over_a_light_tint_of_its_colour() {
    let marks = marks(HighlightStyle::AwaitingReview);
    assert_eq!(marks.len(), 1);
    assert_eq!(
        marks[0].dash,
        DASH_PX.as_slice(),
        "the guides' dash pattern"
    );
    let tint = marks[0].tint.expect("a tint fills the outline");
    assert_eq!((tint.r, tint.g, tint.b), (ink().r, ink().g, ink().b));
    assert!(
        tint.a > 0.0 && tint.a < 1.0 && tint.a == TINT_ALPHA,
        "a light tint"
    );

    let tinted = highlights_drawn(HighlightStyle::AwaitingReview);
    assert!(tinted.contains(&packed(tint)), "the tint fill is drawn");
    assert!(
        tinted.contains(&packed(ink())),
        "the dashed outline is drawn"
    );
    let solid = highlights_drawn(HighlightStyle::Selected);
    assert!(
        tinted.len() > solid.len() + 40,
        "dash segments are many strokes: {} vertices against {} for a solid line",
        tinted.len(),
        solid.len()
    );
}

#[test]
fn a_highlight_is_a_solid_outline_unless_the_review_style_is_set() {
    let state = ViewerState::new();
    assert_eq!(state.highlight_style(), HighlightStyle::Selected);
    let marks = marks(state.highlight_style());
    assert!(marks[0].dash.is_empty(), "a solid line has no dash");
    assert_eq!(marks[0].tint, None, "no tint");
    let drawn = highlights_drawn(HighlightStyle::Selected);
    assert!(drawn.contains(&packed(ink())), "the outline is drawn");
    assert!(
        drawn.iter().all(|c| *c == packed(ink())),
        "nothing but the outline is drawn"
    );
}

#[test]
fn the_highlight_style_of_the_state_reaches_the_marks_the_viewer_draws() {
    let sheet = SchematicSheet::default();
    let mut state = ViewerState::new();
    let marks_of = |state: &ViewerState| {
        DocumentViewer {
            document: ViewedDocument::Schematic(&sheet),
            state,
            colors: canvas_colors(ThemeId::GraphiteLight),
            wheel_mode: WheelMode::Zoom,
            revision: 0,
        }
        .marks(camera(), &[[10.0, 10.0, 60.0, 40.0]])
    };
    assert!(marks_of(&state)[0].tint.is_none());
    state.set_highlight_style(HighlightStyle::AwaitingReview);
    assert_eq!(state.highlight_style(), HighlightStyle::AwaitingReview);
    assert!(marks_of(&state)[0].tint.is_some());
}

#[test]
fn a_plain_sheet_has_no_frame_or_ruler_and_a_dotted_grid() {
    let mut colors = canvas_colors(ThemeId::GraphiteLight);
    colors.paper = colors.background;
    let frame_line = packed(crate::styles::ti(
        colors.frame_line.expect("the theme sets the frame line"),
    ));
    let grid = packed(crate::styles::ti(colors.grid));
    assert_ne!(frame_line, grid, "the test tells the frame from the grid");

    let (framed, framed_text) = backdrop_drawn(&colors, SheetStyle::Framed);
    assert!(
        framed.contains(&frame_line) && framed_text,
        "a framed sheet has its frame"
    );

    let (plain, plain_text) = backdrop_drawn(&colors, SheetStyle::Plain);
    assert!(!plain.contains(&frame_line), "no frame lines");
    assert!(!plain_text, "no zone marks or title block text");
    assert!(plain.contains(&grid), "the grid dots are drawn");
    assert_eq!(SheetStyle::Plain.grid_style(), GridStyle::Dots);
}

#[test]
fn a_sheet_is_framed_unless_the_plain_style_is_set() {
    let mut state = ViewerState::new();
    assert_eq!(state.sheet_style(), SheetStyle::Framed);
    assert!(state.sheet_style().shows_frame());
    assert_eq!(state.sheet_style().grid_style(), GridStyle::default());
    state.set_sheet_style(SheetStyle::Plain);
    assert_eq!(state.sheet_style(), SheetStyle::Plain);
    assert!(!state.sheet_style().shows_frame());
}

#[test]
fn a_new_style_redraws() {
    let sheet = SchematicSheet::default();
    let mut state = ViewerState::new();
    let key_of = |state: &ViewerState| {
        DocumentViewer {
            document: ViewedDocument::Schematic(&sheet),
            state,
            colors: canvas_colors(ThemeId::GraphiteLight),
            wheel_mode: WheelMode::Zoom,
            revision: 0,
        }
        .drawn_at(BOX)
    };
    let before = key_of(&state);
    state.set_highlight_style(HighlightStyle::AwaitingReview);
    let reviewed = key_of(&state);
    assert_ne!(reviewed, before, "a highlight style redraws");
    state.set_sheet_style(SheetStyle::Plain);
    assert_ne!(key_of(&state), reviewed, "a sheet style redraws");
}

fn camera_of(state: &ViewerState) -> ViewCamera {
    let sheet = SchematicSheet::default();
    DocumentViewer {
        document: ViewedDocument::Schematic(&sheet),
        state,
        colors: canvas_colors(ThemeId::GraphiteLight),
        wheel_mode: WheelMode::Zoom,
        revision: 0,
    }
    .camera(BOX, &[])
}

#[test]
fn pan_by_moves_the_camera_by_the_given_pixels() {
    let mut state = ViewerState::new();
    let before = camera_of(&state);
    state.update(ViewerMsg::pan_by(12.0, -7.5), 1.1);
    let after = camera_of(&state);
    assert_eq!(after.scale, before.scale, "a pan does not zoom");
    assert!((after.offset.x - before.offset.x - 12.0).abs() < 1e-3);
    assert!((after.offset.y - before.offset.y + 7.5).abs() < 1e-3);
}

#[test]
fn zoom_at_scales_about_the_point_so_it_stays_under_itself() {
    let mut state = ViewerState::new();
    let before = camera_of(&state);
    let point = Point::new(120.0, 80.0);
    let world = (
        f64::from((point.x - before.offset.x) / before.scale),
        f64::from((point.y - before.offset.y) / before.scale),
    );
    state.update(ViewerMsg::zoom_at(point, 1.5), 1.1);
    let after = camera_of(&state);
    assert!(
        (after.scale / before.scale - 1.5).abs() < 1e-4,
        "zoomed in by the factor"
    );
    let under = after.to_screen(world.0, world.1);
    assert!((under.x - point.x).abs() < 1e-2 && (under.y - point.y).abs() < 1e-2);
}

/// #4150: the review tint's alpha is the state's: the canvas marks' tint
/// until set, the value set after, held to 0..1, and a value that is not a
/// number changes nothing. The review line is 1 px and the solid one stays
/// 2 px; a new alpha redraws.
#[test]
fn the_review_tint_alpha_is_set_on_the_state_and_reaches_the_marks() {
    let sheet = SchematicSheet::default();
    let viewer = |state: &ViewerState| {
        let viewer = DocumentViewer {
            document: ViewedDocument::Schematic(&sheet),
            state,
            colors: canvas_colors(ThemeId::GraphiteLight),
            wheel_mode: WheelMode::Zoom,
            revision: 0,
        };
        (
            viewer.marks(camera(), &[[10.0, 10.0, 60.0, 40.0]]),
            viewer.drawn_at(BOX),
        )
    };
    let mut state = ViewerState::new();
    state.set_highlight_style(HighlightStyle::AwaitingReview);
    assert_eq!(state.highlight_tint_alpha(), TINT_ALPHA, "the default");
    let (before, key_before) = viewer(&state);
    assert_eq!(before[0].tint.map(|t| t.a), Some(TINT_ALPHA));
    assert_eq!(before[0].width, 1.0, "a 1 px dashed line");
    assert_eq!(before[0].dash, DASH_PX.as_slice());

    state.set_highlight_tint_alpha(0.09);
    let (faint, key_faint) = viewer(&state);
    let tint = faint[0].tint.expect("a tint");
    assert!((tint.a - 0.09).abs() < 1e-6, "{}", tint.a);
    assert_eq!((tint.r, tint.g, tint.b), (ink().r, ink().g, ink().b));
    assert_ne!(key_faint, key_before, "a new alpha redraws");
    let drawn = {
        let mut frame = iced::widget::canvas::Frame::<MeshOnly>::new(&MeshOnly, BOX);
        paint_highlights(&mut frame, &faint);
        recorded(frame).0
    };
    assert!(drawn.contains(&packed(tint)), "the faint fill is drawn");

    state.set_highlight_tint_alpha(f32::NAN);
    assert!(
        (state.highlight_tint_alpha() - 0.09).abs() < 1e-6,
        "NaN is ignored"
    );
    state.set_highlight_tint_alpha(4.0);
    assert_eq!(state.highlight_tint_alpha(), 1.0, "held to 1");

    assert_eq!(
        marks(HighlightStyle::Selected)[0].width,
        2.0,
        "solid stays 2 px"
    );
}
