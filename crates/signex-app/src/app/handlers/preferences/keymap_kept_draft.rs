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
        has_kept_keymap_draft(self)
    }

    /// Does a quit ask about a kept draft? Not about the one its Discard All
    /// was answered for, unless the draft was edited since (#4567).
    pub(crate) fn asks_about_keymap_draft(&self) -> bool {
        asks_about_keymap_draft(self)
    }

    /// Discard All was answered for the kept draft: it goes when the quit
    /// can no longer be called off ([`Self::discard_kept_keymap_draft`]).
    pub(crate) fn agree_to_drop_keymap_draft(&mut self) {
        agree_to_drop_keymap_draft(self)
    }

    /// Drop the kept draft: the page goes back to the live set, without the
    /// not-saved banner. Does nothing when no draft is kept.
    pub(crate) fn discard_kept_keymap_draft(&mut self) {
        discard_kept_keymap_draft(self)
    }

    /// A quit waited for the keymap write and it did not save
    /// (`PreferencesMsg::KeymapWriteNotSavedAtQuit`): keep the page's edits
    /// and ask again, so the Exit confirm lists them. Works whether the
    /// write's result arrived first or is still to come. A later quit does
    /// not wait for that write again. Edits discarded while it ran are not
    /// kept. Once the main window has closed the quit's last round exits on
    /// its own, so nothing is asked.
    pub(crate) fn keep_keymap_draft_at_quit(&mut self) -> Task<Message> {
        keep_keymap_draft_at_quit(self)
    }
}

fn has_kept_keymap_draft(app: &Signex) -> bool {
    app.ui_state.preferences_pages.keymap_draft_kept
}

fn asks_about_keymap_draft(app: &Signex) -> bool {
    let ui = &app.ui_state;
    app.has_kept_keymap_draft()
        && !ui
            .quit_end
            .has_agreed_to_drop(&ui.preferences_keymap_editor)
}

fn agree_to_drop_keymap_draft(app: &mut Signex) {
    if app.has_kept_keymap_draft() {
        let draft = app.ui_state.preferences_keymap_editor.clone();
        app.ui_state.quit_end.agree_to_drop(draft);
    }
}

fn discard_kept_keymap_draft(app: &mut Signex) {
    if !std::mem::take(&mut app.ui_state.preferences_pages.keymap_draft_kept) {
        return;
    }
    app.ui_state.preferences_keymap_editor =
        KeymapEditorModel::new(app.ui_state.keymap_profiles.clone());
    app.ui_state.preferences_pages.keymap_not_saved = None;
    crate::diagnostics::log_info("Exit: the unsaved keyboard shortcuts were discarded");
}

fn keep_keymap_draft_at_quit(app: &mut Signex) -> Task<Message> {
    // The wait is over: its unsaved mark (#3991) is not read again.
    app.ui_state.quit_wait_unsaved = None;
    if !app.ui_state.main_window_opened {
        return Task::none();
    }
    let ui = &mut app.ui_state;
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
        // Saved again since it was agreed to go: it is asked about.
        ui.quit_end.forget_agreed_draft();
        crate::diagnostics::log_warning(
            Translatable::new(sids::PREF_KEYMAP_QUIT_KEPT).render_en_us(),
        );
    }
    // The quit was called off: the draft is kept, the next quit asks.
    if app.ui_state.quit_end.is_superseded() && app.ui_state.app_quit_confirm.is_none() {
        return Task::none();
    }
    app.handle_app_quit_requested()
}
