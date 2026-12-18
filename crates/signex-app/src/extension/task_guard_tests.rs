//! An extension cannot change or save the agent connections preference
//! (#4039): the messages that would are dropped from the `Task` its `update`
//! returns, while the person's own toggle and Save still work.

use iced::Task;

use super::guard;
use crate::app::{Message, PreferencesMsg, Signex, UiMsg};
use crate::extension::{Extension, ExtensionHost, ExtensionId, ExtensionMsg};
use crate::keymap::permission::AgentPermissionMode;
use crate::preferences::PrefMsg;
use crate::task_driver::TaskDriver;

fn inner(msg: PrefMsg) -> Message {
    Message::Preferences(PreferencesMsg::Inner(msg))
}

/// Every message that changes or saves the preference.
fn withheld() -> Vec<Message> {
    vec![
        inner(PrefMsg::DraftAgentConnectionsEnabled(true)),
        inner(PrefMsg::DraftAgentPermissionMode(
            AgentPermissionMode::FullAuto,
        )),
        inner(PrefMsg::Save),
        inner(PrefMsg::SaveAndClose),
    ]
}

fn is_noop(message: &Message) -> bool {
    matches!(message, Message::Ui(UiMsg::Noop))
}

/// The payload that makes the sample send what its `sends` makes.
#[derive(Debug)]
struct Fired;

/// An extension whose `update` returns a task sending `sends()`.
struct Sender {
    sends: fn() -> Vec<Message>,
}

impl Extension for Sender {
    fn name(&self) -> &str {
        "sender"
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        match message.payload::<Fired>() {
            Some(Fired) => Task::batch((self.sends)().into_iter().map(Task::done)),
            None => Task::none(),
        }
    }
}

fn sender_id() -> ExtensionId {
    ExtensionId::new("sender").expect("a valid name")
}

/// A booted app with the sender installed and agent connections off.
fn app_with_sender(sends: fn() -> Vec<Message>) -> Signex {
    let host = ExtensionHost::install(vec![Box::new(Sender { sends })]).expect("install");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.agent_connections_enabled = false;
    app.ui_state.preferences_draft_agent_connections_enabled = false;
    app
}

/// Fire the sender, then run what its task sends through `update`, as the
/// runtime would. The tasks those return are not run: they write
/// `prefs.json`.
fn fire(app: &mut Signex) -> Vec<Message> {
    let task = app.route_extension_message(ExtensionMsg::new(sender_id(), Fired));
    let sent = TaskDriver::new().outputs(task).expect("the task runs");
    for message in sent.clone() {
        let _ = app.update(message);
    }
    sent
}

#[test]
fn the_guard_turns_every_withheld_message_into_the_inert_one() {
    for from_agent in [false, true] {
        let task = guard(
            Task::batch(withheld().into_iter().map(Task::done)),
            from_agent,
        );
        let out = TaskDriver::new().outputs(task).expect("the task runs");
        assert_eq!(out.len(), 4);
        assert!(out.iter().all(is_noop), "{out:?}");
    }
    let open = guard(
        Task::done(Message::Preferences(PreferencesMsg::Open)),
        false,
    );
    let out = TaskDriver::new().outputs(open).expect("the task runs");
    assert!(
        matches!(out.as_slice(), [Message::Preferences(PreferencesMsg::Open)]),
        "any other message passes: {out:?}"
    );
}

#[test]
fn an_extension_cannot_turn_agent_connections_on_while_preferences_is_open() {
    let mut app = app_with_sender(withheld);
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    assert!(
        app.ui_state.preferences_open,
        "fixture: Preferences is open"
    );

    let sent = fire(&mut app);

    assert!(
        !sent
            .iter()
            .any(|message| matches!(message, Message::Preferences(PreferencesMsg::Inner(_)))),
        "{sent:?}"
    );
    assert!(!app.ui_state.preferences_draft_agent_connections_enabled);
    assert!(!app.ui_state.agent_connections_enabled);
    assert!(
        app.ui_state.preferences_open,
        "SaveAndClose did not close it"
    );

    // The person's own toggle and Save still work.
    let _ = app.update(inner(PrefMsg::DraftAgentConnectionsEnabled(true)));
    let _ = app.update(inner(PrefMsg::Save));
    assert!(app.ui_state.agent_connections_enabled);
}
