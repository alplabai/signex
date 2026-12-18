//! Library settings dispatcher — distributor / API credential
//! settings (`SettingsMsg`), including DigiKey OAuth and persistence.
//!
//! Extracted verbatim from the library dispatcher (`dispatch/library`);
//! pure code motion, zero behaviour change.

use super::*;

impl Signex {
    pub(super) fn handle_library_settings_message(&mut self, msg: SettingsMsg) -> Task<Message> {
        handle_library_settings_message(self, msg)
    }

    /// Disconnect: delete the stored DigiKey token off the `update` thread
    /// (keyring IO can block on an unlock prompt). Ignored while a Connect or
    /// another keyring delete is outstanding: the keyring has one slot, and
    /// `digikey_worker_busy` keeps a single writer (see `DigiKeyConnect`).
    fn request_digikey_disconnect(&mut self) -> Task<Message> {
        request_digikey_disconnect(self)
    }

    /// The Disconnect delete finished: on success the account is gone; on
    /// failure the token is still stored, so the card keeps "Connected" and
    /// shows why, and the reason reaches the Messages panel.
    fn finish_digikey_disconnect(&mut self, result: Result<(), String>) {
        finish_digikey_disconnect(self, result)
    }

    /// Drop the dragged `src` on `target`'s row: `src` takes that place and
    /// the rows between shift by one. Saved exactly like Up / Down.
    fn move_preferred_order(
        &mut self,
        src: signex_library::DistributorSource,
        target: signex_library::DistributorSource,
    ) -> Task<Message> {
        move_preferred_order(self, src, target)
    }

    /// Move `src` one slot up (or down) the preferred-order list and
    /// persist. A save failure lands in `preferred_order_error` so the
    /// panel can show it inline — silently swallowing it left the user
    /// to discover the reverted order on next launch.
    fn swap_preferred_order(
        &mut self,
        src: signex_library::DistributorSource,
        up: bool,
    ) -> Task<Message> {
        swap_preferred_order(self, src, up)
    }

    /// Persist the preferred order off the `update` thread (#2626). Up /
    /// Down and a dropped grip all save here. The new order is in the Model
    /// at once; the result comes back as `PreferenceOrderSaved`, and only
    /// the newest generation's result sets the inline error.
    fn save_preferred_order(&mut self) -> Task<Message> {
        save_preferred_order(self)
    }
}

fn handle_library_settings_message(app: &mut Signex, msg: SettingsMsg) -> Task<Message> {
    use crate::library::http_transport::ReqwestTransport;
    use crate::library::settings::digikey_oauth;
    use signex_library::distributor::DistributorAdapter;
    use signex_library::distributors::digikey::{DIGIKEY_AUTH_URL, DIGIKEY_TOKEN_URL};
    use signex_library::distributors::keyring::KeyringStore;
    use signex_library::distributors::mouser::MouserAdapter;

    match msg {
        SettingsMsg::DigiKeyConnect => {
            if app.library.settings.digikey_in_flight {
                return Task::none();
            }
            // The keyring has one slot. A cancelled worker may still
            // write its token (or the delete of that token may still be
            // queued), and a second flow writing in between would have
            // its token removed. Refuse until the old worker is done.
            if app.library.settings.digikey_worker_busy {
                let reason = "the cancelled DigiKey attempt is still winding down; \
                        try Connect again in a moment";
                tracing::warn!(
                    target: "signex::distributor",
                    distributor = "digikey",
                    "DigiKey Connect was refused: {reason}"
                );
                app.library.settings.digikey_status = Some(format!("Please wait: {reason}"));
                return Task::none();
            }
            // Bump the generation BEFORE spawning so the worker
            // captures the current value. `DigiKeyOAuthResult`
            // discards messages whose generation is stale — i.e.
            // belonged to a cancelled flow that's only now winding
            // down. Without this, Cancel + reconnect lets the
            // first worker's outcome stomp on the second flow's
            // state.
            app.library.settings.digikey_flow_generation =
                app.library.settings.digikey_flow_generation.wrapping_add(1);
            let generation = app.library.settings.digikey_flow_generation;
            app.library.settings.digikey_in_flight = true;
            app.library.settings.digikey_worker_busy = true;
            app.library.settings.digikey_status = Some("Waiting for browser…".to_string());
            let cancel_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            app.library.settings.digikey_cancel = Some(cancel_flag.clone());
            let (client_id, client_secret) = digikey_oauth::client_credentials();
            let auth_url = DIGIKEY_AUTH_URL.to_string();
            let token_url = DIGIKEY_TOKEN_URL.to_string();
            let opener = app.ui_state.io.opener;
            let i18n = std::sync::Arc::clone(&app.ui_state.i18n);
            return Task::perform(
                async move {
                    let cancel = digikey_oauth::CancelHandle::from_flag(cancel_flag);
                    crate::io_ports::worker::run_job(move || {
                        digikey_oauth::run_blocking(
                            client_id,
                            client_secret,
                            auth_url,
                            token_url,
                            cancel,
                            Some(opener),
                        )
                    })
                    .await
                    .unwrap_or_else(|e| digikey_oauth::Outcome::Failed {
                        reason: worker_panicked(&i18n, &e),
                    })
                },
                move |outcome| {
                    let (label, err) = match outcome {
                        digikey_oauth::Outcome::Connected { account_label } => {
                            (Some(account_label), None)
                        }
                        digikey_oauth::Outcome::Failed { reason } => (None, Some(reason)),
                        digikey_oauth::Outcome::Cancelled => (None, None),
                    };
                    Message::Library(LibraryMessage::Settings(SettingsMsg::DigiKeyOAuthResult {
                        generation,
                        connected_label: label,
                        error: err,
                    }))
                },
            );
        }
        SettingsMsg::DigiKeyCancel => {
            if let Some(flag) = app.library.settings.digikey_cancel.as_ref() {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            // Bump the generation so any in-flight worker's eventual
            // result is treated as stale by the result handler.
            // Then clear the in-flight flag — the user is now free
            // to start a fresh OAuth attempt without the old
            // worker's outcome leaking into the new flow.
            app.library.settings.digikey_flow_generation =
                app.library.settings.digikey_flow_generation.wrapping_add(1);
            app.library.settings.digikey_cancel = None;
            app.library.settings.digikey_in_flight = false;
            app.library.settings.digikey_status = Some("Cancelled".to_string());
        }
        SettingsMsg::DigiKeyOAuthResult {
            generation,
            connected_label,
            error,
        } => {
            // Drop stale results from a cancelled flow — see the
            // comment on `DigiKeyConnect` for why.
            if generation != app.library.settings.digikey_flow_generation {
                // A Connected result from a cancelled flow means the
                // token was stored before the cancel landed; nobody
                // will see it, so take it back out of the keyring.
                // The keyring delete is blocking IO (D-Bus and an
                // unlock prompt on Linux), so it runs off `update`.
                if connected_label.is_none() {
                    // Nothing was stored: the worker is finished.
                    app.library.settings.digikey_worker_busy = false;
                } else {
                    // Stays busy until `DigiKeyStaleTokenRemoved`.
                    let remove = app.library.settings.digikey_token_remover;
                    let i18n = std::sync::Arc::clone(&app.ui_state.i18n);
                    return Task::perform(
                        async move {
                            crate::io_ports::worker::run_job(remove)
                                .await
                                .unwrap_or_else(|e| Err(worker_panicked(&i18n, &e)))
                        },
                        |result| {
                            Message::Library(LibraryMessage::Settings(
                                SettingsMsg::DigiKeyStaleTokenRemoved(result),
                            ))
                        },
                    );
                }
                return Task::none();
            }
            app.library.settings.digikey_worker_busy = false;
            app.library.settings.digikey_in_flight = false;
            app.library.settings.digikey_cancel = None;
            match (connected_label, error) {
                (Some(label), _) => {
                    app.library.settings.digikey_account_email = Some(label.clone());
                    app.library.settings.digikey_status = Some(format!("Connected as {label}"));
                }
                (_, Some(reason)) => {
                    // Every failure reaches the Messages panel, not
                    // only the settings status line (#1093).
                    crate::diagnostics::log_warning(digikey_failure_message(&reason));
                    app.library.settings.digikey_status = Some(format!("Failed: {reason}"));
                }
                (None, None) => {
                    app.library.settings.digikey_status = Some("Cancelled".to_string());
                }
            }
        }
        SettingsMsg::DigiKeyStaleTokenRemoved(result) => {
            app.library.settings.digikey_worker_busy = false;
            let removed = result.is_ok();
            digikey_oauth::log_stale_token_removal(result);
            // The keyring is now empty: the panel must not keep saying
            // "Connected" over it (a reconnect cancelled late took the
            // earlier token with it).
            if removed && app.library.settings.digikey_account_email.take().is_some() {
                crate::diagnostics::log_warning(
                    "The DigiKey connection was cleared: a cancelled reconnect had replaced \
                         the stored token, and that token was removed. Connect again to use DigiKey.",
                );
                if !app.library.settings.digikey_in_flight {
                    app.library.settings.digikey_status = Some("Not connected".to_string());
                }
            }
        }
        SettingsMsg::DigiKeyDisconnectRequested => return app.request_digikey_disconnect(),
        SettingsMsg::DigiKeyDisconnected(result) => app.finish_digikey_disconnect(result),
        SettingsMsg::MouserApiKeyChanged(s) => {
            app.library.settings.mouser_api_key_buf = s;
            // An edited key is untested again; a test still running
            // keeps its "Testing…" line until its result arrives.
            if !app.library.settings.mouser_in_flight {
                app.library.settings.mouser_key_verified = None;
                app.library.settings.mouser_status = None;
            }
        }
        SettingsMsg::MouserTest => {
            if app.library.settings.mouser_in_flight {
                return Task::none();
            }
            let key = app.library.settings.mouser_api_key_buf.clone();
            if key.is_empty() {
                app.library.settings.mouser_status =
                    Some("Cannot test — paste an API key first.".to_string());
                return Task::none();
            }
            app.library.settings.mouser_in_flight = true;
            app.library.settings.mouser_status = Some("Testing…".to_string());
            let key_for_writeback = key.clone();
            let i18n = std::sync::Arc::clone(&app.ui_state.i18n);
            return Task::perform(
                async move {
                    let key_for_test = key.clone();
                    crate::io_ports::worker::run_job(move || {
                        const SENTINEL_MPN: &str = "RC0805FR-0710KL";
                        let adapter = MouserAdapter::with_api_key(
                            "https://api.mouser.com/api/v1/search/keyword",
                            key_for_test,
                            None,
                            ReqwestTransport::shared(),
                        );
                        adapter
                            .lookup_by_mpn(SENTINEL_MPN)
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    })
                    .await
                    .unwrap_or_else(|e| Err(worker_panicked(&i18n, &e)))
                },
                move |result| {
                    let result = match result {
                        Ok(()) => {
                            // MD-17 / #976: a missing OS keychain is a
                            // visible failure, never a silent skip.
                            persist_mouser_key(
                                |key| {
                                    if crate::config_root::is_override_active() {
                                        return Err(signex_library::distributors::keyring::KeyringError::Backend(
                                                crate::config_root::KEYRING_UNUSED_UNDER_OVERRIDE
                                                    .to_string(),
                                            ));
                                    }
                                    KeyringStore::for_provider("mouser", "default")?.set_secret(key)
                                },
                                &key_for_writeback,
                            )
                        }
                        Err(e) => Err(e),
                    };
                    Message::Library(LibraryMessage::Settings(SettingsMsg::MouserTestResult(
                        result,
                    )))
                },
            );
        }
        SettingsMsg::MouserTestResult(result) => {
            app.library.settings.mouser_in_flight = false;
            app.library.settings.mouser_key_verified = Some(result.is_ok());
            app.library.settings.mouser_status = Some(match result {
                Ok(()) => "\u{2713} Connected & key saved to keyring.".to_string(),
                Err(e) => {
                    crate::diagnostics::log_warning(mouser_failure_message(&e));
                    format!("Failed: {e}")
                }
            });
        }
        SettingsMsg::PreferenceUp(src) => return app.swap_preferred_order(src, true),
        SettingsMsg::PreferenceDown(src) => return app.swap_preferred_order(src, false),
        SettingsMsg::PreferenceDragStarted(src) => {
            app.library.settings.preferred_order_drag = Some(src);
            app.library.settings.preferred_order_drop_target = None;
        }
        SettingsMsg::PreferenceDragHovered(src) => {
            if app.library.settings.preferred_order_drag.is_some() {
                app.library.settings.preferred_order_drop_target = Some(src);
            }
        }
        SettingsMsg::PreferenceDropped(target) => {
            app.library.settings.preferred_order_drop_target = None;
            if let Some(src) = app.library.settings.preferred_order_drag.take() {
                return app.move_preferred_order(src, target);
            }
        }
        SettingsMsg::PreferenceDragEnded => {
            app.library.settings.preferred_order_drag = None;
            app.library.settings.preferred_order_drop_target = None;
        }
        SettingsMsg::PreferenceOrderSaved { generation, result } => {
            let settings = &mut app.library.settings;
            if generation == settings.preferred_order_save_generation {
                settings.preferred_order_error = result.err();
            }
        }
    }
    Task::none()
}

fn request_digikey_disconnect(app: &mut Signex) -> Task<Message> {
    let settings = &mut app.library.settings;
    if settings.digikey_in_flight
        || settings.digikey_worker_busy
        || settings.digikey_account_email.is_none()
    {
        return Task::none();
    }
    settings.digikey_worker_busy = true;
    settings.digikey_disconnect_error = None;
    let remove = settings.digikey_token_remover;
    let i18n = std::sync::Arc::clone(&app.ui_state.i18n);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(remove)
                .await
                .unwrap_or_else(|e| Err(worker_panicked(&i18n, &e)))
        },
        |result| {
            Message::Library(LibraryMessage::Settings(SettingsMsg::DigiKeyDisconnected(
                result,
            )))
        },
    )
}

fn finish_digikey_disconnect(app: &mut Signex, result: Result<(), String>) {
    let settings = &mut app.library.settings;
    settings.digikey_worker_busy = false;
    match result {
        Ok(()) => {
            settings.digikey_account_email = None;
            settings.digikey_status = None;
            tracing::info!(
                target: "signex::distributor",
                distributor = "digikey",
                "the DigiKey account was disconnected and its token removed"
            );
        }
        Err(reason) => {
            let line = signex_i18n::t!(
                app.ui_state.i18n,
                signex_i18n::ids::LIBRARY_DIGIKEY_DISCONNECT_FAILED_LOG,
                "why" => reason.as_str()
            );
            crate::diagnostics::log_warning(line.into_string());
            settings.digikey_disconnect_error = Some(reason);
        }
    }
}

fn move_preferred_order(
    app: &mut Signex,
    src: signex_library::DistributorSource,
    target: signex_library::DistributorSource,
) -> Task<Message> {
    let order = &mut app.library.settings.preferred_order;
    let (Some(from), Some(to)) = (
        order.iter().position(|s| *s == src),
        order.iter().position(|s| *s == target),
    ) else {
        return Task::none();
    };
    if from == to {
        return Task::none();
    }
    let moved = order.remove(from);
    order.insert(to, moved);
    app.save_preferred_order()
}

fn swap_preferred_order(
    app: &mut Signex,
    src: signex_library::DistributorSource,
    up: bool,
) -> Task<Message> {
    let order = &mut app.library.settings.preferred_order;
    let Some(i) = order.iter().position(|s| *s == src) else {
        return Task::none();
    };
    let target = if up {
        if i == 0 {
            return Task::none();
        }
        i - 1
    } else {
        if i + 1 >= order.len() {
            return Task::none();
        }
        i + 1
    };
    order.swap(i, target);
    app.save_preferred_order()
}

fn save_preferred_order(app: &mut Signex) -> Task<Message> {
    let settings = &mut app.library.settings;
    settings.preferred_order_save_generation += 1;
    let generation = settings.preferred_order_save_generation;
    let order = settings.preferred_order.clone();
    let written = std::sync::Arc::clone(&settings.preferred_order_written);
    let i18n = std::sync::Arc::clone(&app.ui_state.i18n);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                save_in_turn(&written, generation, || {
                    crate::library::settings::persistence::save_preferred_order(&order)
                })
            })
            .await
            .unwrap_or_else(|e| Err(worker_panicked(&i18n, &e)))
        },
        move |result| {
            Message::Library(LibraryMessage::Settings(
                SettingsMsg::PreferenceOrderSaved { generation, result },
            ))
        },
    )
}

/// Run the order save of `generation` unless a newer one already ran, with
/// `written` held across the write so two saves never interleave. The
/// newest generation that reached the lock is recorded even when its write
/// failed, so an older order can never land after it: the last save wins.
pub(super) fn save_in_turn(
    written: &std::sync::Mutex<u64>,
    generation: u64,
    save: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let mut newest = written
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *newest >= generation {
        return Ok(());
    }
    *newest = generation;
    save()
}

/// Save a validated Mouser API key through `save` (the OS keychain in
/// production) and turn a failure into the user-visible status text. There is
/// no fallback store: when the keychain is unavailable the user is told why,
/// and the key is not kept anywhere.
fn persist_mouser_key(
    save: impl FnOnce(&str) -> Result<(), signex_library::distributors::keyring::KeyringError>,
    key: &str,
) -> Result<(), String> {
    save(key).map_err(|e| format!("API key valid, but it could not be saved: {e}"))
}

/// The reason a distributor settings worker gives when its thread panicked,
/// from the catalog; `error` is the runtime's own text, in English.
fn worker_panicked(i18n: &signex_i18n::I18n, error: impl std::fmt::Display) -> String {
    signex_i18n::t!(
        i18n,
        signex_i18n::ids::LIBRARY_WORKER_PANICKED,
        "error" => error.to_string()
    )
    .into_string()
}

#[cfg(test)]
mod tests {
    use super::persist_mouser_key;
    use signex_library::distributors::keyring::KeyringError;

    #[test]
    fn mouser_key_save_failure_tells_user_why() {
        let err = persist_mouser_key(
            |_| Err(KeyringError::Backend("no Secret Service provider".into())),
            "k",
        )
        .unwrap_err();
        assert!(
            err.starts_with("API key valid, but it could not be saved"),
            "{err}"
        );
        assert!(err.contains("OS keychain unavailable"), "{err}");
        assert!(err.contains("no Secret Service provider"), "{err}");
    }

    #[test]
    fn mouser_key_save_success_passes_key_through() {
        let mut seen = String::new();
        let r = persist_mouser_key(
            |k| {
                seen = k.to_string();
                Ok(())
            },
            "abc",
        );
        assert!(r.is_ok());
        assert_eq!(seen, "abc");
    }
}

/// Messages-panel text for a failed DigiKey connect.
fn digikey_failure_message(reason: &str) -> String {
    format!("DigiKey: connecting the account failed: {reason}")
}

/// Messages-panel text for a failed Mouser key test.
fn mouser_failure_message(reason: &str) -> String {
    format!("Mouser: testing the API key failed: {reason}")
}

#[cfg(test)]
mod failure_message_tests {
    use super::*;

    #[test]
    fn failure_messages_name_the_distributor_and_keep_the_reason() {
        let d = digikey_failure_message("redirect timed out");
        assert!(d.starts_with("DigiKey:") && d.ends_with("redirect timed out"));
        let m = mouser_failure_message("HTTP 401");
        assert!(m.starts_with("Mouser:") && m.ends_with("HTTP 401"));
    }

    #[test]
    fn a_panicked_worker_reads_its_reason_from_the_catalog() {
        let (app, _task) = crate::app::Signex::new();

        let reason = worker_panicked(&app.ui_state.i18n, "task 7 panicked")
            .replace(['\u{2068}', '\u{2069}'], "");

        assert_eq!(reason, "worker thread panicked: task 7 panicked");
    }
}
