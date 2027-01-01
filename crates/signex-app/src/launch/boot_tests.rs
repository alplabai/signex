//! The window's own boot with an extension in the set (ADR-0006, "The
//! registry is open at construction"): what the set adds is there from the
//! first message on, and a set that comes later changes nothing. The boot
//! reads the config root and installs the process's off-screen catalog, so
//! the scenario runs in a child process of this test binary ([`probe`]).

#![allow(
    clippy::disallowed_methods,
    reason = "the test re-runs its own binary as a child process"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use iced::Task;
use serde_json::json;

use super::{Branding, WindowApp, boot_window};
use crate::app::Message;
use crate::extension::{
    CommandFlags, CommandMetadata, Extension, ExtensionHost, ExtensionMsg, ExtensionPoints,
    QueryInput,
};
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;

const PROBE_ENV: &str = "SIGNEX_WINDOW_BOOT_EXTENSION_PROBE";

static GREET: CommandMetadata = CommandMetadata {
    id: "ext.booted.greet",
    category: "booted",
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};
static COUNT: CommandMetadata = CommandMetadata {
    id: "ext.booted.count",
    category: "query",
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};
static LATE: CommandMetadata = CommandMetadata {
    id: "ext.latecomer.greet",
    category: "latecomer",
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};

/// What a command of [`Greeter`] sends.
#[derive(Debug)]
struct Greeted;

/// An extension with one command, a query when it has one, and a count of
/// the times its command reached it.
struct Greeter {
    name: &'static str,
    command: &'static CommandMetadata,
    query: Option<&'static CommandMetadata>,
    greeted: Arc<AtomicUsize>,
}

impl Extension for Greeter {
    fn name(&self) -> &str {
        self.name
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let commands = &mut points.commands;
        commands
            .add(self.command, |_| Ok(Greeted))
            .expect("the command registers");
        if let Some(query) = self.query {
            commands
                .add_query(query, QueryInput::Empty, |_| Ok(json!({ "count": 1 })))
                .expect("the query registers");
        }
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<Greeted>().is_some() {
            self.greeted.fetch_add(1, Ordering::Relaxed);
        }
        Task::none()
    }
}

/// `greeter` installed alone, and its count.
fn host(
    name: &'static str,
    command: &'static CommandMetadata,
    query: Option<&'static CommandMetadata>,
) -> (ExtensionHost, Arc<AtomicUsize>) {
    let greeted = Arc::new(AtomicUsize::new(0));
    let greeter = Greeter {
        name,
        command,
        query,
        greeted: Arc::clone(&greeted),
    };
    let host = ExtensionHost::install(vec![Box::new(greeter)]).expect("the set installs");
    (host, greeted)
}

/// Send what a pick of a menu row that names `command` sends.
fn pick(window: &mut WindowApp, command: &CommandMetadata) {
    let id = AppCommandId::new(command.id).expect("a valid id");
    let _task = window.update(Message::Menu(MenuMessage::Command(id)));
}

/// The ids of the extensions the app runs.
fn installed(window: &WindowApp) -> Vec<&str> {
    window.0.extensions().ids().map(|id| id.name()).collect()
}

#[test]
fn the_window_boot_installs_its_extensions_once_and_for_good() {
    let test = module_path!()
        .split_once("::")
        .map(|(_, rest)| format!("{rest}::probe"))
        .expect("a module path");
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([test.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(PROBE_ENV, "1")
        .output()
        .expect("run the probe");
    let stdout = String::from_utf8_lossy(&output.stdout);
    // The child ran its probe: one test, not none (#3969).
    assert!(
        output.status.success() && stdout.contains("ok. 1 passed;"),
        "the probe failed or never ran ({test}):\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn probe() {
    if std::env::var_os(PROBE_ENV).is_none() {
        return;
    }
    let root = tempfile::tempdir().expect("override root");
    crate::config_root::set_config_root_override(root.path().to_path_buf()).expect("override");

    let (set, greeted) = host("booted", &GREET, Some(&COUNT));
    // The boot task has not run: the set is there before anything else is.
    let (mut window, _boot) = boot_window(None, Vec::new(), Branding::default(), set, false);
    pick(&mut window, &GREET);
    assert_eq!(greeted.load(Ordering::Relaxed), 1);

    let catalog = Arc::clone(window.0.commands.catalog());
    for row in [&GREET, &COUNT] {
        assert_eq!(catalog.row(row.id), Some(row), "{}", row.id);
    }
    assert!(window.0.commands.query(COUNT.id).is_some());

    let (late_set, late_greeted) = host("latecomer", &LATE, None);
    let before = crate::diagnostics::newest_entry_id();
    window.0.install_extensions(late_set);
    let said = crate::diagnostics::entries_since(before).entries;
    let warnings = said
        .iter()
        .filter(|row| row.message.contains("not installed") && row.message.contains("latecomer"))
        .count();
    assert_eq!(warnings, 1, "{said:?}");

    assert!(Arc::ptr_eq(window.0.commands.catalog(), &catalog));
    assert!(window.0.commands.route(LATE.id).is_none());
    assert_eq!(installed(&window), ["booted"]);
    pick(&mut window, &LATE);
    assert_eq!(late_greeted.load(Ordering::Relaxed), 0);
    pick(&mut window, &GREET);
    assert_eq!(greeted.load(Ordering::Relaxed), 2);
}
