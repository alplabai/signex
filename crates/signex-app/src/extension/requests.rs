//! What an extension asks the person for (#4039): the application shows its
//! own dialog, and only the person's answer acts. See
//! `docs/EXTENSION_API.md`, "Preferences".

use crate::app::{Message, PreferencesMsg};

/// The message that asks the person to turn agent connections on. Returned
/// from `update`, it opens the application's "Allow agent connections?"
/// confirm, with the setting's own help text, Cancel and Turn on; nothing
/// changes until the person presses Turn on. It does nothing while agent
/// connections are on, and is refused when the `update` that returned it ran
/// for an agent (a command an agent ran, a headless run).
pub fn agent_connections_request() -> Message {
    Message::Preferences(PreferencesMsg::AgentConnectionsRequested { from_agent: false })
}
