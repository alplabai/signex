//! The Trust this library server? card: raised once per origin, Confirm saves
//! the origin and mounts again, Cancel saves nothing and sends nothing.

use std::sync::atomic::Ordering;

use super::*;
use crate::app::state::NoticeAction;
use crate::library::LibraryMessage;
use crate::library::database_mounts::{
    origin_of, persist_confirmed_origin, unconfirmed_origin_error, unconfirmed_origin_of,
};
use crate::library::database_mounts_tests::{database_file, server};
use crate::library::mount::{MountIntent, PreparedMountCell, prepare_mount};

/// A mount of `path` that stopped at the unconfirmed server `url`, delivered
/// the way the worker delivers it.
fn finish_unconfirmed(app: &mut Signex, path: &std::path::Path, url: &str, intent: MountIntent) {
    app.library.request_mount(path, intent);
    let error = unconfirmed_origin_error(&origin_of(url).expect("origin"), path);
    let _ = app.update(Message::Library(LibraryMessage::MountFinished {
        path: path.to_path_buf(),
        prepared: PreparedMountCell::new(Err(error)),
    }));
}

fn card_origin(app: &Signex) -> Option<String> {
    match app.document_view.error_notice.as_ref()?.action.as_ref()? {
        NoticeAction::TrustLibraryServer { origin, .. } => Some(origin.clone()),
        _ => None,
    }
}

fn dismiss(app: &mut Signex) {
    let _ = app.update(Message::Overlay(OverlayMsg::DismissErrorNotice));
}

fn said_since(since: Option<u64>, needle: &str) -> bool {
    crate::diagnostics::recent_entries()
        .iter()
        .any(|e| Some(e.id) > since && e.message.contains(needle))
}

#[test]
fn an_unconfirmed_origin_raises_the_card_once() {
    let dir = tempfile::tempdir().unwrap();
    let (url, seen) = server();
    let (first, _) = database_file(&dir.path().join("a"), &url, "@signex-keychain:team");
    let (second, _) = database_file(&dir.path().join("b"), &url, "@signex-keychain:team");
    let (mut app, _boot) = Signex::new();

    finish_unconfirmed(&mut app, &first, &url, MountIntent::OpenBrowserTab);
    assert_eq!(card_origin(&app), Some(origin_of(&url).unwrap()));
    let notice = app.document_view.error_notice.clone().expect("card");
    assert!(
        notice
            .detail_text(&app.ui_state.i18n)
            .contains("will send your library token to this server")
    );

    // A second library on the same server does not replace or repeat it.
    finish_unconfirmed(&mut app, &second, &url, MountIntent::Silent);
    assert_eq!(app.document_view.error_notice, Some(notice));
    assert!(app.library.open_libraries.is_empty());
    assert_eq!(seen.load(Ordering::SeqCst), 0, "nothing was sent");
}

#[test]
fn cancel_saves_nothing_sends_nothing_and_says_the_library_was_not_opened() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let (url, seen) = server();
    let (file, _) = database_file(dir.path(), &url, "@signex-keychain:team");
    let (mut app, _boot) = Signex::new();
    finish_unconfirmed(&mut app, &file, &url, MountIntent::OpenBrowserTab);
    let since = crate::diagnostics::newest_entry_id();

    dismiss(&mut app);

    assert!(app.document_view.error_notice.is_none());
    assert!(said_since(since, "was not opened"), "Messages line");
    assert!(
        !crate::fonts::read_confirmed_library_origins().contains(&origin_of(&url).unwrap()),
        "nothing persisted"
    );
    assert_eq!(seen.load(Ordering::SeqCst), 0);
    // Boot may queue other libraries; this one is not mounted again.
    assert!(!app.library.pending_mounts.contains_key(&file));
    // The answer was given, so the origin can be asked about again.
    assert!(
        app.library
            .database
            .should_ask_to_confirm(&origin_of(&url).unwrap())
    );
}

#[test]
fn a_second_unconfirmed_origin_asks_again() {
    let dir = tempfile::tempdir().unwrap();
    let (url_a, _) = server();
    let (url_b, _) = server();
    let (file_a, _) = database_file(&dir.path().join("a"), &url_a, "@signex-keychain:team");
    let (file_b, _) = database_file(&dir.path().join("b"), &url_b, "@signex-keychain:team");
    let (mut app, _boot) = Signex::new();

    finish_unconfirmed(&mut app, &file_a, &url_a, MountIntent::Silent);
    assert_eq!(card_origin(&app), Some(origin_of(&url_a).unwrap()));
    dismiss(&mut app);
    assert!(card_origin(&app).is_none());

    finish_unconfirmed(&mut app, &file_b, &url_b, MountIntent::Silent);
    assert_eq!(card_origin(&app), Some(origin_of(&url_b).unwrap()));
}

/// A File Changed on Disk card waiting for its re-check holds the card
/// slot: the trust card does not go up ahead of it, and the library is
/// reported in Messages as when another card is up (#3776).
#[test]
fn a_disk_card_waiting_for_its_recheck_keeps_the_trust_card_back() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let (url, seen) = server();
    let (file, _) = database_file(dir.path(), &url, "@signex-keychain:team");
    let (mut app, _boot) = Signex::new();
    let job = dir.path().join("fab.snxout");
    app.document_view.hold_slot_for_a_disk_card_recheck(&job);
    let since = crate::diagnostics::newest_entry_id();

    finish_unconfirmed(&mut app, &file, &url, MountIntent::OpenBrowserTab);

    assert!(
        app.document_view.error_notice.is_none(),
        "no card goes up ahead of the re-check"
    );
    assert!(app.document_view.disk_card_recheck.is_some());
    assert!(said_since(since, "is not confirmed yet"), "Messages line");
    assert_eq!(seen.load(Ordering::SeqCst), 0, "nothing was sent");
}

#[tokio::test(flavor = "multi_thread")]
async fn confirm_saves_the_origin_and_mounts_again() {
    let dir = tempfile::tempdir().unwrap();
    let (url, seen) = server();
    let origin = origin_of(&url).unwrap();
    let (file, _) = database_file(dir.path(), &url, "@signex-keychain:team");
    let (mut app, _boot) = Signex::new();
    finish_unconfirmed(&mut app, &file, &url, MountIntent::OpenBrowserTab);

    let _ = app.update(Message::Library(LibraryMessage::OriginTrustConfirmed {
        origin: origin.clone(),
        path: file.clone(),
        intent: MountIntent::OpenBrowserTab,
    }));
    assert!(app.document_view.error_notice.is_none(), "the card closes");

    // What the task the handler returns does, run directly.
    let saved = persist_confirmed_origin(origin.clone()).await;
    assert!(saved);
    assert!(crate::fonts::read_confirmed_library_origins().contains(&origin));
    let _ = app.update(Message::Library(LibraryMessage::OriginTrustSaved {
        origin: origin.clone(),
        path: file.clone(),
        intent: MountIntent::OpenBrowserTab,
        saved,
    }));
    assert_eq!(
        app.library.pending_mounts.get(&file),
        Some(&MountIntent::OpenBrowserTab),
        "the same mount was requested again"
    );

    // The worker now gets past the confirmation: whatever stops it next (the
    // keychain here) is not the origin.
    let path = file.clone();
    let error = tokio::task::spawn_blocking(move || prepare_mount(&path))
        .await
        .unwrap()
        .err()
        .expect("the test has no keychain entry");
    assert!(unconfirmed_origin_of(&error).is_none(), "{error}");
    assert_eq!(seen.load(Ordering::SeqCst), 0, "no token, so no request");
}

#[test]
fn a_failed_save_does_not_mount_and_says_so() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let (url, _seen) = server();
    let (file, _) = database_file(dir.path(), &url, "@signex-keychain:team");
    let (mut app, _boot) = Signex::new();
    let since = crate::diagnostics::newest_entry_id();

    let _ = app.update(Message::Library(LibraryMessage::OriginTrustSaved {
        origin: origin_of(&url).unwrap(),
        path: file.clone(),
        intent: MountIntent::Silent,
        saved: false,
    }));

    // Boot may queue other libraries; this one is not mounted.
    assert!(!app.library.pending_mounts.contains_key(&file));
    assert!(said_since(since, "could not be saved"));
}
