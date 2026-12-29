//! #834 review: a `DigiKeyOAuthResult` from a cancelled flow that still
//! carries `connected_label: Some` means the token was stored before the
//! cancel landed. The handler must request the keyring delete (off the
//! `update` thread, as a `Task`) and must not request it otherwise.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use iced::futures::StreamExt;
use signex_io::{EffectScope, Reply, answer_inline};
use signex_library::ports::conformance::scope_of;
use signex_library::ports::fakes::{MemoryDistributors, MemoryVault};
use signex_library::ports::{
    CredentialChange, CredentialName, CredentialOutcome, CredentialVault, Secret,
};

use crate::app::{Message, Signex};
use crate::configure::native::native_ports;
use crate::library::messages::{LibraryMessage, SettingsMsg};

/// The person's keychain, in memory: the ports hold one clone, the test one.
#[derive(Clone, Default)]
struct TestVault {
    kept: Arc<MemoryVault>,
    changes: Arc<AtomicUsize>,
    /// Why it keeps and forgets nothing.
    closed: Option<&'static str>,
}

impl TestVault {
    fn changes(&self) -> usize {
        self.changes.load(Ordering::SeqCst)
    }

    /// The DigiKey token in the keyring's one slot.
    fn token(&self) -> Option<String> {
        self.kept.kept(&CredentialName::DigiKeySignIn)
    }

    /// What a sign-in that ends well does.
    fn write_token(&self, token: &str) {
        let keep = CredentialChange::Keep {
            name: CredentialName::DigiKeySignIn,
            secret: Secret::new(token.to_owned()),
        };
        let scope = scope_of(&signex_io::StoreKey::root("/keychain").expect("a key"));
        answer_inline(|reply| self.kept.change(&scope, keep, reply))
            .expect("an answer")
            .expect("kept");
    }
}

impl CredentialVault for TestVault {
    fn change(
        &self,
        scope: &EffectScope,
        change: CredentialChange,
        reply: Reply<CredentialOutcome>,
    ) {
        self.changes.fetch_add(1, Ordering::SeqCst);
        match self.closed {
            Some(why) => reply.send(Err(why.to_owned())),
            None => self.kept.change(scope, change, reply),
        }
    }
}

/// An app whose credentials are kept in `vault`, and whose distributors take
/// the key `good` and sign in `me@example.com`, asking nobody.
fn app_keeping_in(vault: &TestVault) -> Signex {
    let (mut app, _startup) = Signex::new();
    let distributors = MemoryDistributors::new([].into(), "good", "me@example.com");
    let ports = native_ports()
        .with_distributors(Box::new(distributors))
        .with_credential_vault(Box::new(vault.clone()));
    app.configure_ports(ports)
        .expect("the native set has every required port");
    app
}

fn result_message(generation: u64, connected_label: Option<&str>) -> SettingsMsg {
    SettingsMsg::DigiKeyOAuthResult {
        generation,
        connected_label: connected_label.map(str::to_string),
        error: None,
    }
}

/// Run every `Message` the task produces to completion on a throwaway
/// runtime, the way iced's executor would.
fn drain(task: iced::Task<Message>) -> Vec<Message> {
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime");
    rt.block_on(async {
        let mut out = Vec::new();
        while let Some(action) = stream.next().await {
            if let iced_runtime::Action::Output(m) = action {
                out.push(m);
            }
        }
        out
    })
}

#[test]
fn stale_connected_result_requests_the_token_delete_and_reports_it() {
    let vault = TestVault::default();
    let mut app = app_keeping_in(&vault);
    app.library.settings.digikey_flow_generation = 5;

    // Not stale: the live flow's own result never deletes the token.
    let live = app.handle_library_settings_message(result_message(5, Some("me@example.com")));
    assert!(drain(live).is_empty(), "a live result schedules no task");
    assert_eq!(vault.changes(), 0);

    // Stale + Cancelled/Failed outcome: nothing was stored, nothing to delete.
    let stale_none = app.handle_library_settings_message(result_message(1, None));
    assert!(drain(stale_none).is_empty());
    assert_eq!(vault.changes(), 0);

    // Stale + Connected: the delete is requested, and its result comes
    // back as a message for the handler to log.
    let stale = app.handle_library_settings_message(result_message(1, Some("me@example.com")));
    assert_eq!(stale.units(), 1, "the delete must be a Task, not inline IO");
    let messages = drain(stale);
    assert_eq!(
        vault.changes(),
        1,
        "the stale Connected branch must request the delete"
    );
    assert!(matches!(
        messages.as_slice(),
        [Message::Library(LibraryMessage::Settings(
            SettingsMsg::DigiKeyStaleTokenRemoved(Ok(()))
        ))]
    ));
}

/// Cancelled flow A already wrote its token; the user presses Connect again
/// before A's stale `Connected` is processed. B must not start, so B can
/// never write between A's write and A's cleanup, and B's token survives.
/// #856: the keyring has one slot, so the stale cleanup is only safe while no
/// second writer can exist.
#[test]
fn a_second_connect_waits_for_the_cancelled_flows_cleanup_so_its_token_survives() {
    let vault = TestVault::default();
    let mut app = app_keeping_in(&vault);

    // Flow A starts (its worker task is never run here), then writes.
    drop(app.handle_library_settings_message(SettingsMsg::DigiKeyConnect));
    let generation_a = app.library.settings.digikey_flow_generation;
    vault.write_token("token-a");
    drop(app.handle_library_settings_message(SettingsMsg::DigiKeyCancel));

    // Connect B while A's result is still outstanding: refused, no new flow.
    let refused = app.handle_library_settings_message(SettingsMsg::DigiKeyConnect);
    assert!(drain(refused).is_empty());
    assert!(!app.library.settings.digikey_in_flight);
    assert!(app.library.settings.digikey_worker_busy);
    assert!(
        app.library
            .settings
            .digikey_status
            .as_deref()
            .is_some_and(|s| s.contains("winding down")),
        "the refusal must be visible to the user"
    );

    // A's stale Connected arrives: delete scheduled, B still refused.
    let cleanup =
        app.handle_library_settings_message(result_message(generation_a, Some("DigiKey")));
    drop(app.handle_library_settings_message(SettingsMsg::DigiKeyConnect));
    assert!(
        !app.library.settings.digikey_in_flight,
        "B waits for the delete"
    );
    let messages = drain(cleanup);
    assert_eq!(vault.token(), None, "A's token was removed");
    for message in messages {
        if let Message::Library(LibraryMessage::Settings(m)) = message {
            drop(app.handle_library_settings_message(m));
        }
    }

    // Only now can B start; its token is written after A's cleanup.
    drop(app.handle_library_settings_message(SettingsMsg::DigiKeyConnect));
    assert!(app.library.settings.digikey_in_flight);
    vault.write_token("token-b");
    let generation_b = app.library.settings.digikey_flow_generation;
    drop(app.handle_library_settings_message(result_message(generation_b, Some("DigiKey"))));
    assert_eq!(
        vault.token().as_deref(),
        Some("token-b"),
        "B's token must survive"
    );
}

/// Connect asks the distributor service off the update thread and shows the
/// account it answers with.
#[test]
fn a_connect_signs_in_through_the_service_and_shows_the_account() {
    let mut app = app_keeping_in(&TestVault::default());

    let task = app.handle_library_settings_message(SettingsMsg::DigiKeyConnect);
    assert_eq!(task.units(), 1, "the sign-in must be a Task, not inline IO");
    run_settings(&mut app, task);

    let settings = &app.library.settings;
    assert_eq!(
        settings.digikey_account_email.as_deref(),
        Some("me@example.com")
    );
    assert_eq!(
        settings.digikey_status.as_deref(),
        Some("Connected as me@example.com")
    );
}

/// The Mouser status after a test of `key`, kept in `vault`.
fn mouser_status_of(key: &str, vault: &TestVault) -> String {
    let mut app = app_keeping_in(vault);
    app.library.settings.mouser_api_key_buf = key.into();
    let task = app.handle_library_settings_message(SettingsMsg::MouserTest);
    assert_eq!(task.units(), 1, "the test must be a Task, not inline IO");
    run_settings(&mut app, task);
    app.library.settings.mouser_status.expect("a status")
}

#[test]
fn a_mouser_key_that_works_is_kept() {
    let vault = TestVault::default();

    let status = mouser_status_of("good", &vault);

    assert_eq!(status, "\u{2713} Connected & key saved to keyring.");
    assert_eq!(
        vault.kept.kept(&CredentialName::MouserKey).as_deref(),
        Some("good")
    );
}

#[test]
fn a_mouser_key_that_fails_its_test_is_not_kept() {
    let vault = TestVault::default();

    let status = mouser_status_of("wrong", &vault);

    assert!(status.starts_with("Failed: "), "{status}");
    assert_eq!(vault.changes(), 0);
}

/// MD-17 / #976: a missing OS keychain is a visible failure.
#[test]
fn a_mouser_key_that_cannot_be_saved_tells_the_user_why() {
    let vault = TestVault {
        closed: Some("OS keychain unavailable (no Secret Service provider)."),
        ..TestVault::default()
    };

    assert_eq!(
        mouser_status_of("good", &vault),
        "Failed: API key valid, but it could not be saved: \
         OS keychain unavailable (no Secret Service provider)."
    );
}

/// A cancelled flow whose worker stored nothing frees the slot at once.
#[test]
fn a_cancelled_flow_that_stored_nothing_frees_connect() {
    let (mut app, _startup) = Signex::new();
    drop(app.handle_library_settings_message(SettingsMsg::DigiKeyConnect));
    let generation = app.library.settings.digikey_flow_generation;
    drop(app.handle_library_settings_message(SettingsMsg::DigiKeyCancel));
    assert!(app.library.settings.digikey_worker_busy);
    drop(app.handle_library_settings_message(result_message(generation, None)));
    assert!(!app.library.settings.digikey_worker_busy);
}

/// Connected, then a reconnect cancelled after its token was stored: the
/// cleanup empties the keyring, so the panel must stop saying "Connected".
#[test]
fn removing_the_stale_token_clears_the_connected_label() {
    let (mut app, _startup) = Signex::new();
    app.library.settings.digikey_account_email = Some("DigiKey".to_string());
    app.library.settings.digikey_status = Some("Connected as DigiKey".to_string());
    app.library.settings.digikey_worker_busy = true;

    drop(app.handle_library_settings_message(SettingsMsg::DigiKeyStaleTokenRemoved(Ok(()))));

    assert_eq!(app.library.settings.digikey_account_email, None);
    assert_eq!(
        app.library.settings.digikey_status.as_deref(),
        Some("Not connected")
    );

    // A failed delete leaves the token in place, so the label stays.
    app.library.settings.digikey_account_email = Some("DigiKey".to_string());
    drop(
        app.handle_library_settings_message(SettingsMsg::DigiKeyStaleTokenRemoved(Err(
            "locked".to_string()
        ))),
    );
    assert_eq!(
        app.library.settings.digikey_account_email.as_deref(),
        Some("DigiKey")
    );
}

#[test]
fn the_busy_refusal_is_one_clean_sentence() {
    let (mut app, _startup) = Signex::new();
    app.library.settings.digikey_worker_busy = true;

    drop(app.handle_library_settings_message(SettingsMsg::DigiKeyConnect));

    let status = app.library.settings.digikey_status.expect("status");
    assert!(!status.contains("  "), "no run of spaces: {status:?}");
    assert!(status.contains("winding down; try Connect"), "{status:?}");
}

fn connected_app(vault: &TestVault) -> Signex {
    let mut app = app_keeping_in(vault);
    app.library.settings.digikey_account_email = Some("me@example.com".to_string());
    app.library.settings.digikey_status = Some("Connected as me@example.com".to_string());
    app
}

#[test]
fn disconnect_removes_the_token_off_the_update_thread_then_clears_the_account() {
    let vault = TestVault::default();
    vault.write_token("token");
    let mut app = connected_app(&vault);

    let task = app.handle_library_settings_message(SettingsMsg::DigiKeyDisconnectRequested);
    assert_eq!(task.units(), 1, "the delete must be a Task, not inline IO");
    assert_eq!(vault.changes(), 0);
    assert!(
        app.library.settings.digikey_worker_busy,
        "the keyring slot is held until the delete is done"
    );
    let again = app.handle_library_settings_message(SettingsMsg::DigiKeyDisconnectRequested);
    assert!(drain(again).is_empty(), "a second press starts nothing");

    let messages = drain(task);
    assert_eq!((vault.changes(), vault.token()), (1, None));
    assert!(matches!(
        messages.as_slice(),
        [Message::Library(LibraryMessage::Settings(
            SettingsMsg::DigiKeyDisconnected(Ok(()))
        ))]
    ));
    for message in messages {
        if let Message::Library(LibraryMessage::Settings(m)) = message {
            drop(app.handle_library_settings_message(m));
        }
    }
    assert_eq!(app.library.settings.digikey_account_email, None);
    assert_eq!(app.library.settings.digikey_status, None);
    assert!(!app.library.settings.digikey_worker_busy);
}

#[test]
fn a_failed_disconnect_keeps_the_account_and_says_why() {
    let mut app = connected_app(&TestVault::default());
    app.library.settings.digikey_worker_busy = true;

    drop(
        app.handle_library_settings_message(SettingsMsg::DigiKeyDisconnected(Err(
            "keyring locked".to_string(),
        ))),
    );

    assert_eq!(
        app.library.settings.digikey_account_email.as_deref(),
        Some("me@example.com"),
        "the token is still stored, so the account stays"
    );
    assert_eq!(
        app.library.settings.digikey_disconnect_error.as_deref(),
        Some("keyring locked")
    );
    assert!(!app.library.settings.digikey_worker_busy);
}

#[test]
fn disconnect_waits_while_a_connect_is_running() {
    let mut app = connected_app(&TestVault::default());
    app.library.settings.digikey_in_flight = true;
    let task = app.handle_library_settings_message(SettingsMsg::DigiKeyDisconnectRequested);
    assert!(drain(task).is_empty());
    assert!(app.library.settings.digikey_account_email.is_some());
}

/// Run a settings task the way iced would and feed its results back.
fn run_settings(app: &mut Signex, task: iced::Task<Message>) {
    for message in drain(task) {
        let Message::Library(LibraryMessage::Settings(msg)) = message else {
            panic!("a settings task answers with a settings message");
        };
        drop(app.handle_library_settings_message(msg));
    }
}

/// Dropping a dragged distributor on a row moves it there and saves
/// the order the way Up / Down do. One test, since both write the shared
/// `distributors.toml` of this test process. The save is a Task (#2626):
/// the order is in the Model at once and on disk once the task ran.
#[test]
fn a_dropped_distributor_takes_the_row_and_the_order_is_saved_like_up_down() {
    use signex_library::DistributorSource::{DigiKey, Jlcpcb, Lcsc, Mouser};
    let (mut app, _startup) = Signex::new();
    app.library.settings.preferred_order = vec![DigiKey, Mouser, Lcsc, Jlcpcb];

    // Hovering without a drag marks nothing.
    drop(app.handle_library_settings_message(SettingsMsg::PreferenceDragHovered(Lcsc)));
    assert_eq!(app.library.settings.preferred_order_drop_target, None);

    drop(app.handle_library_settings_message(SettingsMsg::PreferenceDragStarted(Jlcpcb)));
    drop(app.handle_library_settings_message(SettingsMsg::PreferenceDragHovered(Mouser)));
    assert_eq!(
        app.library.settings.preferred_order_drop_target,
        Some(Mouser)
    );
    let save = app.handle_library_settings_message(SettingsMsg::PreferenceDropped(Mouser));
    assert_eq!(save.units(), 1, "the save must be a Task, not inline IO");

    let moved = vec![DigiKey, Jlcpcb, Mouser, Lcsc];
    assert_eq!(app.library.settings.preferred_order, moved);
    assert_eq!(app.library.settings.preferred_order_drag, None);
    assert_eq!(app.library.settings.preferred_order_drop_target, None);
    run_settings(&mut app, save);
    assert_eq!(app.library.settings.preferred_order_error, None);
    assert_eq!(
        crate::library::settings::persistence::load_preferred_order(),
        moved,
        "saved to distributors.toml"
    );

    // Up keeps saving through the same path.
    let save = app.handle_library_settings_message(SettingsMsg::PreferenceUp(Lcsc));
    assert_eq!(save.units(), 1, "Up saves in a Task too");
    let up = vec![DigiKey, Jlcpcb, Lcsc, Mouser];
    assert_eq!(app.library.settings.preferred_order, up);
    run_settings(&mut app, save);
    assert_eq!(
        crate::library::settings::persistence::load_preferred_order(),
        up
    );

    // A release off the list ends the drag; a drop with no drag moves nothing.
    drop(app.handle_library_settings_message(SettingsMsg::PreferenceDragStarted(DigiKey)));
    drop(app.handle_library_settings_message(SettingsMsg::PreferenceDragEnded));
    let none = app.handle_library_settings_message(SettingsMsg::PreferenceDropped(Mouser));
    assert_eq!(none.units(), 0, "nothing moved, nothing saved");
    assert_eq!(app.library.settings.preferred_order, up);
    assert_eq!(app.library.settings.preferred_order_drag, None);
}

/// A failed save shows its reason; a late result of an older order does
/// not overwrite the caption of the newest one.
#[test]
fn only_the_newest_order_save_sets_the_error_caption() {
    let (mut app, _startup) = Signex::new();
    app.library.settings.preferred_order_save_generation = 3;

    drop(
        app.handle_library_settings_message(SettingsMsg::PreferenceOrderSaved {
            generation: 3,
            result: Err("disk full".into()),
        }),
    );
    assert_eq!(
        app.library.settings.preferred_order_error.as_deref(),
        Some("disk full")
    );

    drop(
        app.handle_library_settings_message(SettingsMsg::PreferenceOrderSaved {
            generation: 2,
            result: Ok(()),
        }),
    );
    assert_eq!(
        app.library.settings.preferred_order_error.as_deref(),
        Some("disk full"),
        "an older save's result is ignored"
    );

    drop(
        app.handle_library_settings_message(SettingsMsg::PreferenceOrderSaved {
            generation: 3,
            result: Ok(()),
        }),
    );
    assert_eq!(app.library.settings.preferred_order_error, None);
}

/// Two saves whose workers run out of order: the older one, arriving
/// after the newer wrote, does not write, so the newest order stays.
#[test]
fn an_older_order_save_never_lands_after_a_newer_one() {
    let written = std::sync::Mutex::new(0);
    let mut writes = Vec::new();

    assert_eq!(
        super::settings::save_in_turn(&written, 2, || {
            writes.push(2);
            Ok(())
        }),
        Ok(())
    );
    assert_eq!(
        super::settings::save_in_turn(&written, 1, || {
            writes.push(1);
            Ok(())
        }),
        Ok(()),
        "a superseded save is not an error"
    );
    assert_eq!(writes, vec![2]);

    // A failed newest save still blocks the older order from landing.
    assert_eq!(
        super::settings::save_in_turn(&written, 4, || Err("denied".to_string())),
        Err("denied".to_string())
    );
    super::settings::save_in_turn(&written, 3, || {
        writes.push(3);
        Ok(())
    })
    .unwrap();
    assert_eq!(writes, vec![2]);
}

/// The Mouser pill reads the last test; an edited key is untested again.
#[test]
fn the_mouser_test_outcome_is_kept_until_the_key_changes() {
    let (mut app, _startup) = Signex::new();
    app.library.settings.mouser_in_flight = true;
    drop(app.handle_library_settings_message(SettingsMsg::MouserTestResult(Ok(()))));
    assert_eq!(app.library.settings.mouser_key_verified, Some(true));

    drop(app.handle_library_settings_message(SettingsMsg::MouserApiKeyChanged("k2".into())));
    assert_eq!(app.library.settings.mouser_key_verified, None);
    assert_eq!(app.library.settings.mouser_status, None);
    assert_eq!(app.library.settings.mouser_api_key_buf, "k2");
}
