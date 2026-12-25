//! The confirm box (quit, close project, file changed on disk, remove,
//! recover), built on [`super::modal`]: a message, a list of choices and the
//! default. The surface describes it as data; the kit draws it and registers
//! its Esc (the cancel choice) and Enter (the default choice).

use iced::Element;
use iced::Widget as _;
use iced::widget::text::Wrapping;
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::dialog_footer::FooterKind;
use super::modal::{ModalKeys, ModalSize, ModalSpec, modal};
use crate::styles::TypeScale;
use crate::styles::ti;

const TS: TypeScale = TypeScale::DEFAULT;

/// One choice of a confirm.
pub struct Choice<'a, M> {
    pub label: Label<'a>,
    /// The footer slot and look: Cancel, Apply, Primary, Secondary or Danger.
    pub kind: FooterKind,
    pub on_press: M,
}

/// What a confirm asks.
pub struct Confirm<'a, M> {
    pub id: &'static str,
    pub title: Label<'a>,
    pub message: Label<'a>,
    /// The choices; exactly one has [`FooterKind::Cancel`], which Esc and the
    /// close button send.
    pub choices: Vec<Choice<'a, M>>,
    /// What Enter does: the index of a choice in `choices`, or `None` to
    /// swallow Enter (a destructive confirm never runs on Enter).
    pub default: Option<usize>,
}

impl<'a, M: Clone> Confirm<'a, M> {
    /// The cancel choice's message.
    fn cancel(&self) -> Option<M> {
        self.choices
            .iter()
            .find(|c| c.kind == FooterKind::Cancel)
            .map(|c| c.on_press.clone())
    }

    /// The modal spec of this confirm. `None` when it has no cancel choice,
    /// which a confirm must have.
    pub fn spec(self) -> Option<ModalSpec<'a, M>> {
        let close = self.cancel()?;
        let enter = self
            .default
            .and_then(|i| self.choices.get(i))
            .map(|c| c.on_press.clone());
        let mut spec = ModalSpec::new(self.id, self.title, ModalSize::Small, close);
        spec.enter = enter;
        for choice in self.choices {
            spec = spec.action(choice.kind, choice.label, Some(choice.on_press));
        }
        Some(spec)
    }

    /// The keys to register while the confirm is open.
    pub fn keys(&self) -> Option<ModalKeys<M>> {
        let escape = self.cancel()?;
        let enter = self
            .default
            .and_then(|i| self.choices.get(i))
            .map(|c| c.on_press.clone());
        Some(ModalKeys {
            id: self.id,
            escape,
            enter,
        })
    }
}

/// The confirm over the window. Draws nothing for a confirm without a cancel
/// choice, so a misbuilt one is caught by [`Confirm::keys`] being `None`.
pub fn confirm<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    confirm: Confirm<'a, M>,
) -> Option<Element<'a, M>> {
    confirm_greying(tokens, confirm, None)
}

/// [`confirm`] with the choices of kind `greyed` drawn greyed: they take no
/// click (an answer guard, #3320). Their keys are unchanged; a confirm that
/// greys its default has none.
pub(crate) fn confirm_greying<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    confirm: Confirm<'a, M>,
    greyed: Option<FooterKind>,
) -> Option<Element<'a, M>> {
    let message = confirm.message.clone();
    let body = text(message)
        .size(TS.body)
        .color(ti(tokens.text))
        .wrapping(Wrapping::Word)
        .boxed();
    let mut spec = confirm.spec()?;
    for action in &mut spec.actions {
        if Some(action.kind) == greyed {
            action.on_press = None;
        }
    }
    Some(modal(tokens, spec, body, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    fn u(s: &'static str) -> Label<'static> {
        UserText::new(s).into()
    }

    fn quit<'a>() -> Confirm<'a, u8> {
        Confirm {
            id: "quit",
            title: u("Quit Signex?"),
            message: u("Unsaved changes will be lost."),
            choices: vec![
                Choice {
                    label: u("Quit"),
                    kind: FooterKind::Danger,
                    on_press: 2,
                },
                Choice {
                    label: u("Save All"),
                    kind: FooterKind::Primary,
                    on_press: 1,
                },
                Choice {
                    label: u("Cancel"),
                    kind: FooterKind::Cancel,
                    on_press: 0,
                },
            ],
            default: Some(1),
        }
    }

    /// Esc is the cancel choice, Enter the default; with no default Enter is
    /// swallowed; without a cancel choice there is no confirm.
    #[test]
    fn esc_is_cancel_and_enter_is_the_default() {
        let keys = quit().keys().expect("has a cancel choice");
        assert_eq!((keys.escape, keys.enter), (0, Some(1)));
        let mut destructive = quit();
        destructive.default = None;
        assert_eq!(destructive.keys().expect("keys").enter, None);
        let mut headless = quit();
        headless.choices.retain(|c| c.kind != FooterKind::Cancel);
        assert!(headless.keys().is_none() && headless.spec().is_none());
    }

    /// The message shows, the destructive choice is left of Cancel, and the
    /// primary is rightmost.
    #[test]
    fn the_choices_follow_the_footer_order() {
        let window = iced::Size::new(800.0, 600.0);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let laid = lay_out_texts(confirm(&t, quit()).expect("confirm"), window);
            let x = |s: &str| find(&laid, s).bounds.x;
            assert!(
                find(&laid, "Unsaved changes will be lost.").bounds.y > 0.0,
                "{id:?}"
            );
            assert!(x("Quit") < x("Cancel"), "{id:?}");
            assert!(x("Cancel") < x("Save All"), "{id:?}");
        }
    }
}
