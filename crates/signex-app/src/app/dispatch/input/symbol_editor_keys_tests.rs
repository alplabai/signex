//! #2602: over a symbol editor, the key the menu shows beside Rotate, Flip,
//! Move Selection, Select All and Delete runs that row; a rebound key moves
//! with the binding (docs/DECISIONS.md, 2026-11-28). #3230: in an undocked
//! symbol window too, and the canvas no longer claims Space, Ctrl+A or
//! Delete itself.

use super::*;
use crate::keymap::{
    AppCommandId, CompiledKeymap, ShortcutBinding, ShortcutBindingAction, ShortcutContext,
    ShortcutProfile, ShortcutProfileKind, ShortcutProfileSet, ShortcutTrigger,
};
use crate::library::editor::symbol::SymbolSelection;
use crate::library::messages::{
    LibraryMessage, PrimitiveEdit, SymbolEditorMsg, SymbolRotatePivotMsg,
};
use keyboard::key::Named;

/// The main window on a symbol editor whose one pin, pointing right from
/// x 2.5 to 5, is selected.
fn app_on_a_symbol() -> (Signex, std::path::PathBuf) {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let path = std::path::PathBuf::from("part.snxsym");
    let mut symbol = signex_library::Symbol::empty("T");
    let mut pin = signex_library::SymbolPin::new("1", "A");
    pin.position = [2.5, 0.0];
    pin.orientation = signex_library::PinOrientation::Right;
    pin.length = 2.5;
    symbol.pins.push(pin);
    let mut editor = crate::app::SymbolDocument::new(
        path.clone(),
        signex_library::SymbolFile::from_symbol(symbol),
    );
    editor.gui.selected = Some(SymbolSelection::Pin(0));
    app.document_state
        .symbol_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "part".to_string(),
        path: path.clone(),
        project_id: None,
        kind: crate::app::TabKind::SymbolEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    (app, path)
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

fn letter(c: &str) -> keyboard::Key {
    keyboard::Key::Character(c.into())
}

/// The symbol message the key earns, if the symbol editor claims it.
fn symbol_message(app: &Signex, key: keyboard::Key) -> Option<SymbolEditorMsg> {
    let main = app.ui_state.main_window_id.expect("main window");
    match app.route_key(main, &press(key)) {
        Some(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            msg: PrimitiveEdit::Symbol(msg),
            ..
        })) => Some(msg),
        _ => None,
    }
}

fn use_built_in(app: &mut Signex, id: &str) {
    let mut set = ShortcutProfileSet::built_ins().expect("built-ins parse");
    set.set_active_profile(id).expect("built-in exists");
    app.ui_state.active_keymap = std::sync::Arc::new(set.compile_active());
}

fn use_bindings(app: &mut Signex, bindings: &[(&str, &str)]) {
    let profile = ShortcutProfile {
        id: "rebound".to_string(),
        name: "Rebound".to_string(),
        kind: ShortcutProfileKind::Custom,
        schema_version: 1,
        description: None,
        base_profile: None,
        bindings: bindings
            .iter()
            .map(|(command, trigger)| ShortcutBinding {
                action: ShortcutBindingAction::Command(AppCommandId::new(*command).unwrap()),
                context: ShortcutContext::Global,
                triggers: vec![ShortcutTrigger::parse(trigger).unwrap()],
                platform: None,
            })
            .collect(),
    };
    app.ui_state.active_keymap = std::sync::Arc::new(CompiledKeymap::compile(&profile));
}

/// Both built-in profiles bind X to the horizontal flip: X flips the
/// selection, and the flip is one undo step.
#[test]
fn x_flips_the_symbol_selection_in_both_built_in_profiles() {
    for profile in ["signex_standard", "classic"] {
        let (mut app, path) = app_on_a_symbol();
        use_built_in(&mut app, profile);
        let main = app.ui_state.main_window_id.expect("main window");
        let routed = app.route_key(main, &press(letter("x")));
        assert!(
            matches!(
                &routed,
                Some(Message::Library(LibraryMessage::PrimitiveEditorEvent {
                    msg: PrimitiveEdit::Symbol(SymbolEditorMsg::FlipSelected),
                    ..
                }))
            ),
            "{profile}: X sent {routed:?}"
        );
        let _ = app.update(routed.expect("a message"));
        let editor = &app.document_state.symbol_editors[&path];
        assert_eq!(editor.primitive().pins[0].position, [5.0, 0.0], "{profile}");
        assert_eq!(editor.draft.history.undo_len(), 1, "{profile}");
    }
}

/// The classic profile rotates on R, the standard one on Space: R is the
/// symbol editor's only in classic, Space only in standard.
#[test]
fn the_rotate_key_follows_the_profile() {
    let (mut app, _path) = app_on_a_symbol();
    use_built_in(&mut app, "classic");
    assert!(matches!(
        symbol_message(&app, letter("r")),
        Some(SymbolEditorMsg::RotateSelected {
            clockwise: false,
            ..
        })
    ));
    assert!(symbol_message(&app, space()).is_none());
    use_built_in(&mut app, "signex_standard");
    assert!(symbol_message(&app, letter("r")).is_none());
    assert!(matches!(
        symbol_message(&app, space()),
        Some(SymbolEditorMsg::RotateSelected {
            clockwise: false,
            pivot: SymbolRotatePivotMsg::WorldOrigin
        })
    ));
}

fn space() -> keyboard::Key {
    keyboard::Key::Named(Named::Space)
}

fn press_with(key: keyboard::Key, modifiers: keyboard::Modifiers) -> keyboard::Event {
    match press(key) {
        keyboard::Event::KeyPressed {
            key,
            modified_key,
            physical_key,
            location,
            text,
            repeat,
            ..
        } => keyboard::Event::KeyPressed {
            key,
            modified_key,
            physical_key,
            location,
            modifiers,
            text,
            repeat,
        },
        other => other,
    }
}

/// The symbol message a key with `modifiers` earns in `window`.
fn symbol_message_in(
    app: &Signex,
    window: iced::window::Id,
    key: keyboard::Key,
    modifiers: keyboard::Modifiers,
) -> Option<SymbolEditorMsg> {
    match app.route_key(window, &press_with(key, modifiers)) {
        Some(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            msg: PrimitiveEdit::Symbol(msg),
            ..
        })) => Some(msg),
        _ => None,
    }
}

/// A window of its own for the symbol document, which no tab of the main
/// window shows any more.
fn undock_the_symbol(app: &mut Signex, path: &std::path::Path) -> iced::window::Id {
    app.document_state.tabs.clear();
    let id = iced::window::Id::unique();
    app.ui_state.windows.insert(
        id,
        crate::app::state::WindowKind::UndockedTab {
            path: path.to_path_buf(),
            title: "part".to_string(),
        },
    );
    id
}

/// #3230: the canvas's own keys are the keymap's. Default bindings keep
/// their old effect. Select all is `Mod+A` in both profiles: Command+A on
/// macOS, Ctrl+A elsewhere, which is iced's `Modifiers::COMMAND`.
#[test]
fn the_default_bindings_still_rotate_select_all_and_delete() {
    for profile in ["signex_standard", "classic"] {
        let (mut app, _path) = app_on_a_symbol();
        use_built_in(&mut app, profile);
        let main = app.ui_state.main_window_id.expect("main window");
        let primary = keyboard::Modifiers::COMMAND;
        let none = keyboard::Modifiers::default();
        assert!(
            matches!(
                symbol_message_in(&app, main, letter("a"), primary),
                Some(SymbolEditorMsg::Select(_))
            ),
            "{profile}: Mod+A"
        );
        assert!(
            matches!(
                symbol_message_in(&app, main, keyboard::Key::Named(Named::Delete), none),
                Some(SymbolEditorMsg::DeleteSelected)
            ),
            "{profile}: Delete"
        );
    }
    let (mut app, _path) = app_on_a_symbol();
    use_built_in(&mut app, "signex_standard");
    let main = app.ui_state.main_window_id.expect("main window");
    let pivot_of = |modifiers| match symbol_message_in(&app, main, space(), modifiers) {
        Some(SymbolEditorMsg::RotateSelected { clockwise, pivot }) => Some((clockwise, pivot)),
        _ => None,
    };
    assert_eq!(
        pivot_of(keyboard::Modifiers::default()),
        Some((false, SymbolRotatePivotMsg::WorldOrigin))
    );
    assert_eq!(
        pivot_of(keyboard::Modifiers::SHIFT),
        Some((true, SymbolRotatePivotMsg::WorldOrigin))
    );
    assert_eq!(
        pivot_of(keyboard::Modifiers::ALT),
        Some((false, SymbolRotatePivotMsg::GeometryCenter))
    );
}

/// #3230: both built-in profiles give Delete Selection a second key,
/// Backspace, in the Library context; the menu still shows Delete. It
/// deletes on the symbol canvas in the main window and an undocked one.
#[test]
fn backspace_deletes_on_the_symbol_canvas_in_both_built_in_profiles() {
    let none = keyboard::Modifiers::default();
    let backspace = || keyboard::Key::Named(Named::Backspace);
    for profile in ["signex_standard", "classic"] {
        let (mut app, path) = app_on_a_symbol();
        use_built_in(&mut app, profile);
        let main = app.ui_state.main_window_id.expect("main window");
        assert!(
            matches!(
                symbol_message_in(&app, main, backspace(), none),
                Some(SymbolEditorMsg::DeleteSelected)
            ),
            "{profile}: Backspace in the main window"
        );
        assert_eq!(
            app.ui_state
                .active_keymap
                .shortcut_label_for_id("delete_selection"),
            // The label the menu gives the Delete key; Backspace is not the hint.
            "Del",
            "{profile}: the menu still shows Delete"
        );
        let undocked = undock_the_symbol(&mut app, &path);
        assert!(
            matches!(
                symbol_message_in(&app, undocked, backspace(), none),
                Some(SymbolEditorMsg::DeleteSelected)
            ),
            "{profile}: Backspace in an undocked window"
        );
        let _ = app.update(
            app.route_key(undocked, &press(backspace()))
                .expect("a message"),
        );
        assert!(
            app.document_state.symbol_editors[&path]
                .primitive()
                .pins
                .is_empty(),
            "{profile}: the selected pin is gone"
        );
    }
}

/// Space, Ctrl+A and Delete rebound: the new keys run on the canvas and in
/// an undocked window, the old ones no longer do; unbound, nothing runs.
#[test]
fn a_rebound_canvas_key_runs_and_the_old_key_does_nothing() {
    let (mut app, path) = app_on_a_symbol();
    use_bindings(
        &mut app,
        &[
            ("rotate_counterclockwise", "F6"),
            ("select_all", "F9"),
            ("delete_selection", "F4"),
        ],
    );
    let main = app.ui_state.main_window_id.expect("main window");
    let undocked = undock_the_symbol(&mut app, &path);
    // The main window shows the symbol too, so both windows are tried.
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "part".to_string(),
        path: path.clone(),
        project_id: None,
        kind: crate::app::TabKind::SymbolEditor(path.clone()),
    });
    app.document_state.active_tab = 0;
    let none = keyboard::Modifiers::default();
    let named = keyboard::Key::Named;
    for window in [main, undocked] {
        assert!(matches!(
            symbol_message_in(&app, window, named(Named::F6), none),
            Some(SymbolEditorMsg::RotateSelected { .. })
        ));
        assert!(matches!(
            symbol_message_in(&app, window, named(Named::F9), none),
            Some(SymbolEditorMsg::Select(_))
        ));
        assert!(matches!(
            symbol_message_in(&app, window, named(Named::F4), none),
            Some(SymbolEditorMsg::DeleteSelected)
        ));
        assert!(symbol_message_in(&app, window, space(), none).is_none());
        assert!(symbol_message_in(&app, window, named(Named::Delete), none).is_none());
        assert!(symbol_message_in(&app, window, named(Named::Backspace), none).is_none());
        // The default select all is `Mod+A`: the platform's primary modifier.
        let primary = keyboard::Modifiers::COMMAND;
        assert!(symbol_message_in(&app, window, letter("a"), primary).is_none());
    }
    use_bindings(&mut app, &[]);
    for window in [main, undocked] {
        assert!(symbol_message_in(&app, window, space(), none).is_none());
        assert!(symbol_message_in(&app, window, named(Named::F4), none).is_none());
    }
}

/// An undocked symbol window runs the keymap's keys on its own document
/// even when the main window shows no symbol editor; a window of another
/// kind of document does not.
#[test]
fn an_undocked_symbol_window_runs_the_keymap_keys() {
    let (mut app, path) = app_on_a_symbol();
    use_built_in(&mut app, "signex_standard");
    let window = undock_the_symbol(&mut app, &path);
    let msg = app.route_key(window, &press(space()));
    assert!(
        matches!(
            &msg,
            Some(Message::Library(LibraryMessage::PrimitiveEditorEvent { path: p, .. })) if *p == path
        ),
        "{msg:?}"
    );
    let _ = app.update(msg.expect("a message"));
    assert_eq!(
        app.document_state.symbol_editors[&path].primitive().pins[0].orientation,
        signex_library::PinOrientation::Up,
        "Space turned the pin counter-clockwise"
    );

    let other = iced::window::Id::unique();
    app.ui_state.windows.insert(
        other,
        crate::app::state::WindowKind::UndockedTab {
            path: std::path::PathBuf::from("/tmp/sheet.snxsch"),
            title: "sheet".to_string(),
        },
    );
    assert!(symbol_message_in(&app, other, space(), keyboard::Modifiers::default()).is_none());
}

/// A rebound key runs its row and the old key no longer does; Move
/// Selection, unbound in the built-in profiles, runs on the key it is
/// given.
#[test]
fn a_rebound_key_runs_its_row_and_the_old_one_does_not() {
    let (mut app, _path) = app_on_a_symbol();
    use_bindings(
        &mut app,
        &[
            ("mirror_x", "F7"),
            ("move_selection_xy", "F8"),
            ("select_all", "F9"),
        ],
    );
    assert!(matches!(
        symbol_message(&app, keyboard::Key::Named(Named::F7)),
        Some(SymbolEditorMsg::FlipSelected)
    ));
    assert!(symbol_message(&app, letter("x")).is_none());
    assert!(matches!(
        symbol_message(&app, keyboard::Key::Named(Named::F8)),
        Some(SymbolEditorMsg::MoveByOpen)
    ));
    assert!(matches!(
        symbol_message(&app, keyboard::Key::Named(Named::F9)),
        Some(SymbolEditorMsg::Select(_))
    ));
}

/// Off a symbol editor, and while its Move Selection By dialog is open, the
/// keys stay the keymap's.
#[test]
fn the_keys_are_the_symbol_editors_only_over_it() {
    let (mut app, path) = app_on_a_symbol();
    use_built_in(&mut app, "signex_standard");
    app.document_state
        .symbol_editors
        .get_mut(&path)
        .expect("the editor")
        .gui
        .move_by = Some(Default::default());
    assert!(symbol_message(&app, letter("x")).is_none());

    let (mut app, _path) = app_on_a_symbol();
    use_built_in(&mut app, "signex_standard");
    app.document_state.tabs.clear();
    assert!(symbol_message(&app, letter("x")).is_none());
}

/// With a chord's first stroke pending, a row key goes to the keymap to
/// finish (or drop) the chord; it does not run its row.
#[test]
fn a_pending_chord_takes_the_next_key_before_the_rows() {
    let (mut app, _path) = app_on_a_symbol();
    assert!(symbol_message(&app, letter("x")).is_some(), "X flips alone");
    let prefix = crate::keymap::KeyStroke::from_iced(&letter("g"), keyboard::Modifiers::default())
        .expect("a stroke");
    app.ui_state.keymap_pending_sequence.push(prefix);
    assert!(
        symbol_message(&app, letter("x")).is_none(),
        "the chord takes X"
    );
}
