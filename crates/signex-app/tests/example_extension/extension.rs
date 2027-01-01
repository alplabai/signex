//! The example extension itself, as a binary built on `signex-app` writes
//! it: every `signex_app` path it names is under `signex_app::extension`
//! (#3086), which `the_example_names_only_extension_paths` checks.

use std::sync::{Arc, Mutex};

use iced::{Element, Task, Widget as _};
use signex_app::extension::points::{MenuRoot, PcbBarGroup, StartScreenSlot};
use signex_app::extension::{
    AppCommandId, CommandArgs, CommandFlags, CommandMetadata, Extension, ExtensionHost,
    ExtensionId, ExtensionMsg, ExtensionPoints, ExtensionView, MenuMessage, Message, MessageId,
    Operand, OperandKind, OperandValue, PanelPosition, PreferenceSaved, PreferenceValues,
    QueryInput, Translatable, ViewContext,
};
use signex_i18n::t;
use signex_widgets::{button, text};

/// The extension's name: every id it adds starts with `ext.example.`.
pub const NAME: &str = "example";
/// The dock panel's layout key, saved in the dock layout.
pub const NOTES: &str = "ext.example.notes";
/// The catalog command the menu row runs.
pub const SAY_HELLO: &str = "ext.example.say_hello";
/// The catalog query a headless run asks.
pub const GREET: &str = "ext.example.greet";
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
/// The Start-screen section's key, its heading and the button it draws.
pub const WELCOME: &str = "ext.example.welcome";
const WELCOME_TITLE: MessageId = own("ext-example-welcome-title");
const WELCOME_BODY: MessageId = own("ext-example-welcome-body");

/// The command's catalog row. It takes no operands, changes no document and
/// runs headless as well as from a window.
static SAY_HELLO_ROW: CommandMetadata = CommandMetadata {
    id: SAY_HELLO,
    category: "example",
    label: LABEL,
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};

/// The query's catalog row: the operand it takes is its declared input.
static GREET_ROW: CommandMetadata = CommandMetadata {
    id: GREET,
    category: "example",
    label: own("ext-example-greet"),
    flags: CommandFlags::RUNS_HEADLESS,
    operands: &[Operand {
        name: "name",
        kind: OperandKind::Text,
        required: true,
    }],
    ..CommandMetadata::DEFAULT
};

/// The answer to [`GREET`]: data, made from the operands alone.
fn greet(args: &CommandArgs) -> Result<serde_json::Value, Translatable> {
    let name = match args.operand("name") {
        Some(OperandValue::Text(name)) => name.as_str(),
        _ => "",
    };
    Ok(serde_json::json!({ "hello": name }))
}

/// The extension's own message: the command ran. A past-tense event.
#[derive(Debug, Clone, PartialEq)]
struct HelloSaid;

/// The panel's own message: its button was pressed.
#[derive(Debug, Clone, PartialEq)]
pub struct NotesPressed;

/// The Start-screen section's own message: its button was pressed.
#[derive(Debug, Clone, PartialEq)]
pub struct WelcomePressed;

/// The extension's own message: run the say-hello command, as its menu row
/// does (`Message::Menu(MenuMessage::Command(id))`, #3513).
#[derive(Debug, Clone, PartialEq)]
pub struct HelloAsked;

/// The extension's own message: save this word as the greeting.
#[derive(Debug, Clone, PartialEq)]
pub struct GreetingChosen(pub &'static str);

/// What the extension saw, shared with the test.
#[derive(Debug, Default)]
pub struct Seen {
    /// `HelloSaid` messages the extension's `update` received.
    pub hellos: usize,
    /// `NotesPressed` messages the panel's `update` received.
    pub presses: usize,
    /// `WelcomePressed` messages the Start-screen section's `update` received.
    pub welcomes: usize,
    /// The values of the saves that landed (`PreferenceSaved` with `Ok`).
    pub saved: Vec<serde_json::Value>,
    /// Saves that were refused, or whose write failed.
    pub save_failures: usize,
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

/// The Start-screen section: one button, under its heading on Home.
struct Welcome {
    owner: ExtensionId,
    seen: Shared,
}

impl ExtensionView for Welcome {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let pressed = ExtensionMsg::for_view(self.owner.clone(), WELCOME, WelcomePressed);
        button(text(t!(cx.i18n, WELCOME_BODY)))
            .on_press(pressed)
            .boxed()
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<WelcomePressed>().is_some() {
            self.seen.lock().expect("seen").welcomes += 1;
        }
        Task::none()
    }
}

struct Example {
    seen: Shared,
    /// The values `preferences_loaded` handed over, kept to save with.
    values: Option<PreferenceValues>,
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
            .commands
            .add_query(&GREET_ROW, QueryInput::RowOperands, greet)
            .expect("the query registers");
        points
            .menu_rows
            .add_menu_row(MenuRoot::Tools, LABEL, SAY_HELLO)
            .expect("the menu row registers");
        points
            .menu_rows
            .add_active_bar_row(PcbBarGroup::Text, LABEL, SAY_HELLO)
            .expect("the Active Bar row registers");
        let welcome = Welcome {
            owner: points.owner().clone(),
            seen: Arc::clone(&self.seen),
        };
        points
            .start_screen
            .add(WELCOME, WELCOME_TITLE, StartScreenSlot::HomeEnd, welcome)
            .expect("the Start-screen section registers");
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

    fn preferences_loaded(&mut self, values: &PreferenceValues) {
        self.values = Some(values.clone());
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<HelloAsked>().is_some() {
            return match AppCommandId::new(SAY_HELLO) {
                Ok(id) => Task::done(Message::Menu(MenuMessage::Command(id))),
                Err(_) => Task::none(),
            };
        }
        let mut seen = self.seen.lock().expect("seen");
        if message.payload::<HelloSaid>().is_some() {
            seen.hellos += 1;
        }
        if let Some(saved) = message.payload::<PreferenceSaved>() {
            match &saved.result {
                Ok(()) => seen.saved.push(saved.value.clone()),
                Err(_) => seen.save_failures += 1,
            }
        }
        if let Some(GreetingChosen(word)) = message.payload::<GreetingChosen>() {
            let save = self
                .values
                .as_ref()
                .map(|values| values.save(GREETING, serde_json::json!(word)));
            match save {
                Some(Ok(task)) => return task,
                _ => seen.save_failures += 1,
            }
        }
        Task::none()
    }
}

/// The example installed alone, and what it sees.
pub fn example_host() -> (ExtensionHost, Shared) {
    let seen = Shared::default();
    let example = Example {
        seen: Arc::clone(&seen),
        values: None,
    };
    let host = ExtensionHost::install(vec![Box::new(example)]).expect("the example installs");
    (host, seen)
}
