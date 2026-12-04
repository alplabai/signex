//! A list row whose hover the model tracks (#3504): the row's content on
//! the hover wash while `hovered`, else on the panel. For rows inside a
//! `mouse_area` (press to drag, double-click), where a button face would
//! take the press.

use iced::widget::{Widget, container};
use iced::{Background, Element, Length, Theme};
use signex_types::theme::ThemeTokens;

use crate::styles::tokens::{Overlay, overlay};

pub(crate) fn list_row<'a, M: 'a>(
    content: impl Widget<M, Theme, iced::Renderer> + 'a,
    hovered: bool,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    let wash = hovered.then(|| overlay(tokens, Overlay::Hover));
    container(content.boxed())
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: wash.map(Background::Color),
            ..container::Style::default()
        })
        .boxed()
}
