//! Net parameters (#3482): add, edit and remove are one undo step each, a run
//! of value edits is one, and the list follows its net through a rename or a
//! join in the same step.

use crate::test_support::test_sheet;
use crate::*;
use signex_types::schematic::{Junction, Label, LabelType, Point, SchematicSheet, Wire};
use uuid::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// Two labelled nets: `SW` is two wires meeting at a junction, `VBUS` one
/// wire, 10 mm below.
fn sheet() -> SchematicSheet {
    let mut sheet = test_sheet();
    let wire = |n, a: Point, b: Point| Wire {
        uuid: id(n),
        start: a,
        end: b,
        ..Default::default()
    };
    sheet
        .wires
        .push(wire(1, Point::new(0.0, 0.0), Point::new(10.0, 0.0)));
    sheet
        .wires
        .push(wire(2, Point::new(10.0, 0.0), Point::new(20.0, 0.0)));
    sheet
        .wires
        .push(wire(3, Point::new(0.0, 10.0), Point::new(20.0, 10.0)));
    sheet.junctions.push(Junction {
        uuid: id(4),
        position: Point::new(10.0, 0.0),
        ..Default::default()
    });
    sheet
        .labels
        .push(Label::new("SW", Point::new(0.0, 0.0), LabelType::Net));
    sheet
        .labels
        .push(Label::new("VBUS", Point::new(0.0, 10.0), LabelType::Net));
    sheet
}

fn add(
    engine: &mut Engine,
    net: &str,
    name: &str,
    value: &str,
) -> Result<CommandResult, EngineError> {
    engine.execute(Command::AddNetParameter {
        net: net.to_string(),
        name: name.to_string(),
        value: value.to_string(),
    })
}

fn set_value(engine: &mut Engine, net: &str, name: &str, value: &str) -> CommandResult {
    engine
        .execute(Command::UpdateNetParameter {
            net: net.to_string(),
            name: name.to_string(),
            new_name: None,
            value: Some(value.to_string()),
        })
        .expect("update net parameter")
}

fn remove(engine: &mut Engine, net: &str, name: &str) {
    engine
        .execute(Command::RemoveNetParameter {
            net: net.to_string(),
            name: name.to_string(),
        })
        .expect("remove net parameter");
}

fn rows(engine: &Engine, net: &str) -> Vec<(String, String)> {
    engine
        .document()
        .net_parameters
        .get(net)
        .into_iter()
        .flatten()
        .map(|p| (p.name.clone(), p.value.clone()))
        .collect()
}

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

fn rename_label(engine: &mut Engine, from: &str, to: &str) {
    let label = engine
        .document()
        .labels
        .iter()
        .find(|l| l.text == from)
        .expect("label")
        .uuid;
    engine
        .execute(Command::UpdateText {
            target: TextTarget::Label(label),
            value: to.to_string(),
        })
        .expect("rename the label");
}

#[test]
fn add_edit_and_remove_are_one_undo_step_each() {
    let mut engine = Engine::new(sheet()).expect("engine");
    let added = add(&mut engine, "SW", "Voltage", "3.3 V").expect("add");
    assert_eq!(
        added.patch_pair.expect("patch").document,
        DocumentPatch::NET_PARAMETERS
    );
    add(&mut engine, "SW", "Current", "1 A").expect("add");
    assert!(set_value(&mut engine, "SW", "Voltage", "5 V").changed);
    assert!(!set_value(&mut engine, "SW", "Voltage", "5 V").changed);
    engine
        .execute(Command::UpdateNetParameter {
            net: "SW".into(),
            name: "Current".into(),
            new_name: Some("Max current".into()),
            value: None,
        })
        .expect("rename");
    assert_eq!(
        rows(&engine, "SW"),
        [pair("Voltage", "5 V"), pair("Max current", "1 A")]
    );

    remove(&mut engine, "SW", "Voltage");
    remove(&mut engine, "SW", "Max current");
    assert!(
        !engine.document().net_parameters.contains_key("SW"),
        "the last parameter takes its entry"
    );

    engine.undo().expect("undo the last remove");
    assert_eq!(rows(&engine, "SW"), [pair("Max current", "1 A")]);
    engine.undo().expect("undo the first remove");
    assert_eq!(
        rows(&engine, "SW"),
        [pair("Voltage", "5 V"), pair("Max current", "1 A")]
    );
    engine.undo().expect("undo the rename");
    assert_eq!(
        rows(&engine, "SW"),
        [pair("Voltage", "5 V"), pair("Current", "1 A")]
    );
    engine.undo().expect("undo the value");
    assert_eq!(
        rows(&engine, "SW"),
        [pair("Voltage", "3.3 V"), pair("Current", "1 A")]
    );
    engine.undo().expect("undo the second add");
    engine.undo().expect("undo the first add");
    assert!(engine.document().net_parameters.is_empty());
}

#[test]
fn a_bad_or_repeated_name_is_refused_and_changes_nothing() {
    let mut engine = Engine::new(sheet()).expect("engine");
    add(&mut engine, "SW", "Voltage", "3.3 V").expect("add");
    for bad in ["", " ", " V", "V ", "a\tb"] {
        assert!(
            matches!(
                add(&mut engine, "SW", bad, ""),
                Err(EngineError::InvalidNetParameter)
            ),
            "{bad:?}"
        );
    }
    assert!(matches!(
        add(&mut engine, "SW", "Voltage", "5"),
        Err(EngineError::NetParameterExists { .. })
    ));
    assert!(matches!(
        add(&mut engine, "SW", "Ok", "line\nbreak"),
        Err(EngineError::InvalidNetParameter)
    ));
    let result = engine.execute(Command::RemoveNetParameter {
        net: "SW".into(),
        name: "Nope".into(),
    });
    assert!(matches!(
        result,
        Err(EngineError::NetParameterNotFound { .. })
    ));
    assert_eq!(rows(&engine, "SW"), [pair("Voltage", "3.3 V")]);
    assert_eq!(engine.document().net_parameters.len(), 1);
}

/// Typing a value is one undo step, whatever its length.
#[test]
fn a_run_of_value_edits_is_one_undo_step() {
    let mut engine = Engine::new(sheet()).expect("engine");
    add(&mut engine, "SW", "Voltage", "").expect("add");
    for typed in ["3", "3.", "3.3", "3.3 V"] {
        assert!(set_value(&mut engine, "SW", "Voltage", typed).changed);
    }
    assert_eq!(rows(&engine, "SW"), [pair("Voltage", "3.3 V")]);
    engine.undo().expect("undo the run");
    assert_eq!(rows(&engine, "SW"), [pair("Voltage", "")]);
    engine.undo().expect("undo the add");
    assert!(engine.document().net_parameters.is_empty());
}

/// Renaming the net's label moves its list to the new name in the same step;
/// one undo puts both back.
#[test]
fn the_list_follows_a_renamed_net_in_the_same_step() {
    let mut engine = Engine::new(sheet()).expect("engine");
    add(&mut engine, "SW", "Voltage", "3.3 V").expect("add");
    add(&mut engine, "VBUS", "Voltage", "5 V").expect("add");

    rename_label(&mut engine, "SW", "SW2");
    assert_eq!(rows(&engine, "SW2"), [pair("Voltage", "3.3 V")]);
    assert!(rows(&engine, "SW").is_empty());
    assert_eq!(rows(&engine, "VBUS"), [pair("Voltage", "5 V")]);

    engine.undo().expect("undo the rename");
    assert_eq!(rows(&engine, "SW"), [pair("Voltage", "3.3 V")]);
    assert!(rows(&engine, "SW2").is_empty());
    engine.redo().expect("redo the rename");
    assert_eq!(rows(&engine, "SW2"), [pair("Voltage", "3.3 V")]);
}

/// Naming one net like another joins them: the list of the name that went
/// merges into the one that stays, whose own values win.
#[test]
fn the_list_of_a_joined_net_merges_into_the_survivor() {
    let mut engine = Engine::new(sheet()).expect("engine");
    add(&mut engine, "SW", "Voltage", "3.3 V").expect("add");
    add(&mut engine, "VBUS", "Voltage", "5 V").expect("add");
    add(&mut engine, "VBUS", "Source", "USB").expect("add");

    rename_label(&mut engine, "VBUS", "SW");
    assert_eq!(
        rows(&engine, "SW"),
        [pair("Voltage", "3.3 V"), pair("Source", "USB")]
    );
    assert!(rows(&engine, "VBUS").is_empty());

    engine.undo().expect("undo the join");
    assert_eq!(rows(&engine, "SW"), [pair("Voltage", "3.3 V")]);
    assert_eq!(
        rows(&engine, "VBUS"),
        [pair("Voltage", "5 V"), pair("Source", "USB")]
    );
}

/// An entry whose net is not on the sheet stays: nothing prunes it.
#[test]
fn an_entry_for_a_net_not_on_the_sheet_is_kept() {
    let mut engine = Engine::new(sheet()).expect("engine");
    add(&mut engine, "ELSEWHERE", "Voltage", "1.8 V").expect("add");
    rename_label(&mut engine, "SW", "SW2");
    assert_eq!(rows(&engine, "ELSEWHERE"), [pair("Voltage", "1.8 V")]);
}
