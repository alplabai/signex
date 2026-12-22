//! The sheet's backdrop, paper and grid: one drawing shared by the schematic
//! editor and the Components panel's Symbol preview, so the grid-over-paper
//! order (#1993) holds in both.

use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Size};
use signex_output::template::{FontStyle, FramePrimitive, FrameTextAnchor};

use super::{Camera, grid};
use crate::render_config::GridStyle;

/// How the paper and its grid look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PaperLook {
    pub backdrop: Color,
    pub paper: Color,
    /// Paper border and grid colour.
    pub grid: Color,
    pub grid_visible: bool,
    /// Visible grid pitch, mm.
    pub grid_mm: f32,
    pub grid_style: GridStyle,
    pub device_px_per_logical_px: f32,
    /// Stroke the paper's border. Off when the paper is the backdrop.
    pub border: bool,
    /// Draw grid dots 1 px wide whatever the zoom.
    pub fine_dots: bool,
}

/// The inks of the sheet frame: its lines and its text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FrameInk {
    pub line: Color,
    pub text: Color,
}

/// A sheet-frame line of `width_mm` between screen points: the stroke law,
/// then the hairline snap, both on the window's device-pixel grid (#1887).
pub(crate) fn sheet_frame_line(
    from: Point,
    to: Point,
    width_mm: f64,
    scale: f32,
    device_px_per_logical_px: f32,
) -> (Point, Point, f32) {
    let width =
        signex_types::schematic::stroke_px(width_mm as f32, scale, device_px_per_logical_px);
    crate::scene_line_snap::snap_hairline(from, to, width, device_px_per_logical_px)
}

/// Paint the lowered sheet frame (#1079): the same primitives the PDF draws,
/// mapped from sheet mm to screen pixels. Shapes first, text last: a Frame
/// draws in call order, so a zone letter or title-block string must follow
/// every border line.
pub(crate) fn paint_sheet_frame<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    camera: &Camera,
    bounds: Rectangle,
    primitives: &[FramePrimitive],
    ink: FrameInk,
    device_px_per_logical_px: f32,
) {
    let at = |x: f64, y: f64| camera.world_to_screen(Point::new(x as f32, y as f32), bounds);
    let line = |frame: &mut canvas::Frame<R>, from: (f64, f64), to: (f64, f64), width_mm: f64| {
        let (p0, p1, width) = sheet_frame_line(
            at(from.0, from.1),
            at(to.0, to.1),
            width_mm,
            camera.scale,
            device_px_per_logical_px,
        );
        frame.stroke(
            &canvas::Path::line(p0, p1),
            canvas::Stroke::default()
                .with_color(ink.line)
                .with_width(width)
                .with_line_cap(canvas::LineCap::Square),
        );
    };
    for text_pass in [false, true] {
        for primitive in primitives {
            if matches!(primitive, FramePrimitive::Text { .. }) != text_pass {
                continue;
            }
            match primitive {
                FramePrimitive::Line { from, to, width_mm } => line(frame, *from, *to, *width_mm),
                FramePrimitive::Rect {
                    x,
                    y,
                    w,
                    h,
                    width_mm,
                } => {
                    let (x0, y0, x1, y1) = (*x, *y, x + w, y + h);
                    for (from, to) in [
                        ((x0, y0), (x1, y0)),
                        ((x1, y0), (x1, y1)),
                        ((x1, y1), (x0, y1)),
                        ((x0, y1), (x0, y0)),
                    ] {
                        line(frame, from, to, *width_mm);
                    }
                }
                FramePrimitive::Text {
                    x,
                    y,
                    size_mm,
                    style,
                    anchor,
                    text,
                } => {
                    let size_px = *size_mm as f32 * camera.scale;
                    // Too small to read: skip rather than draw a smear.
                    if size_px < 3.0 {
                        continue;
                    }
                    let (align_x, align_y) = match anchor {
                        FrameTextAnchor::TopLeft => (
                            iced::alignment::Horizontal::Left,
                            iced::alignment::Vertical::Top,
                        ),
                        FrameTextAnchor::Center => (
                            iced::alignment::Horizontal::Center,
                            iced::alignment::Vertical::Center,
                        ),
                    };
                    let weight = match style {
                        FontStyle::Bold | FontStyle::BoldItalic => iced::font::Weight::Bold,
                        FontStyle::Normal | FontStyle::Italic => iced::font::Weight::Normal,
                    };
                    frame.fill_text(canvas::Text {
                        content: text.clone(),
                        position: at(*x, *y),
                        color: ink.text,
                        size: iced::Pixels(size_px),
                        font: iced::Font {
                            weight,
                            ..crate::render_config::IOSEVKA
                        },
                        align_x: align_x.into(),
                        align_y,
                        ..canvas::Text::default()
                    });
                }
            }
        }
    }
}

/// Paint, in order: backdrop, paper, paper border, grid. The grid comes after
/// the paper fill or the opaque paper would cover it.
pub(crate) fn paint_paper_and_grid<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    camera: &Camera,
    bounds: Rectangle,
    paper_mm: (f32, f32),
    look: &PaperLook,
) {
    frame.fill_rectangle(Point::ORIGIN, bounds.size(), look.backdrop);

    let paper_tl = camera.world_to_screen(Point::new(0.0, 0.0), bounds);
    let paper_br = camera.world_to_screen(Point::new(paper_mm.0, paper_mm.1), bounds);
    let paper_w = paper_br.x - paper_tl.x;
    let paper_h = paper_br.y - paper_tl.y;
    if paper_w > 0.0 && paper_h > 0.0 {
        frame.fill_rectangle(paper_tl, Size::new(paper_w, paper_h), look.paper);
        if look.border {
            let border = canvas::Path::rectangle(paper_tl, Size::new(paper_w, paper_h));
            frame.stroke(
                &border,
                canvas::Stroke::default()
                    .with_color(look.grid)
                    .with_width(1.0),
            );
        }
    }

    if look.grid_visible {
        let _probe = crate::frame_probe::span("canvas.background.grid");
        grid::draw_grid(
            frame,
            camera,
            look.grid_mm,
            bounds,
            look.grid,
            paper_mm.0,
            paper_mm.1,
            look.grid_style,
            look.device_px_per_logical_px,
            look.fine_dots,
        );
    }
}

/// Paint the backdrop and the grid over the whole canvas, with no paper
/// fill and no border (#4188): a plain document viewer's sheet. The grid
/// keeps the paper's origin and the pitch `paper_mm` gets in
/// [`paint_paper_and_grid`], so its stops on the paper are where that draws
/// them.
pub(crate) fn paint_grid_over_canvas<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    camera: &Camera,
    bounds: Rectangle,
    paper_mm: (f32, f32),
    look: &PaperLook,
) {
    frame.fill_rectangle(Point::ORIGIN, bounds.size(), look.backdrop);
    if look.grid_visible {
        grid::draw_grid_over_canvas(
            frame,
            camera,
            look.grid_mm,
            bounds,
            look.grid,
            paper_mm.0,
            paper_mm.1,
            look.grid_style,
            look.device_px_per_logical_px,
            look.fine_dots,
        );
    }
}
