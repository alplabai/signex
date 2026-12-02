//! The dialog footer of mockup v16's `.dlg-foot` (decision D5): secondary
//! actions and a note at the left, then a spacer, then Cancel (or Close),
//! Apply and the primary action at the right. A destructive action is
//! styled danger and stays at the left. The row is 8px apart, padded
//! `--sp-m` by `--sp-l`, on the chrome fill under a `line-soft` hairline.
//!
//! The caller lists the actions in any order; [`FooterKind`] decides the
//! side and the order.

use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Background, Element, Length, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text};

use super::metrics::DIALOG_FOOTER_GAP;
use super::{button as kit_button, divider};
use crate::styles::{Spacing, TypeScale, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// The height of the footer row: the hairline, the padding and a button.
/// Window sizing reads this, so the two cannot drift apart.
pub const HEIGHT: f32 = super::metrics::DIVIDER_THICKNESS
    + 2.0 * SP.m
    + super::metrics::BUTTON_HEIGHT;

/// What an action is, which fixes its side, its place and its look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FooterKind {
    /// An extra action at the left ("Open Folder", "Template").
    Secondary,
    /// A destructive action at the left ("Uninstall"), styled danger.
    Danger,
    /// Cancel or Close: the first of the right group.
    Cancel,
    /// Apply: between Cancel and the primary action.
    Apply,
    /// The dialog's main action: the last, at the right edge.
    Primary,
}

impl FooterKind {
    /// Whether the action sits in the right group.
    pub fn is_right(self) -> bool {
        matches!(self, Self::Cancel | Self::Apply | Self::Primary)
    }
}

/// One footer button. Without `on_press` it is disabled.
pub struct FooterAction<'a, M> {
    pub kind: FooterKind,
    pub label: Label<'a>,
    pub on_press: Option<M>,
}

/// The actions at the left, then at the right, each in footer order: the
/// left group keeps the caller's order, the right group is Cancel, Apply,
/// Primary.
pub fn arranged<'a, M>(
    actions: Vec<FooterAction<'a, M>>,
) -> (Vec<FooterAction<'a, M>>, Vec<FooterAction<'a, M>>) {
    let (mut right, left): (Vec<_>, Vec<_>) = actions.into_iter().partition(|a| a.kind.is_right());
    right.sort_by_key(|a| a.kind);
    (left, right)
}

/// The look of a footer button of `kind`.
fn look(
    tokens: &ThemeTokens,
    kind: FooterKind,
) -> Box<dyn Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style> {
    match kind {
        FooterKind::Primary => Box::new(kit_button::primary(tokens)),
        FooterKind::Danger => Box::new(kit_button::danger(tokens)),
        FooterKind::Secondary | FooterKind::Cancel | FooterKind::Apply => {
            Box::new(kit_button::secondary(tokens))
        }
    }
}

fn action_button<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    action: FooterAction<'a, M>,
) -> Element<'a, M> {
    let size = kit_button::size(false);
    button(text(action.label).size(TS.body))
        .height(size.height)
        .padding(size.padding)
        .on_press_maybe(action.on_press)
        .style(look(tokens, action.kind))
        .boxed()
}

/// The footer row. `note` is a caption beside the left actions.
pub fn dialog_footer<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    actions: Vec<FooterAction<'a, M>>,
    note: Option<Label<'a>>,
) -> Element<'a, M> {
    let (left, right) = arranged(actions);
    let mut line = Row::<Element<'a, M>>::new()
        .spacing(DIALOG_FOOTER_GAP)
        .align_y(Alignment::Center)
        .padding(Padding::from([SP.m, SP.l]));
    for action in left {
        line = line.push(action_button(tokens, action));
    }
    if let Some(note) = note {
        line = line.push(
            text(note)
                .size(TS.caption)
                .color(crate::styles::tokens::resolve(tokens).ink3)
                .boxed(),
        );
    }
    line = line.push(Space::new().width(Length::Fill).boxed());
    for action in right {
        line = line.push(action_button(tokens, action));
    }
    let chrome = ti(tokens.toolbar_bg);
    let body = container(line)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(chrome)),
            ..container::Style::default()
        });
    Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .push(divider::horizontal(tokens))
        .push(body.boxed())
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use crate::styles::tokens::resolve;
    use iced::widget::button::Status;
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

    fn action(kind: FooterKind, label: &'static str) -> FooterAction<'static, ()> {
        FooterAction {
            kind,
            label: UserText::new(label).into(),
            on_press: Some(()),
        }
    }

    fn actions() -> Vec<FooterAction<'static, ()>> {
        vec![
            action(FooterKind::Primary, "Done"),
            action(FooterKind::Cancel, "Close"),
            action(FooterKind::Danger, "Uninstall"),
            action(FooterKind::Secondary, "Open Folder"),
            action(FooterKind::Apply, "Apply"),
        ]
    }

    /// Secondary and destructive actions stay left in the caller's order;
    /// the right group is Cancel, Apply, Primary.
    #[test]
    fn the_footer_order_is_the_mockups() {
        let (left, right) = arranged(actions());
        let names = |v: &[FooterAction<'static, ()>]| -> Vec<String> {
            v.iter().map(|a| a.label.as_str().to_owned()).collect()
        };
        assert_eq!(names(&left), ["Uninstall", "Open Folder"]);
        assert_eq!(names(&right), ["Close", "Apply", "Done"]);
    }

    /// Laid out, the left actions sit left of the right ones and the right
    /// group reads Close, Apply, Done from left to right.
    #[test]
    fn the_buttons_are_laid_out_in_that_order() {
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(
                dialog_footer(&t, actions(), None),
                iced::Size::new(700.0, 100.0),
            );
            let x = |s: &str| find(&laid, s).bounds.x;
            assert!(x("Uninstall") < x("Open Folder"), "{id:?}");
            assert!(x("Open Folder") < x("Close"), "{id:?}");
            assert!(x("Close") < x("Apply"), "{id:?}");
            assert!(x("Apply") < x("Done"), "{id:?}");
        }
    }

    /// The footer lays out as tall as [`HEIGHT`].
    #[test]
    fn the_footer_is_as_tall_as_its_constant() {
        for id in THEMES {
            let t = theme_tokens(id);
            let size = crate::layout_probe::root_size(
                dialog_footer(&t, actions(), None),
                iced::Size::new(700.0, 400.0),
            );
            assert!((size.height - HEIGHT).abs() < 0.5, "{id:?}: {}", size.height);
        }
    }

    /// Primary takes the primary token, destructive the danger look, and
    /// Cancel the secondary look.
    #[test]
    fn the_kinds_take_their_button_looks() {
        for id in THEMES {
            let t = theme_tokens(id);
            let r = resolve(&t);
            let at = |k| look(&t, k)(&Theme::Dark, Status::Active);
            let fill = |c| Some(Background::Color(c));
            assert_eq!(
                at(FooterKind::Primary).background,
                fill(r.primary),
                "{id:?}"
            );
            assert_eq!(
                at(FooterKind::Danger).background,
                fill(r.err_soft),
                "{id:?}"
            );
            assert_eq!(at(FooterKind::Danger).text_color, ti(t.error), "{id:?}");
            assert_eq!(at(FooterKind::Cancel).background, fill(r.field), "{id:?}");
            assert_eq!(
                at(FooterKind::Secondary).background,
                fill(r.field),
                "{id:?}"
            );
        }
    }
}
