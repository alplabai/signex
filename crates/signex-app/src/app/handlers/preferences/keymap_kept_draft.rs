//! The keyboard shortcuts draft kept from a failed write (#3325) is unsaved
//! work: the Exit confirm lists it, and its Discard All drops it. It is kept
//! when the write fails while Preferences is closed, or when a quit waited
//! for the write and it failed or was still running at the limit; the
//! second may happen with Preferences open.

use iced::Task;
use signex_i18n::{RenderTranslatable, Translatable, shortcut_ids as sids};

use crate::app::{Message, Signex};
use crate::keymap::KeymapEditorModel;

impl Signex {
    /// Is a keyboard shortcuts draft kept for the next open of Preferences?
    pub(crate) fn has_kept_keymap_draft(&self) -> bool {
        self.ui_state.preferences_pages.keymap_draft_kept
    }

    /// Drop the kept draft: the page goes back to the live set, without the
    /// not-saved banner. Does nothing when no draft is kept.
    pub(crate) fn discard_kept_keymap_draft(&mut self) {
        if !std::mem::take(&mut self.ui_state.preferences_pages.keymap_draft_kept) {
            return;
        }
        self.ui_state.preferences_keymap_editor =
            KeymapEditorModel::new(self.ui_state.keymap_profiles.clone());
        self.ui_state.preferences_pages.keymap_not_saved = None;
        crate::diagnostics::log_info("Exit: the unsaved keyboard shortcuts were discarded");
    }

    /// A quit waited for the keymap write and it did not save
    /// (`PreferencesMsg::KeymapWriteNotSavedAtQuit`): keep the page's edits
    /// and ask again, so the Exit confirm lists them. Works whether the
    /// write's result arrived first or is still to come. A later quit does
    /// not wait for that write again. Edits discarded while it ran are not
    /// kept. Once the main window has closed the quit's last round exits on
    /// its own, so nothing is asked.
    pub(crate) fn keep_keymap_draft_at_quit(&mut self) -> Task<Message> {
        // The wait is over: its unsaved mark (#3991) is not read again.
        self.ui_state.quit_wait_unsaved = None;
        if !self.ui_state.main_window_opened {
            return Task::none();
        }
        let ui = &mut self.ui_state;
        let keep = match ui.preferences_keymap_writing.as_mut() {
            Some(writing) => {
                writing.quit_gave_up = true;
                !writing.discard_after
            }
            None => ui
                .preferences_keymap_editor
                .differs_from(&ui.keymap_profiles),
        };
        if keep {
            ui.preferences_pages.keymap_draft_kept = true;
            crate::diagnostics::log_warning(
                Translatable::new(sids::PREF_KEYMAP_QUIT_KEPT).render_en_us(),
            );
        }
        self.handle_app_quit_requested()
    }
}
