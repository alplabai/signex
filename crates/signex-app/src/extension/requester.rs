//! Who started a request an extension handles (#4043, #4045). A
//! `Message::Extension` carries it, so a message an extension passes to
//! itself keeps the original requester and its permissions, however many
//! such messages and deferred tasks lie between the request and the write.
//! See `docs/EXTENSION_API.md`, "Who asked".

use super::ExtensionMsg;
use crate::app::core::ports::admission::Action;

use crate::app::schematic_layout::{LayoutRulesMsg, PanelLayoutMsg};
use crate::app::{ErcMsg, FileMsg, Message, PortSaveMsg, Signex};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
pub use crate::keymap::permission::PermissionClass;
use crate::panels::PanelMsg;

/// Who started the request a message belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Requester {
    /// The person: a click, a key, a menu, the palette, an extension view.
    Person,
    /// A command client (a request on the local socket, a headless run),
    /// let in for requests of class `admitted`: its command's class, as the
    /// permission mode or the person's answer let it in.
    CommandClient {
        /// The most the request was let in for.
        admitted: PermissionClass,
    },
}

impl Requester {
    /// Did the person start the request?
    pub fn is_person(self) -> bool {
        matches!(self, Self::Person)
    }

    /// May this requester start a request of class `needed`? The person
    /// may; a command client only up to the class it was let in for.
    pub fn allows(self, needed: PermissionClass) -> bool {
        match self {
            Self::Person => true,
            Self::CommandClient { admitted } => admitted >= needed,
        }
    }

    /// The requester that allows less of the two: a request that passes
    /// through a command client stays that client's.
    pub(crate) fn stricter(self, other: Self) -> Self {
        match (self, other) {
            (Self::Person, other) | (other, Self::Person) => other,
            (Self::CommandClient { admitted: a }, Self::CommandClient { admitted: b }) => {
                Self::CommandClient { admitted: a.min(b) }
            }
        }
    }

    /// The requester the guard's `from_agent` flag stands for, where only
    /// the flag is known: a command client let in for reads alone.
    pub(crate) fn from_agent_flag(from_agent: bool) -> Self {
        if from_agent {
            Self::CommandClient {
                admitted: PermissionClass::Read,
            }
        } else {
            Self::Person
        }
    }
}

/// The requester `message_requester` stands for while the update loop runs
/// under a command client's origin (`agent_origin`): a message that carries
/// the person but arrives inside such a run is that client's, for reads; a
/// message that already carries a client keeps it.
pub(crate) fn effective(message_requester: Requester, agent_origin: bool) -> Requester {
    match message_requester {
        Requester::Person => Requester::from_agent_flag(agent_origin),
        client => client,
    }
}

/// The requester of the extension command `command` run now: the person,
/// or the command client the running origin is, let in for the class its
/// catalog row gives, as admission classes it (`admit_agent`).
pub(crate) fn of_command(app: &Signex, command: &AppCommandId) -> Requester {
    if !app.extensions.agent_origin {
        return Requester::Person;
    }
    let admitted = match Action::of(app.command_metadata(command)) {
        Action::Row {
            capability: Some(capability),
            ..
        } => capability.permission_class(),
        _ => PermissionClass::Read,
    };
    Requester::CommandClient { admitted }
}

/// `message` with the requester of every extension message in it made no
/// looser than `requester`, at any depth: a `Message::Extension`, one
/// wrapped in a dock message (also one scoped to a window), any message a
/// row menu pick carries (`LayoutRulesMsg::RowMenuPicked`, from the ERC
/// dialog or the dock panel), and the one that tells the end of a file's
/// write (`FileStoreEnd::then`), which all reach the same writes. Every other
/// message unchanged. A new message that carries a boxed message must be
/// added here; a test lists the carriers.
pub(crate) fn stamped(message: Message, requester: Requester) -> Message {
    match message {
        Message::Extension(inner) => Message::Extension(stamp(inner, requester)),
        Message::Dock(dock) => Message::Dock(stamped_dock(dock, requester)),
        Message::Erc(ErcMsg::Layout(layout)) => {
            Message::Erc(ErcMsg::Layout(stamped_layout(layout, requester)))
        }
        Message::File(FileMsg::PortSave(PortSaveMsg::FileEnded(mut end))) => {
            end.then = Box::new(stamped(*end.then, requester));
            PortSaveMsg::FileEnded(end).into()
        }
        other => other,
    }
}

/// [`stamped`] for a dock message.
fn stamped_dock(message: DockMessage, requester: Requester) -> DockMessage {
    match message {
        DockMessage::Extension(inner) => DockMessage::Extension(stamp(inner, requester)),
        DockMessage::ScopedToWindow(window, inner) => {
            DockMessage::ScopedToWindow(window, Box::new(stamped_dock(*inner, requester)))
        }
        DockMessage::Panel(PanelMsg::Layout(PanelLayoutMsg::RuleOpened(layout))) => {
            let layout = stamped_layout(layout, requester);
            DockMessage::Panel(PanelMsg::Layout(PanelLayoutMsg::RuleOpened(layout)))
        }
        other => other,
    }
}

/// [`stamped`] for a layout rules message: a row menu pick runs the message
/// it carries.
fn stamped_layout(message: LayoutRulesMsg, requester: Requester) -> LayoutRulesMsg {
    match message {
        LayoutRulesMsg::RowMenuPicked(inner) => {
            LayoutRulesMsg::RowMenuPicked(Box::new(stamped(*inner, requester)))
        }
        other => other,
    }
}

fn stamp(message: ExtensionMsg, requester: Requester) -> ExtensionMsg {
    let carried = message.requester().stricter(requester);
    message.with_requester(carried)
}

#[cfg(test)]
#[path = "requester_tests.rs"]
mod tests;
