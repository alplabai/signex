//! A wavy underline (mockup row 230's error mark under a column of code):
//! a zigzag in `ink`, `width` by `height` pixels, drawn under the text it
//! marks. A drawing only; it takes no input.

use iced::widget::canvas::{self, Canvas, Path, Stroke};
use iced::{Color, Element, Point, Rectangle, Renderer, Theme, Widget as _, mouse};

/// The zigzag's run per half wave, pixels.
const HALF_WAVE: f32 = 2.0;
/// Its stroke, pixels.
const STROKE: f32 = 1.0;

struct Squiggle {
    ink: Color,
}

impl<M> canvas::Program<M> for Squiggle {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let path = Path::new(|b| {
            for (index, point) in zigzag(bounds.width, bounds.height).into_iter().enumerate() {
                if index == 0 {
                    b.move_to(point);
                } else {
                    b.line_to(point);
                }
            }
        });
        frame.stroke(
            &path,
            Stroke::default().with_color(self.ink).with_width(STROKE),
        );
        vec![frame.into_geometry()]
    }
}

/// The zigzag's corners across `width`, between the top and the bottom of
/// `height`.
pub(crate) fn zigzag(width: f32, height: f32) -> Vec<Point> {
    if !(width.is_finite() && height.is_finite()) || width <= 0.0 || height <= 0.0 {
        return Vec::new();
    }
    let (top, bottom) = (STROKE / 2.0, (height - STROKE / 2.0).max(STROKE / 2.0));
    let mut points = vec![Point::new(0.0, bottom)];
    let mut x = 0.0;
    let mut up = true;
    while x < width {
        x = (x + HALF_WAVE).min(width);
        points.push(Point::new(x, if up { top } else { bottom }));
        up = !up;
    }
    points
}

/// The wavy underline, `width` by `height` pixels, in `ink`.
pub fn squiggle<'a, M: 'a>(ink: Color, width: f32, height: f32) -> Element<'a, M> {
    Canvas::<Squiggle, M>::new(Squiggle { ink })
        .width(width)
        .height(height)
        .boxed()
}
