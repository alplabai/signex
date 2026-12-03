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

/// Splits a hint "Enter apply · Esc cancel" into `(key, action)` pairs: the
/// first word of each segment is the key, the rest its action.
pub fn hint_parts(hint: &str) -> Vec<(&str, &str)> {
    hint.split(" · ")
        .map(|seg| seg.split_once(' ').unwrap_or((seg, "")))
        .collect()
}

/// A hint line: each key as a [`key_cap`], its action as caption text in
/// `ink`, the pairs joined by a middle dot (mockup `.small` with `.kc`).
pub fn key_hint<'a, M: 'a>(tokens: &ThemeTokens, hint: &str, ink: iced::Color) -> Element<'a, M> {
    let gap = crate::styles::Spacing::DEFAULT.xs;
    let caption = crate::styles::TypeScale::DEFAULT.caption;
    let mut line = iced::widget::Row::<Element<'a, M>>::new()
        .spacing(gap)
        .align_y(iced::Alignment::Center);
    for (i, (key, action)) in hint_parts(hint).into_iter().enumerate() {
        let part = |s: &str| {
            text(signex_i18n::UserText::new(s.to_owned()))
                .size(caption)
                .color(ink)
                .wrapping(Wrapping::None)
        };
        if i > 0 {
            line = line.push(part("·").boxed());
        }
        line = line.push(key_cap(tokens, signex_i18n::UserText::new(key.to_owned())));
        if !action.is_empty() {
            line = line.push(part(action).boxed());
        }
    }
    line.boxed()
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

    /// A hint line splits into one cap and one action per segment, keys in
    /// the case the locale wrote them.
    #[test]
    fn a_hint_splits_into_keys_and_actions() {
        assert_eq!(
            hint_parts("Enter apply · Esc cancel · Tab next field"),
            [("Enter", "apply"), ("Esc", "cancel"), ("Tab", "next field")]
        );
        assert_eq!(hint_parts("Esc"), [("Esc", "")]);
    }
}
