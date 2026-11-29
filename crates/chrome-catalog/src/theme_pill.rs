use signex_widgets::{button, raw, text};

use iced::{Background, Border, Color, Element, Theme, Widget};
use signex_types::theme::{ThemeId, ThemeTokens};

use crate::catalog::Message;
use crate::theme;

pub(crate) fn view<'a>(
    theme_id: ThemeId,
    is_selected: bool,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    // The picked theme takes the `selected` fill and ink, a hovered one the
    // `hover` fill.
    let (picked, hover) = (
        signex_widgets::theme_ext::selected(tokens),
        theme::color(tokens.hover),
    );
    let text_color = if is_selected {
        signex_widgets::theme_ext::selected_ink(tokens)
    } else {
        theme::color(tokens.text)
    };
    let border = theme::color(tokens.border);
    button(
        text(raw(theme_id.label().to_string()))
            .size(11)
            .color(text_color),
    )
    .padding([4, 10])
    .on_press(Message::SelectTheme(theme_id))
    .style(move |_: &Theme, status: button::Status| {
        let background = match (is_selected, status) {
            (true, _) => picked,
            (false, button::Status::Hovered | button::Status::Pressed) => hover,
            _ => Color::from_rgba(1.0, 1.0, 1.0, 0.04),
        };
        button::Style {
            background: Some(Background::Color(background)),
            border: Border {
                width: 1.0,
                radius: 3.0.into(),
                color: border,
                ..Border::default()
            },
            text_color,
            ..button::Style::default()
        }
    })
    .boxed()
}
