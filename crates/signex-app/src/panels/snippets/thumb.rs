//! A snippet card's thumbnail: the snippet's real symbol outlines, pins and
//! wires, lowered by the project tile's `snapshot::sheet` and drawn in the
//! schematic canvas inks of the theme, fitted into the 52 × 36 px frame.
//! The New Project template cards draw a template's summary thumbnail (wires
//! and part boxes) through [`thumbnail_canvas`].

use std::sync::Arc;

use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke};
use iced::{Color, Element, Point, Rectangle, Renderer, Size, Theme, Widget as _, mouse};
use signex_types::reuse::summary::SnippetThumbnail;
use signex_types::theme::ThemeTokens;

use super::TS;
use crate::app::snippets_panel::SnippetCard;
use crate::project_thumbnail::{self as art, Inks, Thumbnail};
use crate::styles::ti;

/// The drawing area inside the thumbnail frame (52 × 36 px at 12 px body).
const DRAW_W: f32 = TS.body * 52.0 / 12.0;
const DRAW_H: f32 = TS.body * 36.0 / 12.0;
/// Room kept free inside the drawing area.
const INSET: f32 = 2.0;
/// Smallest radius a circle is drawn at, px, so a pin dot stays visible.
const MIN_RADIUS: f32 = 0.6;
/// Line width of a template thumbnail's wires and part boxes, px.
const STROKE: f32 = 1.2;

/// The thumbnail of `card`, for any message (the panel's card and the Reuse
/// Block picker's); an unreadable file draws nothing.
pub(super) fn view<'a, M: 'a>(card: &SnippetCard, tokens: &ThemeTokens) -> Element<'a, M> {
    Canvas::new(SnippetThumb {
        art: card.art.clone(),
        inks: Inks::new(tokens),
    })
    .width(DRAW_W)
    .height(DRAW_H)
    .boxed()
}

struct SnippetThumb {
    art: Option<Arc<Thumbnail>>,
    inks: Inks,
}

impl<M> canvas::Program<M> for SnippetThumb {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        if let Some(thumbnail) = &self.art {
            paint(&mut frame, thumbnail, bounds.size(), &self.inks);
        }
        vec![frame.into_geometry()]
    }
}

/// The line art fitted into `size`, aspect kept.
fn paint(frame: &mut canvas::Frame, thumbnail: &Thumbnail, size: Size, inks: &Inks) {
    let (width, height) = (size.width - 2.0 * INSET, size.height - 2.0 * INSET);
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let [view_w, view_h] = thumbnail.view_box;
    let scale = (width / view_w.max(1.0)).min(height / view_h.max(1.0));
    let origin = (
        INSET + (width - view_w * scale) / 2.0,
        INSET + (height - view_h * scale) / 2.0,
    );
    let place = |[x, y]: [f32; 2]| Point::new(origin.0 + x * scale, origin.1 + y * scale);
    for primitive in &thumbnail.primitives {
        let path = match &primitive.geometry {
            art::Geometry::Polyline { points, closed } => Path::new(|b| {
                let mut points = points.iter().copied().map(place);
                if let Some(first) = points.next() {
                    b.move_to(first);
                    points.for_each(|p| b.line_to(p));
                    if *closed {
                        b.close();
                    }
                }
            }),
            art::Geometry::Circle { center, radius } => {
                Path::circle(place(*center), (radius * scale).max(MIN_RADIUS))
            }
        };
        let colour = inks.colour(primitive.ink);
        if primitive.filled {
            frame.fill(&path, colour);
        } else {
            let width = art::stroke_width(primitive.ink);
            frame.stroke(
                &path,
                Stroke::default().with_color(colour).with_width(width),
            );
        }
    }
}

/// `thumbnail` drawn to fill its widget, wires in the wire green and parts
/// as boxes in the secondary ink: the template cards' thumbnail (mockup row
/// 216). Size it at the call.
pub(crate) fn thumbnail_canvas<M: 'static>(
    thumbnail: Arc<SnippetThumbnail>,
    tokens: &ThemeTokens,
) -> Canvas<ThumbnailDrawing, M> {
    Canvas::new(ThumbnailDrawing {
        thumbnail,
        wire: ti(tokens.success),
        part: ti(tokens.text_secondary),
    })
}

/// A bare thumbnail, for [`thumbnail_canvas`].
pub(crate) struct ThumbnailDrawing {
    thumbnail: Arc<SnippetThumbnail>,
    wire: Color,
    part: Color,
}

impl<M> canvas::Program<M> for ThumbnailDrawing {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        paint_boxes(
            &mut frame,
            &self.thumbnail,
            bounds.size(),
            self.wire,
            self.part,
        );
        vec![frame.into_geometry()]
    }
}

/// The unit-square summary thumbnail scaled into `size`, keeping its aspect.
fn paint_boxes(
    frame: &mut canvas::Frame,
    thumb: &SnippetThumbnail,
    size: Size,
    wire: Color,
    part: Color,
) {
    let side = (size.width - 2.0 * INSET).min(size.height - 2.0 * INSET);
    if side <= 0.0 {
        return;
    }
    let origin = ((size.width - side) / 2.0, (size.height - side) / 2.0);
    let at = |(x, y): (f32, f32)| Point::new(origin.0 + x * side, origin.1 + y * side);
    for [a, b] in &thumb.wires {
        frame.stroke(
            &Path::line(at(*a), at(*b)),
            Stroke::default().with_color(wire).with_width(STROKE),
        );
    }
    for [l, t, r, b] in &thumb.parts {
        let top_left = at((*l, *t));
        let bottom_right = at((*r, *b));
        let path = Path::rectangle(
            top_left,
            Size::new(bottom_right.x - top_left.x, bottom_right.y - top_left.y),
        );
        frame.stroke(&path, Stroke::default().with_color(part).with_width(STROKE));
    }
}
