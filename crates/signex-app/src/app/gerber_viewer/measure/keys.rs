//! The keys of Measure on the tab (mockup row 193c): M starts or stops,
//! P and O pick the mode, S the snap, Delete removes the selected result
//! and Ctrl+C copies its values. Esc is the tab's own (`state.rs`). They
//! are the tab's, like Ctrl+O, so the global keymap's single letters keep
//! their meaning on every other tab.

use iced::keyboard::{self, Key};

use super::state::MeasureMode;
use super::{MeasureMsg, MeasureState};

/// The Measure message `key` stands for on a tab with a package open, or
/// `None` when the key is not Measure's right now: the mode, snap, Delete
/// and Copy keys act only while measuring, Delete and Copy only with a
/// result selected.
pub(in crate::app::gerber_viewer) fn measure_key(
    key: &Key,
    modifiers: keyboard::Modifiers,
    measure: &MeasureState,
) -> Option<MeasureMsg> {
    if modifiers.alt() {
        return None;
    }
    if modifiers.command() || modifiers.control() {
        return copy_key(key, modifiers, measure);
    }
    match key.as_ref() {
        Key::Named(keyboard::key::Named::Delete) if modifiers.is_empty() => {
            (measure.active && measure.selected.is_some()).then_some(MeasureMsg::DeletePressed)
        }
        Key::Character(c) => letter(c, measure),
        _ => None,
    }
}

fn letter(c: &str, measure: &MeasureState) -> Option<MeasureMsg> {
    let is = |wanted: &str| c.eq_ignore_ascii_case(wanted);
    if is("m") {
        return Some(MeasureMsg::Toggled);
    }
    if !measure.active {
        return None;
    }
    if is("p") {
        Some(MeasureMsg::ModePicked(MeasureMode::PointToPoint))
    } else if is("o") {
        Some(MeasureMsg::ModePicked(MeasureMode::ObjectToObject))
    } else if is("s") {
        Some(MeasureMsg::SnapToggled)
    } else {
        None
    }
}

/// Ctrl+C (Cmd+C), while a result is selected.
fn copy_key(
    key: &Key,
    modifiers: keyboard::Modifiers,
    measure: &MeasureState,
) -> Option<MeasureMsg> {
    let is_c = matches!(key.as_ref(), Key::Character(c) if c.eq_ignore_ascii_case("c"));
    (is_c && !modifiers.shift() && measure.active && measure.selected.is_some())
        .then_some(MeasureMsg::CopyPressed)
}
