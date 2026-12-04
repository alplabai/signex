//! Whether a text input has the keyboard (#3496): the edge pan pauses
//! while one has, so typing in a panel field never pans the canvas.
//!
//! iced keeps focus in widget state and the app holds no copy of it, so a
//! widget operation asks every window's tree. A text input reports itself
//! through `text_input` and, when editable, `focusable` with the same
//! bounds; a focused focusable is a text field only when a text input
//! shares its bounds, so a button focused from the keyboard does not
//! count. The probe runs on each tick and on each click or key press the
//! pointer listener hears.

use iced::advanced::widget::operation::{Focusable, Outcome, TextInput};
use iced::advanced::widget::{Id, Operation};
use iced::{Rectangle, Task};

use super::EdgePanMsg;
use crate::app::Message;
use crate::canvas::CanvasEvent;

/// Ask the widget trees whether a text input has the keyboard.
pub(super) fn probe() -> Task<Message> {
    iced::advanced::widget::operate(TextFocusProbe::default()).map(|focused| {
        Message::CanvasEvent(CanvasEvent::EdgePan(EdgePanMsg::TextFocusProbed(focused)))
    })
}

/// The text inputs and the focused focusables an operation passes, by
/// their bounds.
#[derive(Debug, Default)]
struct TextFocusProbe {
    inputs: Vec<Rectangle>,
    focused: Vec<Rectangle>,
}

impl TextFocusProbe {
    fn text_input_focused(&self) -> bool {
        self.focused
            .iter()
            .any(|bounds| self.inputs.contains(bounds))
    }
}

impl Operation<bool> for TextFocusProbe {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<bool>)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        if state.is_focused() {
            self.focused.push(bounds);
        }
    }

    fn text_input(&mut self, _id: Option<&Id>, bounds: Rectangle, _state: &mut dyn TextInput) {
        self.inputs.push(bounds);
    }

    fn finish(&self) -> Outcome<bool> {
        Outcome::Some(self.text_input_focused())
    }
}

#[cfg(test)]
mod tests {
    use iced::advanced::text::{Fragment, Position};
    use iced::{Point, Size};

    use super::*;

    struct Field {
        focused: bool,
    }

    impl Focusable for Field {
        fn is_focused(&self) -> bool {
            self.focused
        }
        fn focus(&mut self) {
            self.focused = true;
        }
        fn unfocus(&mut self) {
            self.focused = false;
        }
    }

    impl TextInput for Field {
        fn text(&self) -> Fragment<'_> {
            "R1".into()
        }
        fn move_cursor_to_front(&mut self) {}
        fn move_cursor_to_end(&mut self) {}
        fn move_cursor_to(&mut self, _: Position) {}
        fn select_all(&mut self) {}
        fn select_range(&mut self, _: Position, _: Position) {}
    }

    fn at(x: f32) -> Rectangle {
        Rectangle::new(Point::new(x, 10.0), Size::new(120.0, 24.0))
    }

    fn outcome(probe: &TextFocusProbe) -> bool {
        matches!(probe.finish(), Outcome::Some(true))
    }

    /// A text input reports itself, then its focus, as the fork's
    /// `text_input` does; a text editor the other way round.
    #[test]
    fn a_focused_text_input_is_seen_in_either_order() {
        let mut probe = TextFocusProbe::default();
        let mut field = Field { focused: true };
        probe.text_input(None, at(0.0), &mut field);
        probe.focusable(None, at(0.0), &mut field);
        assert!(outcome(&probe));

        let mut probe = TextFocusProbe::default();
        probe.focusable(None, at(0.0), &mut field);
        probe.text_input(None, at(0.0), &mut field);
        assert!(outcome(&probe));
    }

    #[test]
    fn unfocused_inputs_and_a_focused_button_are_not_typing() {
        let mut probe = TextFocusProbe::default();
        let mut field = Field { focused: false };
        probe.text_input(None, at(0.0), &mut field);
        probe.focusable(None, at(0.0), &mut field);
        let mut button = Field { focused: true };
        probe.focusable(None, at(300.0), &mut button);
        assert!(!outcome(&probe), "no text input has the keyboard");
        assert!(
            matches!(probe.finish(), Outcome::Some(false)),
            "the probe always answers"
        );
    }
}
