//! A table column header (mockup `.th`): upper-case, 11.5px medium weight,
//! muted ink, 25px high on the chrome fill. The mockup's letter-spacing is
//! recorded in `metrics::LABEL_TRACKING_EM`; iced text cannot track.

use iced::alignment::{Horizontal, Vertical};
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
pub fn upper<'a>(label: impl Into<Label<'a>>) -> Label<'static> {
    UserText::new(label.into().as_str().to_uppercase()).into()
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
    header_cell(tokens, label.into(), width, padding(), Horizontal::Left)
}

/// A header cell with no side padding, aligned `align_x` in its column: for
/// a table whose rows bring their own edge inset, so the label starts or
/// ends exactly over the cell text under it.
pub fn table_header_flush<'a, M: 'a>(
    tokens: &ThemeTokens,
    label: impl Into<Label<'a>>,
    width: Length,
    align_x: Horizontal,
) -> Element<'a, M> {
    header_cell(tokens, label.into(), width, Padding::ZERO, align_x)
}

fn header_cell<'a, M: 'a>(
    tokens: &ThemeTokens,
    label: Label<'a>,
    width: Length,
    pad: Padding,
    align_x: Horizontal,
) -> Element<'a, M> {
    let ink = resolve(tokens).ink3;
    let chrome = ti(tokens.toolbar_bg);
    container(
        text(upper(label))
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
    .padding(pad)
    .align_x(align_x)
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

    /// A flush header starts at the cell edge, or ends at it when right
    /// aligned, so a number column lines up with its digits.
    #[test]
    fn a_flush_header_starts_or_ends_at_the_cell_edge() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let window = iced::Size::new(200.0, 100.0);
            let cell = |align| {
                let view = table_header_flush::<()>(
                    &t,
                    UserText::new("Pins"),
                    Length::Fixed(100.0),
                    align,
                );
                lay_out_texts(view, window)
            };
            let left = cell(Horizontal::Left);
            assert!(left[0].bounds.x.abs() < 0.5, "{id:?} {:?}", left[0].bounds);
            let right = cell(Horizontal::Right);
            let end = right[0].bounds.x + right[0].bounds.width;
            assert!((end - 100.0).abs() < 1.5, "{id:?} {:?}", right[0].bounds);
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
