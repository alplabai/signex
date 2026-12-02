//! A key cap (mockup `kbd`): 10px mono text, 0 4 padding, the sunken fill,
//! a hairline border and the key radius. The looks are
//! [`crate::styles::key_cap`].

use iced::widget::container;
use iced::widget::text::Wrapping;
use iced::{Element, Font, Padding, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::metrics::{KEY_CAP_PAD_X, KEY_CAP_TEXT};

/// Padding inside a key cap.
pub fn padding() -> Padding {
    Padding::from([0.0, KEY_CAP_PAD_X])
}

/// A key cap showing `key`.
pub fn key_cap<'a, M: 'a>(tokens: &ThemeTokens, key: impl Into<Label<'a>>) -> Element<'a, M> {
    container(
        text(key)
            .size(KEY_CAP_TEXT)
            .font(Font::MONOSPACE)
            .wrapping(Wrapping::None),
    )
    .padding(padding())
    .style(crate::styles::key_cap(tokens))
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use crate::styles::tokens::resolve;
    use iced::{Background, Theme};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// A cap is the sunken fill with a `line-soft` border at the key radius,
    /// its text 10px, padded 4px at each side.
    #[test]
    fn a_key_cap_follows_the_mockup() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let r = resolve(&t);
            let s = crate::styles::key_cap(&t)(&Theme::Dark);
            assert_eq!(s.background, Some(Background::Color(r.sunken)), "{id:?}");
            assert_eq!(s.border.color, r.line_soft, "{id:?}");
            assert_eq!(s.border.radius, 4.0.into(), "{id:?}");
            let laid = lay_out_texts(
                key_cap::<()>(&t, UserText::new("Ctrl")),
                iced::Size::new(200.0, 60.0),
            );
            let cap = find(&laid, "Ctrl");
            assert!((cap.bounds.x - 4.0).abs() < 0.5, "{id:?} {cap:?}");
        }
        assert_eq!(padding(), Padding::from([0.0, 4.0]));
    }
}
