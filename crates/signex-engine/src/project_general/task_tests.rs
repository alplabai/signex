//! #3505: each To-Do edit (add, edit, check off, delete) is one step of the
//! project's General history; a refused or empty edit records nothing, and
//! undo leaves what other writers did alone.

use signex_types::project::{ProjectData, TaskProblem, TaskTarget, UnknownJson};
use uuid::Uuid;

use super::*;

fn project() -> ProjectData {
    serde_json::from_str(r#"{"name":"Oscar","dir":"","schematic_root":null,"pcb_file":null}"#)
        .unwrap()
}

fn add(text: &str) -> ProjectTaskCommand {
    ProjectTaskCommand::Add {
        text: text.into(),
        target: None,
    }
}

fn texts(data: &ProjectData) -> Vec<(String, bool)> {
    data.project_tasks()
        .unwrap()
        .into_iter()
        .map(|task| (task.text, task.done))
        .collect()
}

#[test]
fn each_task_edit_is_one_undo_step() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let steps = [
        add("Check R4"),
        ProjectTaskCommand::SetText {
            id: 1,
            text: "Check R4 and R5".into(),
        },
        ProjectTaskCommand::SetDone { id: 1, done: true },
        ProjectTaskCommand::Remove { id: 1 },
    ];
    let mut seen = vec![texts(&data)];
    for step in &steps {
        assert_eq!(history.apply_task(&mut data, step), Ok(true), "{step:?}");
        seen.push(texts(&data));
    }
    assert!(!data.holds_tasks(), "the last task is gone");
    for want in seen.iter().rev().skip(1) {
        assert!(history.undo(&mut data));
        assert_eq!(&texts(&data), want, "one undo, one edit back");
    }
    assert!(!history.can_undo());
    for want in seen.iter().skip(1) {
        assert!(history.redo(&mut data));
        assert_eq!(&texts(&data), want);
    }
}

#[test]
fn a_refused_or_empty_edit_records_nothing() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    assert_eq!(
        history.apply_task(&mut data, &add("  ")),
        Err(TaskProblem::EmptyText)
    );
    assert!(!history.can_undo());
    history.apply_task(&mut data, &add("One")).unwrap();
    let same = ProjectTaskCommand::SetText {
        id: 1,
        text: "One".into(),
    };
    assert_eq!(history.apply_task(&mut data, &same), Ok(false));
    assert!(history.undo(&mut data));
    assert!(!history.can_undo(), "only the add was recorded");
}

#[test]
fn a_task_edit_closes_a_typing_run() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let describe = |text: &str| ProjectGeneralCommand::SetDescription(text.into());
    history.apply(&mut data, describe("Motor"));
    history.apply_task(&mut data, &add("One")).unwrap();
    history.apply(&mut data, describe("Motor X"));
    assert!(history.undo(&mut data));
    assert!(data.holds_tasks(), "the description step goes first");
    assert!(history.undo(&mut data));
    assert!(!data.holds_tasks());
    assert_eq!(data.description.as_deref(), Some("Motor"));
}

#[test]
fn undo_keeps_a_target_and_what_other_writers_did() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let target = TaskTarget {
        document: "power.snxsch".into(),
        object: Uuid::from_u128(40),
        label: Some("R4".into()),
        unknown: UnknownJson::default(),
    };
    let linked = ProjectTaskCommand::Add {
        text: "Check R4".into(),
        target: Some(target.clone()),
    };
    history.apply_task(&mut data, &linked).unwrap();
    history.apply_task(&mut data, &add("Two")).unwrap();
    data.name = "Renamed".into();
    assert!(history.undo(&mut data));
    assert_eq!(data.name, "Renamed");
    let tasks = data.project_tasks().unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].target, Some(target));
}
