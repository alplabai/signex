//! Measure by key, by id and by Esc (#3310, mockup row 193c): the keys M,
//! P, O, S, Delete and Ctrl+C on the tab, `measure_gerber` on the GUI and
//! the headless path, and what Esc and Delete leave.

use std::path::PathBuf;

use iced::keyboard::{self, Key, Modifiers};
use serde_json::Value;
use signex_i18n::{MessageId, ids};

use super::tests::{TOLERANCE, measuring, mm, package};
use super::{MeasureMode, MeasureMsg, MeasureState, facts, measure_key};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::gerber_viewer::{GerberViewerMsg, GerberViewerState, LengthUnit, OpenPackage};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

fn letter(c: &str) -> Key {
    Key::Character(c.into())
}

fn state(active: bool, selected: bool) -> MeasureState {
    let mut state = MeasureState {
        active,
        ..MeasureState::default()
    };
    if selected {
        state.items.push(measuring_item());
        state.selected = Some(0);
    }
    state
}

fn measuring_item() -> super::Measurement {
    let mut open = measuring();
    for (x, y) in [(0.0, 0.0), (10.0, 0.0)] {
        open.measure_update(MeasureMsg::Clicked {
            at: mm(x, y),
            tolerance: TOLERANCE,
        });
    }
    open.measure.items[0]
}

#[test]
fn m_starts_and_stops_measuring_p_o_s_only_while_it_is_on() {
    let none = Modifiers::empty();
    let off = state(false, false);
    assert_eq!(
        measure_key(&letter("m"), none, &off),
        Some(MeasureMsg::Toggled)
    );
    assert_eq!(
        measure_key(&letter("M"), Modifiers::SHIFT, &off),
        Some(MeasureMsg::Toggled)
    );
    for key in ["p", "o", "s"] {
        assert_eq!(measure_key(&letter(key), none, &off), None, "{key} off");
    }
    let on = state(true, false);
    assert_eq!(
        measure_key(&letter("m"), none, &on),
        Some(MeasureMsg::Toggled)
    );
    assert_eq!(
        measure_key(&letter("p"), none, &on),
        Some(MeasureMsg::ModePicked(MeasureMode::PointToPoint))
    );
    assert_eq!(
        measure_key(&letter("o"), none, &on),
        Some(MeasureMsg::ModePicked(MeasureMode::ObjectToObject))
    );
    assert_eq!(
        measure_key(&letter("s"), none, &on),
        Some(MeasureMsg::SnapToggled)
    );
    // Alt keeps the key for a menu.
    assert_eq!(measure_key(&letter("m"), Modifiers::ALT, &on), None);
}

#[test]
fn delete_and_ctrl_c_need_a_selected_result() {
    let delete = Key::Named(keyboard::key::Named::Delete);
    let none = Modifiers::empty();
    let nothing = state(true, false);
    assert_eq!(measure_key(&delete, none, &nothing), None);
    assert_eq!(
        measure_key(&letter("c"), Modifiers::COMMAND, &nothing),
        None
    );
    let picked = state(true, true);
    assert_eq!(
        measure_key(&delete, none, &picked),
        Some(MeasureMsg::DeletePressed)
    );
    assert_eq!(
        measure_key(&letter("c"), Modifiers::COMMAND, &picked),
        Some(MeasureMsg::CopyPressed)
    );
    // Ctrl+O stays the Open menu's, whatever Measure holds.
    assert_eq!(measure_key(&letter("o"), Modifiers::COMMAND, &picked), None);
    // Off, neither key is Measure's.
    let off = state(false, true);
    assert_eq!(measure_key(&delete, none, &off), None);
    assert_eq!(measure_key(&letter("c"), Modifiers::COMMAND, &off), None);
}

fn press(key: Key, modifiers: Modifiers) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    }
}

/// An app on the viewer tab with the package open, Measure off.
fn app_with_package() -> (Signex, iced::window::Id) {
    let (mut app, _task) = Signex::new();
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    app.open_gerber_viewer_tab();
    app.document_view.gerber_viewer.open =
        Some(OpenPackage::new(package(), vec![PathBuf::from("/fab/m")]));
    (app, window)
}

fn open(app: &Signex) -> &OpenPackage {
    app.document_view
        .gerber_viewer
        .open
        .as_ref()
        .expect("a package")
}

/// The tab turns the key into the Measure message and the update acts on it.
#[test]
fn the_keys_reach_measure_through_the_tab() {
    let (mut app, window) = app_with_package();
    let message = app
        .gerber_viewer_key(window, &press(letter("m"), Modifiers::empty()))
        .expect("M is Measure's on the tab");
    assert!(matches!(
        message,
        Message::GerberViewer(GerberViewerMsg::Measure(MeasureMsg::Toggled))
    ));
    let _ = app.update(message);
    assert!(open(&app).measure.active);
    let message = app.gerber_viewer_key(window, &press(letter("s"), Modifiers::empty()));
    let _ = app.update(message.expect("S while measuring"));
    assert!(!open(&app).measure.snap);
    // With no package open, M is nobody's here.
    app.document_view.gerber_viewer.open = None;
    assert!(
        app.gerber_viewer_key(window, &press(letter("m"), Modifiers::empty()))
            .is_none()
    );
}

/// Esc lets go of a half-made measurement first, and clears the selection
/// only when there is none to let go.
#[test]
fn esc_cancels_the_current_measurement_before_anything_else() {
    let mut viewer = GerberViewerState {
        open: Some(measuring()),
        ..GerberViewerState::default()
    };
    let open = viewer.open.as_mut().expect("a package");
    open.measure_update(MeasureMsg::Clicked {
        at: mm(0.0, 0.0),
        tolerance: TOLERANCE,
    });
    open.selected = open.object_at(mm(0.0, 0.0), TOLERANCE);
    assert!(open.selected.is_some() && open.measure.has_pending());
    assert!(viewer.has_escape());
    viewer.escape();
    let open = viewer.open.as_ref().expect("a package");
    assert!(!open.measure.has_pending());
    assert!(
        open.selected.is_some(),
        "the first Esc spares the selection"
    );
    viewer.escape();
    assert!(viewer.open.as_ref().is_some_and(|o| o.selected.is_none()));
}

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a catalog id")
}

fn run(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let args = CommandArgs::parse_operands(&id("measure_gerber"), operands).expect("operands");
    app.run_headless_command_in_test(&id("measure_gerber"), args)
        .0
}

fn answer(app: &mut Signex, operands: &[&str]) -> Value {
    match run(app, operands) {
        CommandOutcome::Answered(value) => value,
        other => panic!("{operands:?}: expected an answer, got {other:?}"),
    }
}

fn refusal(app: &mut Signex, operands: &[&str]) -> Option<MessageId> {
    match run(app, operands) {
        CommandOutcome::Disabled { reason } => reason.id(),
        other => panic!("{operands:?}: expected a refusal, got {other:?}"),
    }
}

#[test]
fn measure_gerber_by_id_sets_mode_snap_and_reads_back() {
    let (mut app, _window) = app_with_package();
    let started = answer(&mut app, &["mode=object"]);
    let measure = &started["view"]["measure"];
    assert_eq!(measure["active"], true);
    assert_eq!(measure["mode"], "object");
    let off = answer(&mut app, &["snap=false"]);
    assert_eq!(off["view"]["measure"]["snap"], false);
    assert_eq!(
        off["view"]["measure"]["active"], true,
        "snap alone keeps it on"
    );
    let stopped = answer(&mut app, &["on=false"]);
    assert_eq!(stopped["view"]["measure"]["active"], false);
    // Without operands it turns over, as M does.
    let turned = answer(&mut app, &[]);
    assert_eq!(turned["view"]["measure"]["active"], true);
}

#[test]
fn measure_gerber_clear_drops_results_and_reads_nothing_else() {
    let (mut app, _window) = app_with_package();
    let _ = answer(&mut app, &["mode=point"]);
    let open = app
        .document_view
        .gerber_viewer
        .open
        .as_mut()
        .expect("a package");
    for (x, y) in [(0.0, 0.0), (10.0, 0.0)] {
        open.measure_update(MeasureMsg::Clicked {
            at: mm(x, y),
            tolerance: TOLERANCE,
        });
    }
    let read = answer(&mut app, &[]);
    assert_eq!(read["view"]["measure"]["active"], false);
    let read = answer(&mut app, &["on=true"]);
    let item = &read["view"]["measure"]["items"][0];
    assert_eq!(item["kind"], "point_to_point");
    assert_eq!(item["distance_mm"], 10.0);
    assert_eq!(item["dx_mm"], 10.0);
    let cleared = answer(&mut app, &["clear=all"]);
    assert_eq!(
        cleared["view"]["measure"]["items"].as_array().map(Vec::len),
        Some(0)
    );
    assert_eq!(
        cleared["view"]["measure"]["active"], true,
        "clear starts nothing"
    );
}

#[test]
fn measure_gerber_refuses_nothing_open_and_what_it_does_not_know() {
    let (mut app, _window) = app_with_package();
    assert_eq!(
        refusal(&mut app, &["mode=triangle"]),
        Some(ids::GERBER_MEASURE_COMMAND_BAD_MODE)
    );
    assert_eq!(
        refusal(&mut app, &["clear=some"]),
        Some(ids::GERBER_MEASURE_COMMAND_BAD_CLEAR)
    );
    app.document_view.gerber_viewer.open = None;
    assert_eq!(
        refusal(&mut app, &[]),
        Some(ids::GERBER_VIEWER_COMMAND_NO_PACKAGE)
    );
}

#[test]
fn the_palette_form_sends_the_toolbar_message() {
    use crate::app::command::bridge::core_to_message;
    let resolved = core_to_message(&id("measure_gerber"), &CommandArgs::none());
    let sent = Message::from(GerberViewerMsg::Measure(MeasureMsg::Toggled));
    assert_eq!(format!("{resolved:?}"), format!("{:?}", Some(sent)));
}

#[test]
fn delete_through_the_update_removes_the_selected_result() {
    let (mut app, _window) = app_with_package();
    let item = measuring_item();
    let package = app
        .document_view
        .gerber_viewer
        .open
        .as_mut()
        .expect("a package");
    package.measure.active = true;
    package.measure.push(item);
    package.measure.push(item);
    package.measure.select(0);
    let _ = app.update(Message::from(GerberViewerMsg::Measure(
        MeasureMsg::DeletePressed,
    )));
    assert_eq!(open_items(&app), 1);
    // Copy needs the app: with a result selected it returns the task that
    // writes the clipboard, and the text it writes is the facts.
    app.document_view
        .gerber_viewer
        .open
        .as_mut()
        .expect("a package")
        .measure
        .select(0);
    let mut driver = crate::task_driver::TaskDriver::new();
    let copy = Message::from(GerberViewerMsg::Measure(MeasureMsg::CopyPressed));
    driver.send(&mut app, copy).expect("the copy settled");
    let text = facts::copy_text(&app.ui_state.i18n, LengthUnit::Mm, open(&app))
        .expect("a selected result");
    assert_eq!(driver.clipboard_text(), Some(text.as_str()));
    assert!(text.starts_with("M1\n"), "{text}");
    assert!(text.contains("From: "), "{text}");
    assert!(text.contains("Distance: 10.000 mm"), "{text}");
    assert!(text.contains("Angle: 0.0°"), "{text}");
}

fn open_items(app: &Signex) -> usize {
    open(app).measure.items.len()
}
