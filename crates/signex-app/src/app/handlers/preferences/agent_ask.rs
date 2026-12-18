//! The "Allow agent connections?" confirm an extension asks for (#4039). Only
//! the person's Turn on turns agent connections on, through the commit and
//! the `prefs.json` writes Preferences Save uses. Turn on takes no click for
//! the answer guard's time after the confirm opens, and once the person
//! cancelled it after that time no extension's ask opens it again this
//! session. See
//! `docs/EXTENSION_API.md`, "Asking for agent connections".

use iced::{Subscription, Task};
use signex_i18n::{ids, t};

use super::super::super::*;

impl Signex {
    /// An extension asked: open the confirm, unless the ask came from an
    /// extension's `update` that ran for an agent (refused), agent
    /// connections are on already, the confirm is open, or the person
    /// cancelled it earlier this session (a Messages line instead).
    pub(crate) fn handle_agent_connections_requested(&mut self, from_agent: bool) -> Task<Message> {
        agent_connections_requested(self, from_agent)
    }

    /// The person answered the confirm: it closes, and Turn on commits the
    /// preference on as Save would. Turn on does nothing while the answer
    /// guard is on; Cancel then closes the confirm but refuses no later ask.
    pub(crate) fn handle_agent_connections_answered(&mut self, turn_on: bool) -> Task<Message> {
        agent_connections_answered(self, turn_on)
    }

    /// The confirm's answer guard `guard` ran its time.
    pub(crate) fn handle_agent_connections_ask_guard_ended(&mut self, guard: u64) -> Task<Message> {
        agent_connections_ask_guard_ended(self, guard)
    }

    /// The end of the confirm's answer guard, while one is on.
    pub(crate) fn agent_connections_ask_guard_subscription(&self) -> Subscription<Message> {
        agent_connections_ask_guard_subscription(self)
    }
}

fn agent_connections_requested(app: &mut Signex, from_agent: bool) -> Task<Message> {
    if from_agent {
        crate::diagnostics::log_warning(
            "An extension asked for agent connections while serving an agent; refused",
        );
        return Task::none();
    }
    let pages = &app.ui_state.preferences_pages;
    if app.ui_state.agent_connections_enabled || pages.agent_connections_ask_open {
        return Task::none();
    }
    if pages.agent_connections_ask_cancelled {
        // One line per refused ask; nothing opens.
        let i18n = app.ui_state.i18n.as_ref();
        let line = t!(i18n, ids::PREFERENCES_AGENT_CONNECTIONS_ASK_REFUSED);
        crate::diagnostics::log_worded_info(line.into_string());
        return Task::none();
    }
    let pages = &mut app.ui_state.preferences_pages;
    pages.agent_connections_ask_open = true;
    pages.agent_connections_ask_guard.arm();
    Task::none()
}

fn agent_connections_answered(app: &mut Signex, turn_on: bool) -> Task<Message> {
    let pages = &mut app.ui_state.preferences_pages;
    let guarded = pages.agent_connections_ask_guard.on().is_some();
    if turn_on && guarded {
        // Too soon after the confirm opened: the button is greyed.
        return Task::none();
    }
    if !std::mem::take(&mut pages.agent_connections_ask_open) {
        return Task::none();
    }
    if !turn_on && guarded {
        // Cancel closes at once, but a click this soon may have been meant
        // for what was under the confirm: it refuses no later ask.
        crate::diagnostics::log_info(
            "Agent connections ask closed right after it opened; a later ask may open it again",
        );
        return Task::none();
    }
    if !turn_on {
        pages.agent_connections_ask_cancelled = true;
        crate::diagnostics::log_info(
            "Agent connections ask cancelled; later asks from extensions are refused this session",
        );
        return Task::none();
    }
    if app.ui_state.agent_connections_enabled {
        return Task::none();
    }
    app.ui_state.preferences_draft_agent_connections_enabled = true;
    app.commit_agent_connections_pref();
    // Draft and live value agree again: an open Preferences is not left
    // dirty by this change.
    app.recompute_preferences_dirty();
    // Every committed value, this one among them: the writes Save makes.
    Task::batch(app.committed_pref_writes())
}

fn agent_connections_ask_guard_ended(app: &mut Signex, guard: u64) -> Task<Message> {
    (app.ui_state.preferences_pages.agent_connections_ask_guard).end(guard);
    Task::none()
}

fn agent_connections_ask_guard_subscription(app: &Signex) -> Subscription<Message> {
    (app.ui_state.preferences_pages.agent_connections_ask_guard)
        .ended("agent-connections-ask-guard", app.ui_state.io.clock)
        .map(|guard| Message::Preferences(PreferencesMsg::AgentConnectionsAskGuardEnded { guard }))
}
