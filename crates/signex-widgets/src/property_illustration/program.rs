//! The canvas program and the view function of the widget.

use iced::widget::canvas::{self, Canvas};
use iced::{Element, Length, Rectangle, Renderer, Theme, Widget, mouse};
use signex_types::theme::ThemeTokens;

use super::callout_layout::label_shifts;
use super::draw::Painter;
use super::geometry::Fit;
use super::hover::{IllustrationHover, IllustrationMsg};
use super::illustration::Illustration;
use super::label_room::LabelRoom;
use super::memo::{DrawKey, Memo};
use super::metrics::Metrics;
use super::palette::Palette;

/// Draws one illustration; holds no state of its own (the hover lives in
/// the caller's [`IllustrationHover`]).
struct IllustrationProgram {
    illustration: Illustration,
    hover: IllustrationHover,
    palette: Palette,
    metrics: Metrics,
}

impl IllustrationProgram {
    /// The fit into `bounds`, which [`LabelRoom`] may have grown past the
    /// drawing's own height.
    fn fit(&self, bounds: Rectangle) -> Fit {
        let base = self.metrics.height(self.illustration.height_in_em());
        Fit::grown(self.illustration.view_size(), bounds.size(), base)
    }
}

impl canvas::Program<IllustrationMsg> for IllustrationProgram {
    /// The drawing does not follow the pointer: only a hovered field row
    /// lights its parts.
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
        self.paint(&mut frame, bounds);
        vec![frame.into_geometry()]
    }
}

impl IllustrationProgram {
    /// The drawing into `frame`, `bounds` in size.
    fn paint(&self, frame: &mut canvas::Frame, bounds: Rectangle) {
        let painter = Painter {
            fit: self.fit(bounds),
            metrics: self.metrics,
            palette: &self.palette,
        };
        let shifts = label_shifts(
            self.illustration.visible_parts(),
            &painter.fit,
            &self.metrics,
            bounds.size(),
        );
        for (part, shift) in self.illustration.visible_parts().zip(shifts) {
            painter.part(frame, part, self.hover.is_part_highlighted(part), shift);
        }
    }
}

/// [`IllustrationProgram`] that keeps its drawing, and the height
/// [`LabelRoom`] works out, from one frame to the next while nothing it
/// shows changes (#3946).
struct Kept(IllustrationProgram);

impl canvas::Program<IllustrationMsg> for Kept {
    type State = Memo;

    fn draw(
        &self,
        state: &Memo,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let program = &self.0;
        // The font is the one the app launched with; it does not change.
        let _ = state.keep_if_same(DrawKey {
            illustration: program.illustration.clone(),
            hover: program.hover.clone(),
            palette: program.palette,
            metrics: program.metrics,
            size: bounds.size(),
        });
        let drawing = state.cache.draw(renderer, bounds.size(), |frame| {
            program.paint(frame, bounds)
        });
        vec![drawing]
    }
}

/// [`IllustrationProgram`] for a drawing no field row links to: it publishes
/// nothing, so it can sit in a view of any message type.
struct InertProgram(IllustrationProgram);

impl<Message> canvas::Program<Message> for InertProgram {
    type State = ();

    fn draw(
        &self,
        state: &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        canvas::Program::<IllustrationMsg>::draw(&self.0, state, renderer, theme, bounds, cursor)
    }
}

/// The program of `illustration`.
fn program_of(
    illustration: Illustration,
    hover: &IllustrationHover,
    tokens: &ThemeTokens,
    text_size: f32,
) -> IllustrationProgram {
    IllustrationProgram {
        illustration,
        hover: hover.clone(),
        palette: Palette::from_tokens(tokens),
        metrics: Metrics::new(text_size),
    }
}

/// A property illustration that no field row links to and that never
/// publishes a message, laid out as [`property_illustration`] lays it out.
/// For a drawing with no hover link (a popover's line art), so the caller
/// needs no message to map it to.
pub fn inert_illustration<'a, Message: 'a>(
    illustration: Illustration,
    tokens: &ThemeTokens,
    text_size: f32,
) -> Element<'a, Message> {
    let program = program_of(
        illustration.clone(),
        &IllustrationHover::default(),
        tokens,
        text_size,
    );
    let metrics = program.metrics;
    let canvas: Element<'a, Message> = Canvas::new(InertProgram(program))
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed();
    LabelRoom::new(canvas, illustration, metrics).into()
}

/// A property illustration on a transparent ground, full panel width and
/// `illustration.height_in_em()` captions tall, grown taller while a label
/// has no free spot at that width (#3346).
///
/// `text_size` is the caption step of the type scale; every stroke, arrow,
/// dash and label size is derived from it. Map the returned messages into
/// the panel's message and feed them to [`IllustrationHover::update`].
///
/// The illustration is taken by value: it is data the panel builds in
/// `view` from the selected object.
pub fn property_illustration<'a>(
    illustration: Illustration,
    hover: &IllustrationHover,
    tokens: &ThemeTokens,
    text_size: f32,
) -> Element<'a, IllustrationMsg> {
    let program = program_of(illustration.clone(), hover, tokens, text_size);
    let metrics = program.metrics;
    let canvas: Element<'a, IllustrationMsg> = Canvas::new(Kept(program))
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed();
    LabelRoom::new(canvas, illustration, metrics).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::property_illustration::{Part, Primitive, Style};
    use iced::widget::canvas::Program;
    use iced::{Point, Radians};
    use signex_types::theme::{ThemeId, theme_tokens};

    /// A drawing whose one part, an arc, is under (50, 70) of a 100 px box.
    fn program(field: &'static str, hover: &IllustrationHover) -> IllustrationProgram {
        let illustration = Illustration::new(100.0, 100.0).part(
            Part::new(
                Primitive::Arc {
                    center: Point::new(50.0, 50.0),
                    radius: 20.0,
                    start: Radians(0.0),
                    end: Radians(std::f32::consts::FRAC_PI_2),
                },
                Style::edge(),
            )
            .linked(field),
        );
        IllustrationProgram {
            illustration,
            hover: hover.clone(),
            palette: Palette::from_tokens(&theme_tokens(ThemeId::DEFAULT)),
            metrics: Metrics::new(10.0),
        }
    }

    /// Moving over a drawn part publishes nothing, so no field row lights.
    #[test]
    fn the_pointer_over_a_drawing_publishes_nothing() {
        let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(100.0, 100.0));
        let hover = IllustrationHover::default();
        for x in [50.0, 50.5, 51.0, 50.5, 50.0] {
            let position = Point::new(x, 70.0);
            let event = canvas::Event::Mouse(mouse::Event::CursorMoved { position });
            let cursor = mouse::Cursor::Available(position);
            assert!(
                program("grid", &hover)
                    .update(&mut (), &event, bounds, cursor)
                    .is_none()
            );
        }
    }

    /// An inert drawing publishes nothing for a move or a press, whatever
    /// message type its view speaks.
    #[test]
    fn an_inert_drawing_publishes_nothing() {
        let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(100.0, 100.0));
        let inert = InertProgram(program("grid", &IllustrationHover::default()));
        let position = Point::new(50.0, 70.0);
        let cursor = mouse::Cursor::Available(position);
        for event in [
            canvas::Event::Mouse(mouse::Event::CursorMoved { position }),
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        ] {
            assert!(Program::<u32>::update(&inert, &mut (), &event, bounds, cursor).is_none());
        }
    }
}
