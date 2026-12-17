//! Reload from disk on the Keyboard shortcuts page (#3325). The file is
//! read in a `Task`; its result resets the live set and the page to what
//! the file holds. The page's edits are dropped only after the person
//! confirmed the discard, or when there were none; a read that fails keeps
//! them.

use std::path::PathBuf;

use iced::Task;
use signex_i18n::{Translatable, shortcut_ids as sids};

use super::super::super::*;
use super::keymap::keymap_failure;
use crate::keymap::{KeymapEditorModel, ProfileLoadError, ShortcutProfileSet};
use crate::preferences::{
    KeymapReloadMsg, KeymapReloadStart, KeymapReloadState, PrefMsg, keymap_reload_start,
};

/// The set `keyboard_shortcuts.toml` at `path` holds, laid over the
/// built-ins; a missing file holds only the built-ins. Blocking IO.
pub(super) fn read_keymap_file(path: PathBuf) -> Result<ShortcutProfileSet, String> {
    crate::keymap::load_profile_set_at(&path).map_err(|error| error.to_string())
}

/// [`read_keymap_file`] as a `Task` whose result is the page's message.
fn read_task(path: PathBuf) -> Task<Message> {
    Task::perform(
        crate::io_ports::worker::run_job(move || read_keymap_file(path)),
        |read| {
            let read = read.and_then(|set| set);
            Message::Preferences(PreferencesMsg::Inner(PrefMsg::KeymapReload(
                KeymapReloadMsg::FileRead(Box::new(read)),
            )))
        },
    )
}

impl Signex {
    /// Handle a Reload from disk message.
    pub(super) fn handle_keymap_reload(&mut self, msg: KeymapReloadMsg) -> Task<Message> {
        match msg {
            KeymapReloadMsg::Requested => self.request_keymap_reload(),
            KeymapReloadMsg::Confirmed => {
                if self.ui_state.preferences_pages.keymap_reload != KeymapReloadState::Confirming {
                    return Task::none();
                }
                self.ui_state.preferences_pages.keymap_reload = KeymapReloadState::Idle;
                if self.ui_state.preferences_keymap_writing.is_some() {
                    self.refuse_keymap_reload_while_writing();
                    return Task::none();
                }
                self.start_keymap_reload_read()
            }
            KeymapReloadMsg::Cancelled => {
                if self.ui_state.preferences_pages.keymap_reload == KeymapReloadState::Confirming {
                    self.ui_state.preferences_pages.keymap_reload = KeymapReloadState::Idle;
                }
                Task::none()
            }
            KeymapReloadMsg::FileRead(read) => self.handle_keymap_file_read(*read),
        }
    }

    /// "Reload from disk" was pressed: ask first while the page has unsaved
    /// edits, read at once otherwise. A reload already asked or reading
    /// goes on as it is.
    fn request_keymap_reload(&mut self) -> Task<Message> {
        if self.ui_state.preferences_pages.keymap_reload != KeymapReloadState::Idle {
            return Task::none();
        }
        let ui = &self.ui_state;
        let unsaved = ui
            .preferences_keymap_editor
            .differs_from(&ui.keymap_profiles);
        match keymap_reload_start(ui.preferences_keymap_writing.is_some(), unsaved) {
            KeymapReloadStart::Refuse => {
                self.refuse_keymap_reload_while_writing();
                Task::none()
            }
            KeymapReloadStart::Ask => {
                self.ui_state.preferences_pages.keymap_reload = KeymapReloadState::Confirming;
                Task::none()
            }
            KeymapReloadStart::Read => self.start_keymap_reload_read(),
        }
    }

    /// Hand the read of the file back as a `Task`, remembering the page it
    /// was decided on.
    fn start_keymap_reload_read(&mut self) -> Task<Message> {
        // Resolved here: a test's config root is local to its thread.
        let Some(path) = crate::keymap::config_path() else {
            self.report_keymap_not_reloaded(ProfileLoadError::NoConfigDir.to_string());
            return Task::none();
        };
        let page = Box::new(self.ui_state.preferences_keymap_editor.clone());
        let live = Box::new(self.ui_state.keymap_profiles.clone());
        self.ui_state.preferences_pages.keymap_reload = KeymapReloadState::Reading { page, live };
        read_task(path)
    }

    /// The read finished. Read: the file's set becomes the live set and the
    /// page, dropping the page's edits. Not read: the page and the live set
    /// stay as they were and the page says why. A result nobody waits for
    /// any more (the page was reseeded, or a save's write started) is
    /// dropped; a page changed since the reload was decided is asked about
    /// again, and a live set changed meanwhile (a save landed) has the file
    /// read again, since the read may predate that write.
    fn handle_keymap_file_read(
        &mut self,
        read: Result<ShortcutProfileSet, String>,
    ) -> Task<Message> {
        let state = std::mem::take(&mut self.ui_state.preferences_pages.keymap_reload);
        let (page, live) = match state {
            KeymapReloadState::Reading { page, live } => (page, live),
            other => {
                self.ui_state.preferences_pages.keymap_reload = other;
                return Task::none();
            }
        };
        if self.ui_state.preferences_keymap_writing.is_some() {
            // The write's result settles the page and the live set.
            tracing::warn!(
                target: "signex::keymap",
                "Reload from disk dropped: a save of the keyboard shortcuts started meanwhile"
            );
            return Task::none();
        }
        if *page != self.ui_state.preferences_keymap_editor
            || *live != self.ui_state.keymap_profiles
        {
            return self.request_keymap_reload();
        }
        match read {
            Ok(set) => {
                self.ui_state.preferences_keymap_recorder = None;
                self.make_keymap_live(set.clone());
                self.ui_state.preferences_keymap_editor = KeymapEditorModel::new(set);
                // The file loads, so the boot-time failure no longer holds
                // and the next Save is an ordinary one (#595).
                self.ui_state.keymap_load_error = None;
                // The page shows the file again: nothing is left unsaved,
                // a draft a quit kept included.
                self.ui_state.preferences_pages.keymap_not_saved = None;
                self.ui_state.preferences_pages.keymap_draft_kept = false;
                self.ui_state
                    .preferences_keymap_status
                    .set(Translatable::new(sids::PREF_KEYMAP_STATUS_RELOADED));
                tracing::info!(
                    target: "signex::keymap",
                    "keyboard shortcuts were reloaded from the file on the user's request"
                );
                self.recompute_preferences_dirty();
            }
            Err(error) => self.report_keymap_not_reloaded(error),
        }
        Task::none()
    }

    /// Say on the page, and in Messages, why the file was not reloaded.
    fn report_keymap_not_reloaded(&mut self, error: String) {
        tracing::error!(
            target: "signex::keymap",
            "Shortcuts not reloaded: {error}. The edits on the page were kept."
        );
        self.ui_state.preferences_keymap_status.set(keymap_failure(
            sids::PREF_KEYMAP_STATUS_RELOAD_FAILED,
            error,
        ));
        self.sync_diagnostics_panel_ctx();
    }

    /// A save's write runs: the read could land between its compare and its
    /// rename, so the reload is refused with the reason on the page.
    fn refuse_keymap_reload_while_writing(&mut self) {
        tracing::error!(
            target: "signex::keymap",
            "Reload from disk refused: a save of the keyboard shortcuts is still being written"
        );
        self.ui_state
            .preferences_keymap_status
            .set(Translatable::new(sids::PREF_KEYMAP_STATUS_RELOAD_WRITING));
    }
}
