//! Keyboard Shortcuts pane handlers — every `PrefMsg::Keymap*` arm.
//!
//! Split out of the flat `handlers/preferences.rs` when it crossed the
//! 1000-line god-file cap (#603). The status line is catalog text (#3050).
//!
//! The caller routes here by listing all 19 `PrefMsg::Keymap*` variants
//! explicitly rather than with a `_ =>` catch-all, so its match stays
//! exhaustive over `PrefMsg`: adding a non-keymap variant is a compile
//! error there instead of a message silently arriving here.

use iced::Task;
use signex_i18n::{MessageId, Translatable, ids, shortcut_ids as sids};

use super::super::super::*;
use crate::preferences::PrefMsg;

/// The status message `id` naming `error` as its reason (#3050).
pub(super) fn keymap_failure(id: MessageId, error: impl std::fmt::Display) -> Translatable {
    Translatable::new(id).arg("error", error.to_string())
}

/// The status message `id` naming the file `path` (#3050).
pub(super) fn keymap_path_status(id: MessageId, path: &std::path::Path) -> Translatable {
    Translatable::new(id).arg("path", path.display().to_string())
}

impl Signex {
    /// The Keyboard shortcuts page's own view state (mockup row 145): the context
    /// chip that is on, and the conflict banner's Show. Pure view state, so
    /// it never marks the dialog dirty and starts no task.
    pub(crate) fn handle_preferences_keymap_view(
        &mut self,
        msg: crate::preferences::KeymapViewMsg,
    ) -> Task<Message> {
        self.ui_state.preferences_pages.keymap_view.apply(msg);
        Task::none()
    }

    /// Handle a Keyboard Shortcuts pane message.
    ///
    /// Only reachable for the variants the caller lists, so the
    /// fall-through arm below is dead by construction. It reports rather
    /// than panicking anyway: if that routing list and this match ever
    /// drift apart, a logged line beats taking the UI thread down over a
    /// misrouted message.
    pub(super) fn handle_keymap_pref_message(
        &mut self,
        msg: crate::preferences::PrefMsg,
    ) -> Task<Message> {
        match msg {
            PrefMsg::KeymapSearchChanged(query) => {
                // Pure view filter — does not touch the editor model or the
                // dirty flag, so opening/searching never marks unsaved work.
                self.ui_state.preferences_keymap_search = query;
            }
            PrefMsg::KeymapProfileSelected(id) => {
                // #1378 - the recorder holds a slot into the profile it was
                // opened on; any change of profile set makes it stale.
                self.ui_state.preferences_keymap_recorder = None;
                match self
                    .ui_state
                    .preferences_keymap_editor
                    .set_active_profile(id)
                {
                    Ok(()) => {
                        self.ui_state.preferences_keymap_status.clear();
                        self.recompute_preferences_dirty();
                    }
                    Err(error) => {
                        self.ui_state.preferences_keymap_status.set(keymap_failure(
                            sids::PREF_KEYMAP_STATUS_SWITCH_FAILED,
                            error,
                        ));
                    }
                }
            }
            PrefMsg::KeymapCreateCustomProfile => {
                // #1378 - the recorder holds a slot into the profile it was
                // opened on; any change of profile set makes it stale.
                self.ui_state.preferences_keymap_recorder = None;
                // Pick the first free `custom-N` id so repeated forks
                // don't collide with an existing draft.
                let profiles = self.ui_state.preferences_keymap_editor.profiles();
                let next_index = profiles
                    .iter()
                    .filter(|profile| profile.kind == crate::keymap::ShortcutProfileKind::Custom)
                    .count()
                    + 1;
                let mut candidate = next_index;
                loop {
                    let id = format!("custom-{candidate}");
                    if profiles.iter().all(|profile| profile.id != id) {
                        let name = format!("Custom {candidate}");
                        match self
                            .ui_state
                            .preferences_keymap_editor
                            .create_custom_from_active(id, name)
                        {
                            Ok(()) => {
                                self.ui_state
                                    .preferences_keymap_status
                                    .set(Translatable::new(sids::PREF_KEYMAP_STATUS_CREATED));
                                self.recompute_preferences_dirty();
                            }
                            Err(error) => {
                                self.ui_state.preferences_keymap_status.set(keymap_failure(
                                    sids::PREF_KEYMAP_STATUS_CREATE_FAILED,
                                    error,
                                ));
                            }
                        }
                        break;
                    }
                    candidate += 1;
                }
            }
            PrefMsg::KeymapDeleteActiveProfile => {
                // #1378 - the recorder holds a slot into the profile it was
                // opened on; any change of profile set makes it stale.
                self.ui_state.preferences_keymap_recorder = None;
                let active_id = self
                    .ui_state
                    .preferences_keymap_editor
                    .profiles()
                    .into_iter()
                    .find(|profile| profile.active)
                    .map(|profile| profile.id);
                if let Some(id) = active_id {
                    match self
                        .ui_state
                        .preferences_keymap_editor
                        .delete_custom_profile(&id)
                    {
                        Ok(()) => {
                            self.ui_state
                                .preferences_keymap_status
                                .set(Translatable::new(sids::PREF_KEYMAP_STATUS_DELETED));
                            self.recompute_preferences_dirty();
                        }
                        Err(error) => {
                            self.ui_state.preferences_keymap_status.set(keymap_failure(
                                sids::PREF_KEYMAP_STATUS_DELETE_FAILED,
                                error,
                            ));
                        }
                    }
                }
            }
            PrefMsg::KeymapRestoreFromBackup => {
                // The restore moves the file aside and writes in place; it
                // must not interleave with a save's write (#2969).
                if self.ui_state.preferences_keymap_writing.is_some() {
                    tracing::error!(
                        target: "signex::keymap",
                        "Restore from backup refused: a save of the keyboard shortcuts is \
                         still being written"
                    );
                    self.ui_state
                        .preferences_keymap_status
                        .set(Translatable::new(sids::PREF_KEYMAP_STATUS_RESTORE_WRITING));
                    return Task::none();
                }
                let Some(bak) =
                    self.displayed_keymap_backup(sids::PREF_KEYMAP_STATUS_NO_BACKUP_RESTORE)
                else {
                    return Task::none();
                };
                // Read it through the normal loader rather than copying
                // the file back: the backup holds the file that failed to
                // load, so putting it back would reproduce the same
                // failure on the next launch.
                let restored = match crate::keymap::read_backup_profiles_at(&bak) {
                    Ok(restored) => restored,
                    Err(error) => {
                        tracing::error!(
                            target: "signex::keymap",
                            path = %bak.display(),
                            error = %error,
                            "the keyboard-shortcuts backup could not be read; both files were \
                             left exactly as they are"
                        );
                        self.ui_state.preferences_keymap_status.set(keymap_failure(
                            sids::PREF_KEYMAP_STATUS_RESTORE_UNREADABLE,
                            error,
                        ));
                        return Task::none();
                    }
                };
                let Some(live) = crate::keymap::config_path() else {
                    self.ui_state
                        .preferences_keymap_status
                        .set(Translatable::new(
                            sids::PREF_KEYMAP_STATUS_RESTORE_NO_CONFIG,
                        ));
                    return Task::none();
                };
                // Under the file's lock, without waiting for it on the UI
                // thread: refused while another program writes (#3033).
                let written = match crate::keymap::with_profile_file_locked(
                    &live,
                    crate::keymap::LockWait::TryOnce,
                    || crate::keymap::restore_profiles_at(&live, &restored.set),
                ) {
                    Ok(written) => written,
                    Err(lock) => Err(lock),
                };
                match written {
                    Ok(previous) => {
                        self.ui_state.preferences_keymap_recorder = None;
                        self.ui_state.set_keymap_profiles(restored.set.clone());
                        self.ui_state.preferences_keymap_editor =
                            crate::keymap::KeymapEditorModel::new(restored.set);
                        self.ui_state.keymap_load_error = None;
                        self.refresh_keymap_backup();
                        self.recompute_preferences_dirty();
                        let kept: signex_i18n::Arg = match previous {
                            Some(p) => {
                                keymap_path_status(sids::PREF_KEYMAP_STATUS_RESTORED_KEPT, &p)
                                    .into()
                            }
                            None => String::new().into(),
                        };
                        // A dangling `active_profile` is the one failure
                        // the restore recovers from rather than refusing,
                        // so say it happened — the user's active profile
                        // is not the one the backup asked for.
                        let reset: signex_i18n::Arg = match restored.active_profile_reset {
                            Some(id) => Translatable::new(sids::PREF_KEYMAP_STATUS_RESTORED_RESET)
                                .arg("profile", id.to_string())
                                .into(),
                            None => String::new().into(),
                        };
                        tracing::info!(
                            target: "signex::keymap",
                            path = %bak.display(),
                            "keyboard-shortcut profiles were restored from the backup on the \
                             user's request"
                        );
                        self.ui_state.preferences_keymap_status.set(
                            Translatable::new(sids::PREF_KEYMAP_STATUS_RESTORED)
                                .arg("kept", kept)
                                .arg("reset", reset),
                        );
                    }
                    Err(error) => {
                        tracing::error!(
                            target: "signex::keymap",
                            path = %live.display(),
                            error = %error,
                            "the restored profiles could not be written; nothing was changed"
                        );
                        self.ui_state.preferences_keymap_status.set(keymap_failure(
                            sids::PREF_KEYMAP_STATUS_RESTORE_WRITE_FAILED,
                            error,
                        ));
                    }
                }
            }
            PrefMsg::KeymapDiscardBackup => {
                let Some(bak) =
                    self.displayed_keymap_backup(sids::PREF_KEYMAP_STATUS_NO_BACKUP_DISCARD)
                else {
                    return Task::none();
                };
                match crate::keymap::discard_profile_backup_at(&bak) {
                    Ok(_) => {
                        self.refresh_keymap_backup();
                        tracing::info!(
                            target: "signex::keymap",
                            path = %bak.display(),
                            "the keyboard-shortcuts backup was deleted on the user's request"
                        );
                        self.ui_state
                            .preferences_keymap_status
                            .set(keymap_path_status(
                                sids::PREF_KEYMAP_STATUS_BACKUP_DELETED,
                                &bak,
                            ));
                    }
                    Err(error) => {
                        tracing::error!(
                            target: "signex::keymap",
                            path = %bak.display(),
                            error = %error,
                            "the keyboard-shortcuts backup could not be deleted"
                        );
                        self.ui_state.preferences_keymap_status.set(
                            keymap_path_status(sids::PREF_KEYMAP_STATUS_BACKUP_DELETE_FAILED, &bak)
                                .arg("error", error.to_string()),
                        );
                    }
                }
            }
            PrefMsg::KeymapImportProfile => {
                let picker = self.ui_state.io.picker.clone();
                let i18n = self.ui_state.i18n.clone();
                return Task::future(async move {
                    let picked = picker
                        .dialog()
                        .title_in(&i18n, ids::FILE_DIALOG_IMPORT_SHORTCUTS)
                        .filter_in(&i18n, ids::FILE_FILTER_SHORTCUTS, &["toml"])
                        .pick_file()
                        .await;
                    let Some(path) = picked else {
                        return Message::noop();
                    };
                    let loaded = match super::read_picked(&path).await {
                        Ok(source) => PrefMsg::KeymapProfileLoaded(source),
                        Err(reason) => PrefMsg::KeymapProfileUnreadable(reason),
                    };
                    Message::Preferences(PreferencesMsg::Inner(loaded))
                });
            }
            PrefMsg::KeymapProfileUnreadable(reason) => {
                self.ui_state.preferences_keymap_status.set(keymap_failure(
                    sids::PREF_KEYMAP_STATUS_IMPORT_FAILED,
                    reason,
                ));
            }
            PrefMsg::KeymapProfileLoaded(source) => {
                // #1378 - the recorder holds a slot into the profile it was
                // opened on; any change of profile set makes it stale.
                self.ui_state.preferences_keymap_recorder = None;
                match crate::keymap::import_custom_profile(&source).and_then(|profile| {
                    self.ui_state
                        .preferences_keymap_editor
                        .insert_custom_profile(profile)
                }) {
                    Ok(()) => {
                        self.ui_state
                            .preferences_keymap_status
                            .set(Translatable::new(sids::PREF_KEYMAP_STATUS_IMPORTED));
                        self.recompute_preferences_dirty();
                    }
                    Err(error) => {
                        self.ui_state.preferences_keymap_status.set(keymap_failure(
                            sids::PREF_KEYMAP_STATUS_IMPORT_FAILED,
                            error,
                        ));
                    }
                }
            }
            PrefMsg::KeymapExportProfile => {
                let profile = self
                    .ui_state
                    .preferences_keymap_editor
                    .active_profile()
                    .clone();
                // Serialised once here so a profile that cannot be written
                // says so before the save dialog opens.
                match crate::keymap::export_custom_profile(&profile) {
                    Ok(_) => {
                        let filename = format!("{}.toml", profile.id);
                        // The status line must describe this attempt, not
                        // the last one.
                        self.ui_state.preferences_keymap_status.clear();
                        let picker = self.ui_state.io.picker.clone();
                        let i18n = self.ui_state.i18n.clone();
                        return Task::future(async move {
                            let picked = picker
                                .dialog()
                                .title_in(&i18n, ids::FILE_DIALOG_EXPORT_SHORTCUTS)
                                .filter_in(&i18n, ids::FILE_FILTER_SHORTCUTS, &["toml"])
                                .set_file_name(&filename)
                                .save_file()
                                .await;
                            let Some(path) = picked else {
                                return Message::noop();
                            };
                            // The write failure is reported too (#533). It
                            // is crash-safe (`atomic_write`): an export over
                            // an existing file never leaves it half written.
                            let target = path.clone();
                            let written = crate::io_ports::worker::run_job(move || {
                                crate::keymap::write_profile_file(&target, &profile)
                                    .map_err(|error| error.to_string())
                            })
                            .await
                            .unwrap_or_else(|error| Err(error.to_string()));
                            let outcome = match written {
                                Ok(()) => Ok(path),
                                Err(error) => {
                                    Err(format!("{path}: {error}", path = path.display()))
                                }
                            };
                            Message::Preferences(PreferencesMsg::Inner(
                                PrefMsg::KeymapExportFinished(outcome),
                            ))
                        });
                    }
                    Err(error) => {
                        self.ui_state.preferences_keymap_status.set(keymap_failure(
                            sids::PREF_KEYMAP_STATUS_EXPORT_FAILED,
                            error,
                        ));
                    }
                }
            }
            PrefMsg::KeymapExportFinished(result) => {
                self.ui_state.preferences_keymap_status.set(match result {
                    Ok(path) => keymap_path_status(sids::PREF_KEYMAP_STATUS_EXPORTED, &path),
                    Err(detail) => keymap_failure(sids::PREF_KEYMAP_STATUS_EXPORT_FAILED, detail),
                });
            }
            PrefMsg::KeymapRecorderOpen {
                slot,
                command,
                label,
                context,
                trigger,
                unassigned,
            } => {
                self.ui_state.preferences_keymap_recorder = Some(crate::app::KeymapRecorderState {
                    unassigned,
                    ..crate::app::KeymapRecorderState::new(slot, command, label, context, trigger)
                });
                self.ui_state.preferences_keymap_status.clear();
            }
            PrefMsg::KeymapRecorderCancel => {
                self.ui_state.preferences_keymap_recorder = None;
            }
            PrefMsg::KeymapRecorderStart => {
                if let Some(recorder) = &mut self.ui_state.preferences_keymap_recorder {
                    recorder.recording = true;
                    recorder.strokes.clear();
                    recorder.modifiers = crate::keymap::Modifiers::default();
                }
            }
            PrefMsg::KeymapRecorderStop => {
                if let Some(recorder) = &mut self.ui_state.preferences_keymap_recorder {
                    recorder.recording = false;
                    recorder.modifiers = crate::keymap::Modifiers::default();
                }
            }
            PrefMsg::KeymapRecorderClear => {
                if let Some(recorder) = &mut self.ui_state.preferences_keymap_recorder {
                    recorder.strokes.clear();
                    recorder.modifiers = crate::keymap::Modifiers::default();
                    recorder.recording = true;
                }
            }
            PrefMsg::KeymapRecorderModifiersChanged(modifiers) => {
                if let Some(recorder) = &mut self.ui_state.preferences_keymap_recorder
                    && recorder.recording
                {
                    recorder.modifiers = modifiers;
                }
            }
            PrefMsg::KeymapRecorderKeyPressed(stroke) => {
                if let Some(recorder) = &mut self.ui_state.preferences_keymap_recorder
                    && recorder.recording
                {
                    // Wrap back to a single stroke once the chord is
                    // full so a fourth press starts a fresh capture.
                    if recorder.strokes.len() >= crate::app::KeymapRecorderState::MAX_STROKES {
                        recorder.strokes.clear();
                    }
                    recorder.strokes.push(stroke);
                    recorder.modifiers = crate::keymap::Modifiers::default();
                }
            }
            PrefMsg::KeymapRecorderApply => {
                let Some(recorder) = self.ui_state.preferences_keymap_recorder.clone() else {
                    return Task::none();
                };
                if recorder.strokes.is_empty() && recorder.unassigned {
                    self.ui_state
                        .preferences_keymap_status
                        .set(Translatable::new(sids::PREF_KEYMAP_STATUS_RECORD_FIRST));
                    return Task::none();
                }
                let editor = &mut self.ui_state.preferences_keymap_editor;
                // Mockup row 145: a command with no key gets a new binding;
                // OK after Clear takes the row's key away.
                let applied = if recorder.unassigned {
                    editor
                        .assign_active_trigger(
                            recorder.command.clone(),
                            recorder.context,
                            recorder.trigger(),
                        )
                        .map(|_| ())
                } else if recorder.strokes.is_empty() {
                    editor.remove_active_trigger(recorder.slot)
                } else {
                    editor.edit_active_trigger_parsed(recorder.slot, recorder.trigger())
                };
                match applied {
                    Ok(()) => {
                        self.ui_state.preferences_keymap_status.clear();
                        self.recompute_preferences_dirty();
                        self.ui_state.preferences_keymap_recorder = None;
                    }
                    Err(error) => {
                        self.ui_state.preferences_keymap_status.set(keymap_failure(
                            sids::PREF_KEYMAP_STATUS_INVALID_SHORTCUT,
                            error,
                        ));
                        self.recompute_preferences_dirty();
                    }
                }
            }
            other => {
                debug_assert!(
                    false,
                    "handle_keymap_pref_message received a non-keymap variant: {other:?}"
                );
                tracing::error!(
                    target: "signex::preferences",
                    message = ?other,
                    "a Preferences message reached the keyboard-shortcuts handler that does \
                     not own it; it was dropped"
                );
            }
        }

        Task::none()
    }
}
