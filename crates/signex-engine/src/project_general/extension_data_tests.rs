//! #3074: storing an extension's project data is one undo step of the
//! General history; storing the same value again records nothing. Values
//! the same extension sends in a row join one step until the run closes.

use serde_json::json;
use signex_types::project::ProjectData;

use super::*;

fn project() -> ProjectData {
    serde_json::from_str(r#"{"name":"P","dir":"","schematic_root":null,"pcb_file":null}"#).unwrap()
}

fn store_for(extension: &str, value: serde_json::Value) -> ProjectExtensionCommand {
    ProjectExtensionCommand {
        extension: extension.into(),
        value: Some(value),
    }
}

fn store(value: serde_json::Value) -> ProjectExtensionCommand {
    store_for("sample", value)
}

/// How many undo steps `history` holds.
fn steps(history: &ProjectGeneralHistory, data: &ProjectData) -> usize {
    let (mut history, mut data) = (history.clone(), data.clone());
    std::iter::from_fn(|| history.undo(&mut data).then_some(())).count()
}

#[test]
fn a_store_is_one_undo_step_and_the_same_value_records_nothing() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    assert!(
        history
            .apply_extension_data(&mut data, &store(json!(1)))
            .unwrap()
    );
    assert!(
        !history
            .apply_extension_data(&mut data, &store(json!(1)))
            .unwrap()
    );
    // A closed run: the next store is a step of its own.
    history.close_run();
    assert!(
        history
            .apply_extension_data(&mut data, &store(json!(2)))
            .unwrap()
    );
    assert!(history.undo(&mut data));
    assert_eq!(data.extensions.value("sample"), Some(json!(1)));
    assert!(history.undo(&mut data));
    assert!(data.extensions.is_empty());
    assert!(!history.can_undo());
    assert!(history.redo(&mut data));
    assert_eq!(data.extensions.value("sample"), Some(json!(1)));
}

/// A text field sends a value per keystroke: those join one undo step, so
/// typing does not push earlier edits out of the history.
#[test]
fn values_one_extension_sends_in_a_row_join_one_undo_step() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    for text in ["a", "ab", "abc"] {
        assert!(
            history
                .apply_extension_data(&mut data, &store(json!(text)))
                .unwrap()
        );
    }
    assert_eq!(steps(&history, &data), 1, "one step for the run");
    assert!(history.undo(&mut data));
    assert!(data.extensions.is_empty(), "the run undoes as one");
    assert!(history.redo(&mut data));
    assert_eq!(data.extensions.value("sample"), Some(json!("abc")));
}

/// Another extension's store, or another kind of edit, ends the run.
#[test]
fn another_extension_or_edit_starts_a_new_step() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let stored = |history: &mut ProjectGeneralHistory, data: &mut ProjectData, c| {
        history.apply_extension_data(data, &c).unwrap()
    };
    assert!(stored(&mut history, &mut data, store(json!(1))));
    assert!(stored(
        &mut history,
        &mut data,
        store_for("other", json!(1))
    ));
    assert!(stored(&mut history, &mut data, store(json!(2))));
    assert_eq!(steps(&history, &data), 3);
    assert!(history.apply(&mut data, ProjectGeneralCommand::SetDescription("d".into())));
    assert!(stored(&mut history, &mut data, store(json!(3))));
    assert_eq!(steps(&history, &data), 5);
}

#[test]
fn a_store_over_an_unreadable_entry_is_refused_and_records_nothing() {
    let mut data: ProjectData = serde_json::from_str(
        r#"{"name":"P","dir":"","schematic_root":null,"pcb_file":null,"extensions":7}"#,
    )
    .unwrap();
    let mut history = ProjectGeneralHistory::default();
    assert!(
        history
            .apply_extension_data(&mut data, &store(json!(1)))
            .is_err()
    );
    assert!(!history.can_undo());
}
