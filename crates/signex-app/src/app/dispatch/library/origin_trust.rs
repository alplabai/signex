//! The Trust this library server? card: the first mount of a library on a
//! server origin the user has not confirmed asks before any token is sent.
//!
//! `update` only decides and records; saving the answer is
//! [`persist_confirmed_origin`] on a blocking worker, and the mount that
//! follows is the ordinary off-thread one.

use std::path::PathBuf;

use super::*;
use crate::app::state::{ErrorNotice, NoticeAction};
use crate::library::database_mounts::persist_confirmed_origin;
use crate::library::mount::{MountIntent, MountRequest, spawn_pending_mounts};

impl Signex {
    /// A mount of `path` stopped at the unconfirmed server `origin`. Raise the
    /// card the first time this origin is met; while it is open (or when
    /// another card, or one waiting for its re-check, holds the slot) the
    /// library is reported in Messages.
    pub(super) fn ask_origin_trust(&mut self, origin: String, path: PathBuf, intent: MountIntent) {
        ask_origin_trust(self, origin, path, intent)
    }

    /// Confirm was pressed: close the card and save the origin off-thread.
    pub(super) fn handle_origin_trust_confirmed(
        &mut self,
        origin: String,
        path: PathBuf,
        intent: MountIntent,
    ) -> Task<Message> {
        handle_origin_trust_confirmed(self, origin, path, intent)
    }

    /// The answer was written (or could not be): mount the library again, now
    /// that the worker reads the origin as confirmed.
    pub(super) fn handle_origin_trust_saved(
        &mut self,
        origin: String,
        path: PathBuf,
        intent: MountIntent,
        saved: bool,
    ) -> Task<Message> {
        handle_origin_trust_saved(self, origin, path, intent, saved)
    }

    /// Cancel or Esc on the card (any dismissal): nothing is saved, nothing is
    /// sent, and Messages says the library was not opened. A no-op for every
    /// other card.
    pub(crate) fn decline_origin_trust(&mut self) {
        decline_origin_trust(self)
    }

    fn trust_card_is_open(&self) -> bool {
        trust_card_is_open(self)
    }
}

fn ask_origin_trust(app: &mut Signex, origin: String, path: PathBuf, intent: MountIntent) {
    let slot_free = app.document_view.card_slot_free();
    if slot_free && app.library.database.should_ask_to_confirm(&origin) {
        app.document_view.error_notice =
            Some(ErrorNotice::trust_library_server(&origin, &path, intent));
    } else {
        crate::diagnostics::log_warning(format!(
            "[library] A library was not opened: the library server {origin} is not \
                 confirmed yet ({})",
            path.display()
        ));
    }
}

fn handle_origin_trust_confirmed(
    app: &mut Signex,
    origin: String,
    path: PathBuf,
    intent: MountIntent,
) -> Task<Message> {
    if app.trust_card_is_open() {
        app.document_view.close_error_notice();
    }
    let saved_origin = origin.clone();
    Task::perform(persist_confirmed_origin(origin), move |saved| {
        Message::Library(LibraryMessage::OriginTrustSaved {
            origin: saved_origin.clone(),
            path: path.clone(),
            intent,
            saved,
        })
    })
}

fn handle_origin_trust_saved(
    app: &mut Signex,
    origin: String,
    path: PathBuf,
    intent: MountIntent,
    saved: bool,
) -> Task<Message> {
    app.library.database.origin_answered(&origin);
    if !saved {
        crate::diagnostics::log_warning(format!(
            "[library] A library was not opened: the confirmation of the library server \
                 {origin} could not be saved ({})",
            path.display()
        ));
        return Task::none();
    }
    match app.library.request_mount(&path, intent) {
        MountRequest::Spawn => spawn_pending_mounts(app, vec![path]),
        MountRequest::AlreadyMounted | MountRequest::InFlight => Task::none(),
    }
}

fn decline_origin_trust(app: &mut Signex) {
    let Some(NoticeAction::TrustLibraryServer { origin, path, .. }) = app
        .document_view
        .error_notice
        .as_ref()
        .and_then(|notice| notice.action.clone())
    else {
        return;
    };
    app.library.database.origin_answered(&origin);
    crate::diagnostics::log_warning(format!(
        "[library] A library was not opened: the library server {origin} was not \
             confirmed ({})",
        path.display()
    ));
}

fn trust_card_is_open(app: &Signex) -> bool {
    app.document_view
        .error_notice
        .as_ref()
        .is_some_and(|notice| {
            matches!(notice.action, Some(NoticeAction::TrustLibraryServer { .. }))
        })
}
