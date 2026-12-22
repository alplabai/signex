//! #3895: an older step is taken back on its own when no later step touches
//! its objects; #3894: the sheet as it was at a revision.

use signex_types::schematic::{
    FillType, Junction, NoConnect, Point, SchDrawing, SelectedItem, SelectedKind,
};

use super::*;
use crate::Command;
use crate::test_support::test_sheet;

fn rect(id: uuid::Uuid, right: f64) -> SchDrawing {
    SchDrawing::Rect {
        uuid: id,
        start: Point::new(0.0, 0.0),
        end: Point::new(right, 10.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    }
}

fn no_connect_at(x: f64) -> Command {
    Command::PlaceNoConnect {
        no_connect: NoConnect {
            uuid: uuid::Uuid::now_v7(),
            position: Point::new(x, 0.0),
        },
    }
}

fn engine() -> Engine {
    Engine::new(test_sheet()).unwrap()
}

fn grouped(engine: &mut Engine, command: Command, raw: u64) -> UndoGroupId {
    let group = UndoGroupId::new(raw);
    engine
        .execute_batch_grouped([command], Some(group))
        .unwrap();
    group
}

#[test]
fn an_older_step_no_later_step_touches_is_taken_back_and_the_later_ones_kept() {
    let mut engine = engine();
    let older = grouped(&mut engine, no_connect_at(10.0), 1);
    let drawing = uuid::Uuid::now_v7();
    engine
        .execute(Command::PlaceSchDrawing {
            drawing: rect(drawing, 20.0),
        })
        .unwrap();
    let sheet = engine.sheet_without_step(older).expect("independent");
    assert!(sheet.no_connects.is_empty(), "the older step is gone");
    assert_eq!(sheet.drawings.len(), 1, "the later step stays");
    assert_eq!(sheet.drawings[0].uuid(), drawing);
    assert_eq!(engine.document().no_connects.len(), 1, "it only reads");
}

#[test]
fn a_later_step_on_the_same_object_blocks_and_is_named() {
    let mut engine = engine();
    let drawing = uuid::Uuid::now_v7();
    let older = grouped(
        &mut engine,
        Command::PlaceSchDrawing {
            drawing: rect(drawing, 20.0),
        },
        2,
    );
    let later = grouped(
        &mut engine,
        Command::UpdateSchDrawing {
            drawing: rect(drawing, 30.0),
        },
        3,
    );
    let Err(StepRevertRefusal::DependedOn(blocking)) = engine.sheet_without_step(older) else {
        panic!("the later edit of the drawing depends on it");
    };
    assert_eq!(blocking.group, Some(later));
    assert_eq!(blocking.revision, engine.revision());
    assert_eq!(
        blocking.shared,
        vec![ObjectRef::new("drawing", drawing.to_string())]
    );
}

#[test]
fn a_changed_object_comes_back_as_it_was() {
    let mut engine = engine();
    let (a, b) = (uuid::Uuid::now_v7(), uuid::Uuid::now_v7());
    for id in [a, b] {
        engine
            .execute(Command::PlaceSchDrawing {
                drawing: rect(id, 20.0),
            })
            .unwrap();
    }
    let older = grouped(
        &mut engine,
        Command::UpdateSchDrawing {
            drawing: rect(a, 40.0),
        },
        4,
    );
    engine.execute(no_connect_at(5.0)).unwrap();
    let sheet = engine.sheet_without_step(older).expect("independent");
    assert_eq!(sheet.drawings[0], rect(a, 20.0));
    assert_eq!(sheet.no_connects.len(), 1);
}

#[test]
fn a_step_that_changed_the_sheets_settings_is_refused() {
    let mut engine = engine();
    let mut wider = engine.document().clone();
    wider.paper_size = "A3".to_string();
    let older = grouped(
        &mut engine,
        Command::ReplaceDocument {
            document: Box::new(wider),
        },
        5,
    );
    engine.execute(no_connect_at(5.0)).unwrap();
    assert_eq!(
        engine.sheet_without_step(older).map(|_| ()),
        Err(StepRevertRefusal::SheetSettings)
    );
}

#[test]
fn a_group_not_in_the_history_is_refused() {
    let engine = engine();
    assert_eq!(
        engine.sheet_without_step(UndoGroupId::new(9)).map(|_| ()),
        Err(StepRevertRefusal::NotInHistory)
    );
}

#[test]
fn the_sheet_at_a_revision_is_the_state_the_steps_up_to_it_left() {
    let mut engine = engine();
    let opened = engine.revision();
    engine.execute(no_connect_at(1.0)).unwrap();
    let first = engine.revision();
    engine.execute(no_connect_at(2.0)).unwrap();
    assert!(
        engine
            .sheet_at_revision(engine.revision())
            .unwrap()
            .is_none()
    );
    let at_first = engine.sheet_at_revision(first).unwrap().expect("older");
    assert_eq!(at_first.no_connects.len(), 1);
    assert_eq!(at_first.uuid, engine.document().uuid);
    let at_open = engine.sheet_at_revision(opened).unwrap().expect("older");
    assert!(at_open.no_connects.is_empty());
}

#[test]
fn a_revision_older_than_the_kept_steps_is_refused() {
    let mut engine = engine();
    engine.set_undo_depth(1);
    let opened = engine.revision();
    engine.execute(no_connect_at(1.0)).unwrap();
    engine.execute(no_connect_at(2.0)).unwrap();
    assert!(matches!(
        engine.sheet_at_revision(opened),
        Err(RevisionDropped)
    ));
    assert!(matches!(
        engine.sheet_at_revision(engine.revision()),
        Ok(None)
    ));
}

/// #3918's example: step 1 draws, step 2 changes that drawing, step 3 is
/// unrelated. Returns the drawing and the three groups.
fn change_with_a_dependent(engine: &mut Engine) -> (uuid::Uuid, [UndoGroupId; 3]) {
    let drawing = uuid::Uuid::now_v7();
    let place = Command::PlaceSchDrawing {
        drawing: rect(drawing, 20.0),
    };
    let first = grouped(engine, place, 11);
    let change = Command::UpdateSchDrawing {
        drawing: rect(drawing, 30.0),
    };
    let second = grouped(engine, change, 12);
    let third = grouped(engine, no_connect_at(5.0), 13);
    (drawing, [first, second, third])
}

#[test]
fn a_change_and_its_dependent_are_taken_back_together_and_the_rest_kept() {
    let mut engine = engine();
    let (_, [first, second, _]) = change_with_a_dependent(&mut engine);
    assert!(
        engine.sheet_without_step(first).is_err(),
        "on its own the change is depended on"
    );
    for groups in [[first, second], [second, first]] {
        let sheet = engine.sheet_without_steps(&groups).expect("together");
        assert!(sheet.drawings.is_empty(), "the drawing and its change go");
        assert_eq!(sheet.no_connects.len(), 1, "the unrelated step stays");
    }
    assert_eq!(engine.document().drawings.len(), 1, "it only reads");
}

#[test]
fn a_list_that_leaves_out_a_dependent_is_refused_naming_it() {
    let mut engine = engine();
    let (drawing, [first, second, _]) = change_with_a_dependent(&mut engine);
    let later = grouped(
        &mut engine,
        Command::UpdateSchDrawing {
            drawing: rect(drawing, 40.0),
        },
        14,
    );
    let Err((_, StepRevertRefusal::DependedOn(blocking))) =
        engine.sheet_without_steps(&[first, second])
    else {
        panic!("the left-out later change depends on the list");
    };
    assert_eq!(blocking.group, Some(later));
    assert_eq!(blocking.revision, engine.revision());
}

/// PR #4148 review: step 1 draws, step 2 deletes that drawing, step 3 is
/// unrelated. Returns the three groups.
fn a_change_and_its_undoing(engine: &mut Engine) -> [UndoGroupId; 3] {
    let drawing = uuid::Uuid::now_v7();
    let place = Command::PlaceSchDrawing {
        drawing: rect(drawing, 20.0),
    };
    let placed = grouped(engine, place, 21);
    let delete = Command::DeleteSelection {
        items: vec![SelectedItem::new(drawing, SelectedKind::Drawing)],
    };
    let deleted = grouped(engine, delete, 22);
    let unrelated = grouped(engine, no_connect_at(5.0), 23);
    [placed, deleted, unrelated]
}

#[test]
fn a_take_back_that_leaves_the_sheet_as_it_is_is_held_and_lands_no_step() {
    let mut engine = engine();
    let [placed, deleted, _] = a_change_and_its_undoing(&mut engine);
    assert!(engine.holds_sheet(engine.document()), "itself");
    let (position, revision) = (engine.undo_position(), engine.revision());
    let sheet = engine
        .sheet_without_steps(&[placed, deleted])
        .expect("together");
    assert!(engine.holds_sheet(&sheet), "the take-back changes nothing");
    assert_eq!(engine.undo_position(), position, "no step landed");
    assert_eq!(engine.revision(), revision, "the revision kept");
}

#[test]
fn a_take_back_that_changes_the_sheet_is_not_held_and_lands_one_step() {
    let mut engine = engine();
    let [_, _, unrelated] = a_change_and_its_undoing(&mut engine);
    let mut wider = engine.document().clone();
    wider.paper_size = "A3".to_string();
    assert!(!engine.holds_sheet(&wider), "a changed setting");
    let sheet = engine.sheet_without_step(unrelated).expect("independent");
    assert!(sheet.no_connects.is_empty());
    assert!(
        !engine.holds_sheet(&sheet),
        "the take-back changes the sheet"
    );
    let (position, revision) = (engine.undo_position(), engine.revision());
    engine
        .execute(Command::ReplaceDocument {
            document: Box::new(sheet),
        })
        .unwrap();
    assert_eq!(engine.undo_position(), position + 1, "one step landed");
    assert_ne!(engine.revision(), revision);
}

fn replace_with(sheet: SchematicSheet) -> Command {
    Command::ReplaceDocument {
        document: Box::new(sheet),
    }
}

/// Junctions [A, B, C, D] on an engine; step 31 deletes B, step 32 C. The
/// junction ids, in order, and the two groups.
fn deleting_b_then_c() -> (Engine, [uuid::Uuid; 4], [UndoGroupId; 2]) {
    let (mut engine, ids) = junctions_at(4);
    let groups = [
        delete_junction(&mut engine, ids[1], 31),
        delete_junction(&mut engine, ids[2], 32),
    ];
    (engine, [ids[0], ids[1], ids[2], ids[3]], groups)
}

/// An engine whose sheet holds `count` junctions, and their ids in order.
fn junctions_at(count: u32) -> (Engine, Vec<uuid::Uuid>) {
    let mut base = test_sheet();
    base.junctions = (0..count)
        .map(|x| Junction {
            uuid: uuid::Uuid::now_v7(),
            position: Point::new(f64::from(x), 0.0),
            ..Default::default()
        })
        .collect();
    let ids: Vec<uuid::Uuid> = base.junctions.iter().map(|j| j.uuid).collect();
    (Engine::new(base).unwrap(), ids)
}

/// Delete the junction `gone` as group `raw`.
fn delete_junction(engine: &mut Engine, gone: uuid::Uuid, raw: u64) -> UndoGroupId {
    let mut sheet = engine.document().clone();
    sheet.junctions.retain(|j| j.uuid != gone);
    grouped(engine, replace_with(sheet), raw)
}

/// Take `group` back on its own and land the sheet as group `raw`, as
/// `revert allow_older=true` does.
fn land_without(engine: &mut Engine, group: UndoGroupId, raw: u64) {
    let sheet = engine.sheet_without_step(group).expect("independent");
    grouped(engine, replace_with(sheet), raw);
}

fn junction_ids(engine: &Engine) -> Vec<uuid::Uuid> {
    engine.document().junctions.iter().map(|j| j.uuid).collect()
}

/// Two adjacent objects deleted by two steps, each taken back on its own,
/// the earlier deletion first: C comes back after B, which the first
/// take-back brought back.
#[test]
fn adjacent_deletions_taken_back_earlier_first_keep_their_order() {
    let (mut engine, [a, b, c, d], [delete_b, delete_c]) = deleting_b_then_c();
    land_without(&mut engine, delete_b, 33);
    assert_eq!(junction_ids(&engine), [a, b, d]);
    land_without(&mut engine, delete_c, 34);
    assert_eq!(junction_ids(&engine), [a, b, c, d]);
}

/// The same with the later deletion taken back first.
#[test]
fn adjacent_deletions_taken_back_later_first_keep_their_order() {
    let (mut engine, [a, b, c, d], [delete_b, delete_c]) = deleting_b_then_c();
    land_without(&mut engine, delete_c, 33);
    assert_eq!(junction_ids(&engine), [a, c, d]);
    land_without(&mut engine, delete_b, 34);
    assert_eq!(junction_ids(&engine), [a, b, c, d]);
}

/// The collection is only [B, C]; step 31 deletes B, step 32 C. Taken back
/// earlier first, no neighbour the second step knows is left, and the older
/// states alone put C after B.
#[test]
fn adjacent_deletions_with_no_other_object_taken_back_earlier_first_keep_their_order() {
    let (mut engine, ids) = junctions_at(2);
    let delete_b = delete_junction(&mut engine, ids[0], 31);
    let delete_c = delete_junction(&mut engine, ids[1], 32);
    land_without(&mut engine, delete_b, 33);
    assert_eq!(junction_ids(&engine), [ids[0]]);
    land_without(&mut engine, delete_c, 34);
    assert_eq!(junction_ids(&engine), ids);
}

/// [B, C, D]; step 31 deletes B, step 32 C, then the person deletes D, the
/// one neighbour C's step knew. Taken back earlier first: [B, C].
#[test]
fn adjacent_deletions_whose_neighbour_is_gone_taken_back_earlier_first_keep_their_order() {
    let (mut engine, ids) = junctions_at(3);
    let delete_b = delete_junction(&mut engine, ids[0], 31);
    let delete_c = delete_junction(&mut engine, ids[1], 32);
    let mut sheet = engine.document().clone();
    sheet.junctions.retain(|j| j.uuid != ids[2]);
    engine.execute(replace_with(sheet)).unwrap();
    land_without(&mut engine, delete_b, 33);
    land_without(&mut engine, delete_c, 34);
    assert_eq!(junction_ids(&engine), [ids[0], ids[1]]);
}

/// Many objects and many steps: 300 junctions, 30 steps each delete one of
/// J100..J129, the person then puts a new junction N right after J99, and
/// each step is taken back on its own, earliest first. Each comes back in
/// its place, and N, added since, stays after them. Order only, no timing.
#[test]
fn many_deletions_taken_back_one_by_one_over_a_long_history_keep_their_order() {
    let (mut engine, ids) = junctions_at(300);
    let steps: Vec<UndoGroupId> = (0..30)
        .map(|i| delete_junction(&mut engine, ids[100 + i], 100 + i as u64))
        .collect();
    let added = Junction {
        uuid: uuid::Uuid::now_v7(),
        position: Point::new(-1.0, 5.0),
        ..Default::default()
    };
    let mut sheet = engine.document().clone();
    sheet.junctions.insert(100, added.clone());
    engine.execute(replace_with(sheet)).unwrap();
    for (raw, step) in (200..).zip(steps) {
        land_without(&mut engine, step, raw);
    }
    let mut expected = ids[..130].to_vec();
    expected.push(added.uuid);
    expected.extend_from_slice(&ids[130..]);
    assert_eq!(junction_ids(&engine), expected);
}
