//! The drawing widget's height: the illustration's own height, grown while
//! a label has no free spot at the width the drawing gets (#3346). The
//! width is known only at layout, so the height is resolved there.

use iced::advanced::layout::Limits;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Layout, Shell, renderer};
use iced::mouse::{self, Cursor};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme};

use super::callout_layout::fitted_height;
use super::illustration::Illustration;
use super::memo::Memo;
use super::metrics::Metrics;

/// The drawing `content` (full width, full height) laid out as tall as
/// `illustration`'s labels need at the width it gets, inside the room the
/// parent gives.
pub(super) struct LabelRoom<'a, Message> {
    content: Element<'a, Message>,
    illustration: Illustration,
    metrics: Metrics,
}

impl<'a, Message> LabelRoom<'a, Message> {
    pub fn new(
        content: Element<'a, Message>,
        illustration: Illustration,
        metrics: Metrics,
    ) -> Self {
        Self {
            content,
            illustration,
            metrics,
        }
    }
}

impl<Message> widget::Meta for LabelRoom<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for LabelRoom<'_, Message> {
    fn tag(&self) -> widget::tree::Tag {
        self.content.tag()
    }

    fn state(&self) -> widget::tree::State {
        self.content.state()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.content.diff(tree);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) {
        // `bounds` is infinite on an unbounded axis: no width to grow at, no
        // cap on the height.
        let room = limits.bounds();
        // The illustration canvas keeps the height it worked out last.
        let memo = match &tree.state {
            widget::tree::State::Some(state) => state.downcast_ref::<Memo>(),
            widget::tree::State::None => None,
        };
        let wanted = match memo {
            Some(memo) => memo.fitted_height(&self.illustration, room.width, &self.metrics),
            None => fitted_height(&self.illustration, room.width, &self.metrics),
        };
        let height = wanted.min(room.height).max(limits.min.height);
        let exact = Limits::with_flags(
            Size::new(limits.min.width, height),
            Size::new(limits.max.width, height),
            Size::new(limits.compression.width, false),
            Size::new(limits.infinite.width, false),
        );
        self.content.layout(tree, renderer, &exact);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content
            .update(tree, event, layout, cursor, renderer, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
}

impl<'a, Message: 'a> From<LabelRoom<'a, Message>> for Element<'a, Message> {
    fn from(room: LabelRoom<'a, Message>) -> Self {
        Widget::_boxed(room)
    }
}
