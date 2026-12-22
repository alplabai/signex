//! How a viewer draws: its highlights and its sheet. Both are opt-in; the
//! defaults are the plain outline and the framed sheet.

use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;
use iced::widget::canvas::{self, LineDash, Path, Stroke};
use iced::{Color, Point, Rectangle, Size};

use super::program::{HIGHLIGHT_PAD, ViewCamera};
#[cfg(test)]
use crate::canvas_marks::TINT_ALPHA;
use crate::canvas_marks::{DASH_PX, GROUP_LINE_PX};
use crate::render_config::GridStyle;

/// The solid highlight outline's width, px.
const HIGHLIGHT_STROKE: f32 = 2.0;
/// The review highlight's dashed line, px: a group mark's (#4150).
const REVIEW_STROKE: f32 = GROUP_LINE_PX;

/// How the highlighted objects are drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HighlightStyle {
    /// A solid outline in the selection colour.
    #[default]
    Selected,
    /// A dashed 1 px outline over a tint of its colour: an object waiting
    /// for review. The tint's alpha is `ViewerState::set_highlight_tint_alpha`'s.
    AwaitingReview,
}

/// How a viewed sheet is drawn. A board has no sheet and ignores it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SheetStyle {
    /// The sheet frame with its column ruler and title block, over the grid.
    #[default]
    Framed,
    /// No frame, ruler or title block, and a dotted grid.
    Plain,
}

impl SheetStyle {
    /// Whether the frame, its ruler and title block are drawn.
    pub(super) fn shows_frame(self) -> bool {
        matches!(self, Self::Framed)
    }

    /// The grid drawn under the objects.
    pub(super) fn grid_style(self) -> GridStyle {
        match self {
            Self::Framed => GridStyle::default(),
            Self::Plain => GridStyle::Dots,
        }
    }
}

/// One highlight on screen: its box, the outline ink, width and dash (empty
/// for a solid line) and the tint filling it, if any.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct HighlightMark {
    pub(super) rect: Rectangle,
    pub(super) ink: Color,
    pub(super) width: f32,
    pub(super) dash: &'static [f32],
    pub(super) tint: Option<Color>,
}

/// The marks of `boxes` (mm) under `camera`, outlined in `ink`, a review
/// tint at the default alpha.
#[cfg(test)]
pub(super) fn highlight_marks(
    boxes: &[[f64; 4]],
    camera: ViewCamera,
    style: HighlightStyle,
    ink: Color,
) -> Vec<HighlightMark> {
    highlight_marks_tinted(boxes, camera, style, ink, TINT_ALPHA)
}

/// The marks of `boxes` (mm) under `camera`, outlined in `ink`; a review
/// highlight's tint is `ink` at `tint_alpha`.
pub(super) fn highlight_marks_tinted(
    boxes: &[[f64; 4]],
    camera: ViewCamera,
    style: HighlightStyle,
    ink: Color,
    tint_alpha: f32,
) -> Vec<HighlightMark> {
    let (dash, width): (&'static [f32], f32) = match style {
        HighlightStyle::Selected => (&[], HIGHLIGHT_STROKE),
        HighlightStyle::AwaitingReview => (&DASH_PX, REVIEW_STROKE),
    };
    let tint = match style {
        HighlightStyle::Selected => None,
        HighlightStyle::AwaitingReview => Some(Color {
            a: tint_alpha,
            ..ink
        }),
    };
    boxes
        .iter()
        .map(|b| {
            let min = camera.to_screen(b[0], b[1]);
            let max = camera.to_screen(b[2], b[3]);
            HighlightMark {
                rect: Rectangle::new(
                    Point::new(min.x - HIGHLIGHT_PAD, min.y - HIGHLIGHT_PAD),
                    Size::new(
                        max.x - min.x + 2.0 * HIGHLIGHT_PAD,
                        max.y - min.y + 2.0 * HIGHLIGHT_PAD,
                    ),
                ),
                ink,
                width,
                dash,
                tint,
            }
        })
        .collect()
}

/// Draw `marks`: each tint first, then its outline over it.
pub(super) fn paint_highlights<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    marks: &[HighlightMark],
) {
    for mark in marks {
        let path = Path::rectangle(mark.rect.position(), mark.rect.size());
        if let Some(tint) = mark.tint {
            frame.fill(&path, tint);
        }
        let stroke = Stroke {
            line_dash: LineDash {
                segments: mark.dash,
                offset: 0,
            },
            ..Stroke::default()
                .with_width(mark.width)
                .with_color(mark.ink)
        };
        frame.stroke(&path, stroke);
    }
}
