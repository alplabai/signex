//! What an extension's `update` may not send (#4039). The `Task` an
//! extension returns may carry any root `Message`, but not one that only
//! the person may send: of the Preferences messages only opening the dialog
//! and moving between its pages pass, no agent message passes (an
//! approval answer among them), and no toggle of another extension's
//! panel passes. Each withheld message becomes the inert
//! one, at every place the host calls an extension's `update`. See
//! `docs/EXTENSION_API.md`, "What `update` may not send".

use iced::Task;

use super::ExtensionId;
use super::requester::{Requester, stamped};
use crate::app::{Message, OverlayMsg, PreferencesMsg};
use crate::panels::PanelKind;
use crate::preferences::PrefMsg;

/// `task` with every message an extension may not send replaced by the
/// inert one. `from_agent` is whether the `update` that returned `task` ran
/// for an agent, read when it was called, so a message the task sends later
/// keeps it. `owner` is the extension whose `update` returned it.
pub(crate) fn guard(task: Task<Message>, from_agent: bool, owner: &ExtensionId) -> Task<Message> {
    guard_for(task, Requester::from_agent_flag(from_agent), owner)
}

/// [`guard`] for an `update` that ran for `requester` (#4045): each
/// `Message::Extension` the task sends carries that requester too, so a
/// request the extension passes to itself keeps it.
pub(crate) fn guard_for(
    task: Task<Message>,
    requester: Requester,
    owner: &ExtensionId,
) -> Task<Message> {
    let owner = owner.clone();
    let from_agent = !requester.is_person();
    task.map(move |message| stamped(screen(message, from_agent, &owner), requester))
}

/// One message of an extension's task, as the application runs it.
fn screen(message: Message, from_agent: bool, owner: &ExtensionId) -> Message {
    // The ask carries who the `update` ran for, whatever the extension put
    // in it: one an agent's command led to is refused (#4039).
    if let Message::Preferences(PreferencesMsg::AgentConnectionsRequested { .. }) = message {
        return Message::Preferences(PreferencesMsg::AgentConnectionsRequested { from_agent });
    }
    if is_withheld(&message) {
        tracing::warn!(
            ?message,
            "dropped a message an extension may not send: only the person sends it"
        );
        return Message::noop();
    }
    if toggles_another_owners_panel(&message, owner) {
        tracing::warn!(
            ?message,
            extension = owner.name(),
            "dropped a toggle of another extension's panel"
        );
        return Message::noop();
    }
    message
}

/// Whether `message` toggles an extension panel `owner` did not add
/// (`ExtensionPanelKind::toggle_message`, #4039).
fn toggles_another_owners_panel(message: &Message, owner: &ExtensionId) -> bool {
    match message {
        Message::Overlay(OverlayMsg::PanelToggled(PanelKind::Extension(kind))) => {
            !owner.owns(kind.key())
        }
        _ => false,
    }
}

/// Whether only the person may send `message`: every Preferences message
/// but opening the dialog and moving between its pages (the answer to the
/// agent connections ask among them), and every agent message.
fn is_withheld(message: &Message) -> bool {
    match message {
        Message::Preferences(preferences) => !is_allowed_preferences(preferences),
        Message::Agent(_) => true,
        _ => false,
    }
}

/// The Preferences messages an extension may send.
fn is_allowed_preferences(message: &PreferencesMsg) -> bool {
    matches!(
        message,
        PreferencesMsg::Open
            | PreferencesMsg::Nav(_)
            | PreferencesMsg::Inner(PrefMsg::Noop | PrefMsg::Nav(_) | PrefMsg::NavSearchChanged(_))
    )
}

#[cfg(test)]
#[path = "task_guard_tests.rs"]
mod tests;
