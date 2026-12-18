//! What an extension's `update` may not send (#4039): of the Preferences
//! messages only opening the dialog and moving between its pages pass, and
//! no agent message passes. Every other one is dropped from the `Task` its
//! `update` returns, while the person's own toggle and Save still work.

use iced::Task;

use super::guard;
use crate::app::agent::{AgentMsg, ApprovalAnswer};
use crate::app::{Message, PreferencesMsg, Signex, UiMsg};
use crate::extension::{Extension, ExtensionHost, ExtensionId, ExtensionMsg};
use crate::keymap::permission::AgentPermissionMode;
use crate::preferences::{PrefMsg, PrefNav};
use crate::task_driver::TaskDriver;

fn inner(msg: PrefMsg) -> Message {
    Message::Preferences(PreferencesMsg::Inner(msg))
}

/// The connected agent whose mode the sender tries to raise.
const PEER: (Option<u32>, Option<String>) = (Some(7), None);

/// Messages only the person may send: the agent connections preference,
/// a connection's mode, a page's defaults, the dialog's Save and close, and
/// an approval answer.
fn withheld() -> Vec<Message> {
    vec![
        inner(PrefMsg::DraftAgentConnectionsEnabled(true)),
        inner(PrefMsg::DraftAgentPermissionMode(
            AgentPermissionMode::FullAuto,
        )),
        inner(PrefMsg::AgentConnectionModeChosen(
            PEER,
            Some(AgentPermissionMode::FullAuto),
        )),
        inner(PrefMsg::RestoreDefaults(PrefNav::General)),
        inner(PrefMsg::Save),
        inner(PrefMsg::SaveAndClose),
        inner(PrefMsg::DiscardAndClose),
        Message::Preferences(PreferencesMsg::Close),
        Message::Agent(AgentMsg::ApprovalAnswered {
            ticket: 1,
            answer: ApprovalAnswer::Allow,
        }),
    ]
}

/// What an extension may send to Preferences: open it on a page.
fn allowed() -> Vec<Message> {
    vec![
        Message::Preferences(PreferencesMsg::Open),
        Message::Preferences(PreferencesMsg::Nav(PrefNav::General)),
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

/// A booted app with the sender installed, agent connections off and one
/// connected agent on the project's mode.
fn app_with_sender(sends: fn() -> Vec<Message>) -> Signex {
    let host = ExtensionHost::install(vec![Box::new(Sender { sends })]).expect("install");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.agent_connections_enabled = false;
    app.ui_state.preferences_draft_agent_connections_enabled = false;
    app.agent.permission.peers.insert(PEER, None);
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
            &sender_id(),
        );
        let out = TaskDriver::new().outputs(task).expect("the task runs");
        assert_eq!(out.len(), withheld().len());
        assert!(out.iter().all(is_noop), "{out:?}");
    }
    let task = guard(
        Task::batch(allowed().into_iter().map(Task::done)),
        false,
        &sender_id(),
    );
    let out = TaskDriver::new().outputs(task).expect("the task runs");
    // A batch need not keep its order: each is looked for on its own.
    assert_eq!(out.len(), 2, "{out:?}");
    assert!(
        out.iter()
            .any(|m| matches!(m, Message::Preferences(PreferencesMsg::Open))),
        "opening Preferences passes: {out:?}"
    );
    assert!(
        out.iter().any(|m| matches!(
            m,
            Message::Preferences(PreferencesMsg::Nav(PrefNav::General))
        )),
        "moving to a page passes: {out:?}"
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

    assert!(sent.iter().all(is_noop), "{sent:?}");
    assert!(!app.ui_state.preferences_draft_agent_connections_enabled);
    assert!(!app.ui_state.agent_connections_enabled);
    assert_eq!(
        app.agent.permission.peers.get(&PEER),
        Some(&None),
        "the connection keeps the project's mode"
    );
    assert!(
        app.ui_state.preferences_open,
        "SaveAndClose, Discard & Close and Close did not close it"
    );

    // The person's own toggle and Save still work.
    let _ = app.update(inner(PrefMsg::DraftAgentConnectionsEnabled(true)));
    let _ = app.update(inner(PrefMsg::Save));
    assert!(app.ui_state.agent_connections_enabled);
}

#[test]
fn an_extension_cannot_restore_or_discard_the_persons_draft() {
    let mut app = app_with_sender(withheld);
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(inner(PrefMsg::DraftAgentConnectionsEnabled(true)));

    fire(&mut app);

    assert!(
        app.ui_state.preferences_draft_agent_connections_enabled,
        "the person's draft is kept"
    );
    assert!(!app.ui_state.agent_connections_enabled, "and not saved");
}

#[test]
fn a_connection_mode_is_picked_only_while_preferences_is_open() {
    let (mut app, _boot) = Signex::new();
    app.agent.permission.peers.insert(PEER, None);
    let chosen = inner(PrefMsg::AgentConnectionModeChosen(
        PEER,
        Some(AgentPermissionMode::FullAuto),
    ));
    let _ = app.update(chosen.clone());
    assert_eq!(app.agent.permission.peers.get(&PEER), Some(&None));

    app.ui_state.preferences_open = true;
    let _ = app.update(chosen);
    assert_eq!(
        app.agent.permission.peers.get(&PEER),
        Some(&Some(AgentPermissionMode::FullAuto)),
        "the person's pick on the open page applies"
    );
}

#[test]
fn an_extension_may_open_preferences_on_a_page() {
    let mut app = app_with_sender(allowed);
    assert!(!app.ui_state.preferences_open, "fixture: closed");

    fire(&mut app);

    assert!(app.ui_state.preferences_open);
    assert_eq!(app.ui_state.preferences_nav, PrefNav::General);
}

#[test]
fn the_guard_stamps_the_ask_with_its_origin_and_withholds_the_answer() {
    for from_agent in [false, true] {
        let task = Task::batch([
            Task::done(crate::extension::agent_connections_request()),
            // An extension that claims the person's side is restamped too.
            Task::done(Message::Preferences(
                PreferencesMsg::AgentConnectionsRequested { from_agent: false },
            )),
            Task::done(Message::Preferences(
                PreferencesMsg::AgentConnectionsAnswered(true),
            )),
        ]);
        let out = TaskDriver::new()
            .outputs(guard(task, from_agent, &sender_id()))
            .expect("the task runs");
        assert_eq!(out.len(), 3, "{out:?}");
        let stamped = out
            .iter()
            .filter(|m| {
                matches!(
                    m,
                    Message::Preferences(PreferencesMsg::AgentConnectionsRequested {
                        from_agent: stamped
                    }) if *stamped == from_agent
                )
            })
            .count();
        assert_eq!(stamped, 2, "both asks carry the origin: {out:?}");
        assert_eq!(
            out.iter().filter(|m| is_noop(m)).count(),
            1,
            "the answer is the person's: {out:?}"
        );
    }
}
