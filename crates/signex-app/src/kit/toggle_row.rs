//! A switch row (mockup row 223's `.tg`): the label, the key that toggles
//! it as a [`key_cap`] when it has one, and the switch at the right end. A
//! sub-row (`.tg.sub`) is indented under its parent and drawn in the muted
//! ink; a row that cannot be switched now is faded and takes no press, and
//! a hover on it says why.

use iced::widget::text::Wrapping;
use iced::widget::tooltip::Position;
use iced::widget::{Row, container};
use iced::{Alignment, Element, Length, Padding, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, ToggleSwitchStyle, text, toggle_switch};

use super::key_cap::key_cap;
use super::metrics::{TOGGLE_ROW_HEIGHT, TOGGLE_SUB_INDENT};
use super::tooltip::tooltip;
use crate::styles::tokens::{accent, on_accent, resolve};
use crate::styles::{Spacing, TypeScale, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// What a switch row shows.
pub struct ToggleRow<'a, M> {
    pub label: Label<'a>,
    /// The key shown beside the label, as the active profile spells it.
    pub key: Option<String>,
    pub is_on: bool,
    /// Indented under the row above, in the muted ink.
    pub is_sub: bool,
    /// The flipped value's message; `None` while it cannot be switched.
    pub on_toggle: Option<M>,
    /// Why it cannot be switched, shown on hover while `on_toggle` is
    /// `None`.
    pub reason: Option<Label<'a>>,
}

impl<'a, M> ToggleRow<'a, M> {
    /// A row of `label` at `is_on`, switched by `on_toggle`.
    pub fn new(label: impl Into<Label<'a>>, is_on: bool, on_toggle: Option<M>) -> Self {
        Self {
            label: label.into(),
            key: None,
            is_on,
            is_sub: false,
            on_toggle,
            reason: None,
        }
    }

    /// The row with its key shown.
    pub fn key(mut self, key: String) -> Self {
        self.key = (!key.is_empty()).then_some(key);
        self
    }

    /// The row indented under its parent.
    pub fn sub(mut self) -> Self {
        self.is_sub = true;
        self
    }

    /// Why the row cannot be switched now.
    pub fn reason(mut self, reason: impl Into<Label<'a>>) -> Self {
        self.reason = Some(reason.into());
        self
    }
}

/// The switch's colours: the accent on, the strong line off.
pub fn switch_style(tokens: &ThemeTokens) -> ToggleSwitchStyle {
    ToggleSwitchStyle::new(
        accent(tokens),
        resolve(tokens).line_strong,
        on_accent(tokens),
    )
}

/// The row as one line of [`TOGGLE_ROW_HEIGHT`].
pub fn toggle_row<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    row: ToggleRow<'a, M>,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let enabled = row.on_toggle.is_some();
    let ink = if row.is_sub || !enabled {
        r.ink3
    } else {
        ti(tokens.text)
    };
    let mut line = Row::<Element<'a, M>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .height(Length::Fixed(TOGGLE_ROW_HEIGHT))
        .push(
            container(
                text(row.label)
                    .size(TS.body)
                    .color(ink)
                    .wrapping(Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true)
            .boxed(),
        );
    if let Some(key) = row.key {
        line = line.push(key_cap(tokens, signex_i18n::UserText::new(key)));
    }
    line = line.push(toggle_switch(
        row.is_on,
        switch_style(tokens),
        row.on_toggle,
    ));
    let indent = if row.is_sub { TOGGLE_SUB_INDENT } else { 0.0 };
    let body = container(line)
        .padding(Padding {
            left: indent,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .boxed();
    match row.reason.filter(|_| !enabled) {
        Some(reason) => tooltip(body, reason, tokens, Position::Bottom),
        None => body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts, messages_on_click};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const WINDOW: iced::Size = iced::Size::new(300.0, 40.0);

    /// The label, then the key cap, on one line of the row height, in both
    /// Graphite themes.
    #[test]
    fn the_label_and_its_key_share_the_line() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let row = ToggleRow::new(UserText::new("Show length gauge"), true, Some(()))
                .key("Shift+L".to_string());
            let laid = lay_out_texts(toggle_row(&t, row), WINDOW);
            let label = find(&laid, "Show length gauge").bounds;
            let key = find(&laid, "Shift+L").bounds;
            assert!(key.x > label.x, "{id:?}");
            assert!((key.center_y() - label.center_y()).abs() < 2.0, "{id:?}");
        }
    }

    /// A sub-row starts further in than a row.
    #[test]
    fn a_sub_row_is_indented() {
        let t = theme_tokens(ThemeId::GraphiteLight);
        let x = |row: ToggleRow<'static, ()>| {
            find(&lay_out_texts(toggle_row(&t, row), WINDOW), "Reduce")
                .bounds
                .x
        };
        let plain = x(ToggleRow::new(UserText::new("Reduce"), false, Some(())));
        let sub = x(ToggleRow::new(UserText::new("Reduce"), false, Some(())).sub());
        assert!(sub > plain + 1.0, "{plain} {sub}");
    }

    /// A row with no message takes no press.
    #[test]
    fn a_row_that_cannot_be_switched_sends_nothing() {
        let t = theme_tokens(ThemeId::GraphiteLight);
        let row: ToggleRow<'static, ()> =
            ToggleRow::new(UserText::new("Reduce"), false, None).reason(UserText::new("Why"));
        assert!(messages_on_click(toggle_row(&t, row), WINDOW, "Reduce").is_empty());
    }
}
