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
use crate::test_scope::OwnLines;

/// The asker's command: it runs headless as well as in a window.
static ASK: CommandMetadata = CommandMetadata {
    id: "ext.asker.ask",
    category: "sample",
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};

/// The asker's payloads: ask, ask and answer Turn on itself, or draft agent
/// connections on and give a connected agent Full Auto itself.
#[derive(Debug, Clone, Copy)]
enum Sent {
    Asked,
    AskedAndAnswered,
    Meddled,
}

/// The connected agent [`Sent::Meddled`] names.
fn peer() -> crate::app::agent::AgentPeer {
    (Some(4039), Some("client".into()))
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
            Some(Sent::Meddled) => {
                use crate::keymap::permission::AgentPermissionMode;
                use crate::preferences::PrefMsg;
                Task::batch([
                    Task::done(Message::Preferences(PreferencesMsg::Inner(
                        PrefMsg::DraftAgentConnectionsEnabled(true),
                    ))),
                    Task::done(Message::Preferences(PreferencesMsg::Inner(
                        PrefMsg::AgentConnectionModeChosen(
                            peer(),
                            Some(AgentPermissionMode::FullAuto),
                        ),
                    ))),
                ])
            }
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

/// The confirm's answer guard runs its time, as its subscription reports it.
fn guard_passes(app: &mut Signex) {
    let guard = app.ui_state.preferences_pages.agent_connections_ask_guard;
    if let Some(guard) = guard.on() {
        let _ = app.update(Message::Preferences(
            PreferencesMsg::AgentConnectionsAskGuardEnded { guard },
        ));
    }
}

/// The confirm open, its answer guard passed.
fn ask_and_wait(app: &mut Signex) {
    let task = route(app, Sent::Asked);
    deliver(app, task);
    guard_passes(app);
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
    ask_and_wait(&mut app);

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

/// #4039 (as #3320): Turn on takes no click for the answer guard's time
/// after the confirm opens, so a click meant for what was under it does not
/// turn agent connections on. An older guard's end leaves the guard on;
/// Cancel is never guarded.
#[test]
fn turn_on_is_inert_until_the_answer_guard_has_run_its_time() {
    let mut app = app_with_asker();
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);
    let guard = app.ui_state.preferences_pages.agent_connections_ask_guard;
    let number = guard.on().expect("the guard is on when the confirm opens");

    let _ = app.update(answered(true));
    assert!(ask_open(&app), "a click within the guard answers nothing");
    assert!(!app.ui_state.agent_connections_enabled);

    let _ = app.update(Message::Preferences(
        PreferencesMsg::AgentConnectionsAskGuardEnded {
            guard: number.wrapping_sub(1),
        },
    ));
    let _ = app.update(answered(true));
    assert!(
        !app.ui_state.agent_connections_enabled,
        "an older guard's end leaves this one on"
    );

    guard_passes(&mut app);
    let _ = app.update(answered(true));
    assert!(app.ui_state.agent_connections_enabled, "now it counts");
    assert!(!ask_open(&app));
}

#[test]
fn cancel_is_not_guarded() {
    let mut app = app_with_asker();
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);
    assert!(
        (app.ui_state.preferences_pages.agent_connections_ask_guard)
            .on()
            .is_some(),
        "fixture: within the guard"
    );
    let _ = app.update(answered(false));
    assert!(!ask_open(&app), "Cancel closes at once");
}

/// #4039: a Cancel that lands while the answer guard is on (a stray second
/// click) closes the confirm but refuses no later ask; one after the guard
/// ran out does.
#[test]
fn a_cancel_within_the_answer_guard_refuses_no_later_ask() {
    let mut app = app_with_asker();
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);
    assert!(
        (app.ui_state.preferences_pages.agent_connections_ask_guard)
            .on()
            .is_some(),
        "fixture: within the guard"
    );
    let _ = app.update(answered(false));
    assert!(!ask_open(&app), "Cancel closes at once");
    assert!(
        !app.ui_state
            .preferences_pages
            .agent_connections_ask_cancelled,
        "no refusal from a click within the guard"
    );

    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);
    assert!(ask_open(&app), "a later ask opens the confirm again");

    // Control: a Cancel after the guard refuses the next ask.
    guard_passes(&mut app);
    let _ = app.update(answered(false));
    assert!(
        app.ui_state
            .preferences_pages
            .agent_connections_ask_cancelled
    );
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);
    assert!(!ask_open(&app), "refused");
}

/// The guard's timer runs on the clock port and ends with the confirm's own
/// message, after the guard's time.
#[test]
fn the_guard_ends_through_its_subscription() {
    use iced::advanced::subscription::into_recipes;
    use iced::futures::executor::block_on;
    use iced::futures::{StreamExt as _, stream};
    let mut app = app_with_asker();
    assert!(
        into_recipes(app.agent_connections_ask_guard_subscription()).is_empty(),
        "no timer while the confirm is closed"
    );
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);
    let number = (app.ui_state.preferences_pages.agent_connections_ask_guard)
        .on()
        .expect("on");
    let recipes = into_recipes(app.agent_connections_ask_guard_subscription());
    assert_eq!(recipes.len(), 1, "one timer");
    let ended: Vec<Message> = recipes
        .into_iter()
        .filter_map(|timer| {
            let mut ended = timer.stream(stream::empty().boxed());
            block_on(ended.next())
        })
        .collect();
    assert_eq!(
        debug(&ended),
        debug(vec![Message::Preferences(
            PreferencesMsg::AgentConnectionsAskGuardEnded { guard: number }
        )])
    );
}

/// #4039: once the person cancelled the confirm, a later ask opens nothing
/// for the rest of the session and says once, in Messages, where the
/// setting is.
#[test]
fn after_cancel_a_later_ask_opens_nothing_and_says_where_the_setting_is() {
    let mut app = app_with_asker();
    ask_and_wait(&mut app);
    let _ = app.update(answered(false));
    assert!(
        app.ui_state
            .preferences_pages
            .agent_connections_ask_cancelled
    );

    let said = crate::diagnostics::said_on_this_thread();
    let caught = OwnLines::begin();
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);
    assert!(!ask_open(&app), "refused");
    assert!(!app.ui_state.preferences_open, "nothing opens by itself");
    assert_eq!(
        crate::diagnostics::said_on_this_thread() - said,
        1,
        "one line for the one ask"
    );
    assert!(
        caught
            .count("Preferences \u{25b8} System \u{25b8} General \u{25b8} Allow agent connections")
            >= 1,
        "the line names the page and the setting"
    );
}

/// #4039: an ask whose task was started while the confirm was open and that
/// lands after Cancel does not reopen it.
#[test]
fn an_ask_that_lands_after_cancel_does_not_reopen_the_confirm() {
    let mut app = app_with_asker();
    let first = route(&mut app, Sent::Asked);
    deliver(&mut app, first);
    // A second ask, started while the confirm is open, not yet run.
    let late = route(&mut app, Sent::Asked);
    guard_passes(&mut app);
    let _ = app.update(answered(false));

    deliver(&mut app, late);
    assert!(!ask_open(&app), "it stays closed");
    assert!(!app.ui_state.agent_connections_enabled);
}

/// #4039: turning agent connections on in Preferences still works after a
/// Cancel and clears the refusal, so once they are off again an ask opens
/// the confirm.
#[test]
fn turning_on_in_preferences_clears_the_refusal() {
    use crate::preferences::PrefMsg;
    let mut app = app_with_asker();
    ask_and_wait(&mut app);
    let _ = app.update(answered(false));
    assert!(
        app.ui_state
            .preferences_pages
            .agent_connections_ask_cancelled,
        "fixture: refused"
    );

    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
        PrefMsg::DraftAgentConnectionsEnabled(true),
    )));
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(PrefMsg::Save)));
    assert!(
        app.ui_state.agent_connections_enabled,
        "Preferences turns it on"
    );
    assert!(
        !app.ui_state
            .preferences_pages
            .agent_connections_ask_cancelled
    );

    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
        PrefMsg::DraftAgentConnectionsEnabled(false),
    )));
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(PrefMsg::Save)));
    assert!(
        !app.ui_state.agent_connections_enabled,
        "fixture: off again"
    );
    let _ = app.update(Message::Preferences(PreferencesMsg::Close));
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);
    assert!(ask_open(&app), "an ask opens the confirm again");
}

/// #4039: with Preferences open and only "Allow agent connections" drafted
/// on, Turn on commits that value, so the dialog has nothing left unsaved.
#[test]
fn turn_on_leaves_an_open_preferences_with_only_that_draft_clean() {
    use crate::preferences::PrefMsg;
    let mut app = app_with_asker();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
        PrefMsg::DraftAgentConnectionsEnabled(true),
    )));
    assert!(
        app.ui_state.preferences_dirty,
        "fixture: the draft is unsaved"
    );

    ask_and_wait(&mut app);
    let _ = app.update(answered(true));

    assert!(app.ui_state.agent_connections_enabled);
    assert!(!app.ui_state.preferences_dirty, "nothing left unsaved");
    assert!(app.ui_state.preferences_pages.dirty_pages.is_empty());
}

/// #4039: the confirm locks the system menu bar's model rows while it is
/// open, like every other confirm.
#[test]
fn the_confirm_locks_the_system_menu_rows_while_it_is_open() {
    let mut app = app_with_asker();
    assert!(!app.has_locking_confirm_modal(), "fixture: nothing locks");
    let task = route(&mut app, Sent::Asked);
    deliver(&mut app, task);
    assert!(
        app.has_locking_confirm_modal(),
        "the confirm locks the rows"
    );
    let _ = app.update(answered(false));
    assert!(!app.has_locking_confirm_modal(), "unlocked once it closes");
}

fn press_enter() -> iced::keyboard::Event {
    use iced::keyboard::{Key, Location, Modifiers, key};
    iced::keyboard::Event::KeyPressed {
        key: Key::Named(key::Named::Enter),
        modified_key: Key::Named(key::Named::Enter),
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers: Modifiers::default(),
        text: None,
        repeat: false,
    }
}

/// #4039: Enter, routed as the keyboard routes it, accepts nothing while
/// the confirm is open, even after its answer guard ran out.
#[test]
fn enter_with_the_confirm_open_accepts_nothing() {
    let mut app = app_with_asker();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    ask_and_wait(&mut app);

    if let Some(message) = app.route_key_for_test(main, &press_enter()) {
        assert_ne!(
            debug(&message),
            debug(answered(true)),
            "Enter is not Turn on"
        );
        let _ = app.update(message);
    }
    assert!(!app.ui_state.agent_connections_enabled);
    assert!(ask_open(&app), "the confirm stays open");
}

/// #4039: an extension task started while the confirm is open drafts agent
/// connections on and gives a connected agent Full Auto; it lands after the
/// person answered, and both of its messages are refused.
#[test]
fn a_task_that_lands_after_the_answer_changes_no_setting() {
    for turn_on in [false, true] {
        let mut app = app_with_asker();
        app.agent.permission.peers.insert(peer(), None);
        ask_and_wait(&mut app);
        let late = route(&mut app, Sent::Meddled);
        let _ = app.update(answered(turn_on));

        deliver(&mut app, late);
        assert_eq!(
            app.ui_state.agent_connections_enabled, turn_on,
            "only the person's answer counts"
        );
        assert_eq!(
            app.ui_state.preferences_draft_agent_connections_enabled, turn_on,
            "{turn_on}: the draft is the person's"
        );
        assert_eq!(
            app.agent.permission.peers.get(&peer()),
            Some(&None),
            "{turn_on}: the agent keeps the project's mode"
        );
    }
}
