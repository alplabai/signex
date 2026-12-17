//! `NumpadPoint` wraps a numeric engineering field so the numeric keypad's
//! decimal key types `.` whatever the keyboard layout (#2182). A comma-locale
//! layout (Turkish, German, ...) gives that key `,`, which no engineering
//! field takes: `.` is the decimal separator in every UI locale.

use iced::advanced::layout::Limits;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Layout, Shell, overlay, renderer};
use iced::keyboard::{self, Key, Location, key};
use iced::mouse::{self, Cursor};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

pub struct NumpadPoint<'a, Message, Theme = iced::Theme, Renderer = iced::Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    content: Element<'a, Message, Theme, Renderer>,
}

/// `content` with the keypad's decimal key typing `.`. Returned as the
/// wrapper, not an `Element`, so the place it goes into fixes its message
/// type, as the crate's other wrappers do.
pub fn numpad_point<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> NumpadPoint<'a, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    NumpadPoint {
        content: content.into(),
    }
}

impl<'a, Message, Theme, Renderer> From<NumpadPoint<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(w: NumpadPoint<'a, Message, Theme, Renderer>) -> Self {
        Widget::_boxed(w)
    }
}

/// `event` with the keypad's decimal key typing `.`, or `None` when it is
/// any other event. The key is the keypad's decimal key by its code, or, on
/// a platform that does not name the code, a `,` typed on the keypad. A
/// press that types nothing (Num Lock off: Delete) is left alone.
pub fn as_point_key(event: &Event) -> Option<Event> {
    let Event::Keyboard(keyboard::Event::KeyPressed {
        physical_key,
        location,
        modifiers,
        text: Some(text),
        repeat,
        ..
    }) = event
    else {
        return None;
    };
    let is_decimal_code = *physical_key == key::Physical::Code(key::Code::NumpadDecimal);
    let is_keypad_comma = *location == Location::Numpad && text.as_str() == ",";
    if !(is_decimal_code || is_keypad_comma) || text.as_str() == "." {
        return None;
    }
    let point = Key::Character(".".into());
    Some(Event::Keyboard(keyboard::Event::KeyPressed {
        key: point.clone(),
        modified_key: point,
        physical_key: *physical_key,
        location: *location,
        modifiers: *modifiers,
        text: Some(".".into()),
        repeat: *repeat,
    }))
}

impl<Message, Theme, Renderer> widget::Meta for NumpadPoint<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn is_void(&self) -> bool {
        widget::Meta::is_void(&self.content)
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for NumpadPoint<'_, Message, Theme, Renderer>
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
        let point = as_point_key(event);
        let event = point.as_ref().unwrap_or(event);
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

    /// The content's overlays (a value tooltip, a dropdown) stay drawn.
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content
            .overlay(tree, layout, renderer, viewport, translation, window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(physical: key::Physical, location: Location, text: Option<&str>) -> Event {
        let key = text.map_or(Key::Unidentified, |t| Key::Character(t.into()));
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: physical,
            location,
            modifiers: keyboard::Modifiers::default(),
            text: text.map(Into::into),
            repeat: false,
        })
    }

    fn typed(event: &Event) -> Option<&str> {
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed { text, .. }) => text.as_deref(),
            _ => None,
        }
    }

    /// #2182: the keypad's decimal key types `.` on a comma layout, found by
    /// its code or, without one, by a `,` typed on the keypad.
    #[test]
    fn the_keypad_decimal_key_types_a_point() {
        let decimal = key::Physical::Code(key::Code::NumpadDecimal);
        let unnamed = key::Physical::Unidentified(key::NativeCode::Unidentified);
        for event in [
            press(decimal, Location::Numpad, Some(",")),
            press(decimal, Location::Standard, Some(",")),
            press(unnamed, Location::Numpad, Some(",")),
        ] {
            let point = as_point_key(&event).expect("rewritten");
            assert_eq!(typed(&point), Some("."), "{event:?}");
            let Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) = &point else {
                panic!("a key press");
            };
            assert_eq!(*key, Key::Character(".".into()));
        }
    }

    /// The main row's comma, a keypad digit, a key that types nothing and a
    /// keypad decimal that already types `.` are left alone.
    #[test]
    fn every_other_key_is_left_alone() {
        let comma = key::Physical::Code(key::Code::Comma);
        let decimal = key::Physical::Code(key::Code::NumpadDecimal);
        let digit = key::Physical::Code(key::Code::Numpad1);
        for event in [
            press(comma, Location::Standard, Some(",")),
            press(digit, Location::Numpad, Some("1")),
            press(decimal, Location::Numpad, None),
            press(decimal, Location::Numpad, Some(".")),
        ] {
            assert_eq!(as_point_key(&event), None, "{event:?}");
        }
    }
}
