//! Extension canvas overlays as the sheet, the board and the document viewer
//! draw them: free geometry in document mm, placed in screen px with the
//! canvas's own camera every frame, in the Graphite status inks. The twin of
//! `crate::canvas_marks`, which it shares its inks, dash and tint with.
//! Pure but for [`draw`]; nothing here reaches a document. Rules:
//! `docs/EXTENSION_API.md`, "Canvas overlays".

use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::{Color, Point, Rectangle, Size};
use signex_i18n::I18n;
use signex_types::theme::ThemeTokens;
use uuid::Uuid;

use crate::canvas_marks::{
    DASH_PX, MarkInk, OUTLINE_PX, PAD_PX, TINT_ALPHA, WorldBox, label, text_box,
};
use crate::extension::points::{CanvasOverlay, OverlayPoint, OverlayShape, OverlayStroke};

/// The pointer's arrow: its height and its width, px.
const POINTER_HEIGHT_PX: f32 = 14.0;
const POINTER_WIDTH_PX: f32 = 10.0;
/// Where a pointer's label sits from its tip, px.
const LABEL_OFFSET_PX: f32 = 12.0;

/// An overlay ready for a canvas: its text rendered in the window's
/// language.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OverlayInput {
    pub overlay: CanvasOverlay,
    pub label: Option<String>,
}

/// The overlays one canvas draws this frame and the inks it draws them in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OverlayLayer {
    pub inputs: Vec<OverlayInput>,
    pub ink: MarkInk,
}

impl OverlayLayer {
    /// The overlays `overlays` hold, in `i18n`'s language and `tokens`'
    /// inks; `None` when there are none, so a canvas with no overlay draws
    /// no layer.
    pub(crate) fn of<'a>(
        overlays: impl IntoIterator<Item = &'a CanvasOverlay>,
        i18n: &I18n,
        tokens: &ThemeTokens,
    ) -> Option<Self> {
        let inputs = inputs(overlays, i18n);
        (!inputs.is_empty()).then(|| Self {
            inputs,
            ink: MarkInk::from_tokens(tokens),
        })
    }
}

/// `overlays` with their texts rendered in `i18n`'s language.
pub(crate) fn inputs<'a>(
    overlays: impl IntoIterator<Item = &'a CanvasOverlay>,
    i18n: &I18n,
) -> Vec<OverlayInput> {
    overlays
        .into_iter()
        .map(|overlay| OverlayInput {
            label: match &overlay.shape {
                OverlayShape::Pointer {
                    label: Some(text), ..
                } => Some(text.render(i18n)),
                _ => None,
            },
            overlay: overlay.clone(),
        })
        .collect()
}

/// The geometry of an overlay on the screen.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ScreenShape {
    Pointer {
        tip: Point,
        label: Option<String>,
    },
    Polyline {
        points: Vec<Point>,
        width_px: f32,
    },
    Polygon {
        points: Vec<Point>,
    },
    /// A box, also what an object's ghost is.
    Rect {
        rect: Rectangle,
    },
}

/// An overlay placed on the screen.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ScreenOverlay {
    pub shape: ScreenShape,
    pub dashed: bool,
    /// The tone's strong ink: the line, a pointer's fill.
    pub strong: Color,
    /// The tone's soft ink: a polygon's wash.
    pub soft: Color,
    /// The text ink on the strong fill.
    pub text: Color,
}

/// Place `inputs`: an object ghost by `object_box` (`None`: the document
/// does not hold the object, and nothing is drawn), every point through
/// `to_screen`, the canvas's camera now. A shape with a coordinate that is
/// not a number, a line of fewer than two points and an outline of fewer
/// than three are not drawn.
pub(crate) fn place(
    inputs: &[OverlayInput],
    object_box: impl Fn(Uuid) -> Option<WorldBox>,
    to_screen: impl Fn(f64, f64) -> Point,
    ink: &MarkInk,
) -> Vec<ScreenOverlay> {
    let at = |p: &OverlayPoint| to_screen(p.x_mm, p.y_mm);
    inputs
        .iter()
        .filter_map(|input| {
            let (strong, soft) = ink.of(input.overlay.tone);
            let shape = match &input.overlay.shape {
                OverlayShape::Pointer { at: tip, .. } if is_finite(tip) => ScreenShape::Pointer {
                    tip: at(tip),
                    label: input.label.clone(),
                },
                OverlayShape::Polyline { points, width_mm }
                    if points.len() >= 2
                        && points.iter().all(is_finite)
                        && width_mm.is_finite() =>
                {
                    let origin = to_screen(0.0, 0.0);
                    let unit = to_screen(*width_mm, 0.0);
                    let width_px = (unit.x - origin.x).hypot(unit.y - origin.y);
                    ScreenShape::Polyline {
                        points: points.iter().map(at).collect(),
                        width_px: width_px.max(OUTLINE_PX),
                    }
                }
                OverlayShape::Polygon { points }
                    if points.len() >= 3 && points.iter().all(is_finite) =>
                {
                    ScreenShape::Polygon {
                        points: points.iter().map(at).collect(),
                    }
                }
                OverlayShape::Rect { min, max } if is_finite(min) && is_finite(max) => {
                    ScreenShape::Rect {
                        rect: screen_box([min.x_mm, min.y_mm, max.x_mm, max.y_mm], &to_screen),
                    }
                }
                OverlayShape::ObjectGhost { object, offset_mm } if is_finite(offset_mm) => {
                    let [x0, y0, x1, y1] = object_box(*object)?;
                    let (dx, dy) = (offset_mm.x_mm, offset_mm.y_mm);
                    ScreenShape::Rect {
                        rect: screen_box([x0 + dx, y0 + dy, x1 + dx, y1 + dy], &to_screen),
                    }
                }
                _ => return None,
            };
            Some(ScreenOverlay {
                shape,
                dashed: input.overlay.stroke == OverlayStroke::Dashed,
                strong,
                soft,
                text: ink.on_strong(),
            })
        })
        .collect()
}

fn is_finite(point: &OverlayPoint) -> bool {
    point.x_mm.is_finite() && point.y_mm.is_finite()
}

/// The screen box around `world`, unpadded: all four corners go through
/// `to_screen`, since a turned board view turns the box.
fn screen_box(world: WorldBox, to_screen: &impl Fn(f64, f64) -> Point) -> Rectangle {
    let [x0, y0, x1, y1] = world;
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| to_screen(x, y));
    let min_x = corners.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    let min_y = corners.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let max_x = corners
        .iter()
        .map(|p| p.x)
        .fold(f32::NEG_INFINITY, f32::max);
    let max_y = corners
        .iter()
        .map(|p| p.y)
        .fold(f32::NEG_INFINITY, f32::max);
    Rectangle::new(
        Point::new(min_x, min_y),
        Size::new(max_x - min_x, max_y - min_y),
    )
}

/// The line of an overlay: dashed with the canvas marks' dash, or solid.
pub(crate) fn stroke(ink: Color, width_px: f32, dashed: bool) -> Stroke<'static> {
    let line = Stroke::default().with_color(ink).with_width(width_px);
    if dashed {
        Stroke {
            line_dash: canvas::LineDash {
                segments: &DASH_PX,
                offset: 0,
            },
            ..line
        }
    } else {
        line
    }
}

/// A line through `points`, closed or not.
fn through(points: &[Point], closed: bool) -> Path {
    Path::new(|builder| {
        if let Some((first, rest)) = points.split_first() {
            builder.move_to(*first);
            for point in rest {
                builder.line_to(*point);
            }
            if closed {
                builder.close();
            }
        }
    })
}

/// Draw `overlays` in order.
pub(crate) fn draw(frame: &mut Frame, overlays: &[ScreenOverlay]) {
    let font = crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT);
    for overlay in overlays {
        let line = |width_px: f32| stroke(overlay.strong, width_px, overlay.dashed);
        match &overlay.shape {
            ScreenShape::Polyline { points, width_px } => {
                frame.stroke(&through(points, false), line(*width_px));
            }
            ScreenShape::Polygon { points } => {
                let outline = through(points, true);
                let wash = Color {
                    a: TINT_ALPHA,
                    ..overlay.soft
                };
                frame.fill(&outline, wash);
                frame.stroke(&outline, line(OUTLINE_PX));
            }
            ScreenShape::Rect { rect } => {
                let path = Path::rectangle(rect.position(), rect.size());
                frame.stroke(&path, line(OUTLINE_PX));
            }
            ScreenShape::Pointer { tip, label: text } => {
                let arrow = through(
                    &[
                        *tip,
                        Point::new(tip.x, tip.y + POINTER_HEIGHT_PX),
                        Point::new(tip.x + POINTER_WIDTH_PX, tip.y + POINTER_HEIGHT_PX * 0.7),
                    ],
                    true,
                );
                if overlay.dashed {
                    frame.stroke(&arrow, line(OUTLINE_PX));
                } else {
                    frame.fill(&arrow, overlay.strong);
                }
                if let Some(text) = text {
                    let size = text_box(text);
                    let top_left =
                        Point::new(tip.x + LABEL_OFFSET_PX, tip.y + LABEL_OFFSET_PX + PAD_PX);
                    let pill = Path::rounded_rectangle(top_left, size, (size.height / 2.0).into());
                    frame.fill(&pill, overlay.strong);
                    frame.fill_text(label(text, top_left, overlay.text, font));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "canvas_overlays_tests.rs"]
mod tests;
