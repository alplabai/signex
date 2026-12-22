//! #2182: the value typed on the footprint canvas while placing takes the
//! keypad's decimal key as `.`, as every number field does, through
//! `canvas::Program::update` with real key events. A `,` typed on the main
//! keys is dropped there, as before.

use std::path::Path;

use iced::event::Event;
use iced::keyboard::{self, Key, Location, key::Code, key::Named, key::Physical};

use super::guide_tests::footprint;
use super::tests::{
    footprint_sketch_data, footprint_sketching, last_point, near, pick_line_tool, sketch_edit,
};
use crate::app::Signex;
use crate::app::handlers::footprint_canvas_click;
use crate::library::messages::FootprintEditorMsg;

/// A press of `key` on `code` at `location`, typing `text`.
fn key_event(key: Key, code: Code, location: Location, text: Option<&str>) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: Physical::Code(code),
        location,
        modifiers: keyboard::Modifiers::empty(),
        text: text.map(Into::into),
        repeat: false,
    })
}

/// A key typing `text`, on `code` at `location`.
fn typing(text: &str, code: Code, location: Location) -> Event {
    key_event(Key::Character(text.into()), code, location, Some(text))
}

/// A key on the main keys typing `text`.
fn main_key(text: &str, code: Code) -> Event {
    typing(text, code, Location::Standard)
}

fn press(app: &mut Signex, path: &Path, event: &Event) -> Option<FootprintEditorMsg> {
    footprint_canvas_click::press_key(app, path, footprint, sketch_edit, event)
}

/// The open placement buffer's text.
fn buffer(app: &Signex, path: &Path) -> Option<String> {
    let input = footprint(app, path).gui.state.placement_input.as_ref();
    input.map(|input| input.buffer.clone())
}

/// A footprint tab with a Line started at (15, 10).
fn line_started() -> (Signex, std::path::PathBuf) {
    let (mut app, path) = footprint_sketching();
    pick_line_tool(&mut app, &path);
    let click = FootprintEditorMsg::SketchToolClick {
        x_mm: 15.0,
        y_mm: 10.0,
        snap_id: None,
    };
    sketch_edit(&mut app, &path, click);
    (app, path)
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_canvas_placement_value() {
    let (mut app, path) = line_started();
    for event in [
        typing("1", Code::Numpad1, Location::Numpad),
        typing(",", Code::NumpadDecimal, Location::Numpad),
        typing("5", Code::Numpad5, Location::Numpad),
    ] {
        press(&mut app, &path, &event);
    }
    assert_eq!(buffer(&app, &path).as_deref(), Some("1.5"));

    let tab = key_event(Key::Named(Named::Tab), Code::Tab, Location::Standard, None);
    press(&mut app, &path, &tab);
    press(&mut app, &path, &main_key("0", Code::Digit0));
    let commit = FootprintEditorMsg::SketchToolClick {
        x_mm: 1.0,
        y_mm: 1.0,
        snap_id: None,
    };
    sketch_edit(&mut app, &path, commit);

    let end = last_point(&footprint_sketch_data(&app, &path));
    let long = near(end.0, 16.5) && near(end.1, 10.0);
    assert!(long, "1.5 mm long: {end:?}");
}

#[test]
fn a_comma_on_the_main_keys_stays_dropped_from_the_canvas_placement_value() {
    let (mut app, path) = line_started();
    press(&mut app, &path, &main_key("1", Code::Digit1));
    let sent = press(&mut app, &path, &main_key(",", Code::Comma));
    assert!(sent.is_none(), "the comma publishes nothing: {sent:?}");
    press(&mut app, &path, &main_key("5", Code::Digit5));
    assert_eq!(buffer(&app, &path).as_deref(), Some("15"));
}
