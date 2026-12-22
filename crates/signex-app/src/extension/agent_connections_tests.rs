//! Agent connections as an extension hears of them (#4179): one notice per
//! change of "Allow agent connections" or of whether a command client can
//! attach, on the Preferences path and the confirm's Turn on, and the
//! current values a view and the host read.

use std::sync::{Arc, Mutex};

use iced::{Element, Task, Widget as _};
use signex_widgets::text;

use super::*;
use crate::app::agent::AgentMsg;
use crate::app::{LoadedProject, PreferencesMsg, Signex, UiMsg};
use crate::preferences::PrefMsg;
use crate::task_driver::TaskDriver;

const NAME: &str = "agentwatch";
const OTHER: &str = "agentwatch_b";
const PANEL: &str = "ext.agentwatch.view";

/// What one extension's `update` received, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Heard {
    Context,
    Agent(AgentConnectionsChanged),
}

type Log = Arc<Mutex<Vec<Heard>>>;

/// The watcher's own message: ask for agent connections.
#[derive(Debug, Clone, Copy)]
struct AskForConnections;

struct Watcher {
    name: &'static str,
    log: Log,
}

impl Extension for Watcher {
    fn name(&self) -> &str {
        self.name
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        if self.name != NAME {
            return;
        }
        let title = MessageId::extension("ext-agentwatch-title").expect("an extension id");
        points
            .panels
            .add(PANEL, title, PanelPosition::Right, ConnectionsShown)
            .expect("the panel registers");
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        // As `docs/EXTENSION_API.md` shows it: the fields read by name.
        if let Some(&AgentConnectionsChanged { on, listening, .. }) = message.payload() {
            let changed = AgentConnectionsChanged::new(AgentConnections::new(on, listening));
            self.log.lock().expect("log").push(Heard::Agent(changed));
            return Task::none();
        }
        if message.payload::<ContextChanged>().is_some() {
            self.log.lock().expect("log").push(Heard::Context);
        }
        if message.payload::<AskForConnections>().is_some() {
            return Task::done(agent_connections_request());
        }
        Task::none()
    }
}

/// A panel that shows the agent connections its view context reads.
struct ConnectionsShown;

impl ExtensionView for ConnectionsShown {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let now = cx.agent_connections();
        let shown = format!("on={} listening={}", now.on, now.listening);
        text(signex_i18n::UserText::new(shown)).boxed()
    }
}

/// The app with two watchers installed, agent connections as `on`, and the
/// open projects listed in the registry as the window lists them.
fn app_with_watchers(on: bool) -> (Signex, Log, Log) {
    let (log, other) = (Log::default(), Log::default());
    let watchers: Vec<Box<dyn Extension>> = vec![
        Box::new(Watcher {
            name: NAME,
            log: Arc::clone(&log),
        }),
        Box::new(Watcher {
            name: OTHER,
            log: Arc::clone(&other),
        }),
    ];
    let host = ExtensionHost::install(watchers).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.agent_connections_enabled = on;
    app.ui_state.preferences_draft_agent_connections_enabled = on;
    app.agent.lists_projects = true;
    (app, log, other)
}

fn notice(on: bool, listening: bool) -> Heard {
    Heard::Agent(AgentConnectionsChanged::new(AgentConnections::new(
        on, listening,
    )))
}

fn heard(log: &Log) -> Vec<Heard> {
    log.lock().expect("log").clone()
}

/// Any message, so the update loop reads agent connections afterwards.
fn settle(app: &mut Signex) {
    let _ = app.update(Message::Ui(UiMsg::Noop));
}

/// The frame tick the subscription sends while a change is owed.
fn frame(app: &mut Signex) {
    let _ = app.update(Message::Ui(UiMsg::ExtensionContextTicked));
}

/// Draft the setting as `on` in Preferences and press Save.
fn save_setting(app: &mut Signex, on: bool) {
    let inner = |msg| Message::Preferences(PreferencesMsg::Inner(msg));
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(inner(PrefMsg::DraftAgentConnectionsEnabled(on)));
    let _ = app.update(inner(PrefMsg::Save));
}

/// The listener of the current boot id reports it is up.
fn listener_started(app: &mut Signex) {
    let (boot_id, _) = app.agent.registry_write_for_tests();
    let _ = app.update(Message::Agent(AgentMsg::ListenerStarted {
        boot_id,
        endpoint: "/4179.sock".into(),
    }));
}

/// The last registry write started lands with `result`.
fn registry_landed(app: &mut Signex, result: Result<(), String>) {
    let (boot_id, seq) = app.agent.registry_write_for_tests();
    registry_write_landed(app, boot_id, seq, result);
}

fn registry_write_landed(app: &mut Signex, boot_id: String, seq: u64, result: Result<(), String>) {
    let _ = app.update(Message::Agent(AgentMsg::RegistrySynced {
        boot_id,
        seq,
        result,
    }));
}

/// The listener comes up and its registry write lands: a client can attach.
fn listening(app: &mut Signex) {
    listener_started(app);
    registry_landed(app, Ok(()));
}

/// The confirm an extension asked for is open and its answer guard ran.
fn confirm_open(app: &mut Signex) {
    let id = ExtensionId::new(NAME).expect("a valid name");
    let task = app.route_extension_message(ExtensionMsg::new(id, AskForConnections));
    for message in TaskDriver::new().outputs(task).expect("the task runs") {
        let _ = app.update(message);
    }
    assert!(app.ui_state.preferences_pages.agent_connections_ask_open);
    let guard = app.ui_state.preferences_pages.agent_connections_ask_guard;
    if let Some(guard) = guard.on() {
        let _ = app.update(Message::Preferences(
            PreferencesMsg::AgentConnectionsAskGuardEnded { guard },
        ));
    }
}

fn answered(app: &mut Signex, turn_on: bool) {
    let _ = app.update(Message::Preferences(
        PreferencesMsg::AgentConnectionsAnswered(turn_on),
    ));
}

fn panel_text(app: &Signex) -> Vec<String> {
    let kind = app.extensions().panel(PANEL).expect("the panel");
    let i18n = signex_i18n::I18n::en_us();
    let now = app.extensions().agent_connections();
    let cx = ViewContext::new(&app.document_view.panel_ctx.tokens, &i18n, now);
    let view = app.extensions().view_panel(kind, cx);
    crate::layout_probe::lay_out_texts(view, iced::Size::new(400.0, 300.0))
        .into_iter()
        .map(|laid| laid.text)
        .collect()
}

#[test]
fn turning_it_on_in_preferences_sends_on_then_listening_once_a_client_can_attach() {
    let (mut app, log, other) = app_with_watchers(false);
    settle(&mut app);
    frame(&mut app);
    assert!(heard(&log).is_empty(), "off and not listening: the default");

    save_setting(&mut app, true);
    assert!(heard(&log).is_empty(), "a change waits for the frame");
    assert!(app.extension_context_subscription().units() > 0);
    assert_eq!(
        app.extensions().agent_connections(),
        AgentConnections::new(true, false),
        "the current values, before the notice is sent"
    );
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, false)]);
    assert_eq!(
        app.extensions().agent_connections(),
        AgentConnections::new(true, false)
    );

    // Up, but the registry does not name it yet: nothing to attach to.
    listener_started(&mut app);
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, false)]);

    registry_landed(&mut app, Ok(()));
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, false), notice(true, true)]);
    assert_eq!(heard(&other), heard(&log), "every extension hears it");
    assert_eq!(
        app.extensions().agent_connections(),
        AgentConnections::new(true, true)
    );
    assert!(
        panel_text(&app).contains(&"on=true listening=true".to_owned()),
        "{:?}",
        panel_text(&app)
    );

    // Nothing changed: the next frame sends nothing.
    settle(&mut app);
    frame(&mut app);
    assert_eq!(heard(&log).len(), 2);
    assert_eq!(app.extension_context_subscription().units(), 0);
}

#[test]
fn turn_on_in_the_confirm_sends_on_then_listening() {
    let (mut app, log, _) = app_with_watchers(false);
    confirm_open(&mut app);
    frame(&mut app);
    assert!(heard(&log).is_empty(), "an open confirm changes nothing");

    answered(&mut app, true);
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, false)]);

    listening(&mut app);
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, false), notice(true, true)]);
}

#[test]
fn a_draft_not_saved_sends_nothing() {
    let (mut app, log, _) = app_with_watchers(false);
    let inner = |msg| Message::Preferences(PreferencesMsg::Inner(msg));
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(inner(PrefMsg::DraftAgentConnectionsEnabled(true)));
    frame(&mut app);
    assert!(app.ui_state.preferences_draft_agent_connections_enabled);
    assert!(heard(&log).is_empty());
}

#[test]
fn cancel_in_the_confirm_sends_nothing() {
    let (mut app, log, _) = app_with_watchers(false);
    confirm_open(&mut app);
    answered(&mut app, false);
    settle(&mut app);
    frame(&mut app);
    assert!(!app.ui_state.agent_connections_enabled);
    assert!(heard(&log).is_empty());
}

#[test]
fn turning_it_off_sends_one_notice_with_neither() {
    let (mut app, log, _) = app_with_watchers(true);
    listening(&mut app);
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, true)]);

    save_setting(&mut app, false);
    frame(&mut app);
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, true), notice(false, false)]);
    assert_eq!(panel_text(&app), ["on=false listening=false"]);
}

#[test]
fn a_failed_listener_sends_not_listening_and_its_restart_listening_again() {
    let (mut app, log, _) = app_with_watchers(true);
    listening(&mut app);
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, true)]);

    let (failed, _) = app.agent.registry_write_for_tests();
    let _ = app.update(Message::Agent(AgentMsg::ListenerFailed {
        boot_id: failed.clone(),
        reason: "closed".into(),
    }));
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, true), notice(true, false)]);

    // The restart itself changes nothing an extension reads.
    let _ = app.update(Message::Agent(AgentMsg::RestartListener {
        boot_id: failed,
    }));
    listener_started(&mut app);
    frame(&mut app);
    assert_eq!(heard(&log).len(), 2, "a restart attempt sends nothing");

    registry_landed(&mut app, Ok(()));
    frame(&mut app);
    assert_eq!(
        heard(&log),
        [notice(true, true), notice(true, false), notice(true, true)]
    );
}

#[test]
fn only_a_registry_write_started_after_the_listener_came_up_makes_it_listening() {
    let (mut app, log, _) = app_with_watchers(true);
    settle(&mut app);
    // A write started while no listener was up, still running.
    let (boot_id, before) = app.agent.registry_write_for_tests();
    assert!(before > 0, "fixture: the window wrote its entries");
    listener_started(&mut app);
    let (_, after) = app.agent.registry_write_for_tests();
    assert!(after > before, "fixture: the start wrote the entries again");

    registry_write_landed(&mut app, boot_id.clone(), before, Ok(()));
    frame(&mut app);
    assert_eq!(
        heard(&log),
        [notice(true, false)],
        "the older write names no endpoint"
    );

    registry_write_landed(&mut app, boot_id.clone(), after, Err("held".into()));
    frame(&mut app);
    assert_eq!(
        heard(&log).len(),
        1,
        "a failed write leaves it not listening"
    );

    registry_write_landed(&mut app, boot_id.clone(), after, Ok(()));
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, false), notice(true, true)]);

    // A later failure while listening does not take it back.
    registry_write_landed(&mut app, boot_id, after, Err("held".into()));
    frame(&mut app);
    assert_eq!(heard(&log).len(), 2);
}

#[test]
fn a_change_undone_within_a_frame_sends_nothing() {
    let (mut app, log, _) = app_with_watchers(false);
    save_setting(&mut app, true);
    save_setting(&mut app, false);
    assert!(!app.extensions().is_agent_connections_owed());
    frame(&mut app);
    assert!(heard(&log).is_empty());
}

#[test]
fn on_at_boot_sends_on_then_listening() {
    let (mut app, log, _) = app_with_watchers(true);
    settle(&mut app);
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, false)]);
    listening(&mut app);
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, false), notice(true, true)]);
}

#[test]
fn an_app_that_lists_no_projects_never_listens() {
    let (mut app, log, _) = app_with_watchers(true);
    app.agent.lists_projects = false;
    listening(&mut app);
    frame(&mut app);
    assert_eq!(heard(&log), [notice(true, false)]);
    assert!(!app.agent.is_listening());
}

#[test]
fn the_notice_comes_after_the_context_change_of_the_same_frame() {
    let (mut app, log, _) = app_with_watchers(false);
    // No registry entry, so the project is not claimed: only the context
    // changes with it.
    app.agent.lists_projects = false;
    let dir = std::env::temp_dir().join("snx-4179");
    let data = serde_json::from_value(serde_json::json!({
        "document_id": uuid::Uuid::from_u128(0x4179).to_string(),
        "name": "Board",
        "dir": dir.display().to_string(),
        "schematic_root": "a.snxsch",
        "sheets": [{"name": "A", "filename": "a.snxsch"}],
        "pcb_file": null,
    }))
    .expect("project data");
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: dir.join("board.snxprj"),
        data,
        pending_libraries: std::collections::HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    save_setting(&mut app, true);
    frame(&mut app);
    assert_eq!(heard(&log), [Heard::Context, notice(true, false)]);
}

#[test]
fn nothing_is_read_without_extensions() {
    let (app, _boot) = Signex::new();
    let mut app = app;
    app.ui_state.agent_connections_enabled = false;
    app.ui_state.preferences_draft_agent_connections_enabled = false;
    save_setting(&mut app, true);
    assert!(app.ui_state.agent_connections_enabled, "fixture: it is on");
    assert_eq!(
        app.extensions().agent_connections(),
        AgentConnections::default()
    );
    assert!(!app.extensions().is_agent_connections_owed());
}
