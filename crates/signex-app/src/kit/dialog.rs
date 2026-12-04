//! The dialog scaffold: [`super::modal`] plus the optional preview split.
//! There is one way to build a dialog; this is the data-to-view wrapper a
//! surface fills in: its [`ModalSpec`], its body, and a preview pane if it
//! has one. A dialog with a preview is a large modal.

use iced::Element;
use signex_types::theme::ThemeTokens;

use super::modal::{ModalKeys, ModalSize, ModalSpec, modal, modal_card};

/// What a dialog shows.
pub struct Dialog<'a, M> {
    pub spec: ModalSpec<'a, M>,
    pub body: Element<'a, M>,
    /// The pane at the right of the body (a print or export preview).
    pub preview: Option<Element<'a, M>>,
}

impl<'a, M: Clone> Dialog<'a, M> {
    /// The keys to register while the dialog is open.
    pub fn keys(&self) -> ModalKeys<M> {
        self.spec.keys()
    }

    /// The spec, in the large class when there is a preview to fit.
    fn classed(mut self) -> Self {
        if self.preview.is_some() {
            self.spec.size = ModalSize::Large;
        }
        self
    }
}

/// The dialog over the window: backdrop, centred card, footer in the D5 order.
pub fn dialog<'a, M: Clone + 'a>(tokens: &ThemeTokens, dialog: Dialog<'a, M>) -> Element<'a, M> {
    let Dialog {
        spec,
        body,
        preview,
    } = dialog.classed();
    modal(tokens, spec, body, preview)
}

/// The dialog's card alone, for a dialog that has a window of its own.
pub fn dialog_card<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    dialog: Dialog<'a, M>,
) -> Element<'a, M> {
    let Dialog {
        spec,
        body,
        preview,
    } = dialog.classed();
    modal_card(tokens, spec, body, preview)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::dialog_footer::FooterKind;
    use crate::layout_probe::{find, lay_out_texts};
    use iced::Widget as _;
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};
    use signex_widgets::{Label, text};

    fn u(s: &'static str) -> Label<'static> {
        UserText::new(s).into()
    }

    fn view(preview: bool) -> Dialog<'static, u8> {
        Dialog {
            spec: ModalSpec::new("export", u("Export"), ModalSize::Medium, 0)
                .on_enter(1)
                .action(FooterKind::Primary, u("Export now"), Some(1))
                .action(FooterKind::Cancel, u("Cancel"), Some(0)),
            body: text(u("options")).boxed(),
            preview: preview.then(|| text(u("preview")).boxed()),
        }
    }

    /// The footer sits under the body and shows Cancel before the primary;
    /// a preview pane splits the body and makes the dialog large.
    #[test]
    fn footer_present_and_the_preview_splits_the_body() {
        let window = iced::Size::new(1200.0, 800.0);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let plain = lay_out_texts(dialog(&t, view(false)), window);
            assert!(
                find(&plain, "Export now").bounds.y > find(&plain, "options").bounds.y,
                "{id:?}"
            );
            assert!(
                find(&plain, "Cancel").bounds.x < find(&plain, "Export now").bounds.x,
                "{id:?}"
            );
            assert!(plain.iter().all(|l| l.text != "preview"), "{id:?}");
            let split = lay_out_texts(dialog(&t, view(true)), window);
            assert!(
                find(&split, "preview").bounds.x > find(&split, "options").bounds.x,
                "{id:?}"
            );
        }
        assert_eq!(view(false).keys().escape, 0);
    }
}
