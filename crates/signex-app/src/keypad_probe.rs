//! Typing the numeric keypad's decimal key into a laid-out field, as a
//! comma layout (Turkish, German) gives it: the key types `,` (#2182).

use iced::keyboard::{self, Key, Location, key};
use iced::{Element, Event, Size, Theme};
use iced_test::Simulator;

use crate::layout_probe::lay_out_inputs;

/// Wide and tall enough for one form row or one table cell.
const WINDOW: Size = Size::new(480.0, 600.0);

/// The keypad's decimal key on a comma layout: it types `,`.
pub(crate) fn keypad_decimal_comma() -> Event {
    let comma = Key::Character(",".into());
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: comma.clone(),
        modified_key: comma,
        physical_key: key::Physical::Code(key::Code::NumpadDecimal),
        location: Location::Numpad,
        modifiers: keyboard::Modifiers::default(),
        text: Some(",".into()),
        repeat: false,
    })
}

/// The messages `field()` publishes when its first text input is clicked
/// and the keypad's decimal key is pressed on a comma layout. `field` is
/// called twice: once to find the input, once to type into it.
pub(crate) fn keypad_decimal_into<'a, M: 'a>(
    field: impl Fn() -> Element<'a, M, Theme, iced::Renderer>,
) -> Vec<M> {
    let input = lay_out_inputs(field(), WINDOW)
        .into_iter()
        .next()
        .expect("a text input");
    keypad_decimal_at(field(), WINDOW, input.bounds.center())
}

/// The messages `view`, laid out in `window`, publishes when the text
/// input showing `shown` is clicked and the keypad's decimal key is pressed
/// on a comma layout.
pub(crate) fn keypad_decimal_in<'a, M: 'a>(
    view: impl Fn() -> Element<'a, M, Theme, iced::Renderer>,
    window: Size,
    shown: &str,
) -> Vec<M> {
    let input = lay_out_inputs(view(), window)
        .into_iter()
        .find(|input| input.text == shown)
        .unwrap_or_else(|| panic!("no text input shows {shown:?}"));
    keypad_decimal_at(view(), window, input.bounds.center())
}

/// [`keypad_decimal_in`] for the last text input showing `shown`, when a
/// second input of the same field (a value typed on a drawing) follows the
/// form's own.
pub(crate) fn keypad_decimal_in_last<'a, M: 'a>(
    view: impl Fn() -> Element<'a, M, Theme, iced::Renderer>,
    window: Size,
    shown: &str,
) -> Vec<M> {
    let input = lay_out_inputs(view(), window)
        .into_iter()
        .rfind(|input| input.text == shown)
        .unwrap_or_else(|| panic!("no text input shows {shown:?}"));
    keypad_decimal_at(view(), window, input.bounds.center())
}

fn keypad_decimal_at<'a, M: 'a>(
    view: Element<'a, M, Theme, iced::Renderer>,
    window: Size,
    at: iced::Point,
) -> Vec<M> {
    let mut ui: Simulator<'a, M> = Simulator::with_size(iced::Settings::default(), window, view);
    ui.point_at(at);
    let _ = ui.simulate(iced_test::simulator::click());
    let _ = ui.simulate([keypad_decimal_comma()]);
    ui.into_messages().collect()
}

/// The text the last typed message carries, read by `text_of`; panics when
/// nothing was typed.
pub(crate) fn last_typed<M>(messages: Vec<M>, text_of: impl Fn(M) -> Option<String>) -> String {
    messages
        .into_iter()
        .rev()
        .find_map(text_of)
        .expect("the field took the key")
}
