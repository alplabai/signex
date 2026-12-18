//! An extension asks the person to turn agent connections on (#4039): the
//! application opens its own confirm, and only the person's Turn on turns
//! them on. An ask made while the extension served an agent is refused, and
//! an extension cannot answer the confirm itself.

use iced::Task;

use crate::app::agent::Origin;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, PreferencesMsg, Signex};
use crate::extension::{
    CommandFlags, CommandMetadata, Extension, ExtensionHost, ExtensionId, ExtensionMsg,
    ExtensionPoints, agent_connections_request,
};
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;

/// The asker's command: it runs headless as well as in a window.
static ASK: CommandMetadata = CommandMetadata {
    id: "ext.asker.ask",
    category: "sample",
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};

/// The asker's payloads: ask, or ask and answer Turn on itself.
#[derive(Debug, Clone, Copy)]
enum Sent {
    Asked,
    AskedAndAnswered,
}

/// An extension whose `update` asks for agent connections.
struct Asker;

impl Extension for Asker {
    fn name(&self) -> &str {
        "asker"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .commands
            .add(&ASK, |_| Ok(Sent::Asked))
            .expect("the command is accepted");
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        match message.payload::<Sent>() {
            Some(Sent::Asked) => Task::done(agent_connections_request()),
            Some(Sent::AskedAndAnswered) => Task::batch([
                Task::done(agent_connections_request()),
                Task::done(answered(true)),
            ]),
            None => Task::none(),
        }
    }
}

fn answered(turn_on: bool) -> Message {
    Message::Preferences(PreferencesMsg::AgentConnectionsAnswered(turn_on))
}

fn asker_id() -> ExtensionId {
    ExtensionId::new("asker").expect("a valid name")
}

/// A booted app with the asker installed, agent connections off.
fn app_with_asker() -> Signex {
    let host = ExtensionHost::install(vec![Box::new(Asker)]).expect("install");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.agent_connections_enabled = false;
    app.ui_state.preferences_draft_agent_connections_enabled = false;
    app
}

/// Run what `task` sends through `update`, as the runtime would. The tasks
/// those return are not run: they write `prefs.json`.
fn deliver(app: &mut Signex, task: Task<Message>) {
    for message in TaskDriver::new().outputs(task).expect("the task runs") {
        let _ = app.update(message);
    }
}

/// The asker's `update` with `sent`, the way a message of its own reaches it.
fn route(app: &mut Signex, sent: Sent) -> Task<Message> {
    app.route_extension_message(ExtensionMsg::new(asker_id(), sent))
}

fn ask_open(app: &Signex) -> bool {
    app.ui_state.preferences_pages.agent_connections_ask_open
}

fn debug<T: std::fmt::Debug>(value: T) -> String {
    format!("{value:?}")
}

#[test]
fn a_request_opens_the_confirm_with_cancel_on_escape_and_no_enter() {
    let mut app = app_with_asker();
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);

    assert!(ask_open(&app));
    assert!(
        !app.ui_state.agent_connections_enabled,
        "nothing changes yet"
    );
    let keys = app
        .agent_connections_ask_keys()
        .expect("the confirm's keys");
    assert_eq!(debug(&keys.escape), debug(answered(false)));
    assert!(keys.enter.is_none(), "Enter never accepts");
}

#[test]
fn turn_on_enables_agent_connections() {
    let mut app = app_with_asker();
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);

    let _ = app.update(answered(true));

    assert!(app.ui_state.agent_connections_enabled);
    assert!(!ask_open(&app), "the confirm closes");
}

#[test]
fn cancel_and_escape_leave_agent_connections_off() {
    for by_escape in [false, true] {
        let mut app = app_with_asker();
        let task = route(&mut app, Sent::Asked);
        deliver(&mut app, task);

        let cancel = if by_escape {
            app.escape_overlay_message().expect("Esc is claimed")
        } else {
            answered(false)
        };
        assert_eq!(debug(&cancel), debug(answered(false)), "Esc is Cancel");
        let _ = app.update(cancel);

        assert!(!app.ui_state.agent_connections_enabled, "{by_escape}");
        assert!(!ask_open(&app), "{by_escape}: the confirm closes");
    }
}

#[test]
fn an_extension_cannot_answer_the_confirm_itself() {
    let mut app = app_with_asker();
    let task = route(&mut app, Sent::AskedAndAnswered);
    deliver(&mut app, task);

    assert!(ask_open(&app), "the ask stands, unanswered");
    assert!(!app.ui_state.agent_connections_enabled);
}

#[test]
fn a_request_made_while_serving_an_agent_is_refused_even_when_it_lands_later() {
    let mut app = app_with_asker();
    let task = app.with_origin(Origin::agent(Some(5)), |app| route(app, Sent::Asked));
    // The task runs after the agent's command returned, under the person.
    assert!(!app.agent.origin.is_agent(), "fixture: the person again");
    deliver(&mut app, task);

    assert!(!ask_open(&app), "refused");
    assert!(!app.ui_state.agent_connections_enabled);

    // The same ask from the person's side opens it.
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);
    assert!(ask_open(&app), "control");
}

#[test]
fn a_headless_run_of_an_extension_command_that_asks_is_refused() {
    let mut app = app_with_asker();
    let id = AppCommandId::new(ASK.id).expect("an id");
    let (outcome, task) = app.run_headless_command_in_test(&id, CommandArgs::none());
    assert_eq!(outcome, CommandOutcome::Ran);
    deliver(&mut app, task);

    assert!(!ask_open(&app), "refused");
    assert!(!app.ui_state.agent_connections_enabled);
}

#[test]
fn a_request_does_nothing_while_agent_connections_are_on() {
    let mut app = app_with_asker();
    app.ui_state.agent_connections_enabled = true;
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);
    assert!(!ask_open(&app));
}
