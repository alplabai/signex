//! The fill and ink of a table row for each [`RowFace`], and the accent
//! edge of an [`RowFace::Edge`] row. The kit's other row looks
//! (`row_button::style`, `button::list_row`) are these faces.

use iced::advanced::widget::Id;
use iced::widget::{Space, container};
use iced::{Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::button;

use super::spec::RowFace;
use crate::styles::radii::Radii;
use crate::styles::ti;
use crate::styles::tokens::{Overlay, accent, overlay, resolve};

/// Id of the accent edge of an [`RowFace::Edge`] row, for layout probes.
pub const ROW_EDGE_ID: &str = "kit.table.row_edge";

/// What a face paints, worked out once from the tokens.
#[derive(Clone, Copy)]
struct Look {
    selected_fill: Color,
    /// Ink on the selected fill.
    selected_ink: Color,
    ink: Color,
    hover: Option<Color>,
    /// Whether a pressed row keeps the hover fill.
    pressed_hovers: bool,
    radius: f32,
}

fn look(tokens: &ThemeTokens, face: RowFace) -> Look {
    let r = resolve(tokens);
    let ink = ti(tokens.text);
    let plain = |radius: f32, hover: bool| Look {
        selected_fill: r.selected,
        selected_ink: ink,
        ink,
        hover: hover.then(|| ti(tokens.hover)),
        pressed_hovers: false,
        radius,
    };
    match face {
        RowFace::Kit => {
            return look(
                tokens,
                RowFace::Overlay {
                    radius: Radii::GRAPHITE.small,
                },
            );
        }
        RowFace::Overlay { radius } => Look {
            selected_fill: r.selected,
            selected_ink: r.selected_ink,
            ink,
            hover: Some(overlay(tokens, Overlay::Hover)),
            pressed_hovers: true,
            radius,
        },
        RowFace::Plain { radius } => plain(radius, true),
        RowFace::MenuItem => plain(Radii::GRAPHITE.small, true),
        RowFace::Edge { hover, .. } => plain(0.0, hover),
    }
}

/// Style of a row button in `face`: the selected fill when `selected`
/// (whatever the pointer does), else the face's hover fill under the
/// pointer, else bare.
pub fn face_style(
    tokens: &ThemeTokens,
    face: RowFace,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let look = look(tokens, face);
    move |_: &Theme, status: button::Status| {
        let hovered = match status {
            button::Status::Hovered => true,
            button::Status::Pressed => look.pressed_hovers,
            _ => false,
        };
        let fill = if selected {
            Some(look.selected_fill)
        } else if hovered {
            look.hover
        } else {
            None
        };
        button::Style {
            background: fill.map(Background::Color),
            text_color: if selected {
                look.selected_ink
            } else {
                look.ink
            },
            border: Border {
                radius: look.radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// The accent edge of an [`RowFace::Edge`] row: `width` wide and as tall as
/// the row, accent when `selected`, clear otherwise.
pub(super) fn row_edge<'a, M: 'a>(
    tokens: &ThemeTokens,
    width: f32,
    selected: bool,
) -> Element<'a, M> {
    let ink = if selected {
        accent(tokens)
    } else {
        Color::TRANSPARENT
    };
    container(Space::new())
        .id(Id::new(ROW_EDGE_ID))
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(ink)),
            ..container::Style::default()
        })
        .boxed()
}
