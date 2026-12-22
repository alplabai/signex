//! `ComposingWatch` — wraps a text editor and sends a message when an
//! input method starts or stops composing text. The editor keeps the
//! composition in its own widget state and does not tell its key binding,
//! so the surface learns it here and can hold Enter back while it lasts.
//! The child sees every event unchanged; the message is extra and the
//! event is not captured.

use iced::advanced::input_method;
use iced::advanced::layout::Limits;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Layout, Shell, renderer};
use iced::mouse::{self, Cursor};
use iced::{Element, Event, Length, Rectangle, Size};

pub struct ComposingWatch<'a, Message, Theme = iced::Theme, Renderer = iced::Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    content: Element<'a, Message, Theme, Renderer>,
    composing: bool,
    on_change: Box<dyn Fn(bool) -> Message + 'a>,
}

impl<'a, Message, Theme, Renderer> ComposingWatch<'a, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    /// Wrap `content`, whose input method is `composing` as the state
    /// last heard; `on_change` is sent with the new state when it changes.
    pub fn new(
        content: Element<'a, Message, Theme, Renderer>,
        composing: bool,
        on_change: impl Fn(bool) -> Message + 'a,
    ) -> Self {
        Self {
            content,
            composing,
            on_change: Box::new(on_change),
        }
    }
}

/// Whether an input method composes text after `event`: a non-empty
/// preedit composes; an empty one, a commit, and the method opening or
/// closing end it.
fn composes_after(event: &input_method::Event) -> bool {
    match event {
        input_method::Event::Preedit(text, _) => !text.is_empty(),
        input_method::Event::Opened
        | input_method::Event::Commit(_)
        | input_method::Event::Closed => false,
    }
}

impl<Message, Theme, Renderer> widget::Meta for ComposingWatch<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn is_void(&self) -> bool {
        widget::Meta::is_void(&self.content)
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for ComposingWatch<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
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
        self.content.size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) {
        self.content.layout(tree, renderer, limits);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content
            .operate(tree, layout, viewport, renderer, operation);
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
        if let Event::InputMethod(method) = event {
            let composing = composes_after(method);
            if composing != self.composing {
                self.composing = composing;
                shell.publish((self.on_change)(composing));
            }
        }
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

impl<'a, Message, Theme, Renderer> From<ComposingWatch<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(w: ComposingWatch<'a, Message, Theme, Renderer>) -> Self {
        Widget::_boxed(w)
    }
}

// iced's headless `()` renderer exists only with debug assertions.
#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    use iced::Widget as _;
    use iced::advanced::shell::{Bus, Waker};
    use iced::widget::Space;
    use iced::window::Headless;
    use iced::{Point, Theme};

    /// The messages a watch that last heard `composing` sends on `event`,
    /// over a 40x20 box in a 200x100 window.
    fn heard(composing: bool, event: input_method::Event) -> Vec<bool> {
        let inner: Element<'static, bool, Theme, ()> = Space::new().width(40).height(20).boxed();
        let mut element: Element<'static, bool, Theme, ()> =
            ComposingWatch::new(inner, composing, |now| now).into();
        let mut tree = Tree::new(&element);
        tree.diff(&mut element);
        let limits = Limits::new(Size::ZERO, Size::new(200.0, 100.0));
        element.layout(&mut tree, &(), &limits);
        let layout = Layout::new(tree.size);
        let viewport = Rectangle::with_size(Size::new(200.0, 100.0));
        let mut messages = Bus::new();
        let mut shell = Shell::new(&Headless, Waker::noop(), &mut messages);
        element.update(
            &mut tree,
            &Event::InputMethod(event),
            layout,
            Cursor::Available(Point::new(5.0, 5.0)),
            &(),
            &mut shell,
            &viewport,
        );
        messages.drain().map(|(message, _)| message).collect()
    }

    fn preedit(text: &str) -> input_method::Event {
        input_method::Event::Preedit(text.to_string(), None)
    }

    #[test]
    fn a_non_empty_preedit_starts_composing_and_a_further_one_is_silent() {
        assert_eq!(heard(false, preedit("\u{304B}")), vec![true]);
        assert!(heard(true, preedit("\u{304B}\u{3093}")).is_empty());
    }

    #[test]
    fn an_empty_preedit_a_commit_or_a_close_ends_composing() {
        assert_eq!(heard(true, preedit("")), vec![false]);
        let commit = input_method::Event::Commit("\u{304B}".to_string());
        assert_eq!(heard(true, commit), vec![false]);
        assert_eq!(heard(true, input_method::Event::Closed), vec![false]);
    }

    #[test]
    fn opening_the_method_and_an_idle_state_send_nothing() {
        assert!(heard(false, input_method::Event::Opened).is_empty());
        assert!(heard(false, preedit("")).is_empty());
        assert!(heard(false, input_method::Event::Closed).is_empty());
    }
}
