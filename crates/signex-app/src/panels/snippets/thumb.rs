//! A snippet card's thumbnail: the snippet's real symbol outlines, pins and
//! wires, lowered by the project tile's `snapshot::sheet` and drawn in the
//! schematic canvas inks of the theme, fitted into the 52 × 36 px frame.

use std::sync::Arc;

use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke};
use iced::{Element, Point, Rectangle, Renderer, Theme, Widget as _, mouse};
use signex_types::theme::ThemeTokens;

use super::{PanelMsg, TS};
use crate::app::snippets_panel::SnippetCard;
use crate::project_thumbnail::{self as art, Inks, Thumbnail};

/// The drawing area inside the thumbnail frame (52 × 36 px at 12 px body).
const DRAW_W: f32 = TS.body * 52.0 / 12.0;
const DRAW_H: f32 = TS.body * 36.0 / 12.0;
/// Room kept free inside the drawing area.
const INSET: f32 = 2.0;
/// Smallest radius a circle is drawn at, px, so a pin dot stays visible.
const MIN_RADIUS: f32 = 0.6;

/// The thumbnail of `card`; an unreadable file draws nothing.
pub(super) fn view<'a>(card: &SnippetCard, tokens: &ThemeTokens) -> Element<'a, PanelMsg> {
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
fn paint(frame: &mut canvas::Frame, thumbnail: &Thumbnail, size: iced::Size, inks: &Inks) {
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
