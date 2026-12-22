//! Agent connections as an extension reads them (#4179): whether "Allow
//! agent connections" is on, and whether a command client can attach now.
//! A change reaches each extension as an [`AgentConnectionsChanged`]
//! message at the next frame, after the context change. Rules:
//! `docs/EXTENSION_API.md`, "Asking for agent connections".

use iced::Task;

use super::{ExtensionHost, ExtensionMsg};
use crate::app::{Message, Signex};

/// Agent connections as they are now. The default is off and not
/// listening.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct AgentConnections {
    /// The setting as committed, by Preferences Save or the confirm's Turn
    /// on.
    pub on: bool,
    /// A command client can attach now: the listener is up and the
    /// registry entries name it.
    pub listening: bool,
}

impl AgentConnections {
    pub(crate) fn new(on: bool, listening: bool) -> Self {
        Self { on, listening }
    }
}

/// The payload of the message that tells an extension agent connections
/// changed: the setting, the listener, or both. Only the application makes
/// one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct AgentConnectionsChanged {
    /// The setting as committed.
    pub on: bool,
    /// A command client can attach now.
    pub listening: bool,
}

impl AgentConnectionsChanged {
    pub(crate) fn new(now: AgentConnections) -> Self {
        Self {
            on: now.on,
            listening: now.listening,
        }
    }
}

/// Agent connections as last read, and as last sent to the extensions.
#[derive(Debug, Default)]
pub(super) struct AgentConnectionsFeed {
    now: AgentConnections,
    sent: AgentConnections,
}

impl ExtensionHost {
    /// Agent connections as last read, which every view hook receives
    /// (`ViewContext::agent_connections`).
    pub fn agent_connections(&self) -> AgentConnections {
        self.agent_connections.now
    }

    /// Keep `now` as the values read after an update.
    pub(crate) fn observe_agent_connections(&mut self, now: AgentConnections) {
        self.agent_connections.now = now;
    }

    /// Do the values read differ from the ones last sent? A change undone
    /// before the frame owes nothing.
    pub(crate) fn is_agent_connections_owed(&self) -> bool {
        self.agent_connections.now != self.agent_connections.sent
    }

    /// Hand each installed extension the values read, when they differ
    /// from the ones last sent.
    pub(crate) fn deliver_agent_connections(&mut self) -> Task<Message> {
        if !self.is_agent_connections_owed() {
            return Task::none();
        }
        let now = self.agent_connections.now;
        self.agent_connections.sent = now;
        let changed = AgentConnectionsChanged::new(now);
        let from_agent = self.agent_origin;
        let tasks: Vec<_> = self
            .installed
            .iter_mut()
            .map(|entry| {
                let message = ExtensionMsg::new(entry.id.clone(), changed);
                super::task_guard::guard(entry.extension.update(message), from_agent, &entry.id)
            })
            .collect();
        Task::batch(tasks)
    }
}

impl Signex {
    /// Read agent connections after an update; a change is sent at the next
    /// frame. Reads nothing when no extension is installed.
    pub(crate) fn sync_extension_agent_connections(&mut self) {
        sync_agent_connections(self)
    }
}

fn sync_agent_connections(app: &mut Signex) {
    if app.extensions.is_empty() {
        return;
    }
    let on = app.ui_state.agent_connections_enabled;
    let now = AgentConnections::new(on, app.agent.is_listening());
    app.extensions.observe_agent_connections(now);
}
