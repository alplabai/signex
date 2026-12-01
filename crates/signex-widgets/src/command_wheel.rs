//! `CommandWheel` — wraps content and sends a message when the wheel turns
//! over it with Ctrl held (Cmd on macOS): the notebook preview zooms on
//! Ctrl+wheel. A plain wheel reaches the content as before (a scrollable
//! scrolls); a Ctrl+wheel is taken here. A mouse event carries no
//! modifiers, so the held keys are tracked from `ModifiersChanged` in this
//! widget's tree state, as `CommandPress` does.

use iced::advanced::layout::Limits;
use iced::advanced::widget::{self, Tree, Widget, tree};
use iced::advanced::{Layout, Shell, overlay, renderer};
use iced::keyboard::{self, Modifiers};
use iced::mouse::{self, Cursor, ScrollDelta};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

pub struct CommandWheel<'a, Message, Theme = iced::Theme, Renderer = iced::Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    content: Element<'a, Message, Theme, Renderer>,
    on_command_wheel: Box<dyn Fn(bool) -> Message + 'a>,
}

impl<'a, Message, Theme, Renderer> CommandWheel<'a, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    /// Wrap `content`; `on_command_wheel(up)` is sent for each wheel turn
    /// over it with Ctrl (Cmd on macOS) held, `up` true when the wheel
    /// turns away from the person.
    pub fn new(
        content: impl Into<Element<'a, Message, Theme, Renderer>>,
        on_command_wheel: impl Fn(bool) -> Message + 'a,
    ) -> Self {
        Self {
            content: content.into(),
            on_command_wheel: Box::new(on_command_wheel),
        }
    }
}

/// The modifier keys held, as the last `ModifiersChanged` said.
#[derive(Debug, Default)]
struct State {
    modifiers: Modifiers,
}

impl<Message, Theme, Renderer> widget::Meta for CommandWheel<'_, Message, Theme, Renderer> where
    Renderer: iced::advanced::Renderer
{
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for CommandWheel<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) {
        self.content.layout(&mut tree.children[0], renderer, limits);
        tree.size = tree.children[0].size;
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
            .operate(&mut tree.children[0], layout, viewport, renderer, operation);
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
        let state: &mut State = tree.state.downcast_mut();
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
            state.modifiers = *modifiers;
        }
        if let Event::Mouse(mouse::Event::WheelScrolled { delta }) = event
            && state.modifiers.command()
            && cursor.is_over(layout.bounds())
        {
            let y = match delta {
                ScrollDelta::Lines { y, .. } | ScrollDelta::Pixels { y, .. } => *y,
            };
            if y != 0.0 {
                shell.publish((self.on_command_wheel)(y > 0.0));
            }
            shell.capture_event();
            return;
        }
        self.content.update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            shell,
            viewport,
        );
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
            .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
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
        self.content.draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
            window,
        )
    }
}

impl<'a, Message, Theme, Renderer> From<CommandWheel<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(w: CommandWheel<'a, Message, Theme, Renderer>) -> Self {
        Widget::_boxed(w)
    }
}

// iced's headless `()` renderer exists only with debug assertions.
#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    use iced::Widget as _;
    use iced::advanced::shell::{Bus, Waker};
    use iced::widget::{Space, mouse_area};
    use iced::window::Headless;
    use iced::{Point, Theme};

    /// A wheel turn `y` lines at `at` over a 40x20 area (message 7 on any
    /// wheel) wrapped to send 1 (up) or 2 (down) on a Ctrl+wheel, with
    /// `held` as the last modifier change, in a 200x100 window.
    fn wheel(held: Modifiers, at: Point, y: f32) -> Vec<u8> {
        let area: Element<'static, u8, Theme, ()> = mouse_area(Space::new().width(40).height(20))
            .on_scroll(|_| 7)
            .boxed();
        let mut element: Element<'static, u8, Theme, ()> =
            CommandWheel::new(area, |up| if up { 1 } else { 2 }).into();
        let mut tree = Tree::new(&element);
        tree.diff(&mut element);
        let limits = Limits::new(Size::ZERO, Size::new(200.0, 100.0));
        element.layout(&mut tree, &(), &limits);
        let layout = Layout::new(tree.size);
        let viewport = Rectangle::with_size(Size::new(200.0, 100.0));
        let cursor = Cursor::Available(at);
        let mut messages = Bus::new();
        for event in [
            Event::Keyboard(keyboard::Event::ModifiersChanged(held)),
            Event::Mouse(mouse::Event::CursorMoved { position: at }),
            Event::Mouse(mouse::Event::WheelScrolled {
                delta: ScrollDelta::Lines { x: 0.0, y },
            }),
        ] {
            let mut shell = Shell::new(&Headless, Waker::noop(), &mut messages);
            element.update(
                &mut tree,
                &event,
                layout,
                cursor,
                &(),
                &mut shell,
                &viewport,
            );
        }
        messages.drain().map(|(message, _)| message).collect()
    }

    #[test]
    fn a_plain_wheel_reaches_the_content() {
        assert_eq!(
            wheel(Modifiers::empty(), Point::new(5.0, 5.0), 1.0),
            vec![7]
        );
    }

    #[test]
    fn a_command_wheel_sends_its_direction_only() {
        assert_eq!(
            wheel(Modifiers::COMMAND, Point::new(5.0, 5.0), 1.0),
            vec![1]
        );
        assert_eq!(
            wheel(Modifiers::COMMAND, Point::new(5.0, 5.0), -1.0),
            vec![2]
        );
    }

    #[test]
    fn a_command_wheel_elsewhere_sends_nothing() {
        assert!(wheel(Modifiers::COMMAND, Point::new(150.0, 80.0), 1.0).is_empty());
    }
}
