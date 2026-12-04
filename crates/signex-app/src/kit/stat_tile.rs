//! A stat tile (mockup `.st-sum div`): a bordered box, 8 10 padding, a 20px
//! semibold value over an 11px muted label.

use iced::font::Weight;
use iced::widget::{Column, container};
use iced::{Border, Element, Font, Length, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::metrics::{STAT_LABEL_TEXT, STAT_PAD_X, STAT_PAD_Y, STAT_VALUE_TEXT};
use crate::styles::radii::Radii;
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// Padding inside a tile.
pub fn padding() -> Padding {
    Padding::from([STAT_PAD_Y, STAT_PAD_X])
}

/// Border and radius of a tile: the border token, the button radius (8).
pub fn style(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let line = ti(tokens.border);
    move |_: &Theme| container::Style {
        border: Border {
            width: 1.0,
            color: line,
            radius: Radii::GRAPHITE.button.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A tile showing `value` over `label`.
pub fn stat_tile<'a, M: 'a>(
    tokens: &ThemeTokens,
    value: impl Into<Label<'a>>,
    label: impl Into<Label<'a>>,
) -> Element<'a, M> {
    stat_tile_sized(tokens, value, label, Length::Shrink, Length::Shrink)
}

/// [`stat_tile`] of a given `width` and `height`; a grid gives `Fill` so the
/// tiles of a row share one height.
pub fn stat_tile_sized<'a, M: 'a>(
    tokens: &ThemeTokens,
    value: impl Into<Label<'a>>,
    label: impl Into<Label<'a>>,
    width: Length,
    height: Length,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let body = Column::<Element<'a, M>>::new()
        .push(
            text(value)
                .size(STAT_VALUE_TEXT)
                .color(ti(tokens.text))
                .font(Font {
                    weight: Weight::Semibold,
                    ..signex_widgets::ui_font::regular()
                })
                .boxed(),
        )
        .push(text(label).size(STAT_LABEL_TEXT).color(r.ink3).boxed());
    container(body)
        .width(width)
        .height(height)
        .padding(padding())
        .style(style(tokens))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The value sits above the label, both inside the 10px side padding and
    /// 8px top padding; the box edge is the border token at radius 8.
    #[test]
    fn a_tile_follows_the_mockup() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let s = style(&t)(&Theme::Dark);
            assert_eq!(s.border.color, ti(t.border), "{id:?}");
            assert_eq!(s.border.radius, 8.0.into(), "{id:?}");
            let laid = lay_out_texts(
                stat_tile::<()>(&t, UserText::new("42"), UserText::new("Parts")),
                iced::Size::new(200.0, 100.0),
            );
            let (value, label) = (find(&laid, "42"), find(&laid, "Parts"));
            assert!((value.bounds.x - 10.0).abs() < 0.5, "{id:?} {value:?}");
            assert!((value.bounds.y - 8.0).abs() < 0.5, "{id:?} {value:?}");
            assert!(
                label.bounds.y >= value.bounds.y + value.bounds.height - 0.5,
                "{id:?}"
            );
        }
        assert_eq!(padding(), Padding::from([8.0, 10.0]));
    }
}
