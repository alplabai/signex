//! The "Allow agent connections?" confirm an extension asks for (#4039). Only
//! the person's Turn on turns agent connections on, through the commit and
//! the `prefs.json` writes Preferences Save uses. See
//! `docs/EXTENSION_API.md`, "Preferences".

use iced::Task;

use super::super::super::*;

impl Signex {
    /// An extension asked: open the confirm, unless the ask came from an
    /// extension's `update` that ran for an agent (refused), agent
    /// connections are on already, or the confirm is open.
    pub(crate) fn handle_agent_connections_requested(&mut self, from_agent: bool) -> Task<Message> {
        agent_connections_requested(self, from_agent)
    }

    /// The person answered the confirm: it closes, and Turn on commits the
    /// preference on as Save would.
    pub(crate) fn handle_agent_connections_answered(&mut self, turn_on: bool) -> Task<Message> {
        agent_connections_answered(self, turn_on)
    }
}

fn agent_connections_requested(app: &mut Signex, from_agent: bool) -> Task<Message> {
    if from_agent {
        crate::diagnostics::log_warning(
            "An extension asked for agent connections while serving an agent; refused",
        );
        return Task::none();
    }
    if app.ui_state.agent_connections_enabled
        || app.ui_state.preferences_pages.agent_connections_ask_open
    {
        return Task::none();
    }
    app.ui_state.preferences_pages.agent_connections_ask_open = true;
    Task::none()
}

fn agent_connections_answered(app: &mut Signex, turn_on: bool) -> Task<Message> {
    let was_open = std::mem::take(&mut app.ui_state.preferences_pages.agent_connections_ask_open);
    if !was_open || !turn_on || app.ui_state.agent_connections_enabled {
        return Task::none();
    }
    app.ui_state.preferences_draft_agent_connections_enabled = true;
    app.commit_agent_connections_pref();
    // Every committed value, this one among them: the writes Save makes.
    Task::batch(app.committed_pref_writes())
}
