//! A snippet card's thumbnail: its wires in the wire green and its parts as
//! boxes in the secondary ink, scaled into the 52 × 36 px frame. Drawn from
//! the summary `signex_types::reuse::summary` made when the file was read.

use std::sync::Arc;

use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke};
use iced::{Color, Element, Point, Rectangle, Renderer, Size, Theme, Widget as _, mouse};
use signex_types::reuse::summary::SnippetSummary;
use signex_types::theme::ThemeTokens;

use super::{PanelMsg, TS};
use crate::app::snippets_panel::SnippetCard;
use crate::styles::ti;

/// The drawing area inside the thumbnail frame (52 × 36 px at 12 px body).
const DRAW_W: f32 = TS.body * 52.0 / 12.0;
const DRAW_H: f32 = TS.body * 36.0 / 12.0;
/// Room kept free inside the drawing area.
const INSET: f32 = 2.0;
const STROKE: f32 = 1.2;

/// The thumbnail of `card`.
pub(super) fn view<'a>(card: &SnippetCard, tokens: &ThemeTokens) -> Element<'a, PanelMsg> {
    Canvas::new(SnippetThumb {
        summary: Arc::clone(&card.summary),
        wire: ti(tokens.success),
        part: ti(tokens.text_secondary),
    })
    .width(DRAW_W)
    .height(DRAW_H)
    .boxed()
}

struct SnippetThumb {
    summary: Arc<Result<SnippetSummary, String>>,
    wire: Color,
    part: Color,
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
        if let Ok(summary) = &*self.summary {
            paint(&mut frame, summary, bounds.size(), self.wire, self.part);
        }
        vec![frame.into_geometry()]
    }
}

/// The unit-square thumbnail scaled into `size`, keeping its aspect.
fn paint(
    frame: &mut canvas::Frame,
    summary: &SnippetSummary,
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
    let thumb = &summary.thumbnail;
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
