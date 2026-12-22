//! #4176: a `revert` whose discard moves a sheet always leaves the sheet's
//! unsaved mark and views following the engine. A value the person is still
//! typing that the undone sheet refuses is dropped with a notice, and the
//! revert answers. A revert that stops part-way counts a sheet as taken back
//! only once the group's steps are gone from it, settles every sheet that
//! moved, and keeps the group's record and label while a history still
//! holds the group, so its net-class and rules steps stay reachable.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::{Command, NetClassCommand, UndoGroupId};
use signex_types::net_class::NetClass;
use signex_types::schematic::{FillType, NoConnect, Point, SchDrawing, SelectedItem, SelectedKind};

use super::{app_in, call, end_the_wire};
use crate::app::state::rules_history::RuleState;
use crate::app::{Message, ProjectId, Signex};
use crate::dock::DockMessage;
use crate::panels::{DrawingFieldId as F, PanelMsg};

fn doc(path: &Path) -> String {
    path.display().to_string()
}

/// The width of the rectangle on `sheet`, and whether it is locked.
fn rectangle(app: &Signex, sheet: &Path) -> (f64, bool) {
    let drawings = &app.document_state.engines[sheet].document().drawings;
    match drawings.last().expect("the rectangle") {
        SchDrawing::Rect {
            start, end, locked, ..
        } => ((end.x - start.x).abs(), *locked),
        other => panic!("not a rectangle: {other:?}"),
    }
}

/// The sheet at `sheet` saved as it is now.
fn save(app: &mut Signex, sheet: &Path) {
    let engine = app.document_state.engines.get_mut(sheet).expect("open");
    engine.mark_saved();
    app.document_state.mark_document_clean(sheet);
}

/// The issue's steps: a rectangle of width 20 placed on `b` (revision R),
/// then locked and saved; a client's `restore_revisions` to R lands one
/// grouped step that unlocks it, and the sheet is saved again; the person
/// selects the rectangle and types 45 into its Width without leaving the
/// box. The group the restore answered.
fn typing_over_a_restore(app: &mut Signex, b: &Path) -> u64 {
    let drawing = SchDrawing::Rect {
        uuid: uuid::Uuid::now_v7(),
        start: Point::new(10.0, 10.0),
        end: Point::new(30.0, 20.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    };
    let item = SelectedItem::new(drawing.uuid(), SelectedKind::Drawing);
    let engine = app.document_state.engines.get_mut(b).expect("b");
    engine
        .execute(Command::PlaceSchDrawing { drawing })
        .expect("placed");
    let unlocked_at = engine.revision();
    engine
        .execute(Command::SetItemLocked { item, locked: true })
        .expect("locked");
    save(app, b);
    assert_eq!(rectangle(app, b), (20.0, true));

    let mut revisions = serde_json::Map::new();
    revisions.insert(doc(b), json!(unlocked_at));
    let args = json!({"document": doc(b), "revisions": Value::Object(revisions)});
    let restored = call(app, "restore_revisions", args);
    assert_eq!(restored["data"]["restored"], true, "{restored}");
    let group = restored["data"]["group"].as_u64().expect("a group");
    assert_eq!(rectangle(app, b), (20.0, false), "the restore unlocked it");
    save(app, b);

    let canvas = app.interaction_state.active_canvas_mut();
    canvas.selected = vec![item];
    app.update_selection_info();
    let typed = PanelMsg::DrawingFieldTyping(F::RectWidth, "45".into());
    let _ = app.update(Message::Dock(DockMessage::Panel(typed)));
    assert_eq!(rectangle(app, b), (45.0, false), "the preview is shown");
    assert!(app.document_state.engines[b].live_edit_drawing().is_some());
    assert!(!app.document_state.is_document_dirty(b));
    group
}

/// The issue's case: the revert undoes the restore, which locks the
/// rectangle again, so the typed width cannot go back. The revert answers,
/// the group is gone with nothing to redo, the typed value is dropped, the
/// sheet (no longer its file) reads unsaved and the answer's revision is
/// the engine's. Fails on 0cdcb55ef: the discard returns an error after the
/// step is gone, the revert is refused, and the sheet reads saved.
#[test]
fn a_revert_whose_typed_value_cannot_land_leaves_the_sheet_unsaved() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    // A revert waits for a wire, so this person draws nothing.
    end_the_wire(&mut app);
    let b = dir.path().join("b.snxsch");
    let group = typing_over_a_restore(&mut app, &b);

    let args = json!({"document": doc(&b), "group": group});
    let reverted = call(&mut app, "revert", args);
    assert_eq!(reverted["status"], "answered", "{reverted}");
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    let engine = &app.document_state.engines[&b];
    assert_eq!(reverted["data"]["revision"], json!(engine.revision()));
    assert_eq!(engine.live_edit_drawing(), None);
    assert_eq!(engine.next_undo_group(), None, "the group's step is gone");
    assert!(!engine.can_redo(), "with nothing to redo");
    assert_eq!(rectangle(&app, &b), (20.0, true), "typed value dropped");
    assert!(app.document_state.is_document_dirty(&b), "not its file");
    let labels = &app.document_state.agent_edits.labels;
    assert!(!labels.contains_key(&UndoGroupId::new(group)), "label gone");
}

/// A plain step on the sheet at `sheet`.
fn step(app: &mut Signex, sheet: &Path, command: Command) {
    let engine = app.document_state.engines.get_mut(sheet).expect("open");
    engine.execute(command).expect("the sheet takes the step");
}

/// One step in project `id`'s net-class history and one in its rules
/// history, as a run that wrote a class and a rule makes.
fn project_steps(app: &mut Signex, id: ProjectId) {
    let mut classes = Vec::new();
    let history = app.document_state.net_class_history.entry(id).or_default();
    let added = NetClassCommand::Add {
        class: NetClass::named("HS"),
    };
    history.apply(&mut classes, added).expect("a class step");
    let before = RuleState {
        rules: None,
        router_tool_diameter: None,
    };
    let rules = app.document_state.rules_history.entry(id).or_default();
    rules.record_at(before, 0);
}

/// Whether project `id`'s net-class and rules histories hold `group`.
fn project_holds(app: &Signex, id: ProjectId, group: UndoGroupId) -> (bool, bool) {
    let docs = &app.document_state;
    let classes = (docs.net_class_history.get(&id)).is_some_and(|h| h.holds_group(group));
    let rules = (docs.rules_history.get(&id)).is_some_and(|h| h.holds_group(group));
    (classes, rules)
}

/// A client's group on `a` (one step), on `b` (two steps) and in the
/// project's net-class and rules histories; both sheets saved. `b`'s first
/// discard fails after it moved the sheet (`Engine::fail_next_discard`).
/// The revert takes `a` back, stops on `b` and leaves the project steps:
/// `a` is taken back and reads unsaved; `b` moved, so it reads unsaved too,
/// but keeps a step of the group and is not counted; the group's record
/// and label stay without `a`, so the class and rules steps still belong
/// to a recorded group, and a later revert of what is left takes them
/// back. Fails on 0cdcb55ef, which has no `fail_next_discard`; there, the
/// same stop drops the record and the label (the class and rules steps
/// keep a group nothing names), and `b`, which moved, reads saved.
#[test]
fn a_revert_that_stops_part_way_keeps_the_group_for_what_is_left() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    end_the_wire(&mut app);
    let a = dir.path().join("a.snxsch");
    let b = dir.path().join("b.snxsch");
    let prj = dir.path().join("P.snxprj");
    let id = app.document_state.projects[0].id;

    let mark = signex_engine::step_mark();
    let paper = || Command::SetPaperSize {
        paper_size: "A3".into(),
    };
    step(&mut app, &a, paper());
    step(&mut app, &b, paper());
    let no_connect = NoConnect {
        uuid: uuid::Uuid::now_v7(),
        position: Point::new(60.0, 60.0),
    };
    step(&mut app, &b, Command::PlaceNoConnect { no_connect });
    project_steps(&mut app, id);
    let group = (app.document_state.group_steps_after(mark)).expect("the run's group");
    // The order the revert walks the sheets in: `a`, then `b`.
    let record = (app.document_state.undo_groups.get_mut(&group)).expect("a record");
    assert_eq!(record.live.len(), 2, "both sheets hold the group");
    record.live = vec![a.clone(), b.clone()];
    let label = "Command client: a test run on a.snxsch, b.snxsch".to_string();
    app.document_state.agent_edits.labels.insert(group, label);
    save(&mut app, &a);
    save(&mut app, &b);
    let engine = app.document_state.engines.get_mut(&b).expect("b");
    engine.fail_next_discard();
    let b_before = engine.revision();

    let documents = json!([doc(&b), doc(&prj)]);
    let args = json!({"document": doc(&a), "group": group.get(), "documents": documents});
    let stopped = call(&mut app, "revert", args);
    assert_eq!(stopped["status"], "refused", "{stopped}");
    let reason = stopped["reason"].as_str().unwrap_or_default();
    let counted = "1 document(s) of the group were already taken back";
    assert!(reason.contains(counted), "{reason}");
    // The sheet that stopped part-way says so.
    let part_way = "b.snxsch: part of this group was taken back. A later step on this file now sits above the rest, so the rest stays. ";
    assert!(reason.starts_with(part_way), "{reason}");

    let docs = &app.document_state;
    assert!(!docs.engines[&a].holds_group(group), "a is taken back");
    assert!(docs.is_document_dirty(&a), "a's unsaved mark follows it");
    let b_engine = &docs.engines[&b];
    assert_ne!(b_engine.revision(), b_before, "b moved");
    assert_eq!(b_engine.next_undo_group(), Some(group), "b keeps a step");
    assert!(docs.is_document_dirty(&b), "b's unsaved mark follows it");
    let record = docs.undo_groups.get(&group).expect("the record stays");
    assert_eq!(record.live, vec![b.clone()], "without a");
    let members = (record.classes.clone(), record.rules.clone());
    assert_eq!(members, (vec![id], vec![id]), "with the project parts");
    let labels = &docs.agent_edits.labels;
    assert!(labels.contains_key(&group), "the label stays");
    let held = project_holds(&app, id, group);
    assert_eq!(held, (true, true), "the project parts not taken back");
    let named = app.document_state.recorded_group_documents(group);
    assert_eq!(named, Some(vec![b.clone(), prj.clone()]));

    // What is left is still the client's group: a revert reaches it.
    let documents = json!([doc(&prj)]);
    let args = json!({"document": doc(&b), "group": group.get(), "documents": documents});
    let reverted = call(&mut app, "revert", args);
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    let docs = &app.document_state;
    assert!(!docs.engines[&b].holds_group(group));
    assert_eq!(project_holds(&app, id, group), (false, false));
    assert!(!docs.undo_groups.contains_key(&group), "the record went");
    assert!(!docs.agent_edits.labels.contains_key(&group));
}

/// A rectangle of width 20 placed on `b` and saved; a client's group of
/// two steps on `b` (paper size, a no-connect) with its label, saved
/// again. The group.
fn two_group_steps(app: &mut Signex, b: &Path) -> UndoGroupId {
    let drawing = SchDrawing::Rect {
        uuid: uuid::Uuid::now_v7(),
        start: Point::new(10.0, 10.0),
        end: Point::new(30.0, 20.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    };
    step(app, b, Command::PlaceSchDrawing { drawing });
    save(app, b);
    let mark = signex_engine::step_mark();
    let paper = Command::SetPaperSize {
        paper_size: "A3".into(),
    };
    step(app, b, paper);
    let no_connect = NoConnect {
        uuid: uuid::Uuid::now_v7(),
        position: Point::new(60.0, 60.0),
    };
    step(app, b, Command::PlaceNoConnect { no_connect });
    let group = (app.document_state.group_steps_after(mark)).expect("the run's group");
    let label = "Command client: a test run on b.snxsch".to_string();
    app.document_state.agent_edits.labels.insert(group, label);
    save(app, b);
    let engine = &app.document_state.engines[b];
    assert_eq!(engine.undo_group_top_len(group), 2, "two group steps");
    group
}

/// The person selects the rectangle on `b` and types 45 into its Width
/// without leaving the box.
fn type_a_width(app: &mut Signex, b: &Path) {
    let id = (app.document_state.engines[b].document().drawings.last())
        .expect("the rectangle")
        .uuid();
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.selected = vec![SelectedItem::new(id, SelectedKind::Drawing)];
    app.update_selection_info();
    let typed = PanelMsg::DrawingFieldTyping(F::RectWidth, "45".into());
    let _ = app.update(Message::Dock(DockMessage::Panel(typed)));
    assert_eq!(rectangle(app, b), (45.0, false), "the preview is shown");
    assert!(app.document_state.engines[b].live_edit_drawing().is_some());
}

/// A group with two steps on one sheet, and the person typing a
/// drawing value. The revert takes the whole group back, and the typed
/// value lands afterwards as the person's own step on top; the sheet reads
/// unsaved and the group's record and label go. Fails on 02d802e1a: the
/// first step's discard landed the typed value on top of the second, the
/// take-back stopped there, and the revert was refused with "nothing was
/// changed" while the sheet had moved.
#[test]
fn a_revert_of_two_steps_on_a_sheet_with_a_typed_value_takes_the_group_whole() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    end_the_wire(&mut app);
    let b = dir.path().join("b.snxsch");
    let group = two_group_steps(&mut app, &b);
    type_a_width(&mut app, &b);

    let args = json!({"document": doc(&b), "group": group.get()});
    let reverted = call(&mut app, "revert", args);
    assert_eq!(reverted["status"], "answered", "{reverted}");
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    let docs = &app.document_state;
    let engine = &docs.engines[&b];
    assert_eq!(reverted["data"]["revision"], json!(engine.revision()));
    assert!(!engine.holds_group(group), "the whole group is gone");
    assert_eq!(engine.document().paper_size, "A4");
    assert!(engine.document().no_connects.is_empty());
    assert_eq!(engine.live_edit_drawing(), None);
    assert_eq!(rectangle(&app, &b), (45.0, false), "the typed value landed");
    assert_eq!(engine.next_undo_group(), None, "the person's step on top");
    assert!(!engine.can_redo());
    assert!(docs.is_document_dirty(&b), "not its file");
    assert!(!docs.undo_groups.contains_key(&group), "the record went");
    assert!(!docs.agent_edits.labels.contains_key(&group), "label gone");
}

/// A take-back that stops on a sheet with part of the group
/// gone and the rest still in its history answers with the part-way text,
/// never "nothing was changed". No product path is known to reach it once
/// a typed value lands after the whole group; the test seam
/// (`Engine::fail_next_discard`) stops the discard after the first of two
/// steps. The sheet reads unsaved and the group's record and label stay.
/// Fails on 02d802e1a: the answer was the discard's error.
#[test]
fn a_revert_that_stops_part_way_on_a_sheet_says_so() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    end_the_wire(&mut app);
    let b = dir.path().join("b.snxsch");
    let group = two_group_steps(&mut app, &b);
    let engine = app.document_state.engines.get_mut(&b).expect("b");
    engine.fail_next_discard();
    let before = engine.revision();

    let args = json!({"document": doc(&b), "group": group.get()});
    let stopped = call(&mut app, "revert", args);
    assert_eq!(stopped["status"], "refused", "{stopped}");
    assert_eq!(
        stopped["reason"],
        "b.snxsch: part of this group was taken back. A later step on this file now sits above the rest, so the rest stays.",
        "{stopped}"
    );
    let docs = &app.document_state;
    let engine = &docs.engines[&b];
    assert_ne!(engine.revision(), before, "b moved");
    // The no-connect was the group's top step; the paper size is under it.
    assert!(engine.document().no_connects.is_empty(), "the top went");
    assert_eq!(engine.document().paper_size, "A3", "the first stays");
    assert_eq!(engine.next_undo_group(), Some(group), "the rest stays");
    assert!(docs.is_document_dirty(&b), "b's unsaved mark follows it");
    assert!(docs.undo_groups.contains_key(&group), "the record stays");
    assert!(docs.agent_edits.labels.contains_key(&group), "label stays");
}
