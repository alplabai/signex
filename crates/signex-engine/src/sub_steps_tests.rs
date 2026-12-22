//! #4132: which later edit of one call uses an object an earlier edit made,
//! and taking chosen edits back while the others stay.

use signex_types::schematic::{
    HAlign, Junction, Point, SchUnion, SchematicSheet, Symbol, TextNote, VAlign, Wire,
};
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

/// Review of #4148: a junction placed first and a wire laid over it after
/// are in contact as the netlist joins them, so the wire uses the junction
/// whichever edit came first.
#[test]
fn a_later_wire_laid_over_an_earlier_junction_uses_it() {
    let base = test_sheet();
    let (dotted, dot) = step(&base, |s| s.junctions.push(junction(10.0)));
    let (_, wired) = step(&dotted, |s| s.wires.push(wire((0.0, 0.0), (20.0, 0.0))));
    assert!(uses(&wired, &dot), "the junction sits on the later wire");
    let (laid, run) = step(&base, |s| s.wires.push(wire((0.0, 0.0), (20.0, 0.0))));
    let (_, dotted) = step(&laid, |s| s.junctions.push(junction(10.0)));
    assert!(uses(&dotted, &run), "the other order");
}

/// Two wires that only cross, with no junction, are not in contact.
#[test]
fn wires_that_only_cross_do_not_use_each_other() {
    let base = test_sheet();
    let across = || wire((0.0, 0.0), (20.0, 0.0));
    let upright = || wire((10.0, -10.0), (10.0, 10.0));
    let (first, a) = step(&base, |s| s.wires.push(across()));
    let (_, b) = step(&first, |s| s.wires.push(upright()));
    assert!(!uses(&b, &a));
    let (first, a) = step(&base, |s| s.wires.push(upright()));
    let (_, b) = step(&first, |s| s.wires.push(across()));
    assert!(!uses(&b, &a), "the other order");
}

/// The wire laid over the earlier junction is its dependent, so a partial
/// revert of the junction names it and `with_dependents` takes it too.
#[test]
fn a_wire_laid_over_an_earlier_junction_is_its_dependent() {
    let base = test_sheet();
    let (dotted, dot) = step(&base, |s| s.junctions.push(junction(10.0)));
    let (_, wired) = step(&dotted, |s| s.wires.push(wire((0.0, 0.0), (20.0, 0.0))));
    let call = on_one_sheet(vec![dot, wired]);
    let steps: Vec<&SubStep> = call.iter().collect();
    assert_eq!(users_of(&steps, 0, &[0]), [1]);
    assert_eq!(with_dependents(&steps, &[0]), [0, 1]);
}

/// `parts`, in call order, as the edits of one call on one sheet.
fn on_one_sheet(parts: Vec<SubStepSheet>) -> Vec<SubStep> {
    let sheet = std::path::PathBuf::from("a.snxsch");
    (parts.into_iter().enumerate())
        .map(|(index, part)| SubStep {
            index,
            command: "edit".into(),
            sheets: vec![(sheet.clone(), part)],
        })
        .collect()
}

/// A note at (100, 100) whose prose reads `text`.
fn note(text: String) -> TextNote {
    TextNote {
        uuid: Uuid::now_v7(),
        text,
        position: Point::new(100.0, 100.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
    }
}

/// Review of #4148: a note whose prose spells an earlier junction's uuid
/// holds no reference to it, so it neither uses the junction nor is taken
/// back with it.
#[test]
fn a_uuid_in_a_notes_text_is_no_reference() {
    let base = test_sheet();
    let dot = junction(10.0);
    let prose = format!("Inspection log, old identifier {}", dot.uuid);
    let (dotted, placed) = step(&base, |s| s.junctions.push(dot));
    let (_, noted) = step(&dotted, |s| s.text_notes.push(note(prose)));
    assert!(!uses(&noted, &placed));
    let call = on_one_sheet(vec![placed, noted]);
    let steps: Vec<&SubStep> = call.iter().collect();
    assert_eq!(with_dependents(&steps, &[0]), [0]);
}

/// The opposite control: a union that holds an earlier junction as a
/// member is a typed reference, so it uses the junction.
#[test]
fn a_union_holding_an_earlier_object_uses_it() {
    let base = test_sheet();
    let dot = junction(10.0);
    let id = dot.uuid;
    let (dotted, placed) = step(&base, |s| s.junctions.push(dot));
    let (_, grouped) = step(&dotted, |s| {
        s.unions.push(SchUnion {
            uuid: Uuid::now_v7(),
            name: "Union 1".into(),
            tags: Vec::new(),
            members: vec![id],
            locked: false,
        });
    });
    assert!(uses(&grouped, &placed));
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

/// The junction ids of `sheet`, in order.
fn dots(sheet: &SchematicSheet) -> Vec<Uuid> {
    sheet.junctions.iter().map(|j| j.uuid).collect()
}

/// An edit that deletes the junctions `ids`.
fn without(ids: Vec<Uuid>) -> impl FnOnce(&mut SchematicSheet) {
    move |s: &mut SchematicSheet| s.junctions.retain(|j| !ids.contains(&j.uuid))
}

/// Review of #4148: junctions [A, B, C]; one edit deletes B, the next A.
/// Taking back only B's deletion leaves what deleting A alone leaves,
/// [B, C], not B after C at its old index.
#[test]
fn taking_back_an_earlier_deletion_keeps_the_order_against_surviving_neighbours() {
    let mut base = test_sheet();
    let [a, b, c] = [1.0, 2.0, 3.0].map(junction);
    base.junctions = vec![a.clone(), b.clone(), c.clone()];
    let (without_b, delete_b) = step(&base, without(vec![b.uuid]));
    let (mut last, _) = step(&without_b, without(vec![a.uuid]));
    take_back_sub_steps(&[&delete_b], &mut last);
    assert_eq!(dots(&last), [b.uuid, c.uuid]);
}

/// Two neighbours one edit deleted come back between their neighbours, in
/// their order, alone or with a later deletion taken back too.
#[test]
fn taking_back_adjacent_deletions_puts_each_back_between_its_neighbours() {
    let mut base = test_sheet();
    let [a, b, c, d] = [1.0, 2.0, 3.0, 4.0].map(junction);
    base.junctions = vec![a.clone(), b.clone(), c.clone(), d.clone()];
    let (middle, delete_bc) = step(&base, without(vec![b.uuid, c.uuid]));
    let (last, delete_a) = step(&middle, without(vec![a.uuid]));
    let mut one = last.clone();
    take_back_sub_steps(&[&delete_bc], &mut one);
    assert_eq!(dots(&one), [b.uuid, c.uuid, d.uuid]);
    let mut all = last;
    take_back_sub_steps(&[&delete_bc, &delete_a], &mut all);
    assert_eq!(dots(&all), [a.uuid, b.uuid, c.uuid, d.uuid]);
}

/// The landed take-back saves the bytes deleting A alone saves, and keeps
/// them through undo and redo.
#[test]
fn a_landed_take_back_of_an_earlier_deletion_saves_the_retained_edits_bytes() {
    let mut base = test_sheet();
    let [a, b, c] = [1.0, 2.0, 3.0].map(junction);
    base.junctions = vec![a.clone(), b.clone(), c];
    let (without_b, delete_b) = step(&base, without(vec![b.uuid]));
    let (call, _) = step(&without_b, without(vec![a.uuid]));
    let replace = |sheet: SchematicSheet| crate::Command::ReplaceDocument {
        document: Box::new(sheet),
    };
    let mut engine = Engine::new(base.clone()).unwrap();
    let group = UndoGroupId::new(7);
    engine
        .execute_batch_grouped([replace(call)], Some(group))
        .unwrap();
    let taken = engine.sheet_without_sub_steps(group, &[&delete_b]).unwrap();
    engine
        .execute_batch_grouped([replace(taken)], Some(UndoGroupId::new(8)))
        .unwrap();
    let (retained, _) = step(&base, without(vec![a.uuid]));
    let mut never = Engine::new(base).unwrap();
    never
        .execute_batch_grouped([replace(retained)], Some(group))
        .unwrap();
    let saved = never.serialize().unwrap();
    assert_eq!(engine.serialize().unwrap(), saved);
    engine.undo().unwrap();
    engine.redo().unwrap();
    assert_eq!(engine.serialize().unwrap(), saved, "after undo and redo");
}

fn replace_with(sheet: SchematicSheet) -> crate::Command {
    crate::Command::ReplaceDocument {
        document: Box::new(sheet),
    }
}

/// Junctions [A, B, C, D]; one call, landed as group 7, deletes B in its
/// first edit and C in its second. The engine, the dots and the edits.
fn call_deleting_b_then_c() -> (Engine, [Junction; 4], [SubStepSheet; 2]) {
    let four = [1.0, 2.0, 3.0, 4.0].map(junction);
    let (engine, edits) = call_deleting(&four, [four[1].uuid, four[2].uuid]);
    (engine, four, edits)
}

/// `junctions` on an engine; one call, landed as group 7, deletes
/// `gone[0]` in its first edit and `gone[1]` in its second. The engine and
/// the edits.
fn call_deleting(junctions: &[Junction], gone: [Uuid; 2]) -> (Engine, [SubStepSheet; 2]) {
    let mut base = test_sheet();
    base.junctions = junctions.to_vec();
    let (first, delete_first) = step(&base, without(vec![gone[0]]));
    let (call, delete_second) = step(&first, without(vec![gone[1]]));
    let mut engine = Engine::new(base).unwrap();
    engine
        .execute_batch_grouped([replace_with(call)], Some(UndoGroupId::new(7)))
        .unwrap();
    (engine, [delete_first, delete_second])
}

/// Take back `part` of group 7 and land the sheet as group `raw`, as a
/// partial revert does.
fn land_take_back(engine: &mut Engine, part: &SubStepSheet, raw: u64) {
    let taken = engine
        .sheet_without_sub_steps(UndoGroupId::new(7), &[part])
        .expect("independent");
    engine
        .execute_batch_grouped([replace_with(taken)], Some(UndoGroupId::new(raw)))
        .unwrap();
}

/// Two adjacent objects one call deleted, each taken back by its own
/// revert, the earlier deletion first: C comes back after B, which the
/// first revert brought back, not between A and B.
#[test]
fn adjacent_deletions_taken_back_one_by_one_earlier_first_keep_their_order() {
    let (mut engine, [a, b, c, d], [delete_b, delete_c]) = call_deleting_b_then_c();
    land_take_back(&mut engine, &delete_b, 8);
    assert_eq!(dots(engine.document()), [a.uuid, b.uuid, d.uuid]);
    land_take_back(&mut engine, &delete_c, 9);
    assert_eq!(dots(engine.document()), [a.uuid, b.uuid, c.uuid, d.uuid]);
}

/// The same with the later deletion taken back first.
#[test]
fn adjacent_deletions_taken_back_one_by_one_later_first_keep_their_order() {
    let (mut engine, [a, b, c, d], [delete_b, delete_c]) = call_deleting_b_then_c();
    land_take_back(&mut engine, &delete_c, 8);
    assert_eq!(dots(engine.document()), [a.uuid, c.uuid, d.uuid]);
    land_take_back(&mut engine, &delete_b, 9);
    assert_eq!(dots(engine.document()), [a.uuid, b.uuid, c.uuid, d.uuid]);
}

/// The collection is only [B, C]; one call deletes B, then C. Taken back
/// earlier first, no neighbour C's edit knew is left, and the sheet before
/// the call alone puts C after B.
#[test]
fn adjacent_deletions_with_no_other_object_taken_back_one_by_one_keep_their_order() {
    let [b, c] = [2.0, 3.0].map(junction);
    let (mut engine, [delete_b, delete_c]) =
        call_deleting(&[b.clone(), c.clone()], [b.uuid, c.uuid]);
    land_take_back(&mut engine, &delete_b, 8);
    assert_eq!(dots(engine.document()), [b.uuid]);
    land_take_back(&mut engine, &delete_c, 9);
    assert_eq!(dots(engine.document()), [b.uuid, c.uuid]);
}

/// [B, C, D]; one call deletes B, then C, and the person then deletes D,
/// the one neighbour C's edit knew. Taken back earlier first: [B, C].
#[test]
fn adjacent_deletions_whose_neighbour_is_gone_taken_back_one_by_one_keep_their_order() {
    let [b, c, d] = [2.0, 3.0, 4.0].map(junction);
    let three = [b.clone(), c.clone(), d.clone()];
    let (mut engine, [delete_b, delete_c]) = call_deleting(&three, [b.uuid, c.uuid]);
    let mut sheet = engine.document().clone();
    sheet.junctions.retain(|j| j.uuid != d.uuid);
    engine.execute(replace_with(sheet)).unwrap();
    land_take_back(&mut engine, &delete_b, 8);
    land_take_back(&mut engine, &delete_c, 9);
    assert_eq!(dots(engine.document()), [b.uuid, c.uuid]);
}

/// An object added after the call, right after the removed object's
/// neighbour, is no neighbour: the removed object comes back before it.
#[test]
fn an_object_added_since_next_to_the_neighbour_is_not_stepped_over() {
    let mut base = test_sheet();
    let [a, c, d] = [1.0, 3.0, 4.0].map(junction);
    base.junctions = vec![a.clone(), c.clone(), d.clone()];
    let (call, delete_c) = step(&base, without(vec![c.uuid]));
    let mut engine = Engine::new(base).unwrap();
    engine
        .execute_batch_grouped([replace_with(call.clone())], Some(UndoGroupId::new(7)))
        .unwrap();
    let added = junction(2.0);
    let mut later = call;
    later.junctions.insert(1, added.clone());
    engine
        .execute_batch_grouped([replace_with(later)], Some(UndoGroupId::new(8)))
        .unwrap();
    land_take_back(&mut engine, &delete_c, 9);
    assert_eq!(
        dots(engine.document()),
        [a.uuid, c.uuid, added.uuid, d.uuid]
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
