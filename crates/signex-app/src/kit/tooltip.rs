//! The tooltip: an opaque floating card (the `raised` fill, a border token,
//! the shadow token), kept inside the window so it never runs off an edge.
//! A see-through tooltip is unreadable over the rows it floats on.

use iced::widget::container;
use iced::widget::tooltip::Position;
use iced::{Background, Border, Element, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::metrics::{TOOLTIP_GAP, TOOLTIP_PAD_X, TOOLTIP_PAD_Y};
use crate::styles::radii::Radii;
use crate::styles::tokens::resolve;
use crate::styles::{TypeScale, floating_shadow, ti};

const TS: TypeScale = TypeScale::DEFAULT;

/// The opaque fill, border and shadow of a tooltip.
pub fn style(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let (bg, ink, line) = (resolve(tokens).raised, ti(tokens.text), ti(tokens.border));
    let shadow = floating_shadow(tokens);
    move |_: &Theme| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(ink),
        border: Border {
            width: 1.0,
            color: line,
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// Padding inside a tooltip.
pub fn padding() -> Padding {
    Padding::from([TOOLTIP_PAD_Y, TOOLTIP_PAD_X])
}

/// `content` with `hint` shown at `position` on hover.
pub fn tooltip<'a, M: 'a>(
    tokens: &ThemeTokens,
    content: Element<'a, M>,
    hint: impl Into<Label<'a>>,
    position: Position,
) -> Element<'a, M> {
    let tip = container(text(hint).size(TS.caption).color(ti(tokens.text)))
        .padding(padding())
        .style(style(tokens));
    signex_widgets::tooltip(content, tip, position)
        .gap(TOOLTIP_GAP)
        .snap_within_viewport(true)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The tip is an opaque card in the `raised` token with a shadow, on both
    /// themes.
    #[test]
    fn the_tooltip_is_opaque_with_a_shadow() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let s = style(&t)(&Theme::Dark);
            let Some(Background::Color(fill)) = s.background else {
                panic!("{id:?}: no fill");
            };
            assert_eq!(fill, resolve(&t).raised, "{id:?}");
            assert_eq!(fill.a, 1.0, "{id:?}: the fill is opaque");
            assert_eq!(s.border.color, ti(t.border), "{id:?}");
            assert!(s.shadow.blur_radius > 0.0, "{id:?}");
        }
        assert_eq!(padding(), Padding::from([3.0, 8.0]));
    }
}
