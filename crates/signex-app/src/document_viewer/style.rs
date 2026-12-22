//! How a viewer draws: its highlights and its sheet. Both are opt-in; the
//! defaults are the plain outline and the framed sheet.

use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;
use iced::widget::canvas::{self, LineDash, Path, Stroke};
use iced::{Color, Point, Rectangle, Size};

use super::program::{HIGHLIGHT_PAD, ViewCamera};
#[cfg(test)]
use crate::canvas_marks::TINT_ALPHA;
use crate::canvas_marks::{
    DASH_PX, GROUP_DASH_PX, GROUP_LINE_PX, GroupBox, GroupLook, fill_group_washes, group_wash,
    stroke_group_lines,
};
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
    /// The editor canvas's group mark: a faint wash inside a thin dashed
    /// box with rounded corners, standing well clear of the object and, on
    /// a part, taking in its shown designator, value and parameter texts.
    /// On a sheet or a board the wash lies under the drawing and the line
    /// over it; on a library footprint the wash lies over it too. Groups
    /// whose boxes meet are one area (#4189).
    ReviewGroup,
}

impl HighlightStyle {
    /// Whether a highlight frames its object with the texts that belong to
    /// it (a part's designator, value and parameters).
    pub(super) fn frames_texts(self) -> bool {
        matches!(self, Self::ReviewGroup)
    }
}

/// How a viewed sheet is drawn. A board has no sheet and ignores it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SheetStyle {
    /// The sheet frame with its column ruler and title block, over the grid.
    #[default]
    Framed,
    /// No frame, ruler or title block, no paper fill or border, and a
    /// dotted grid over the whole viewer, aligned to the paper (#4188).
    Plain,
}

impl SheetStyle {
    /// Whether the frame, its ruler and title block are drawn.
    pub(super) fn shows_frame(self) -> bool {
        matches!(self, Self::Framed)
    }

    /// Whether the paper is filled and bordered and the grid kept on it;
    /// otherwise the grid covers the whole viewer (#4188).
    pub(super) fn shows_paper(self) -> bool {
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
/// for a solid line), the tint filling it, if any, and its corner radius
/// when it is drawn as the editor's group mark (square otherwise).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct HighlightMark {
    pub(super) rect: Rectangle,
    pub(super) ink: Color,
    pub(super) width: f32,
    pub(super) dash: &'static [f32],
    pub(super) tint: Option<Color>,
    pub(super) group_radius: Option<f32>,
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
    let group = GroupLook::sized(None);
    highlight_marks_tinted(boxes, camera, style, ink, TINT_ALPHA, group)
}

/// The marks of `boxes` (mm) under `camera`, outlined in `ink`; a review
/// highlight's tint is `ink` at `tint_alpha`. A review group is the
/// editor's group mark in the look `group`, whatever `tint_alpha`.
pub(super) fn highlight_marks_tinted(
    boxes: &[[f64; 4]],
    camera: ViewCamera,
    style: HighlightStyle,
    ink: Color,
    tint_alpha: f32,
    group: GroupLook,
) -> Vec<HighlightMark> {
    let (dash, width): (&'static [f32], f32) = match style {
        HighlightStyle::Selected => (&[], HIGHLIGHT_STROKE),
        HighlightStyle::AwaitingReview => (&DASH_PX, REVIEW_STROKE),
        HighlightStyle::ReviewGroup => (&GROUP_DASH_PX, GROUP_LINE_PX),
    };
    let tint = match style {
        HighlightStyle::Selected => None,
        HighlightStyle::AwaitingReview => Some(Color {
            a: tint_alpha,
            ..ink
        }),
        HighlightStyle::ReviewGroup => Some(group_wash(ink)),
    };
    let (pad, group_radius) = match style {
        HighlightStyle::Selected | HighlightStyle::AwaitingReview => (HIGHLIGHT_PAD, None),
        HighlightStyle::ReviewGroup => (group.pad, Some(group.radius)),
    };
    boxes
        .iter()
        .map(|b| {
            let min = camera.to_screen(b[0], b[1]);
            let max = camera.to_screen(b[2], b[3]);
            HighlightMark {
                rect: Rectangle::new(
                    Point::new(min.x - pad, min.y - pad),
                    Size::new(max.x - min.x + 2.0 * pad, max.y - min.y + 2.0 * pad),
                ),
                ink,
                width,
                dash,
                tint,
                group_radius,
            }
        })
        .collect()
}

/// Draw `marks` whole: [`paint_highlight_washes`], then
/// [`paint_highlight_lines`]. The viewer draws its document between them.
#[cfg(test)]
pub(super) fn paint_highlights<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    marks: &[HighlightMark],
) {
    paint_highlight_washes(frame, marks);
    paint_highlight_lines(frame, marks);
}

/// The group marks' boxes among `marks`.
fn group_boxes(marks: &[HighlightMark]) -> Vec<GroupBox> {
    marks
        .iter()
        .filter_map(|mark| {
            let radius = mark.group_radius?;
            let (rect, ink) = (mark.rect, mark.ink);
            Some(GroupBox { rect, ink, radius })
        })
        .collect()
}

/// The washes of the group marks among `marks`, one area per ink as the
/// editor canvas washes its groups: painted under the document (#4189).
pub(super) fn paint_highlight_washes<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    marks: &[HighlightMark],
) {
    fill_group_washes(frame, &group_boxes(marks));
}

/// Draw `marks` over the document but for the group washes: each tint
/// first, then its outline over it; the group marks' dashed lines, one per
/// area they cover together, as the editor canvas draws them.
pub(super) fn paint_highlight_lines<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    marks: &[HighlightMark],
) {
    stroke_group_lines(frame, &group_boxes(marks));
    for mark in marks {
        if mark.group_radius.is_some() {
            continue;
        }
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
