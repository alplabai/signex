//! How a viewer draws: its highlights and its sheet. Both are opt-in; the
//! defaults are the plain outline and the framed sheet.

use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;
use iced::widget::canvas::{self, LineDash, Path, Stroke};
use iced::{Color, Point, Rectangle, Size};

use super::program::{HIGHLIGHT_PAD, ViewCamera};
use crate::canvas_marks::{DASH_PX, TINT_ALPHA};
use crate::render_config::GridStyle;

/// The highlight outline's width, px.
const HIGHLIGHT_STROKE: f32 = 2.0;

/// How the highlighted objects are drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HighlightStyle {
    /// A solid outline in the selection colour.
    #[default]
    Selected,
    /// A dashed outline over a light tint of its colour: an object waiting
    /// for review.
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

/// One highlight on screen: its box, the outline ink and dash (empty for a
/// solid line) and the tint filling it, if any.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct HighlightMark {
    pub(super) rect: Rectangle,
    pub(super) ink: Color,
    pub(super) dash: &'static [f32],
    pub(super) tint: Option<Color>,
}

/// The marks of `boxes` (mm) under `camera`, outlined in `ink`.
pub(super) fn highlight_marks(
    boxes: &[[f64; 4]],
    camera: ViewCamera,
    style: HighlightStyle,
    ink: Color,
) -> Vec<HighlightMark> {
    let dash: &'static [f32] = match style {
        HighlightStyle::Selected => &[],
        HighlightStyle::AwaitingReview => &DASH_PX,
    };
    let tint = match style {
        HighlightStyle::Selected => None,
        HighlightStyle::AwaitingReview => Some(Color {
            a: TINT_ALPHA,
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
                .with_width(HIGHLIGHT_STROKE)
                .with_color(mark.ink)
        };
        frame.stroke(&path, stroke);
    }
}
