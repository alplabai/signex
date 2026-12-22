//! The viewer's highlight style and sheet style: each option reaches the
//! geometry drawn, and the default draws as before.

use iced::advanced::graphics::Mesh;
use iced::{Color, Point, Rectangle, Size};
use signex_types::schematic::{
    HAlign, Point as SchPoint, SchematicSheet, Symbol, TextProp, VAlign,
};
use signex_types::theme::{CanvasColors, ThemeId, canvas_colors};
use uuid::Uuid;

use super::program::{DocumentViewer, ViewCamera, fit, paint_sheet_backdrop};
use super::style::{HighlightMark, HighlightStyle, SheetStyle, highlight_marks, paint_highlights};
use super::{ViewedDocument, ViewerMsg, ViewerState, highlight_boxes};
use crate::canvas::WheelMode;
use crate::canvas::grid::{GRID_SIZES_MM, min_grid_pitch_px, visible_pitch_mm};
use crate::canvas::grid_order_tests::MeshOnly;
use crate::canvas_marks::{
    DASH_PX, GROUP_DASH_PX, GROUP_LINE_PX, GroupLook, TINT_ALPHA, draw_group, group_wash,
};
use crate::render_config::GridStyle;
use crate::styles::TextScale;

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

/// The viewer of the plain-grid checks, px.
const GRID_VIEW: Size = Size {
    width: 1600.0,
    height: 1200.0,
};

/// An A4 sheet at 2 px per mm, its paper (594 by 420 px) clear of every
/// edge of [`GRID_VIEW`], its corner off the pixel grid so a border line
/// stands apart from the grid dots.
fn grid_camera() -> ViewCamera {
    ViewCamera {
        scale: 2.0,
        offset: Point::new(400.3, 300.3),
    }
}

fn a4() -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".to_string(),
        ..SchematicSheet::default()
    }
}

/// The paper on the screen under [`grid_camera`]: `[x0, y0, x1, y1]` px.
fn paper_px() -> [f32; 4] {
    let (w, h) = a4().paper_mm();
    let camera = grid_camera();
    let (tl, br) = (camera.to_screen(0.0, 0.0), camera.to_screen(w, h));
    [tl.x, tl.y, br.x, br.y]
}

/// The solid vertices (position, colour) the backdrop of `style` paints.
fn backdrop_vertices(colors: &CanvasColors, style: SheetStyle) -> Vec<([f32; 2], [f32; 4])> {
    backdrop_vertices_under(colors, style, grid_camera())
}

/// [`backdrop_vertices`] under `camera`.
fn backdrop_vertices_under(
    colors: &CanvasColors,
    style: SheetStyle,
    camera: ViewCamera,
) -> Vec<([f32; 2], [f32; 4])> {
    let mut frame = iced::widget::canvas::Frame::<MeshOnly>::new(&MeshOnly, GRID_VIEW);
    paint_sheet_backdrop(&mut frame, &a4(), None, camera, colors, style);
    let iced_wgpu::Geometry::Live { sections } = frame.into_geometry() else {
        panic!("a fresh frame is live geometry");
    };
    sections
        .iter()
        .flat_map(|s| s.meshes.iter())
        .filter_map(|mesh| match mesh {
            Mesh::Solid { buffers, .. } => Some(buffers.vertices.iter()),
            Mesh::Gradient { .. } => None,
        })
        .flatten()
        .map(|v| (v.position, v.color.components()))
        .collect()
}

/// The positions of the grid dots' corners the backdrop of `style` paints.
fn grid_dots(colors: &CanvasColors, style: SheetStyle) -> Vec<[f32; 2]> {
    let grid = packed(crate::styles::ti(colors.grid));
    backdrop_vertices(colors, style)
        .into_iter()
        .filter(|(_, color)| *color == grid)
        .map(|(at, _)| at)
        .collect()
}

/// Graphite Light with the paper in the backdrop's colour, so no border
/// line is drawn in the grid's colour.
fn borderless() -> CanvasColors {
    let mut colors = canvas_colors(ThemeId::GraphiteLight);
    colors.paper = colors.background;
    assert_ne!(colors.grid, colors.background, "the grid shows");
    colors
}

/// Whether `at` lies outside the paper by more than a pixel.
fn off_paper(at: [f32; 2]) -> bool {
    let [x0, y0, x1, y1] = paper_px();
    at[0] < x0 - 1.0 || at[0] > x1 + 1.0 || at[1] < y0 - 1.0 || at[1] > y1 + 1.0
}

/// #4188: the plain grid reaches the canvas past every side of the paper,
/// out to the canvas's corners.
#[test]
fn a_plain_sheet_draws_its_grid_over_the_whole_canvas() {
    let dots = grid_dots(&borderless(), SheetStyle::Plain);
    let [x0, y0, x1, y1] = paper_px();
    assert!(dots.iter().any(|p| p[0] < x0 - 1.0), "left of the paper");
    assert!(dots.iter().any(|p| p[0] > x1 + 1.0), "right of the paper");
    assert!(dots.iter().any(|p| p[1] < y0 - 1.0), "above the paper");
    assert!(dots.iter().any(|p| p[1] > y1 + 1.0), "below the paper");
    let near_top_left = dots.iter().any(|p| p[0] < 20.0 && p[1] < 20.0);
    assert!(near_top_left, "the canvas's top left");
    let (w, h) = (GRID_VIEW.width - 20.0, GRID_VIEW.height - 20.0);
    let near_bottom_right = dots.iter().any(|p| p[0] > w && p[1] > h);
    assert!(near_bottom_right, "the canvas's bottom right");
}

/// #4188: every stop the framed sheet draws on the paper is drawn by the
/// plain one at the same place, and the stops past the paper keep its
/// pitch from the paper's origin.
#[test]
fn a_plain_sheets_grid_stops_on_the_paper_stay_where_the_paper_clip_puts_them() {
    let colors = borderless();
    let framed = grid_dots(&colors, SheetStyle::Framed);
    let plain = grid_dots(&colors, SheetStyle::Plain);
    assert!(!framed.is_empty(), "the framed sheet has its grid");
    let key = |p: &[f32; 2]| (p[0].to_bits(), p[1].to_bits());
    let drawn: std::collections::HashSet<_> = plain.iter().map(key).collect();
    let moved = framed.iter().filter(|p| !drawn.contains(&key(p))).count();
    assert_eq!(moved, 0, "framed stops the plain grid does not draw");

    let camera = grid_camera();
    let (w, h) = a4().paper_mm();
    let (w, h) = (w as f32, h as f32);
    let min_px = min_grid_pitch_px(1.0);
    let pitch_mm = visible_pitch_mm(GRID_SIZES_MM[1], 2.0, min_px, w, h).expect("a pitch");
    let pitch = pitch_mm * camera.scale;
    // A dot's corner is its stop, snapped to a pixel middle, half a pixel out.
    let on_pitch = |v: f32, origin: f32| {
        let steps = (v - origin) / pitch;
        (steps - steps.round()).abs() * pitch <= 1.01
    };
    let past: Vec<_> = plain.iter().filter(|p| off_paper(**p)).collect();
    assert!(!past.is_empty(), "the plain grid reaches past the paper");
    for p in past {
        assert!(
            on_pitch(p[0], camera.offset.x) && on_pitch(p[1], camera.offset.y),
            "{p:?} is off the paper's pitch of {pitch} px"
        );
    }
}

/// #4188: the plain grid's pitch is the framed one, picked for the paper in
/// view, not coarsened for the canvas around it. At 5.2 px per mm the
/// viewer's 1.27 mm grid (6.6 px) clears the minimum pitch on screen and
/// the cell cap over the A4 paper (about 39 500 cells), but not the cap
/// over the whole 1600 by 1200 canvas (about 44 900).
#[test]
fn a_plain_sheets_grid_on_the_paper_is_the_framed_grid_when_zoomed_in() {
    let camera = ViewCamera {
        scale: 5.2,
        offset: Point::new(28.3, 54.3),
    };
    let (w, h) = a4().paper_mm();
    let (tl, br) = (camera.to_screen(0.0, 0.0), camera.to_screen(w, h));
    // Two px inside the paper: the edge's glyph test differs between the
    // paper's clip and the canvas's.
    let inside = |at: &[f32; 2]| {
        (tl.x + 2.0..=br.x - 2.0).contains(&at[0]) && (tl.y + 2.0..=br.y - 2.0).contains(&at[1])
    };
    let colors = borderless();
    let grid = packed(crate::styles::ti(colors.grid));
    let on_paper = |style| {
        let mut dots: Vec<_> = backdrop_vertices_under(&colors, style, camera)
            .into_iter()
            .filter(|(at, color)| *color == grid && inside(at))
            .map(|(at, _)| (at[0].to_bits(), at[1].to_bits()))
            .collect();
        dots.sort_unstable();
        dots
    };
    let framed = on_paper(SheetStyle::Framed);
    let min_px = min_grid_pitch_px(1.0);
    let pitch = visible_pitch_mm(GRID_SIZES_MM[1], camera.scale, min_px, w as f32, h as f32);
    assert_eq!(pitch, Some(GRID_SIZES_MM[1]), "the grid is the pitch");
    assert!(!framed.is_empty(), "the framed sheet has its grid");
    let plain = on_paper(SheetStyle::Plain);
    assert_eq!(
        plain.len(),
        framed.len(),
        "plain dot corners on the paper against framed"
    );
    assert!(plain == framed, "the plain grid on the paper is framed");
}

/// #4188: a plain sheet paints no paper fill and no paper border; the
/// framed one paints both.
#[test]
fn a_plain_sheet_paints_no_paper_fill_or_border() {
    let mut colors = canvas_colors(ThemeId::GraphiteLight);
    colors.paper = signex_types::theme::Color::new(0x12, 0x34, 0x56, 0xFF);
    let paper = packed(crate::styles::ti(colors.paper));
    let grid = packed(crate::styles::ti(colors.grid));
    let [_, y0, x1, y1] = paper_px();
    // The paper's right edge lies 2 px or more from every grid stop.
    let on_right_edge = |(at, color): &([f32; 2], [f32; 4])| {
        *color == grid && (at[0] - x1).abs() < 1.0 && (y0 - 1.0..=y1 + 1.0).contains(&at[1])
    };

    let has_fill = |drawn: &[([f32; 2], [f32; 4])]| drawn.iter().any(|(_, c)| *c == paper);

    let framed = backdrop_vertices(&colors, SheetStyle::Framed);
    assert!(has_fill(&framed), "a framed paper fill");
    assert!(framed.iter().any(on_right_edge), "a framed paper border");

    let plain = backdrop_vertices(&colors, SheetStyle::Plain);
    assert!(!has_fill(&plain), "no paper fill");
    assert!(!plain.iter().any(on_right_edge), "no paper border");
}

/// #1940 holds for a framed viewer: no grid stop off its paper.
#[test]
fn a_framed_sheet_draws_no_grid_stop_outside_its_paper() {
    let dots = grid_dots(&borderless(), SheetStyle::Framed);
    assert!(!dots.is_empty(), "the framed sheet has its grid");
    let off: Vec<_> = dots.iter().filter(|p| off_paper(**p)).collect();
    assert!(off.is_empty(), "grid stops off the paper: {off:?}");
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

/// The review group is the editor canvas's group mark: its pad and rounded
/// corners at the text scale the view sets, its thin 4 / 3 dash and its
/// faint wash, drawn by the same code as on the canvas.
#[test]
fn a_review_group_highlight_is_the_editor_group_mark() {
    let sheet = SchematicSheet::default();
    let mut state = ViewerState::new();
    state.set_highlight_style(HighlightStyle::ReviewGroup);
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
    let unsized_pad = marks_of(&state)[0].rect.x;
    let scale = TextScale::from_base(16.0);
    state.set_text_scale(scale);
    let look = GroupLook::at(scale);
    let marks = marks_of(&state);
    let [mark] = marks.as_slice() else {
        panic!("one mark: {marks:?}");
    };
    assert!(mark.rect.x < unsized_pad, "the set scale reaches the box");
    // The box 10..60 by 10..40 mm at 4 px per mm is 40..240 by 40..160 px.
    assert_eq!(
        mark.rect,
        Rectangle::new(
            Point::new(40.0 - look.pad, 40.0 - look.pad),
            Size::new(200.0 + 2.0 * look.pad, 120.0 + 2.0 * look.pad)
        ),
        "the group's pad"
    );
    assert_eq!(mark.group_radius, Some(look.radius), "rounded corners");
    assert_eq!(mark.dash, GROUP_DASH_PX.as_slice());
    assert_eq!(mark.width, GROUP_LINE_PX);
    assert_eq!(mark.tint, Some(group_wash(ink())), "the group's faint wash");

    let drawn = {
        let mut frame = iced::widget::canvas::Frame::<MeshOnly>::new(&MeshOnly, BOX);
        paint_highlights(&mut frame, &marks);
        recorded(frame).0
    };
    let editor = {
        let mut frame = iced::widget::canvas::Frame::<MeshOnly>::new(&MeshOnly, BOX);
        draw_group(&mut frame, mark.rect, ink(), look.radius);
        recorded(frame).0
    };
    assert_eq!(drawn, editor, "drawn as the canvas draws a group");
    assert_ne!(drawn, highlights_drawn(HighlightStyle::AwaitingReview));
}

/// A part at (50, 50) mm with no library body, its designator ending 10 mm
/// above it and its value starting 10 mm below.
fn part_sheet(id: Uuid) -> SchematicSheet {
    let field = |y: f64, justify_v: VAlign| TextProp {
        position: SchPoint::new(50.0, y),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        justify_h: HAlign::Left,
        justify_v,
        hidden: false,
    };
    SchematicSheet {
        symbols: vec![Symbol {
            uuid: id,
            reference: "R1".into(),
            value: "10k".into(),
            position: SchPoint::new(50.0, 50.0),
            ref_text: Some(field(40.0, VAlign::Bottom)),
            val_text: Some(field(60.0, VAlign::Top)),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The review group frames a part with its designator and value, as the
/// editor's group mark does; the other styles frame the body alone.
#[test]
fn a_review_group_frames_a_part_with_its_designator_and_value() {
    let id = Uuid::from_u128(31);
    let sheet = part_sheet(id);
    let own = highlight_boxes(ViewedDocument::Schematic(&sheet), &[id]);
    let [body] = own.as_slice() else {
        panic!("the part has a box: {own:?}");
    };
    assert!(body[1] > 41.0 && body[3] < 59.0, "the body alone: {body:?}");
    let mut state = ViewerState::new();
    state.highlight([id]);
    let framed = |state: &ViewerState| {
        DocumentViewer {
            document: ViewedDocument::Schematic(&sheet),
            state,
            colors: canvas_colors(ThemeId::GraphiteLight),
            wheel_mode: WheelMode::Zoom,
            revision: 0,
        }
        .mark_boxes(own.clone())
    };
    assert_eq!(framed(&state), own, "the default frames the body");
    state.set_highlight_style(HighlightStyle::AwaitingReview);
    assert_eq!(framed(&state), own, "the dashed review frames the body");

    state.set_highlight_style(HighlightStyle::ReviewGroup);
    let grouped = framed(&state);
    let [group] = grouped.as_slice() else {
        panic!("one group box: {grouped:?}");
    };
    assert!(group[1] < 41.0, "the designator above is inside: {group:?}");
    assert!(group[3] > 59.0, "the value below is inside: {group:?}");
    assert!(group[0] <= body[0] && group[2] >= body[2], "{group:?}");
}

/// An extension sets the highlights' ink; unset, they keep the selection
/// colour. A new ink redraws.
#[test]
fn a_set_highlight_ink_draws_the_highlights_and_redraws() {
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
    assert_eq!(state.highlight_ink(), None, "unset by default");
    state.set_highlight_style(HighlightStyle::ReviewGroup);
    let (before, key_before) = viewer(&state);
    assert_eq!(before[0].ink, ink(), "the selection colour");

    let set = Color::from_rgb(0.2, 0.4, 0.9);
    state.set_highlight_ink(Some(set));
    assert_eq!(state.highlight_ink(), Some(set));
    let (after, key_after) = viewer(&state);
    assert_eq!(after[0].ink, set, "the line in the set ink");
    assert_eq!(after[0].tint, Some(group_wash(set)), "the wash too");
    assert_ne!(key_after, key_before, "a new ink redraws");

    state.set_highlight_ink(None);
    let (back, key_back) = viewer(&state);
    assert_eq!(back[0].ink, ink(), "the selection colour again");
    assert_eq!(key_back, key_before);
}

/// The marks and drawing key a viewer in theme `id`'s canvas colours draws
/// `state`'s highlights with.
fn tone_marks(
    sheet: &SchematicSheet,
    state: &ViewerState,
    id: ThemeId,
) -> (Vec<HighlightMark>, super::program::DrawnAt) {
    let viewer = DocumentViewer {
        document: ViewedDocument::Schematic(sheet),
        state,
        colors: canvas_colors(id),
        wheel_mode: WheelMode::Zoom,
        revision: 0,
    };
    (
        viewer.marks(camera(), &[[10.0, 10.0, 60.0, 40.0]]),
        viewer.drawn_at(BOX),
    )
}

fn success_ink(id: ThemeId) -> Color {
    crate::render_config::to_iced(&signex_types::theme::theme_tokens(id).success)
}

/// #4171: a success tone with no ink draws the highlights in the theme's
/// success colour from the first frame, in both themes, and a theme change
/// (the canvas colours the next view passes) recolours them with no new
/// call. A new tone redraws; clearing it is the selection colour again.
#[test]
fn a_success_highlight_tone_takes_the_themes_success_colour() {
    use crate::extension::points::MarkTone;
    let sheet = SchematicSheet::default();
    let light = success_ink(ThemeId::GraphiteLight);
    let dark = success_ink(ThemeId::GraphiteDark);
    assert_ne!(light, dark, "the themes' success colours differ");
    for style in [HighlightStyle::Selected, HighlightStyle::ReviewGroup] {
        let mut state = ViewerState::new();
        state.set_highlight_style(style);
        assert_eq!(state.highlight_tone(), None, "unset by default");
        let (_, key_before) = tone_marks(&sheet, &state, ThemeId::GraphiteLight);
        state.set_highlight_tone(Some(MarkTone::Success));
        assert_eq!(state.highlight_tone(), Some(MarkTone::Success));
        assert_eq!(state.highlight_ink(), None, "no ink is set");

        let (marks, key_light) = tone_marks(&sheet, &state, ThemeId::GraphiteLight);
        assert_eq!(marks[0].ink, light, "{style:?}: light success");
        assert_ne!(key_light, key_before, "{style:?}: a new tone redraws");
        let (marks, key_dark) = tone_marks(&sheet, &state, ThemeId::GraphiteDark);
        assert_eq!(marks[0].ink, dark, "{style:?}: dark success, no new call");
        assert_ne!(key_dark, key_light, "{style:?}: a theme change redraws");
        let (marks, _) = tone_marks(&sheet, &state, ThemeId::GraphiteLight);
        assert_eq!(marks[0].ink, light, "{style:?}: back to light");

        state.set_highlight_tone(None);
        let (marks, key_back) = tone_marks(&sheet, &state, ThemeId::GraphiteLight);
        assert_eq!(marks[0].ink, ink(), "{style:?}: the selection colour");
        assert_eq!(key_back, key_before, "{style:?}");
    }
}

/// #4171: an ink the extension set wins over a tone, in both themes; the
/// tone shows again when the ink is cleared.
#[test]
fn a_set_highlight_ink_wins_over_the_tone() {
    use crate::extension::points::MarkTone;
    let sheet = SchematicSheet::default();
    let set = Color::from_rgb(0.2, 0.4, 0.9);
    let mut state = ViewerState::new();
    state.set_highlight_tone(Some(MarkTone::Success));
    state.set_highlight_ink(Some(set));
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (marks, _) = tone_marks(&sheet, &state, id);
        assert_eq!(marks[0].ink, set, "{id:?}: the ink wins");
    }
    state.set_highlight_ink(None);
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (marks, _) = tone_marks(&sheet, &state, id);
        assert_eq!(marks[0].ink, success_ink(id), "{id:?}: the tone again");
    }
}

/// #4171: the tone's theme is decided by the canvas paper's
/// relative luminance, not by the Graphite Dark paper alone: the Graphite
/// Light paper takes the light tone, the Graphite Dark paper the dark one,
/// and a dark paper of no Graphite theme the dark one too. A light custom
/// paper stays light.
#[test]
fn the_highlight_tone_theme_follows_the_papers_luminance() {
    use crate::extension::points::MarkTone;
    use signex_types::theme::Color as ThemeColor;
    let sheet = SchematicSheet::default();
    let mut state = ViewerState::new();
    state.set_highlight_tone(Some(MarkTone::Success));
    let ink_on = |colors: CanvasColors| {
        let viewer = DocumentViewer {
            document: ViewedDocument::Schematic(&sheet),
            state: &state,
            colors,
            wheel_mode: WheelMode::Zoom,
            revision: 0,
        };
        viewer.marks(camera(), &[[10.0, 10.0, 60.0, 40.0]])[0].ink
    };
    let (light, dark) = (
        success_ink(ThemeId::GraphiteLight),
        success_ink(ThemeId::GraphiteDark),
    );
    assert_ne!(light, dark, "the themes' success colours differ");
    assert_eq!(
        ink_on(canvas_colors(ThemeId::GraphiteLight)),
        light,
        "the Graphite Light paper"
    );
    assert_eq!(
        ink_on(canvas_colors(ThemeId::GraphiteDark)),
        dark,
        "the Graphite Dark paper"
    );
    let custom_dark = CanvasColors {
        paper: ThemeColor::new(0x22, 0x1A, 0x30, 0xFF),
        ..canvas_colors(ThemeId::GraphiteLight)
    };
    assert_ne!(
        custom_dark.paper,
        canvas_colors(ThemeId::GraphiteDark).paper,
        "not the Graphite Dark paper"
    );
    assert_eq!(ink_on(custom_dark), dark, "a custom dark paper");
    let custom_light = CanvasColors {
        paper: ThemeColor::new(0xF0, 0xEC, 0xE0, 0xFF),
        ..canvas_colors(ThemeId::GraphiteDark)
    };
    assert_eq!(ink_on(custom_light), light, "a custom light paper");
}
