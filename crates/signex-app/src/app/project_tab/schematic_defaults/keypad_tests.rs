//! #2182: on a comma layout the keypad's decimal key types `.` in each
//! Schematic defaults field, typed through the Project tab as it lays out.

use signex_types::project::SchematicDefaultField as Field;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::project_tab::ProjectSection;
use crate::app::{Message, ProjectMsg, ProjectTabMsg};

const WINDOW: iced::Size = iced::Size::new(1600.0, 1600.0);

/// The text `field`, holding `77`, publishes when it takes the keypad's
/// decimal key on a comma layout.
fn keypad_decimal_typed(field: Field) -> String {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    app.open_project_tab(0);
    let id = app.document_state.projects[0].id;
    for msg in [
        ProjectTabMsg::SectionSelected {
            project_id: id,
            section: ProjectSection::SchematicDefaults,
        },
        ProjectTabMsg::SchematicDefaultEdited {
            project_id: id,
            field,
            text: "77".into(),
        },
    ] {
        let _ = app.update(Message::Project(ProjectMsg::Tab(msg)));
    }
    let messages =
        crate::keypad_probe::keypad_decimal_in(|| app.view_project_tab(id), WINDOW, "77");
    crate::keypad_probe::last_typed(messages, |m| match m {
        Message::Project(ProjectMsg::Tab(ProjectTabMsg::SchematicDefaultEdited {
            field: f,
            text,
            ..
        })) if f == field => Some(text),
        _ => None,
    })
}

/// The keypad's decimal key typed a point, never a comma.
fn assert_typed_point(typed: &str) {
    assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_wire_width() {
    assert_typed_point(&keypad_decimal_typed(Field::WireWidth));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_bus_width() {
    assert_typed_point(&keypad_decimal_typed(Field::BusWidth));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_symbol_line_width() {
    assert_typed_point(&keypad_decimal_typed(Field::SymbolLineWidth));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_shape_stroke() {
    assert_typed_point(&keypad_decimal_typed(Field::ShapeStroke));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_junction_diameter() {
    assert_typed_point(&keypad_decimal_typed(Field::JunctionDiameter));
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_the_text_size() {
    assert_typed_point(&keypad_decimal_typed(Field::TextSize));
}
