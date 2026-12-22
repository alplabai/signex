//! The text pointer in nested overlays and in a window's view (#4194).

use iced::advanced::layout::{Layout, Limits};
use iced::advanced::widget::{self, Tree};
use iced::advanced::{Overlay, Widget, overlay, renderer};
use iced::mouse::{Cursor, Interaction};
use iced::widget::Widget as _;
use iced::window::cursor;
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use signex_i18n::UserText;
use signex_widgets::text_input;

use super::tests::{WINDOW, dropdown, input, interaction_at, text_point_under_field};
use super::{TextPointerMsg, with_text_pointer};
use crate::app::view::with_window_text_pointer;
use crate::app::{Message, Signex, WindowMsg};

/// A window-sized widget showing nothing itself: its overlay shows `content`
/// at the origin, with `nested` (when set) as a further overlay asking for
/// that pointer everywhere.
struct Host<'a> {
    content: Element<'a, ()>,
    nested: Option<Interaction>,
}

fn host(content: Element<'_, ()>, nested: Option<Interaction>) -> Element<'_, ()> {
    Host { content, nested }.boxed()
}

impl widget::Meta for Host<'_> {}

impl Widget<(), Theme, Renderer> for Host<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) {
        self.content.layout(&mut tree.children[0], renderer, limits);
        tree.size = limits.resolve(Length::Fill, Length::Fill, Size::ZERO);
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout,
        _cursor: Cursor,
        _viewport: &Rectangle,
    ) {
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        _layout: Layout,
        _renderer: &Renderer,
        _viewport: &Rectangle,
        _translation: Vector,
        _window: Size,
    ) -> Vec<overlay::Element<'b, (), Theme, Renderer>> {
        let tree = &mut tree.children[0];
        let layout = Layout::new(tree.size);
        let shown = Shown {
            content: &mut self.content,
            tree,
            layout,
            nested: self.nested,
        };
        vec![overlay::Element::new(Box::new(shown))]
    }
}

/// [`Host`]'s overlay: its content's pointer, and as nested overlays the
/// content's own and then `nested`.
struct Shown<'b, 'a> {
    content: &'b mut Element<'a, ()>,
    tree: &'b mut Tree,
    layout: Layout,
    nested: Option<Interaction>,
}

impl Overlay<(), Theme, Renderer> for Shown<'_, '_> {
    fn draw(
        &self,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _cursor: Cursor,
    ) {
    }

    fn mouse_interaction(&self, cursor: Cursor, renderer: &Renderer) -> Interaction {
        let view = Rectangle::with_size(WINDOW);
        let tree = &*self.tree;
        self.content
            .mouse_interaction(tree, self.layout, cursor, &view, renderer)
    }

    fn overlay<'c>(
        &'c mut self,
        renderer: &Renderer,
    ) -> Vec<overlay::Element<'c, (), Theme, Renderer>> {
        let view = Rectangle::with_size(WINDOW);
        let (tree, layout) = (&mut *self.tree, self.layout);
        let mut nested = self
            .content
            .overlay(tree, layout, renderer, &view, Vector::ZERO, WINDOW);
        if let Some(asked) = self.nested {
            nested.push(overlay::Element::new(Box::new(Asks(asked))));
        }
        nested
    }
}

/// An overlay over the whole window asking for one pointer.
struct Asks(Interaction);

impl Overlay<(), Theme, Renderer> for Asks {
    fn draw(
        &self,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _cursor: Cursor,
    ) {
    }

    fn mouse_interaction(&self, _cursor: Cursor, _renderer: &Renderer) -> Interaction {
        self.0
    }
}

/// Fails if the wrapper hooked only the first level of overlays: the text
/// input here is in an overlay of an overlay.
#[test]
fn a_text_input_in_a_nested_overlay_asks_for_the_custom_pointer() {
    let nested = || host(dropdown(), None);
    let at = text_point_under_field(nested);
    let id = cursor::Id::unique();
    assert_eq!(
        interaction_at(with_text_pointer(nested(), Some(id)), at),
        Interaction::Custom(id)
    );
}

/// Known limit, to confirm by Caner (2026-12-22): the runtime takes the
/// largest pointer an overlay and its nested overlays ask for, and `Custom`
/// sorts after every other one. A nested overlay asking for Grab over a text
/// box in its parent overlay won over `Text`; it loses to our pointer.
#[test]
fn a_nested_grab_over_a_text_box_shows_our_text_pointer() {
    let at = Point::new(20.0, 8.0);
    let grabbing = || host(input(), Some(Interaction::Grab));
    let without = interaction_at(grabbing(), at);
    assert_eq!(without, Interaction::Grab, "without ours");
    let id = cursor::Id::unique();
    let ours = interaction_at(with_text_pointer(grabbing(), Some(id)), at);
    assert_eq!(ours, Interaction::Custom(id), "with ours: the known limit");
}

fn pointer_message(msg: TextPointerMsg) -> Message {
    Message::Window(WindowMsg::TextPointer(msg))
}

/// Fails if the window's wrapping step (`with_window_text_pointer`, which
/// `Signex::view` calls) stops wrapping or looks the cursor up for another
/// window: fed a text box, it shows the cursor made for the window's scale.
#[test]
fn a_windows_view_shows_the_cursor_made_for_its_scale() {
    let (mut app, _boot) = Signex::new();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    let _ = app.update(Message::Window(WindowMsg::WindowScaleChanged(main, 1.0)));
    let ours = super::PointerSource::Ours { base_px: 32 };
    let _ = app.update(pointer_message(TextPointerMsg::SourceRead(Ok(ours))));
    let id = cursor::Id::unique();
    let _ = app.update(pointer_message(TextPointerMsg::CursorCreated {
        size: 32,
        id,
    }));
    let text_box = || -> Element<'static, Message> {
        text_input(UserText::new(String::new()), "")
            .on_input(|_| Message::Window(WindowMsg::UntileRequested))
            .width(200.0)
            .boxed()
    };
    let at = Point::new(20.0, 8.0);
    let shown = interaction_at(with_window_text_pointer(&app, main, text_box()), at);
    assert_eq!(shown, Interaction::Custom(id));
    let other = iced::window::Id::unique();
    let unmeasured = interaction_at(with_window_text_pointer(&app, other, text_box()), at);
    assert_eq!(unmeasured, Interaction::Text, "not measured: the system's");
}
