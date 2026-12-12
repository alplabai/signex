//! The leading kind tag of a styled tree row ("SCH", "PCB").

use iced::widget::container;
use iced::{Background, Color, Element, Theme, Widget};

use super::TreeMsg;
use crate::text;

/// A leading kind tag ("SCH"): mono caption on its tone fill, small radius.
/// The mono is the bundled chrome face, so the tag sits the same on every
/// system (#3844).
pub(super) fn kind_tag(
    tag: crate::Label<'static>,
    size: f32,
    fill: Color,
    ink: Color,
) -> Element<'static, TreeMsg> {
    container(
        text(tag)
            .size(size)
            .font(crate::ui_font::mono())
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding([0.0, 4.0])
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: iced::Border {
            radius: 3.0.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}
