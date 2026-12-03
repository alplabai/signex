//! Keys typed in the main window while a full-window surface is up (#3070):
//! the documents behind it are hidden, so a key that would edit them does
//! nothing, and global keys stay live. Every key goes the app's own path,
//! `Message::Input(KeyInput)`, with the booted keymap.

use iced::keyboard::{self, Key, Modifiers as Held, key::Code, key::Named, key::Physical};
use signex_types::corner::DragWiringMode;
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, Symbol};

use super::tests::{FOCUS, app_with_focus, surface};
use crate::app::{InputMsg, Message, Signex, TabInfo, TabKind};
use crate::extension::points::FullWindowSurfaceKind;

fn press(key: Key, code: Code, held: Held) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers: held,
        text: None,
        repeat: false,
    }
}

fn delete() -> keyboard::Event {
    press(Key::Named(Named::Delete), Code::Delete, Held::empty())
}

fn undo() -> keyboard::Event {
    press(Key::Character("z".into()), Code::KeyZ, Held::COMMAND)
}

fn ctrl_space() -> keyboard::Event {
    press(Key::Named(Named::Space), Code::Space, Held::CTRL)
}

fn send(app: &mut Signex, event: keyboard::Event) {
    let window = app.ui_state.main_window_id.expect("main window");
    let _ = app.update(Message::Input(InputMsg::KeyInput { window, event }));
}

/// The focus extension's app, showing a sheet whose one symbol is selected.
pub(super) fn app_with_selected_symbol() -> Signex {
    let (mut app, _) = app_with_focus();
    let uuid = uuid::Uuid::now_v7();
    let sheet = SchematicSheet {
        paper_size: "A4".to_string(),
        symbols: vec![Symbol {
            uuid,
            lib_id: "Device:R".to_string(),
            reference: "R1".to_string(),
            position: Point::new(50.8, 50.8),
            ..Default::default()
        }],
        ..Default::default()
    };
    let path = std::path::PathBuf::from("hidden.snxsch");
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "hidden".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(uuid, SelectedKind::Symbol)];
    app
}

pub(super) fn symbol_count(app: &Signex) -> usize {
    let engine = app.document_state.active_engine().expect("engine");
    engine.document().symbols.len()
}

fn can_undo(app: &Signex) -> bool {
    let engine = app.document_state.active_engine().expect("engine");
    engine.can_undo()
}

#[test]
fn delete_does_not_edit_the_sheet_a_surface_hides() {
    let mut app = app_with_selected_symbol();
    let _ = app.update(surface(&app, FOCUS).enter_message());

    send(&mut app, delete());
    assert_eq!(symbol_count(&app), 1, "the hidden sheet is unchanged");
    assert!(!can_undo(&app), "no undo entry");

    // The same key deletes once the documents are back on screen.
    let _ = app.update(FullWindowSurfaceKind::leave_message());
    send(&mut app, delete());
    assert_eq!(symbol_count(&app), 0);
}

#[test]
fn undo_does_not_reach_the_sheet_a_surface_hides() {
    let mut app = app_with_selected_symbol();
    send(&mut app, delete());
    assert_eq!(symbol_count(&app), 0);
    let _ = app.update(surface(&app, FOCUS).enter_message());

    send(&mut app, undo());
    assert_eq!(symbol_count(&app), 0, "the hidden sheet is unchanged");

    let _ = app.update(FullWindowSurfaceKind::leave_message());
    send(&mut app, undo());
    assert_eq!(symbol_count(&app), 1);
}

#[test]
fn a_global_key_that_edits_no_document_stays_live() {
    let mut app = app_with_selected_symbol();
    let _ = app.update(surface(&app, FOCUS).enter_message());
    assert_eq!(app.interaction_state.drag_wiring, DragWiringMode::Auto);
    send(&mut app, ctrl_space());
    assert_eq!(
        app.interaction_state.drag_wiring,
        DragWiringMode::HorizontalFirst
    );
}

#[test]
fn only_global_shortcuts_resolve_in_the_main_window_under_a_surface() {
    let mut app = app_with_selected_symbol();
    let window = app.ui_state.main_window_id;
    let before = app.shortcut_contexts(window);
    assert!(before.contains(&crate::keymap::ShortcutContext::Schematic));
    let _ = app.update(surface(&app, FOCUS).enter_message());
    assert_eq!(
        app.shortcut_contexts(window),
        vec![crate::keymap::ShortcutContext::Global]
    );
}
