//! A stat tile (mockup `.st-sum div`): a bordered box, 8 10 padding, a 20px
//! semibold value over an 11px muted label.

use iced::font::Weight;
use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Column, container};
use iced::{Background, Border, Color, Element, Font, Length, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::metrics::{
    COMPACT_LABEL_LINES, COMPACT_LINE, COMPACT_PAD_X, COMPACT_PAD_Y, STAT_LABEL_TEXT, STAT_PAD_X,
    STAT_PAD_Y, STAT_VALUE_TEXT,
};
use crate::styles::radii::Radii;
use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, Spacing, TypeScale, ti};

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

/// How a compact tile reads: its value's ink and the tile's fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// A count that does something: accent value.
    Link,
    /// A count above zero that needs work: warning value on the soft fill.
    Warn,
}

/// A compact tile (mockup `.tile`): a muted label over a medium mono value.
pub struct Compact<'a> {
    pub label: Label<'a>,
    pub value: Label<'a>,
    pub tone: Tone,
    /// The accent ring and label of a tile whose illustration callout is lit.
    pub hot: bool,
    /// The label may take a second line (`.k.wrap`).
    pub wraps: bool,
}

/// The height of every compact tile: the two-line label case, in whole
/// pixels so that the bottom border, like the top one, is one crisp row.
pub fn compact_height() -> f32 {
    let ts = TypeScale::DEFAULT;
    (2.0 * (HAIRLINE + COMPACT_PAD_Y)
        + COMPACT_LABEL_LINES * ts.caption * COMPACT_LINE
        + Spacing::DEFAULT.xs
        + ts.body * COMPACT_LINE)
        .round()
}

/// A compact tile of [`compact_height`], as wide as its cell.
pub fn compact_tile<'a, M: 'a>(tokens: &ThemeTokens, tile: Compact<'a>) -> Element<'a, M> {
    let Compact {
        label,
        value,
        tone,
        hot,
        wraps,
    } = tile;
    let ts = TypeScale::DEFAULT;
    let r = resolve(tokens);
    let value_ink = match tone {
        Tone::Warn => ti(tokens.warning),
        Tone::Link => r.accent_text,
        Tone::Plain => ti(tokens.text),
    };
    let label = text(label)
        .size(ts.caption)
        .color(if hot { r.accent_text } else { r.ink4 })
        .wrapping(if wraps {
            Wrapping::Word
        } else {
            Wrapping::None
        })
        .ellipsis(Ellipsis::End);
    let value = text(value)
        .size(ts.body)
        .font(Font {
            weight: Weight::Medium,
            ..crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
        })
        .color(value_ink)
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End);
    let body = Column::<Element<'a, M>>::new()
        .spacing(Spacing::DEFAULT.xs)
        .width(Length::Fill)
        .push(label.boxed())
        .push(value.boxed());
    let edge = if hot {
        ti(tokens.accent)
    } else if tone == Tone::Warn {
        Color::TRANSPARENT
    } else {
        r.line_soft
    };
    let fill = if tone == Tone::Warn {
        r.warn_soft
    } else {
        ti(tokens.panel_bg)
    };
    container(body)
        .padding([COMPACT_PAD_Y, COMPACT_PAD_X])
        .width(Length::Fill)
        .height(Length::Fixed(compact_height()))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                width: HAIRLINE,
                color: edge,
                radius: Radii::GRAPHITE.button.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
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
