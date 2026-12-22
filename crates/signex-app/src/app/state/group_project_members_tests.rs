//! #4078 part (a): a command's group in the project histories. The record
//! of a group keeps its project members, a record with only those survives
//! `record_undo_group` and the prune, and closing or restarting a project
//! drops its membership. Each fails on the code before part (a), where the
//! record has no project members and the histories no groups.

use std::path::PathBuf;

use signex_engine::{Command, Engine, NetClassCommand, NetClassHistory, UndoGroupId};
use signex_types::net_class::NetClass;
use signex_types::schematic::SchematicSheet;

use crate::app::state::rules_history::{RuleState, RulesHistory};
use crate::app::{DocumentState, ProjectId, Signex, UndoGroupKind, UndoGroupSheets};

const PROJECT: ProjectId = ProjectId::test_id(5);

fn state() -> DocumentState {
    Signex::new().0.document_state
}

fn add(name: &str) -> NetClassCommand {
    NetClassCommand::Add {
        class: NetClass::named(name),
    }
}

/// One step in `PROJECT`'s net-class history and one in its rules history.
fn project_steps(d: &mut DocumentState) {
    let mut classes = Vec::new();
    let history = d.net_class_history.entry(PROJECT).or_default();
    let applied = history.apply(&mut classes, add("HS"));
    applied.expect("a class step");
    let before = RuleState {
        rules: None,
        router_tool_diameter: None,
    };
    let rules = d.rules_history.entry(PROJECT).or_default();
    rules.record_at(before, 0);
}

/// An open sheet at `path` with one plain step.
fn sheet_with_step(d: &mut DocumentState, path: &str) {
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    let mut engine = Engine::new(sheet).expect("the sheet's engine");
    let paper = Command::SetPaperSize {
        paper_size: "A3".into(),
    };
    engine
        .execute_batch_grouped([paper], None)
        .expect("the sheet takes the step");
    d.engines.insert(PathBuf::from(path), engine);
}

fn class_group(d: &DocumentState) -> Option<UndoGroupId> {
    d.net_class_history[&PROJECT].next_undo_group()
}

fn rules_group(d: &DocumentState) -> Option<UndoGroupId> {
    d.rules_history[&PROJECT].next_undo_group()
}

/// A run's sheet step and its project steps share one group; the record
/// names the sheet and the project in both lists.
#[test]
fn a_runs_project_steps_join_the_group_of_its_sheet_step() {
    let mut d = state();
    let mark = signex_engine::step_mark();
    sheet_with_step(&mut d, "/p/a.snxsch");
    project_steps(&mut d);

    let group = d.group_steps_after(mark).expect("the sheet step's group");

    assert_eq!(class_group(&d), Some(group));
    assert_eq!(rules_group(&d), Some(group));
    let record = &d.undo_groups[&group];
    assert_eq!(record.live, [PathBuf::from("/p/a.snxsch")]);
    assert_eq!(record.classes, [PROJECT]);
    assert_eq!(record.rules, [PROJECT]);
}

/// Part (b): a run that stepped only project histories (a net-class or
/// rules command) gets a group of its own, which its record names, so the
/// command answers it and its client can revert it. Part (a) minted none:
/// fails on b793564e2, where `group_steps_after` answers `None`.
#[test]
fn a_run_of_project_steps_alone_gets_a_group_of_its_own() {
    let mut d = state();
    let mark = signex_engine::step_mark();
    project_steps(&mut d);
    let next = d.next_undo_group;

    let group = d.group_steps_after(mark).expect("a group of its own");

    assert_eq!(group, UndoGroupId::new(next));
    assert_eq!(d.next_undo_group, next + 1, "one id spent");
    assert_eq!(class_group(&d), Some(group));
    assert_eq!(rules_group(&d), Some(group));
    let record = &d.undo_groups[&group];
    assert!(!record.has_documents(), "no sheet or board");
    assert_eq!(record.classes, [PROJECT]);
    assert_eq!(record.rules, [PROJECT]);

    // A run that stepped nothing still spends no id.
    assert_eq!(d.group_steps_after(signex_engine::step_mark()), None);
    assert_eq!(d.next_undo_group, next + 1);
}

/// A record that still names a project's class or rules step
/// is not removed when a per-sheet undo takes its last sheet out of it, and
/// the prune keeps it while only the project histories hold the group (its
/// board closed). Fails on b793564e2: the per-sheet undo removes the record
/// (`sheet_change/execute.rs`), and so does the prune once no sheet or
/// board holds the group.
#[test]
fn a_record_with_project_steps_is_kept_while_a_history_holds_it() {
    let mut d = state();
    let mark = signex_engine::step_mark();
    sheet_with_step(&mut d, "/p/a.snxsch");
    project_steps(&mut d);
    let group = d.group_steps_after(mark).expect("a group");

    let step = d.step_history_at(std::path::Path::new("/p/a.snxsch"), true);
    assert!(step.stepped, "the sheet stepped alone");
    let record = d.undo_groups.get(&group).expect("the record stays");
    assert!(record.live.is_empty(), "the sheet left it");
    assert_eq!(record.classes, [PROJECT]);

    // A board the record names, closed: no sheet or board history holds the
    // group, the project histories still do.
    let board = PathBuf::from("/p/b.snxpcb");
    d.undo_groups.get_mut(&group).expect("the record").boards = vec![board.clone()];
    d.group_steps_after(signex_engine::step_mark());
    let record = d.undo_groups.get(&group).expect("kept by the prune");
    assert_eq!(record.boards, [board], "the closed board stays named");

    d.net_class_history
        .insert(PROJECT, NetClassHistory::default());
    d.rules_history.insert(PROJECT, RulesHistory::default());
    d.group_steps_after(signex_engine::step_mark());
    assert!(!d.undo_groups.contains_key(&group), "no history holds it");
}

/// A record naming only project histories is kept by `record_undo_group`
/// and by the prune while a history holds the group, and pruned once none
/// does. The group's id is spent before the prune runs, as a run spends
/// it, so the prune's own call cannot mint the same id and record the
/// group again.
#[test]
fn a_record_of_project_histories_alone_survives_while_they_hold_it() {
    let mut d = state();
    let mark = signex_engine::step_mark();
    project_steps(&mut d);
    let group = UndoGroupId::new(d.next_undo_group);
    d.next_undo_group += 1;
    d.net_class_history
        .get_mut(&PROJECT)
        .expect("the history")
        .group_steps_after(mark, group);
    let record = UndoGroupSheets {
        kind: UndoGroupKind::Command,
        classes: vec![PROJECT],
        ..UndoGroupSheets::default()
    };

    d.record_undo_group(group, record);
    assert!(d.undo_groups.contains_key(&group), "kept when recorded");
    let next = d.next_undo_group;
    assert_eq!(d.group_steps_after(signex_engine::step_mark()), None);
    assert_eq!(d.next_undo_group, next, "the prune's call spends no id");
    let record = d.undo_groups.get(&group).expect("kept by the prune");
    assert_eq!(record.kind, UndoGroupKind::Command);
    assert_eq!(record.classes, [PROJECT], "the project stays named");
    assert!(!record.has_documents(), "no sheet or board");

    let emptied = NetClassHistory::default();
    d.net_class_history.insert(PROJECT, emptied);
    assert_eq!(d.group_steps_after(signex_engine::step_mark()), None);
    assert!(!d.undo_groups.contains_key(&group), "no history holds it");
}

/// Closing the project (or replacing its data) drops it from every record:
/// a group that also has a sheet keeps its record and the sheet; one that
/// had only the project goes.
#[test]
fn closing_a_project_drops_its_membership() {
    let mut d = state();
    let mark = signex_engine::step_mark();
    sheet_with_step(&mut d, "/p/a.snxsch");
    project_steps(&mut d);
    let mixed = d.group_steps_after(mark).expect("a group");
    let only = UndoGroupId::new(d.next_undo_group + 7);
    let record = UndoGroupSheets {
        kind: UndoGroupKind::Command,
        rules: vec![PROJECT],
        ..UndoGroupSheets::default()
    };
    d.record_undo_group(only, record);

    d.forget_project_group_members(PROJECT);

    let record = &d.undo_groups[&mixed];
    assert_eq!(record.live, [PathBuf::from("/p/a.snxsch")], "kept");
    assert!(record.classes.is_empty() && record.rules.is_empty());
    assert!(!d.undo_groups.contains_key(&only), "nothing else held it");
}

/// The depth cap or a restart that takes the project's step leaves the
/// project out of the record at the next prune; the sheet keeps it.
#[test]
fn a_restarted_history_leaves_the_record_at_the_prune() {
    let mut d = state();
    let mark = signex_engine::step_mark();
    sheet_with_step(&mut d, "/p/a.snxsch");
    project_steps(&mut d);
    let group = d.group_steps_after(mark).expect("a group");

    d.net_class_history
        .get_mut(&PROJECT)
        .expect("the history")
        .restart();
    d.rules_history.insert(PROJECT, RulesHistory::default());
    d.group_steps_after(signex_engine::step_mark());

    let record = &d.undo_groups[&group];
    assert_eq!(record.live, [PathBuf::from("/p/a.snxsch")]);
    assert!(record.classes.is_empty(), "{:?}", record.classes);
    assert!(record.rules.is_empty(), "{:?}", record.rules);
}
