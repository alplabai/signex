//! A table column header (mockup `.th`): upper-case, 11.5px medium weight,
//! muted ink, 25px high on the chrome fill. The mockup's letter-spacing is
//! recorded in `metrics::LABEL_TRACKING_EM`; iced text cannot track.

use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::container;
use iced::widget::text::Wrapping;
use iced::{Background, Element, Font, Length, Padding, Theme, Widget as _};
use signex_i18n::UserText;
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::metrics::{
    TABLE_HEADER_HEIGHT, TABLE_HEADER_PAD_LEFT, TABLE_HEADER_PAD_RIGHT, TABLE_HEADER_TEXT,
};
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// `label` in capitals, for the locale's casing rules.
pub fn upper(label: Label<'_>) -> Label<'static> {
    UserText::new(label.as_str().to_uppercase()).into()
}

/// Padding inside a header cell.
pub fn padding() -> Padding {
    Padding {
        left: TABLE_HEADER_PAD_LEFT,
        right: TABLE_HEADER_PAD_RIGHT,
        ..Padding::ZERO
    }
}

/// A header cell showing `label` upper-cased.
pub fn table_header<'a, M: 'a>(
    tokens: &ThemeTokens,
    label: impl Into<Label<'a>>,
) -> Element<'a, M> {
    table_header_sized(tokens, label, Length::Shrink)
}

/// [`table_header`] in a column of `width`, so the cells line up with the
/// rows under them.
pub fn table_header_sized<'a, M: 'a>(
    tokens: &ThemeTokens,
    label: impl Into<Label<'a>>,
    width: Length,
) -> Element<'a, M> {
    let ink = resolve(tokens).ink3;
    let chrome = ti(tokens.toolbar_bg);
    container(
        text(upper(label.into()))
            .size(TABLE_HEADER_TEXT)
            .color(ink)
            .font(Font {
                weight: Weight::Medium,
                ..signex_widgets::ui_font::regular()
            })
            .wrapping(Wrapping::None),
    )
    .width(width)
    .height(Length::Fixed(TABLE_HEADER_HEIGHT))
    .padding(padding())
    .align_y(Vertical::Center)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(chrome)),
        ..container::Style::default()
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{lay_out_texts, root_size};
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The label is drawn in capitals and the cell is 25px high.
    #[test]
    fn the_header_is_upper_case_and_25_high() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let window = iced::Size::new(200.0, 100.0);
            let laid = lay_out_texts(table_header::<()>(&t, UserText::new("Net name")), window);
            assert_eq!(laid[0].text, "NET NAME", "{id:?}");
            assert!((laid[0].bounds.x - 6.0).abs() < 0.5, "{id:?}");
            let size = root_size(table_header::<()>(&t, UserText::new("Net")), window);
            assert!((size.height - 25.0).abs() < 0.5, "{id:?} {size:?}");
        }
    }

    /// The ink is the muted `ink3` token, not the body ink.
    #[test]
    fn the_header_ink_is_muted() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            assert_ne!(resolve(&t).ink3, ti(t.text), "{id:?}");
        }
    }
}
