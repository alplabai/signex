//! What an extension's `update` may not send (#4039). The `Task` an
//! extension returns may carry any root `Message`, but not the ones that
//! change or save the "Allow agent connections" preference: only the person
//! does that, in Preferences. Each of those becomes the inert message, at
//! every place the host calls an extension's `update`. See
//! `docs/EXTENSION_API.md`, "Messages".

use iced::Task;

use crate::app::{Message, PreferencesMsg};
use crate::preferences::PrefMsg;

/// `task` with every message an extension may not send replaced by the
/// inert one. `from_agent` is whether the `update` that returned `task` ran
/// for an agent, read when it was called, so a message the task sends later
/// keeps it.
pub(crate) fn guard(task: Task<Message>, from_agent: bool) -> Task<Message> {
    task.map(move |message| screen(message, from_agent))
}

/// One message of an extension's task, as the application runs it.
fn screen(message: Message, _from_agent: bool) -> Message {
    if is_withheld(&message) {
        tracing::warn!(
            ?message,
            "dropped a message an extension may not send: only the person changes agent connections"
        );
        return Message::noop();
    }
    message
}

/// Whether `message` changes or saves the agent connections preference.
fn is_withheld(message: &Message) -> bool {
    matches!(
        message,
        Message::Preferences(PreferencesMsg::Inner(
            PrefMsg::DraftAgentConnectionsEnabled(_)
                | PrefMsg::DraftAgentPermissionMode(_)
                | PrefMsg::Save
                | PrefMsg::SaveAndClose
        ))
    )
}

#[cfg(test)]
#[path = "task_guard_tests.rs"]
mod tests;
