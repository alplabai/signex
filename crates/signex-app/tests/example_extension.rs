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

use extension::{GREETING, NAME, NOTES, NotesPressed, SAY_HELLO, Shared, example_host};
use signex_app::app::Signex;
use signex_app::config_root::set_config_root_override;
use signex_app::dock::PanelSite;
use signex_app::extension::points::MenuRoot;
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
    let request = CommandRequest::new(say_hello(), CommandArgs::none());
    let (outcome, _task) = app.run_command_request(RequestSurface::Gui { window: None }, request);
    assert_eq!(outcome, RequestOutcome::Ran);
    assert_eq!(seen.lock().expect("seen").hellos, 1);

    // An id in the example's namespace that it did not add is no command.
    let missing = AppCommandId::new("ext.example.missing").expect("an extension command id");
    let request = CommandRequest::new(missing, CommandArgs::none());
    let (outcome, _task) = app.run_command_request(RequestSurface::Gui { window: None }, request);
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
        .args(["probe", "--exact", "--nocapture", "--test-threads=1"])
        .env(PROBE_ENV, scenario)
        .output()
        .expect("run the probe");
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
        other => panic!("unknown scenario {other}"),
    }
}

/// Boot headless as `signex-cli` does, install the example, and run its
/// command by id: directly, then as a headless request.
fn headless() {
    let isolated = tempfile::tempdir().expect("override root");
    set_config_root_override(isolated.path().to_path_buf()).expect("override");
    install_before_boot(FontSet::BundledOnly).expect("fonts");
    let rules = RuleProfile::new("Headless", "1", ErcRules::default());
    let (booted, boot) = Signex::boot_headless(Vec::new(), &rules).expect("boot");
    let (host, seen) = example_host();
    let mut app = Box::new((*booted).with_extensions(host));
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, boot).expect("boot settled");

    let (outcome, task) = app.dispatch_command_headless(&say_hello(), CommandArgs::none());
    assert_eq!(outcome, CommandOutcome::Ran);
    driver.settle(&mut app, task).expect("the run settled");

    let request = CommandRequest::new(say_hello(), CommandArgs::none());
    let (outcome, task) = app.run_command_request(RequestSurface::Headless, request);
    assert_eq!(outcome, RequestOutcome::Ran);
    driver.settle(&mut app, task).expect("the request settled");
    assert_eq!(seen.lock().expect("seen").hellos, 2);
}
