//! `tasks` in the `.snxprj` (#3505; Caner, 2026-12-03): a project with no
//! task keeps its token byte for byte, one with a task writes `snxprj/1.7`
//! and reads back the same, a build that reads up to 1.6 opens it read-only,
//! keys a newer build wrote are kept, and the edits' refusals.

use serde_json::{Value, json};
use uuid::Uuid;

use super::*;
use crate::format_version::{FormatVersion, MissingToken, NewerMinor};

fn bare() -> Value {
    json!({"name": "Proj", "dir": "", "schematic_root": null, "pcb_file": null})
}

fn write_raw(dir: &Path, body: &Value) -> PathBuf {
    let path = dir.join("Proj.snxprj");
    std::fs::write(&path, body.to_string()).unwrap();
    path
}

/// A project with no task, read from a file.
fn fresh() -> ProjectData {
    let dir = tempfile::tempdir().unwrap();
    parse_project(&write_raw(dir.path(), &bare())).unwrap()
}

fn saved(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn target() -> TaskTarget {
    TaskTarget {
        document: "power.snxsch".into(),
        object: Uuid::from_u128(40),
        label: Some("R4".into()),
        unknown: UnknownJson::default(),
    }
}

/// The policy of a build that reads up to `snxprj/1.6`.
fn up_to_1_6() -> FormatVersion {
    FormatVersion {
        current: SNXPRJ_FORMAT_SHEET_PREFIXES,
        readable: &[
            SNXPRJ_FORMAT_V1,
            SNXPRJ_FORMAT_V1_1,
            SNXPRJ_FORMAT_V1_2,
            SNXPRJ_FORMAT_LIB_SYMBOLS,
            SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL,
            SNXPRJ_FORMAT_PIN_INSIDE_MARKS,
            SNXPRJ_FORMAT_SHEET_PREFIXES,
        ],
        newer_minor: NewerMinor::ReadOnly,
        missing: MissingToken::ReadAs(SNXPRJ_FORMAT_V1),
    }
}

#[test]
fn a_project_without_tasks_keeps_its_token_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_raw(dir.path(), &bare());
    write_project(&path, &parse_project(&path).unwrap()).unwrap();
    let before = std::fs::read(&path).unwrap();
    let data = parse_project(&path).unwrap();
    assert!(!data.holds_tasks());
    assert_eq!(data.project_tasks().unwrap(), Vec::new());
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_V1);
    write_project(&path, &data).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before, "byte-identical");
    assert!(saved(&path).get(TASKS_KEY).is_none(), "no key written");
}

#[test]
fn tasks_write_snxprj_1_7_and_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_raw(dir.path(), &bare());
    let mut data = parse_project(&path).unwrap();
    let padded = "  Check the FB divider  ";
    assert_eq!(data.add_task(padded, Some(target())), Ok(1));
    assert_eq!(data.add_task("Annotate the mcu", None), Ok(2));
    data.set_task_done(2, true).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_TASKS);
    write_project(&path, &data).unwrap();
    let first = std::fs::read(&path).unwrap();
    let json = saved(&path);
    assert_eq!(json["format"], json!(SNXPRJ_FORMAT_TASKS));
    assert_eq!(json[TASKS_KEY][0]["id"], 1);
    assert_eq!(json[TASKS_KEY][0]["text"], "Check the FB divider");
    assert_eq!(json[TASKS_KEY][0]["target"]["document"], "power.snxsch");
    assert_eq!(json[TASKS_KEY][0]["target"]["label"], "R4");
    let open_task = &json[TASKS_KEY][0];
    assert!(open_task.get("done").is_none(), "open is the default");
    assert_eq!(json[TASKS_KEY][1]["done"], true);

    let back = parse_project(&path).unwrap();
    assert!(!back.is_from_newer_minor(), "this build reads 1.7");
    assert_eq!(back.project_tasks(), data.project_tasks());
    write_project(&path, &back).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), first, "byte-identical");
}

#[test]
fn deleting_the_last_task_writes_the_lower_token_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_raw(dir.path(), &bare());
    write_project(&path, &parse_project(&path).unwrap()).unwrap();
    let before = std::fs::read(&path).unwrap();
    let mut data = parse_project(&path).unwrap();
    let one = data.add_task("One", None).unwrap();
    write_project(&path, &data).unwrap();
    assert_eq!(saved(&path)["format"], json!(SNXPRJ_FORMAT_TASKS));
    data.delete_task(one).unwrap();
    assert!(!data.holds_tasks(), "the key goes with the last task");
    write_project(&path, &data).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before, "byte-identical");
}

/// The tasks token is checked first: it wins over every lower one.
#[test]
fn the_tasks_token_wins_over_sheet_prefixes() {
    let mut data = fresh();
    data.set_annotate_numbering(crate::designator::NumberingScheme::SheetPrefix);
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_SHEET_PREFIXES);
    data.add_task("One", None).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_TASKS);
}

/// A build that reads up to `snxprj/1.6` opens a 1.7 project read-only and
/// refuses its saves (its file is never written over), so it cannot drop
/// the tasks; this build reads 1.7 in full. A still-newer minor opens here
/// read-only the same way.
#[test]
fn a_build_before_1_7_opens_tasks_read_only() {
    let older = up_to_1_6();
    assert_eq!(SNXPRJ_FORMAT_TASKS, "snxprj/1.7");
    assert_eq!(
        older.read(Some(SNXPRJ_FORMAT_TASKS)).unwrap(),
        SNXPRJ_FORMAT_TASKS
    );
    assert!(older.is_newer_minor(SNXPRJ_FORMAT_TASKS));
    assert!(older.refuse_save(SNXPRJ_FORMAT_TASKS).is_err());
    assert!(!SNXPRJ_VERSION.is_newer_minor(SNXPRJ_FORMAT_TASKS));
    assert!(SNXPRJ_VERSION.refuse_save(SNXPRJ_FORMAT_TASKS).is_ok());
    assert!(!snxprj_opens_read_only(SNXPRJ_FORMAT_TASKS));
    assert!(snxprj_opens_read_only("snxprj/1.8"));
}

/// Read as a newer minor (what a 1.6 build does with a 1.7 file), the list
/// stays in the unknown-key bag as written and every save is refused.
#[test]
fn a_newer_minor_keeps_the_list_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = bare();
    body["format"] = json!("snxprj/1.8");
    body[TASKS_KEY] = json!([{"id": 1, "text": "Kept", "priority": 2}]);
    let path = write_raw(dir.path(), &body);
    let data = parse_project(&path).unwrap();
    assert!(data.is_from_newer_minor());
    assert!(write_project(&path, &data).is_err(), "saves refused");
    assert_eq!(data.tasks_value(), Some(&body[TASKS_KEY]));
}

#[test]
fn keys_a_newer_build_wrote_are_kept_through_edits() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = bare();
    body["format"] = json!(SNXPRJ_FORMAT_TASKS);
    let object = Uuid::from_u128(9);
    body[TASKS_KEY] = json!([
        {"id": 1, "text": "A", "priority": 2,
         "target": {"document": "b.snxpcb", "object": object, "layer": "top"}},
        {"id": 2, "text": "B"}
    ]);
    let path = write_raw(dir.path(), &body);
    let mut data = parse_project(&path).unwrap();
    data.set_task_text(1, "A, edited").unwrap();
    data.set_task_done(2, true).unwrap();
    let json: Value = serde_json::from_slice(&encode_project(&data).unwrap()).unwrap();
    assert_eq!(json[TASKS_KEY][0]["priority"], 2);
    assert_eq!(json[TASKS_KEY][0]["target"]["layer"], "top");
    assert_eq!(json[TASKS_KEY][0]["text"], "A, edited");
    assert_eq!(json[TASKS_KEY][1]["done"], true);
}

#[test]
fn an_unreadable_list_is_kept_and_never_edited_over() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = bare();
    body["format"] = json!(SNXPRJ_FORMAT_TASKS);
    body[TASKS_KEY] = json!({"not": "a list"});
    let path = write_raw(dir.path(), &body);
    let mut data = parse_project(&path).unwrap();
    assert_eq!(data.project_tasks(), Err(TaskProblem::Unreadable));
    assert_eq!(data.add_task("x", None), Err(TaskProblem::Unreadable));
    assert_eq!(data.tasks_value(), Some(&body[TASKS_KEY]));
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_TASKS, "kept, so 1.7");
}

#[test]
fn edits_are_checked_and_ids_follow_the_highest() {
    let mut data = fresh();
    assert_eq!(data.add_task("   ", None), Err(TaskProblem::EmptyText));
    let long = "x".repeat(MAX_TASK_CHARS + 1);
    assert_eq!(data.add_task(&long, None), Err(TaskProblem::TooLong));
    assert_eq!(data.add_task("One", None), Ok(1));
    assert_eq!(data.add_task("Two", None), Ok(2));
    data.delete_task(1).unwrap();
    assert_eq!(data.add_task("Three", None), Ok(3), "above the highest");
    assert_eq!(
        data.set_task_text(2, ""),
        Err(TaskProblem::EmptyText),
        "editing to nothing is refused; delete removes a task"
    );
    let unknown = Err(TaskProblem::UnknownTask(7));
    assert_eq!(data.set_task_done(7, true), unknown);
    assert_eq!(data.delete_task(7), unknown);
    assert_eq!(data.project_tasks().unwrap().len(), 2, "nothing changed");
}

#[test]
fn restoring_a_taken_value_puts_the_list_back() {
    let mut data = fresh();
    let empty = data.tasks_value().cloned();
    data.add_task("One", Some(target())).unwrap();
    let one = data.tasks_value().cloned();
    data.restore_tasks_value(empty);
    assert!(!data.holds_tasks());
    data.restore_tasks_value(one);
    assert_eq!(data.project_tasks().unwrap()[0].target, Some(target()));
}
