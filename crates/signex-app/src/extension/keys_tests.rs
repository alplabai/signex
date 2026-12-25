//! #4151: a key press nothing else took goes to the extension view that has
//! the keyboard: the full-window surface on screen, or the shown panel the
//! pointer is over. A key the view uses does not reach the keymap; a key it
//! leaves, and every key while no view has the keyboard, does.

use std::sync::{Arc, Mutex};

use iced::keyboard::{self, key::Named};
use iced::widget::Space;
use iced::{Element, Widget as _};

use crate::app::{Message, Signex, UiMsg};
use crate::dock::{DockMessage, PanelPosition};
use crate::extension::{
    Extension, ExtensionHost, ExtensionId, ExtensionMsg, ExtensionPoints, ExtensionView, KeyPress,
    MessageId, ViewContext,
};

const PANEL: &str = "ext.keys.panel";
const SURFACE: &str = "ext.keys.surface";
const TITLE: MessageId = signex_i18n::ids::PANELS_KIND_TODO;

/// The message a view's F2 answer carries.
#[derive(Debug)]
struct RenameStarted;

/// The keys each view was asked about, by view key.
type Asked = Arc<Mutex<Vec<(&'static str, KeyPress)>>>;

/// A view that uses F2 and leaves every other key.
struct F2Only {
    owner: ExtensionId,
    key: &'static str,
    asked: Asked,
}

impl ExtensionView for F2Only {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }

    fn key_pressed(&self, _cx: ViewContext<'_>, press: &KeyPress) -> Option<ExtensionMsg> {
        self.asked
            .lock()
            .expect("asked")
            .push((self.key, press.clone()));
        let f2 = keyboard::Key::Named(Named::F2);
        (press.key == f2 && press.modifiers.is_empty())
            .then(|| ExtensionMsg::for_view(self.owner.clone(), self.key, RenameStarted))
    }
}

struct Keys {
    asked: Asked,
}

impl Extension for Keys {
    fn name(&self) -> &str {
        "keys"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let view = |key| F2Only {
            owner: points.owner().clone(),
            key,
            asked: Arc::clone(&self.asked),
        };
        let (panel, surface) = (view(PANEL), view(SURFACE));
        points
            .panels
            .add(PANEL, TITLE, PanelPosition::Right, panel)
            .expect("the panel");
        points
            .full_window
            .add(SURFACE, TITLE, surface)
            .expect("the surface");
    }
}

/// The app with the extension installed and its panel open in the dock.
fn app() -> (Signex, Asked) {
    let asked = Asked::default();
    let host = ExtensionHost::install(vec![Box::new(Keys {
        asked: Arc::clone(&asked),
    })])
    .expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    let kind = app.extensions().panel(PANEL).expect("registered");
    let _ = app.update(kind.open_message());
    assert!(
        app.extensions.shown.panels.contains(&PANEL),
        "fixture: the panel is on screen"
    );
    (app, asked)
}

fn pointer(app: &mut Signex, message: DockMessage) {
    let _ = app.update(Message::Dock(message));
}

fn press(key: keyboard::Key) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::default(),
        text: None,
        repeat: false,
    }
}

fn f2() -> keyboard::Event {
    press(keyboard::Key::Named(Named::F2))
}

fn route(app: &Signex, event: &keyboard::Event) -> Option<Message> {
    let main = app.ui_state.main_window_id.expect("main window");
    app.route_key_for_test(main, event)
}

/// Whether `routed` is the view `key`'s F2 answer.
fn renames(routed: &Option<Message>, key: &str) -> bool {
    matches!(
        routed,
        Some(Message::Extension(message))
            if message.payload::<RenameStarted>().is_some() && message.view() == Some(key)
    )
}

fn reaches_keymap(routed: &Option<Message>) -> bool {
    matches!(routed, Some(Message::Ui(UiMsg::KeymapStroke { .. })))
}

fn take(asked: &Asked) -> Vec<&'static str> {
    std::mem::take(&mut *asked.lock().expect("asked"))
        .into_iter()
        .map(|(key, _)| key)
        .collect()
}

#[test]
fn a_key_the_panel_uses_does_not_reach_the_keymap() {
    let (mut app, asked) = app();
    pointer(&mut app, DockMessage::ExtensionPanelPointerEntered(PANEL));
    let routed = route(&app, &f2());
    assert!(renames(&routed, PANEL), "{routed:?}");
    assert_eq!(take(&asked), [PANEL], "asked once");
}

#[test]
fn a_key_the_panel_leaves_reaches_the_keymap() {
    let (mut app, asked) = app();
    pointer(&mut app, DockMessage::ExtensionPanelPointerEntered(PANEL));
    let routed = route(&app, &press(keyboard::Key::Character("w".into())));
    assert!(reaches_keymap(&routed), "{routed:?}");
    assert_eq!(take(&asked), [PANEL], "the panel was asked first");
}

/// Only the view under the pointer has the keyboard: with the pointer off
/// the panel, F2 is the keymap's and the panel is not asked.
#[test]
fn with_the_pointer_off_the_panel_keys_go_to_the_keymap() {
    let (mut app, asked) = app();
    let routed = route(&app, &f2());
    assert!(reaches_keymap(&routed), "never entered: {routed:?}");
    pointer(&mut app, DockMessage::ExtensionPanelPointerEntered(PANEL));
    pointer(&mut app, DockMessage::ExtensionPanelPointerLeft(PANEL));
    let routed = route(&app, &f2());
    assert!(reaches_keymap(&routed), "left: {routed:?}");
    assert!(take(&asked).is_empty(), "the panel was not asked");
}

/// The full-window surface on screen has the keyboard; the panel it hides
/// is not asked, wherever the pointer was.
#[test]
fn the_surface_on_screen_gets_the_keys() {
    let (mut app, asked) = app();
    pointer(&mut app, DockMessage::ExtensionPanelPointerEntered(PANEL));
    let kind = app
        .extensions()
        .full_window_surface(SURFACE)
        .expect("registered");
    let _ = app.update(kind.enter_message());
    assert!(app.full_window_surface().is_some(), "fixture: surface up");
    let routed = route(&app, &f2());
    assert!(renames(&routed, SURFACE), "{routed:?}");
    let routed = route(&app, &press(keyboard::Key::Character("w".into())));
    assert!(reaches_keymap(&routed), "{routed:?}");
    assert_eq!(take(&asked), [SURFACE, SURFACE]);
}

/// A panel closed under the pointer sends no exit: once it is off screen
/// the host forgets it, so reopened it does not take F2 the pointer left
/// over the canvas.
#[test]
fn a_panel_closed_under_the_pointer_and_reopened_leaves_f2_to_the_keymap() {
    let (mut app, asked) = app();
    pointer(&mut app, DockMessage::ExtensionPanelPointerEntered(PANEL));
    let kind = app.extensions().panel(PANEL).expect("registered");
    let _ = app.update(kind.close_message());
    assert_eq!(
        app.extensions.pointer_panel(),
        None,
        "forgotten when hidden"
    );
    let _ = app.update(kind.open_message());
    assert!(
        app.extensions.shown.panels.contains(&PANEL),
        "fixture: on screen again"
    );
    let routed = route(&app, &f2());
    assert!(reaches_keymap(&routed), "{routed:?}");
    assert!(take(&asked).is_empty(), "the panel was not asked");
}

/// A dialog open over the main window keeps every key from the views.
#[test]
fn an_open_dialog_keeps_the_key_from_the_panel() {
    let (mut app, asked) = app();
    pointer(&mut app, DockMessage::ExtensionPanelPointerEntered(PANEL));
    app.ui_state.keyboard_shortcuts_open = true;
    assert!(
        app.escape_overlay_message().is_some(),
        "fixture: an overlay is open"
    );
    let routed = route(&app, &f2());
    assert!(!renames(&routed, PANEL), "{routed:?}");
    assert!(take(&asked).is_empty(), "the panel was not asked");
}

/// The stroke after a pending chord prefix finishes the chord in the
/// keymap; the panel is not asked.
#[test]
fn a_key_after_a_pending_chord_prefix_goes_to_the_keymap() {
    let (mut app, asked) = app();
    pointer(&mut app, DockMessage::ExtensionPanelPointerEntered(PANEL));
    let prefix = crate::keymap::KeyStroke::from_iced(
        &keyboard::Key::Character("p".into()),
        keyboard::Modifiers::default(),
    )
    .expect("a stroke");
    app.ui_state.keymap_pending_sequence = vec![prefix];
    app.ui_state.keymap_pending_target = Some(crate::app::dispatch::input::InputTarget::Main);
    let routed = route(&app, &f2());
    assert!(reaches_keymap(&routed), "{routed:?}");
    assert!(take(&asked).is_empty(), "the panel was not asked");
}

fn open_window(app: &mut Signex, kind: crate::app::WindowKind) -> iced::window::Id {
    let id = iced::window::Id::unique();
    app.ui_state.windows.insert(id, kind);
    id
}

/// A key typed in the panel's own window goes to it, with no pointer; in
/// the main window the detached panel is not shown, so the pointer left
/// there gives it nothing.
#[test]
fn a_detached_panel_gets_the_keys_of_its_own_window_only() {
    let (mut app, asked) = app();
    pointer(&mut app, DockMessage::ExtensionPanelPointerEntered(PANEL));
    let kind = app.extensions().panel(PANEL).expect("registered");
    let window = open_window(
        &mut app,
        crate::app::WindowKind::DetachedPanel(crate::panels::PanelKind::Extension(kind)),
    );
    let routed = app.route_key_for_test(window, &f2());
    assert!(renames(&routed, PANEL), "its own window: {routed:?}");
    let routed = app.route_key_for_test(window, &press(keyboard::Key::Character("w".into())));
    assert!(reaches_keymap(&routed), "left to the keymap: {routed:?}");
    assert_eq!(take(&asked), [PANEL, PANEL]);

    let routed = route(&app, &f2());
    assert!(reaches_keymap(&routed), "the main window: {routed:?}");
    assert!(take(&asked).is_empty(), "not shown in the main window");
}

/// An undocked tab, a detached dialog and a Component Preview ask no view,
/// wherever the pointer was.
#[test]
fn other_windows_ask_no_view() {
    let (mut app, asked) = app();
    pointer(&mut app, DockMessage::ExtensionPanelPointerEntered(PANEL));
    let windows = [
        crate::app::WindowKind::UndockedTab {
            path: std::path::PathBuf::from("/tmp/sheet.snxsch"),
            title: "sheet".to_string(),
        },
        crate::app::WindowKind::DetachedModal(crate::app::ModalId::ErcDialog),
        crate::app::WindowKind::ComponentEditor {
            library_path: std::path::PathBuf::from("/tmp/parts.snxlib"),
            table: "Resistors".to_string(),
            row_id: signex_library::RowId::new(),
        },
    ];
    for kind in windows {
        let window = open_window(&mut app, kind);
        let routed = app.route_key_for_test(window, &f2());
        assert!(!renames(&routed, PANEL), "{routed:?}");
    }
    assert!(take(&asked).is_empty(), "no view was asked");
}
