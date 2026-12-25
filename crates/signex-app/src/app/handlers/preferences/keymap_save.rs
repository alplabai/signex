//! Preferences Save for the Keyboard shortcuts page. The working copy is
//! written by a `Task`, never inside `update` (#2969), and only over a file
//! that still holds the live set, so an edit another writer (`signex-cli`)
//! made since this window read the file is never lost (#3033). The live set
//! takes the working copy when the write's result arrives.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, shortcut_ids as sids};

use super::super::super::state::WriteEnded;
use super::super::super::*;
use super::keymap::{keymap_failure, keymap_path_status};
use crate::keymap::{KeymapEditorModel, ProfileLoadError, ShortcutProfileSet};
use crate::preferences::{KeymapDraftNotWritten, KeymapDraftWritten, PrefMsg};

/// What Save did with the keymap working copy.
pub(super) enum KeymapCommit {
    /// The page holds no change: nothing is written.
    Unchanged,
    /// A write runs; its result arrives as `PrefMsg::KeymapDraftWritten`.
    /// The page stays unsaved until then.
    Writing(Task<Message>),
    /// Nothing was started; the reason is on the page, which stays dirty.
    Refused,
}

/// One write of the working copy, moved to the blocking pool.
pub(super) struct KeymapDraftJob {
    pub(super) path: PathBuf,
    /// The live set: the file is written only while it still holds it.
    pub(super) base: ShortcutProfileSet,
    pub(super) set: ShortcutProfileSet,
    /// The file failed to load at boot (#595): copy it aside first, and
    /// write nothing if that copy cannot be made. The copy keeps whatever
    /// the file holds, so this write does not compare it with `base`.
    pub(super) back_up_first: bool,
}

/// The write itself. Blocking: run it off the update thread.
pub(super) fn write_keymap_draft(job: KeymapDraftJob) -> KeymapDraftWritten {
    let not_written = |error: ProfileLoadError| match error {
        ProfileLoadError::ChangedOnDisk => KeymapDraftNotWritten::ChangedOnDisk,
        error => KeymapDraftNotWritten::WriteFailed(error.to_string()),
    };
    let (backup, outcome) = if job.back_up_first {
        // The copy aside and the write under the file's lock, so no other
        // writer lands between them (#3033).
        let locked = crate::keymap::with_profile_file_locked(
            &job.path,
            crate::keymap::LockWait::Blocking,
            || match crate::keymap::back_up_profile_file_at(&job.path) {
                Ok(backup) => (
                    backup,
                    crate::keymap::save_profile_set_at(&job.path, &job.set).map_err(not_written),
                ),
                Err(error) => (
                    None,
                    Err(KeymapDraftNotWritten::BackupFailed(error.to_string())),
                ),
            },
        );
        locked.unwrap_or_else(|error| (None, Err(not_written(error))))
    } else {
        (
            None,
            crate::keymap::save_profile_set_over_at(&job.path, &job.base, &job.set)
                .map_err(not_written),
        )
    };
    KeymapDraftWritten {
        base: job.base,
        set: job.set,
        backup,
        outcome,
    }
}

/// [`write_keymap_draft`] as a `Task` whose result is the page's message.
/// `ended` is raised when the worker finishes, for the quit path to wait on
/// (#3340), marked saved first when the write saved (#3325); a worker that
/// never starts leaves it unset, and one that panics leaves it unsaved.
fn write_task(job: KeymapDraftJob, ended: WriteEnded) -> Task<Message> {
    let (base, set) = (job.base.clone(), job.set.clone());
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let ended = ended.guard();
                let written = write_keymap_draft(job);
                if written.outcome.is_ok() {
                    ended.mark_saved();
                }
                written
            })
            .await
            .unwrap_or_else(|error| KeymapDraftWritten {
                base,
                set,
                backup: None,
                outcome: Err(KeymapDraftNotWritten::WriteFailed(format!(
                    "the write task failed ({error})"
                ))),
            })
        },
        |written| {
            Message::Preferences(PreferencesMsg::Inner(PrefMsg::KeymapDraftWritten(
                Box::new(written),
            )))
        },
    )
}

impl Signex {
    /// Start the write of the keymap working copy, or nothing when the page
    /// holds no change (#3033). A page left unchanged over a file that failed
    /// to load is still written, after the copy aside: that is how Save
    /// replaces a broken file (#595).
    pub(super) fn commit_keymap_draft(&mut self) -> KeymapCommit {
        commit_keymap_draft(self)
    }

    /// The write of the working copy to `path`, over the live set.
    pub(super) fn keymap_draft_job(&self, path: PathBuf) -> KeymapDraftJob {
        keymap_draft_job(self, path)
    }

    /// The write finished. Written: the working copy becomes the live set and
    /// the running keymap. Not written: the page keeps it, stays unsaved and
    /// says why. A page discarded while the write ran is reseeded from the
    /// live set either way; one whose window was destroyed instead keeps a
    /// draft that was not written for the next open (#3325). A close asked
    /// for meanwhile happens once nothing is left unsaved.
    pub(super) fn handle_keymap_draft_written(
        &mut self,
        written: KeymapDraftWritten,
    ) -> Task<Message> {
        handle_keymap_draft_written(self, written)
    }

    /// The working copy is on disk: make it the live set and recompile, so
    /// the dispatch bridge (`ui_state.active_keymap`) has the rebinds.
    fn adopt_saved_keymap(&mut self, set: ShortcutProfileSet, backup: Option<&Path>) {
        adopt_saved_keymap(self, set, backup)
    }

    /// Make `set` the live set and recompile the running keymap from it.
    /// Shared by a save that landed and a Reload from disk (#3325).
    pub(super) fn make_keymap_live(&mut self, set: ShortcutProfileSet) {
        make_keymap_live(self, set)
    }

    /// Say on the page, and in Messages, why the file was left as it was.
    /// `discarded`: the page was discarded while the write ran, so it no
    /// longer holds the edits and there is nothing to export.
    fn report_keymap_not_saved(&mut self, failure: KeymapDraftNotWritten, discarded: bool) {
        report_keymap_not_saved(self, failure, discarded)
    }

    /// Say why the save left the file as it was, on the status line and in
    /// the banner that offers Reload from disk (#3325).
    fn show_keymap_not_saved(&mut self, reason: Translatable) {
        show_keymap_not_saved(self, reason)
    }
}

fn commit_keymap_draft(app: &mut Signex) -> KeymapCommit {
    let ui = &app.ui_state;
    if ui.preferences_keymap_writing.is_some() {
        // The running write's result settles the page.
        return KeymapCommit::Writing(Task::none());
    }
    let changed = ui
        .preferences_keymap_editor
        .differs_from(&ui.keymap_profiles);
    let back_up_first = ui.keymap_load_error.is_some();
    if !changed && !back_up_first {
        app.ui_state.preferences_keymap_recorder = None;
        return KeymapCommit::Unchanged;
    }
    // Resolved here: a test's config root is local to its thread.
    let Some(path) = crate::keymap::config_path() else {
        app.show_keymap_not_saved(keymap_failure(
            sids::PREF_KEYMAP_STATUS_SAVE_FAILED,
            ProfileLoadError::NoConfigDir,
        ));
        return KeymapCommit::Refused;
    };
    let job = app.keymap_draft_job(path);
    app.ui_state.preferences_keymap_recorder = None;
    let writing = KeymapWriting::default();
    let ended = writing.ended.clone();
    app.ui_state.preferences_keymap_writing = Some(writing);
    KeymapCommit::Writing(write_task(job, ended))
}

fn keymap_draft_job(app: &Signex, path: PathBuf) -> KeymapDraftJob {
    let ui = &app.ui_state;
    KeymapDraftJob {
        path,
        base: ui.keymap_profiles.clone(),
        set: ui.preferences_keymap_editor.clone().into_profiles(),
        back_up_first: ui.keymap_load_error.is_some(),
    }
}

fn handle_keymap_draft_written(app: &mut Signex, written: KeymapDraftWritten) -> Task<Message> {
    let writing = app
        .ui_state
        .preferences_keymap_writing
        .take()
        .unwrap_or_default();
    let KeymapDraftWritten {
        base,
        set,
        backup,
        outcome,
    } = written;
    if let Some(bak) = &backup {
        app.ui_state.keymap_backup = Some(bak.display().to_string());
    }
    if outcome.is_ok() {
        // The file holds a save now: the not-saved banner goes, and so
        // does a draft a quit kept while the write ran (#3325).
        app.ui_state.preferences_pages.keymap_not_saved = None;
        app.ui_state.preferences_pages.keymap_draft_kept = false;
    }
    match outcome {
        // A later change (the move to the Command key, a command run in
        // the window) replaced the live set after this write landed: the
        // file holds that change now.
        Ok(()) if app.ui_state.keymap_profiles != base => {
            crate::diagnostics::log_warning(
                "Keyboard shortcuts were saved, then replaced by a later change, which the \
                     file now holds.",
            );
            app.sync_diagnostics_panel_ctx();
        }
        Ok(()) => {
            // A page that still shows the set the write started from
            // (it was discarded and reopened) takes the written one, so
            // a later Save cannot write the older set back.
            let page = &app.ui_state.preferences_keymap_editor;
            let stale = page.profile_set() == &base && !page.has_trigger_drafts();
            if stale && !writing.discard_after {
                app.ui_state.preferences_keymap_recorder = None;
                app.ui_state.preferences_keymap_editor = KeymapEditorModel::new(set.clone());
            }
            app.adopt_saved_keymap(set, backup.as_deref());
        }
        Err(failure) => {
            app.report_keymap_not_saved(failure, writing.discard_after);
            // The window was destroyed while the write ran, not
            // discarded: the next open shows this draft (#3325).
            if !writing.discard_after && !app.ui_state.preferences_open {
                app.ui_state.preferences_pages.keymap_draft_kept = true;
            }
        }
    }
    if writing.discard_after {
        app.ui_state.preferences_keymap_editor =
            KeymapEditorModel::new(app.ui_state.keymap_profiles.clone());
        app.ui_state.preferences_pages.keymap_draft_kept = false;
    }
    if !app.ui_state.preferences_open {
        return Task::none();
    }
    app.recompute_preferences_dirty();
    if writing.close_after && !app.ui_state.preferences_dirty {
        return app.handle_preferences_close_requested();
    }
    Task::none()
}

fn adopt_saved_keymap(app: &mut Signex, set: ShortcutProfileSet, backup: Option<&Path>) {
    app.make_keymap_live(set);
    let kept: signex_i18n::Arg = match backup {
        Some(bak) => keymap_path_status(sids::PREF_KEYMAP_STATUS_SAVED_KEPT, bak).into(),
        None => String::new().into(),
    };
    app.ui_state
        .preferences_keymap_status
        .set(Translatable::new(sids::PREF_KEYMAP_STATUS_SAVED).arg("kept", kept));
    // This process wrote a valid file, so the boot-time failure no longer
    // holds: drop the banner and let the next Save be an ordinary one.
    app.ui_state.keymap_load_error = None;
}

fn make_keymap_live(app: &mut Signex, set: ShortcutProfileSet) {
    app.ui_state.set_keymap_profiles(set);
    app.ui_state.active_keymap = std::sync::Arc::new(
        app.ui_state
            .keymap_profiles
            .compile_active_in(&app.ui_state.i18n),
    );
}

fn report_keymap_not_saved(app: &mut Signex, failure: KeymapDraftNotWritten, discarded: bool) {
    // Messages cuts at 157 bytes, so the point comes first.
    let (id, error) = match failure {
        KeymapDraftNotWritten::BackupFailed(error) => {
            tracing::error!(
                target: "signex::keymap",
                "keymap backup failed, file left untouched: {error}"
            );
            (sids::PREF_KEYMAP_STATUS_BACKUP_FAILED, error)
        }
        // Save is refused again until the page holds the file: the live
        // set stays the write's base. Reload from disk drops the edits,
        // so Export… keeps them across it (#3325).
        KeymapDraftNotWritten::ChangedOnDisk if discarded => {
            tracing::error!(
                target: "signex::keymap",
                "Shortcuts not saved: the file changed outside this window. The edits you \
                 discarded were not written."
            );
            (
                sids::PREF_KEYMAP_STATUS_SAVE_FAILED,
                format!(
                    "{}. The edits you discarded were not written",
                    ProfileLoadError::ChangedOnDisk
                ),
            )
        }
        KeymapDraftNotWritten::ChangedOnDisk => {
            tracing::error!(
                target: "signex::keymap",
                "Shortcuts not saved: the file changed outside this window. Reload from \
                 disk loads it; Export\u{2026} your profile first to keep the edits."
            );
            (
                sids::PREF_KEYMAP_STATUS_SAVE_FAILED,
                format!(
                    "{}. Reload from disk loads it and drops these edits; to keep them, \
                         Export\u{2026} each profile you changed first, then Import\u{2026} it \
                         after the reload.",
                    ProfileLoadError::ChangedOnDisk
                ),
            )
        }
        KeymapDraftNotWritten::WriteFailed(error) => {
            tracing::error!(target: "signex::keymap", "Shortcuts not saved: {error}");
            (sids::PREF_KEYMAP_STATUS_SAVE_FAILED, error)
        }
    };
    app.show_keymap_not_saved(keymap_failure(id, error));
    app.sync_diagnostics_panel_ctx();
}

fn show_keymap_not_saved(app: &mut Signex, reason: Translatable) {
    app.ui_state.preferences_keymap_status.set(reason.clone());
    app.ui_state.preferences_pages.keymap_not_saved = Some(reason);
}
