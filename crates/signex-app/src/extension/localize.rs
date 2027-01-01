//! The installed extensions' `.ftl` files in the app's message catalog
//! (#2495): every `I18n` the app builds for a language carries them, so an
//! extension's titles and labels follow a language switch.

use std::sync::Arc;

use signex_i18n::{ExtensionMessages, I18n, LanguagePref};

use super::ExtensionHost;
use crate::app::Signex;

impl ExtensionHost {
    /// Every message file the installed extensions ship, in install order.
    pub fn message_files(&self) -> Vec<ExtensionMessages> {
        self.points()
            .flat_map(|points| points.messages.files().iter().copied())
            .collect()
    }

    /// The built-in messages for `pref` with the installed extensions'.
    pub(crate) fn i18n_for(&self, pref: &LanguagePref) -> I18n {
        I18n::new(pref).with_extension_messages(&self.message_files())
    }
}

impl Signex {
    /// The catalog for `pref`, with the installed extensions' messages.
    pub(crate) fn i18n_for(&self, pref: &LanguagePref) -> I18n {
        let i18n = self.extensions.i18n_for(pref);
        // The launch's product name wins over the built-in term; an
        // extension's messages cannot define it (#2958).
        if self.ui_state.branding.is_default() {
            i18n
        } else {
            i18n.with_brand_name(&self.ui_state.branding.product_name)
        }
    }

    /// The en-US catalog with this launch's product name and extension
    /// messages, for text that leaves the screen (`I18n::off_screen`).
    pub(crate) fn off_screen_i18n(&self) -> I18n {
        self.i18n_for(&LanguagePref::Locale("en-US".to_owned()))
    }

    /// Rebuild the catalog in force with the installed extensions' messages,
    /// and what was rendered from it at boot (the keymap's labels, the panel
    /// context). Called by `with_extensions` when an extension ships
    /// messages.
    pub(crate) fn relocalize_for_extensions(&mut self) {
        let next = Arc::new(self.i18n_for(self.ui_state.i18n.pref()));
        self.ui_state.i18n = next;
        self.ui_state.active_keymap =
            Arc::new(self.ui_state.active_keymap.labelled_in(&self.ui_state.i18n));
        self.document_view.panel_ctx.i18n = Arc::clone(&self.ui_state.i18n);
        self.ui_state.refresh_shortcut_sections();
        self.ui_state.refresh_menu_row_width();
    }
}
