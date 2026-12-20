//! #4132: which later edit of one call uses an object an earlier edit made,
//! and taking chosen edits back while the others stay.

use signex_types::schematic::{Junction, Point, SchematicSheet, Symbol, Wire};
use uuid::Uuid;

use super::*;
use crate::test_support::test_sheet;

fn junction(x: f64) -> Junction {
    Junction {
        uuid: Uuid::now_v7(),
        position: Point::new(x, 0.0),
        ..Default::default()
    }
}

/// A power port: its one pin's tip is at its own spot.
fn port_at(x: f64, y: f64) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "power:GND".into(),
        reference: "#PWR1".into(),
        is_power: true,
        position: Point::new(x, y),
        ..Default::default()
    }
}

fn wire(from: (f64, f64), to: (f64, f64)) -> Wire {
    Wire {
        uuid: Uuid::now_v7(),
        start: Point::new(from.0, from.1),
        end: Point::new(to.0, to.1),
        ..Default::default()
    }
}

/// `sheet` with `edit` applied, and the sub-step it was.
fn step(
    sheet: &SchematicSheet,
    edit: impl FnOnce(&mut SchematicSheet),
) -> (SchematicSheet, SubStepSheet) {
    let mut after = sheet.clone();
    edit(&mut after);
    let part = SubStepSheet::between(sheet, &after);
    (after, part)
}

#[test]
fn a_later_wire_on_a_pin_of_an_added_part_uses_it() {
    let base = test_sheet();
    let (placed, part) = step(&base, |s| s.symbols.push(port_at(10.0, 10.0)));
    let (_, wired) = step(&placed, |s| s.wires.push(wire((10.0, 10.0), (20.0, 10.0))));
    assert!(uses(&wired, &part), "the wire ends on the part's pin");
}

#[test]
fn a_later_change_to_an_added_object_uses_it() {
    let base = test_sheet();
    let dot = junction(10.0);
    let id = dot.uuid;
    let (placed, part) = step(&base, |s| s.junctions.push(dot));
    let (_, moved) = step(&placed, |s| {
        let found = s.junctions.iter_mut().find(|j| j.uuid == id).unwrap();
        found.position = Point::new(30.0, 0.0);
    });
    assert!(uses(&moved, &part));
    let (_, removed) = step(&placed, |s| s.junctions.retain(|j| j.uuid != id));
    assert!(uses(&removed, &part), "a removal uses it too");
}

#[test]
fn an_unconnected_later_addition_does_not_use_it() {
    let base = test_sheet();
    let (placed, part) = step(&base, |s| s.symbols.push(port_at(10.0, 10.0)));
    let (_, apart) = step(&placed, |s| s.wires.push(wire((30.0, 30.0), (40.0, 30.0))));
    assert!(!uses(&apart, &part));
}

/// Ruling C: only a direct contact counts; a part already on the same net
/// through a wire that was there before is not a dependent.
#[test]
fn a_part_on_the_same_net_through_another_path_is_not_a_dependent() {
    let mut base = test_sheet();
    base.wires.push(wire((10.0, 10.0), (20.0, 10.0)));
    let (placed, part) = step(&base, |s| s.symbols.push(port_at(10.0, 10.0)));
    let (_, further) = step(&placed, |s| s.wires.push(wire((20.0, 10.0), (30.0, 10.0))));
    assert!(
        !uses(&further, &part),
        "it reaches the pin only through the old wire"
    );
}

#[test]
fn taking_back_a_sub_step_restores_only_its_objects() {
    let mut base = test_sheet();
    let kept = junction(1.0);
    base.junctions.push(kept.clone());
    let (a, b) = (junction(10.0), junction(20.0));
    let (first, a_step) = step(&base, |s| s.junctions.push(a.clone()));
    let (mut last, _) = step(&first, |s| s.junctions.push(b.clone()));
    take_back_sub_steps(&[&a_step], &mut last);
    let ids: Vec<Uuid> = last.junctions.iter().map(|j| j.uuid).collect();
    assert_eq!(
        ids,
        [kept.uuid, b.uuid],
        "only the first edit's dot is gone"
    );
}

#[test]
fn taking_back_sub_steps_in_reverse_order_restores_a_changed_object_twice_changed() {
    let mut base = test_sheet();
    let dot = junction(0.0);
    let id = dot.uuid;
    base.junctions.push(dot);
    let move_to = |x: f64| {
        move |s: &mut SchematicSheet| {
            let found = s.junctions.iter_mut().find(|j| j.uuid == id).unwrap();
            found.position = Point::new(x, 0.0);
        }
    };
    let (once, first) = step(&base, move_to(10.0));
    let (mut twice, second) = step(&once, move_to(20.0));
    take_back_sub_steps(&[&first, &second], &mut twice);
    assert_eq!(twice.junctions[0].position, Point::new(0.0, 0.0));
}

#[test]
fn a_sheet_variable_set_is_a_settings_change_not_an_empty_step() {
    let base = test_sheet();
    let (_, set) = step(&base, |s| {
        s.variables.insert("REV".into(), "B".into());
    });
    assert!(set.changes.is_empty(), "no object changed");
    assert!(set.changed_settings());
    assert!(!set.is_empty(), "the settings change is kept");
    let (_, placed) = step(&base, |s| s.junctions.push(junction(10.0)));
    assert!(!placed.changed_settings(), "an object alone is no setting");
}

/// A partial revert cannot put settings back, so a listed edit that changed
/// them refuses it rather than leaving them changed.
#[test]
fn taking_back_a_sub_step_that_changed_settings_is_refused() {
    let mut engine = Engine::new(test_sheet()).unwrap();
    let before = engine.document().clone();
    let dot = junction(10.0);
    let (dotted, placed) = step(&before, |s| s.junctions.push(dot.clone()));
    let (coloured, colour) = step(&dotted, |s| {
        let red = signex_types::theme::Color::new(255, 0, 0, 255);
        s.net_colors.insert(dot.uuid, red);
    });
    let group = UndoGroupId::new(7);
    let replace = crate::Command::ReplaceDocument {
        document: Box::new(coloured),
    };
    engine
        .execute_batch_grouped([replace], Some(group))
        .unwrap();
    for steps in [vec![&colour], vec![&placed, &colour]] {
        assert_eq!(
            engine.sheet_without_sub_steps(group, &steps).map(|_| ()),
            Err(StepRevertRefusal::SheetSettings)
        );
    }
    assert!(engine.sheet_without_sub_steps(group, &[&placed]).is_ok());
}
