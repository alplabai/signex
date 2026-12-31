//! The example extension of `docs/EXTENSION_API.md`, "Walkthrough: an
//! example extension" (#2495). It uses only the public API a binary built
//! on `signex-app` sees, and adds one of each: a dock panel, a Tools menu
//! row and a catalog command the row runs. Each test drives one of them
//! through the application the way a user or a script would: the panel is
//! opened and its view's message reaches its own update hook, the menu row
//! is picked from the menu the window draws, and the command runs from a
//! window, headless, and through the one request path.
//!
//! The extension is `example_extension/extension.rs` and names only
//! `signex_app::extension` paths (#3086); this file drives it through the
//! application, which a test reaches through the rest of the crate.
//!
//! The headless boot needs a process-wide config root override, so that
//! test runs in a child process of this binary ([`probe`]).

#![allow(
    clippy::disallowed_methods,
    reason = "the headless test re-runs its own binary as a child process"
)]

#[path = "example_extension/extension.rs"]
mod extension;

use std::sync::Arc;

use extension::{
    GREET, GREETING, GreetingChosen, HelloAsked, NAME, NOTES, NotesPressed, SAY_HELLO, Shared,
    WELCOME, WelcomePressed, example_host,
};
use signex_app::app::{PcbBarMsg, PcbMsg, Signex};
use signex_app::config_root::set_config_root_override;
use signex_app::dock::PanelSite;
use signex_app::extension::points::{MenuRoot, PcbBarGroup};
use signex_app::extension::{ExtensionMsg, Message, PanelPosition};
use signex_app::fonts::catalog::{FontSet, install_before_boot};
use signex_app::headless::{
    CommandArgs, CommandOutcome, CommandRequest, RefusalCause, RequestOutcome, RequestSurface,
};
use signex_app::keymap::AppCommandId;
use signex_app::menu_bar::model::{MenuEntry, menu_bar_model};
use signex_app::menu_bar::{MenuContext, MenuMessage};
use signex_app::panels::PanelKind;
use signex_app::task_driver::TaskDriver;
use signex_i18n::MessageId;
use signex_types::project::{ErcRules, RuleProfile};

fn app_with_example() -> (Signex, Shared) {
    let (host, seen) = example_host();
    let (app, _boot) = Signex::new();
    (app.with_extensions(host), seen)
}

fn say_hello() -> AppCommandId {
    AppCommandId::new(SAY_HELLO).expect("an extension command id")
}

// --- Driving it ------------------------------------------------------------

#[test]
fn the_panel_opens_in_its_home_region_and_its_messages_reach_its_update() {
    let (mut app, seen) = app_with_example();
    let notes = app
        .extensions()
        .panel(NOTES)
        .expect("the panel is registered");
    // Its title is the example's own message, in the app's language.
    assert_eq!(
        app.ui_state.i18n.message(notes.title(), &[]).into_string(),
        "Notes"
    );
    assert!(
        app.document_view
            .dock
            .locate(PanelKind::Extension(notes))
            .is_none()
    );

    let _task = app.update(notes.open_message());
    assert!(matches!(
        app.document_view.dock.locate(PanelKind::Extension(notes)),
        Some(PanelSite::Docked(PanelPosition::Right, _))
    ));

    // The message the panel's button sends goes to the panel, not to the
    // extension.
    // Outside the crate an id comes only from install: the extension keeps
    // its own from `ExtensionPoints::owner`; a test reads it off the host.
    let owner = app
        .extensions()
        .ids()
        .find(|id| id.name() == NAME)
        .cloned()
        .expect("the example is installed");
    let pressed = ExtensionMsg::for_view(owner, NOTES, NotesPressed);
    let _task = app.update(Message::Extension(pressed));
    let seen = seen.lock().expect("seen");
    assert_eq!((seen.presses, seen.hellos), (1, 0));
}

#[test]
fn the_menu_row_ends_tools_and_picking_it_runs_the_command() {
    let (mut app, seen) = app_with_example();
    // The menu in the app's language, which carries the example's messages.
    let mut ctx = MenuContext::default()
        .with_extension_rows(app.extensions().menu_rows())
        .with_extension_panels(app.extensions().panels());
    ctx.i18n = Arc::clone(&app.ui_state.i18n);
    let menu = menu_bar_model(&ctx);
    let tools = MenuRoot::ALL
        .iter()
        .position(|root| *root == MenuRoot::Tools)
        .expect("Tools is a root menu");
    let [.., MenuEntry::Separator, MenuEntry::Item(row)] = menu.menus[tools].entries.as_slice()
    else {
        panic!("Tools ends with a separator and the example's row");
    };
    assert_eq!(row.label, "Say hello");
    let picked = row.dispatches().cloned().expect("the row is live");
    assert!(matches!(&picked, MenuMessage::Command(id) if id.as_str() == SAY_HELLO));

    let _task = app.update(Message::Menu(picked));
    assert_eq!(seen.lock().expect("seen").hellos, 1);
}

/// The id of the installed example, which only install hands out.
fn owner_of(app: &Signex) -> signex_app::extension::ExtensionId {
    app.extensions()
        .ids()
        .find(|id| id.name() == NAME)
        .cloned()
        .expect("the example is installed")
}

#[test]
fn a_start_screen_section_is_registered_and_its_messages_reach_its_update() {
    let (mut app, seen) = app_with_example();
    let keys: Vec<&str> = app
        .extensions()
        .points()
        .flat_map(|points| points.start_screen.keys())
        .collect();
    assert_eq!(keys, [WELCOME]);

    // What the section's button sends goes to the section, not to the
    // extension.
    let pressed = ExtensionMsg::for_view(owner_of(&app), WELCOME, WelcomePressed);
    let _task = app.update(Message::Extension(pressed));
    let seen = seen.lock().expect("seen");
    assert_eq!((seen.welcomes, seen.hellos), (1, 0));
}

#[test]
fn an_active_bar_row_in_the_text_group_runs_its_command_when_picked() {
    let (mut app, seen) = app_with_example();
    let rows = app.extensions().active_bar_rows();
    let [row] = rows.as_slice() else {
        panic!("one Active Bar row: {rows:?}");
    };
    assert_eq!(row.group, PcbBarGroup::Text);
    assert_eq!(row.command.as_str(), SAY_HELLO);

    // What a pick in the group's dropdown sends.
    let picked = Message::Pcb(PcbMsg::Bar(PcbBarMsg::CommandPicked(row.command.clone())));
    let _task = app.update(picked);
    assert_eq!(seen.lock().expect("seen").hellos, 1);
}

/// #3513: the documented way for an extension to run a command, through
/// `signex_app::extension` alone: its `update` returns
/// `Message::Menu(MenuMessage::Command(id))` and the command runs.
#[test]
fn the_extension_runs_its_command_by_returning_the_menu_message() {
    let (app, seen) = app_with_example();
    let mut app = Box::new(app);
    let asked = ExtensionMsg::new(owner_of(&app), HelloAsked);
    TaskDriver::new()
        .send(&mut app, Message::Extension(asked))
        .expect("the returned task settled");
    assert_eq!(seen.lock().expect("seen").hellos, 1);
    // The re-exports are the application's own types, not copies.
    let _same: fn(signex_app::extension::AppCommandId) -> MenuMessage =
        signex_app::extension::MenuMessage::Command;
}

#[test]
fn the_preference_page_names_the_setting_by_its_own_label_and_help() {
    let (app, _seen) = app_with_example();
    let page = app
        .extensions()
        .preference_pages()
        .find(|page| page.name == NAME)
        .expect("the example's Preferences page");
    assert_eq!(page.values.get(GREETING), Some(&serde_json::json!("hello")));
    let texts = page.preferences.texts(GREETING).expect("the preference");
    let shown = |id: MessageId| app.ui_state.i18n.message(id, &[]).into_string();
    assert_eq!(shown(texts.label), "Greeting");
    assert_eq!(
        texts.help.map(shown).as_deref(),
        Some("The word the example says hello with.")
    );
}

#[test]
fn the_command_runs_from_a_window_through_the_request_path() {
    let (mut app, seen) = app_with_example();
    // The window surface and the person it stamps are the app's own; a test
    // drives them through their test constructors.
    let window = || RequestSurface::window_for_tests(None);
    let request = CommandRequest::new(say_hello(), CommandArgs::none());
    let person = app.window_subject_for_tests();
    let (outcome, _task) = app.run_command_request(window(), person, request);
    assert_eq!(outcome, RequestOutcome::ran());
    assert_eq!(seen.lock().expect("seen").hellos, 1);

    // An id in the example's namespace that it did not add is no command.
    let missing = AppCommandId::new("ext.example.missing").expect("an extension command id");
    let request = CommandRequest::new(missing, CommandArgs::none());
    let person = app.window_subject_for_tests();
    let (outcome, _task) = app.run_command_request(window(), person, request);
    assert!(
        matches!(
            outcome,
            RequestOutcome::Refused {
                cause: RefusalCause::NoSuchCommand,
                ..
            }
        ),
        "{outcome:?}"
    );
    assert_eq!(seen.lock().expect("seen").hellos, 1);
}

#[test]
fn the_command_runs_headless_and_through_the_request_path() {
    run_probe("headless");
}

#[test]
fn extensions_that_come_after_a_headless_request_are_not_installed() {
    run_probe("late");
}

#[test]
fn a_saved_preference_reaches_the_extension_and_its_page() {
    run_probe("preferences");
}

/// The extension names `signex_app` only through `signex_app::extension`
/// (#3086): no `signex_app::app`, no `signex_app::dock`, nor any other
/// module of the application.
#[test]
fn the_example_names_only_extension_paths() {
    let source = include_str!("example_extension/extension.rs");
    let named: Vec<&str> = source
        .match_indices("signex_app::")
        .map(|(at, _)| {
            let rest = &source[at..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':'))
                .unwrap_or(rest.len());
            &rest[..end]
        })
        .collect();
    assert!(
        named
            .iter()
            .any(|path| path.starts_with("signex_app::extension")),
        "the check reads the example"
    );
    let outside: Vec<&str> = named
        .iter()
        .copied()
        .filter(|path| {
            *path != "signex_app::extension" && !path.starts_with("signex_app::extension::")
        })
        .collect();
    assert!(outside.is_empty(), "the example names {outside:?}");
    // A rename or a path through this driver would get past the scan above.
    for escape in ["signex_app as", "super::", "crate::"] {
        assert!(!source.contains(escape), "the example names `{escape}`");
    }
}

// --- The headless child process ---------------------------------------------

const PROBE_ENV: &str = "SIGNEX_EXAMPLE_EXTENSION_PROBE";

fn run_probe(scenario: &str) {
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "example_extension::probe",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(PROBE_ENV, scenario)
        .output()
        .expect("run the probe");
    // The child ran its probe: one test, not none (#3969).
    let ran = String::from_utf8_lossy(&output.stdout);
    assert!(
        ran.contains("ok. 1 passed;"),
        "the probe ran no test:\n{ran}"
    );
    assert!(
        output.status.success(),
        "scenario {scenario} failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn probe() {
    let Ok(scenario) = std::env::var(PROBE_ENV) else {
        return;
    };
    match scenario.as_str() {
        "headless" => headless(),
        "late" => late(),
        "preferences" => preferences(),
        other => panic!("unknown scenario {other}"),
    }
}

/// Load the example's preferences, have it save one through
/// `PreferenceValues::save`, and run the write: the extension hears it landed
/// and its Preferences page shows the new value. The write goes to a config
/// root of its own.
fn preferences() {
    let isolated = tempfile::tempdir().expect("override root");
    set_config_root_override(isolated.path().to_path_buf()).expect("override");
    let (mut host, seen) = example_host();
    host.load_preferences(&std::collections::BTreeMap::new());
    let (booted, _boot) = Signex::new();
    let mut app = Box::new(booted.with_extensions(host));
    let mut driver = TaskDriver::new();

    let chosen = ExtensionMsg::new(owner_of(&app), GreetingChosen("hej"));
    driver
        .send(&mut app, Message::Extension(chosen))
        .expect("the save settled");

    {
        let seen = seen.lock().expect("seen");
        assert_eq!(seen.saved, [serde_json::json!("hej")]);
        assert_eq!(seen.save_failures, 0);
    }
    let page = app.extensions().preference_page(0).expect("the page");
    assert_eq!(page.values.get(GREETING), Some(&serde_json::json!("hej")));
}

/// An app booted headless as `signex-cli` does, with its config root in
/// `root` and its boot task not run yet.
fn booted_in(root: &std::path::Path) -> (Box<Signex>, iced::Task<Message>) {
    set_config_root_override(root.to_path_buf()).expect("override");
    install_before_boot(FontSet::BundledOnly).expect("fonts");
    let rules = RuleProfile::new("Headless", "1", ErcRules::default());
    Signex::boot_headless(Vec::new(), &rules).expect("boot")
}

/// Ask a headless app a query first, then hand it the example: the app keeps
/// the empty set it answered by, and Messages says so once.
fn late() {
    let isolated = tempfile::tempdir().expect("override root");
    let (mut app, boot) = booted_in(isolated.path());
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, boot).expect("boot settled");
    let query = AppCommandId::new("list_documents").expect("a built-in id");
    let request = CommandRequest::new(query, CommandArgs::none());
    let subject = app.agent_subject();
    let (outcome, task) = app.run_command_request(RequestSurface::Headless, subject, request);
    assert!(
        matches!(outcome, RequestOutcome::Answered { .. }),
        "{outcome:?}"
    );
    driver.settle(&mut app, task).expect("the query settled");

    let before = signex_app::diagnostics::newest_entry_id();
    app.install_extensions(example_host().0);
    let said = signex_app::diagnostics::entries_since(before).entries;
    let late = |text: &str| text.contains("not installed") && text.contains(NAME);
    assert_eq!(said.iter().filter(|row| late(&row.message)).count(), 1);
    assert!(app.extensions().is_empty());
    let (outcome, _task) = app.dispatch_command_headless(&say_hello(), CommandArgs::none());
    assert_eq!(outcome, CommandOutcome::UnknownId);
}

/// Boot headless as `signex-cli` does, install the example, and run its
/// command by id: directly, then as a headless request. Then ask its query.
fn headless() {
    let isolated = tempfile::tempdir().expect("override root");
    let (booted, boot) = booted_in(isolated.path());
    let (host, seen) = example_host();
    let mut app = Box::new((*booted).with_extensions(host));
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, boot).expect("boot settled");

    let (outcome, task) = app.dispatch_command_headless(&say_hello(), CommandArgs::none());
    assert_eq!(outcome, CommandOutcome::Ran);
    driver.settle(&mut app, task).expect("the run settled");

    let request = CommandRequest::new(say_hello(), CommandArgs::none());
    let subject = app.agent_subject();
    let (outcome, task) = app.run_command_request(RequestSurface::Headless, subject, request);
    assert_eq!(outcome, RequestOutcome::ran());
    driver.settle(&mut app, task).expect("the request settled");
    assert_eq!(seen.lock().expect("seen").hellos, 2);

    let greet = AppCommandId::new(GREET).expect("an extension query id");
    let args = (app.parse_operands(&greet, &["name=Ada"])).expect("the declared operand");
    let request = CommandRequest::new(greet, args);
    let subject = app.agent_subject();
    let (outcome, task) = app.run_command_request(RequestSurface::Headless, subject, request);
    let answer = serde_json::json!({ "hello": "Ada" });
    assert_eq!(outcome, RequestOutcome::answered(answer));
    driver.settle(&mut app, task).expect("the query settled");
}
