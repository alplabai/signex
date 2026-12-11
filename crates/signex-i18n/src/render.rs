//! Rendering a [`Translatable`] (epic #2053, decision 4): the ids crate holds
//! the value, this crate supplies the [`I18n`] that renders it.

use std::sync::{Arc, OnceLock};

use crate::catalog::EN_US;
use crate::i18n::I18n;
use crate::{Arg, Localized, MessageId, MessageRenderer, Translatable};

impl MessageRenderer for I18n {
    fn message_plain(&self, id: MessageId, args: &[(&str, Arg)]) -> String {
        I18n::message_plain(self, id, args)
    }
}

/// The en-US catalog the launch installed for off-screen text; set once,
/// never edited.
static OFF_SCREEN: OnceLock<Arc<I18n>> = OnceLock::new();

impl I18n {
    /// Install `i18n`, an en-US catalog built with the launch's product
    /// name and extension messages, as the one [`Self::off_screen`] hands
    /// out. Once per process, at launch: `false`, and nothing installed,
    /// when one already is or `i18n` is not en-US.
    pub fn install_off_screen(i18n: I18n) -> bool {
        i18n.locale() == EN_US && OFF_SCREEN.set(Arc::new(i18n)).is_ok()
    }

    /// The en-US catalog for output that leaves the screen (logs, files,
    /// agent replies): the one the launch installed, else [`Self::en_us`].
    pub fn off_screen() -> Arc<Self> {
        OFF_SCREEN.get().map_or_else(Self::en_us, Arc::clone)
    }
}

/// The renderings of a [`Translatable`] that need this crate: a widget's
/// [`Localized`], and en-US for output that leaves the screen. Import it
/// where those are called; [`Translatable::render`] needs no import.
pub trait RenderTranslatable {
    /// [`Translatable::render`] for a widget.
    fn localized(&self, i18n: &I18n) -> Localized;

    /// [`Translatable::render`] in en-US, for output that leaves the screen:
    /// with [`I18n::off_screen`], so it names the launch's product.
    fn render_en_us(&self) -> String;
}

impl RenderTranslatable for Translatable {
    fn localized(&self, i18n: &I18n) -> Localized {
        Localized::new(self.render(i18n))
    }

    fn render_en_us(&self) -> String {
        self.render(&I18n::off_screen())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LanguagePref, UserText, ids};

    fn pseudo() -> I18n {
        I18n::new(&LanguagePref::Locale("en-XA".to_owned()))
    }

    #[test]
    fn render_fills_the_arguments_without_isolation_marks() {
        let text =
            Translatable::new(ids::NOTICE_LIBRARY_READ_ONLY_DETAIL).arg("library", "Basic Parts");
        assert_eq!(
            text.render_en_us(),
            "The library \"Basic Parts\" ships with Signex and is not editable."
        );
        assert_eq!(text.id(), Some(ids::NOTICE_LIBRARY_READ_ONLY_DETAIL));
    }

    #[test]
    fn render_follows_the_language_it_is_given() {
        let text = Translatable::new(ids::NOTICE_SAVE_FAILED);
        let shown = text.render(&pseudo());
        assert_ne!(shown, "Save Failed");
        assert_eq!(text.render_en_us(), "Save Failed");
    }

    /// #2059: `t!`, `message` and `message_plain` render a nested message
    /// argument too, in their own language, never as its id.
    #[test]
    fn every_render_path_renders_a_nested_message() {
        let en = I18n::en_us();
        let project = || Translatable::new(crate::menu_ids::MENU_PROJECT);
        let shown = crate::t!(en, ids::NOTICE_MENU_PATH, "menu" => project(), "row" => "Run")
            .into_string()
            .replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(shown, "Project \u{25B8} Run");
        let args = [("menu", Arg::from(project())), ("row", Arg::from("Run"))];
        assert_eq!(
            en.message_plain(ids::NOTICE_MENU_PATH, &args),
            "Project \u{25B8} Run"
        );
        let xa = pseudo().message_plain(ids::NOTICE_MENU_PATH, &args);
        assert!(!xa.contains("menu-project"), "{xa}");
        // Mockup row 144a: the path and its nested menu are each bracketed.
        let menu = pseudo().message_plain(crate::menu_ids::MENU_PROJECT, &[]);
        assert!(
            xa.strip_prefix('[')
                .is_some_and(|inner| inner.starts_with(&menu)),
            "{xa}"
        );
    }

    /// Off-screen text stays en-US: a catalog in another language is not
    /// installed for it. (The installed case is `tests/off_screen.rs`, in a
    /// process of its own.)
    #[test]
    fn a_catalog_in_another_language_is_not_installed_off_screen() {
        assert!(!I18n::install_off_screen(pseudo()));
        assert_eq!(I18n::off_screen().locale(), EN_US);
    }

    #[test]
    fn verbatim_text_passes_through_in_every_language() {
        let line = "Permission denied (os error 13): C:\\Projekt\\ü.snxsch";
        let text = Translatable::from(UserText::new(line)).arg("ignored", "x");
        assert_eq!(text.render(&pseudo()), line);
        assert_eq!(text.render_en_us(), line);
        assert_eq!(text.id(), None);
    }
}
