//! The example extension itself, as a binary built on `signex-app` writes
//! it: every `signex_app` path it names is under `signex_app::extension`
//! (#3086), which `the_example_names_only_extension_paths` checks.

use std::sync::{Arc, Mutex};

use iced::{Element, Task, Widget as _};
use signex_app::extension::points::MenuRoot;
use signex_app::extension::{
    CommandFlags, CommandMetadata, Extension, ExtensionHost, ExtensionId, ExtensionMsg,
    ExtensionPoints, ExtensionView, Message, MessageId, PanelPosition, ViewContext,
};
use signex_i18n::t;
use signex_widgets::{button, text};

/// The extension's name: every id it adds starts with `ext.example.`.
pub const NAME: &str = "example";
/// The dock panel's layout key, saved in the dock layout.
pub const NOTES: &str = "ext.example.notes";
/// The catalog command the menu row runs.
pub const SAY_HELLO: &str = "ext.example.say_hello";
/// The extension's own messages, in its own `.ftl` file. Each id starts with
/// `ext-example-`, so it cannot shadow a built-in message.
const MESSAGES: &str = include_str!("en-US.ftl");

/// One of the extension's message ids, checked when the binary compiles.
const fn own(id: &'static str) -> MessageId {
    match MessageId::extension(id) {
        Some(id) => id,
        None => panic!("not an extension message id"),
    }
}

/// The panel's title, the button it draws, and the command's label.
const TITLE: MessageId = own("ext-example-notes-title");
const BODY: MessageId = own("ext-example-notes-body");
const LABEL: MessageId = own("ext-example-say-hello");
/// The extension's one preference, and its label and help on the
/// extension's Preferences page.
pub const GREETING: &str = "ext.example.greeting";
const GREETING_LABEL: MessageId = own("ext-example-greeting");
const GREETING_HELP: MessageId = own("ext-example-greeting-help");

/// The command's catalog row. It takes no operands, changes no document and
/// runs headless as well as from a window.
static SAY_HELLO_ROW: CommandMetadata = CommandMetadata {
    id: SAY_HELLO,
    category: "example",
    label: LABEL,
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};

/// The extension's own message: the command ran. A past-tense event.
#[derive(Debug, Clone, PartialEq)]
struct HelloSaid;

/// The panel's own message: its button was pressed.
#[derive(Debug, Clone, PartialEq)]
pub struct NotesPressed;

/// What the extension saw, shared with the test.
#[derive(Debug, Default)]
pub struct Seen {
    /// `HelloSaid` messages the extension's `update` received.
    pub hellos: usize,
    /// `NotesPressed` messages the panel's `update` received.
    pub presses: usize,
}

pub type Shared = Arc<Mutex<Seen>>;

/// The panel: one button. The object is the panel's state.
struct Notes {
    owner: ExtensionId,
    seen: Shared,
}

impl ExtensionView for Notes {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let pressed = ExtensionMsg::for_view(self.owner.clone(), NOTES, NotesPressed);
        button(text(t!(cx.i18n, BODY))).on_press(pressed).boxed()
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<NotesPressed>().is_some() {
            self.seen.lock().expect("seen").presses += 1;
        }
        Task::none()
    }
}

struct Example {
    seen: Shared,
}

impl Extension for Example {
    fn name(&self) -> &str {
        NAME
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .messages
            .add("en-US", MESSAGES)
            .expect("the messages register");
        let notes = Notes {
            owner: points.owner().clone(),
            seen: Arc::clone(&self.seen),
        };
        points
            .panels
            .add(NOTES, TITLE, PanelPosition::Right, notes)
            .expect("the panel registers");
        points
            .commands
            .add(&SAY_HELLO_ROW, |_args| Ok(HelloSaid))
            .expect("the command registers");
        points
            .menu_rows
            .add_menu_row(MenuRoot::Tools, LABEL, SAY_HELLO)
            .expect("the menu row registers");
        points
            .preferences
            .add(
                GREETING,
                GREETING_LABEL,
                Some(GREETING_HELP),
                serde_json::json!("hello"),
            )
            .expect("the preference registers");
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<HelloSaid>().is_some() {
            self.seen.lock().expect("seen").hellos += 1;
        }
        Task::none()
    }
}

/// The example installed alone, and what it sees.
pub fn example_host() -> (ExtensionHost, Shared) {
    let seen = Shared::default();
    let example = Example {
        seen: Arc::clone(&seen),
    };
    let host = ExtensionHost::install(vec![Box::new(example)]).expect("the example installs");
    (host, seen)
}
