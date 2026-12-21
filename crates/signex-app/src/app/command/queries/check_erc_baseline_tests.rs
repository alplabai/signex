//! #4158 through a real ERC run: a child sheet the check cannot read makes
//! the run incomplete (#3887), and the findings on that sheet must neither
//! read as fixed when the current run skipped it nor as new when the
//! baseline did. Shape-neutral predicates: `check_baseline_tests`.

use std::path::Path;

use serde_json::Value;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{Point, Wire};
use uuid::Uuid;

use super::check_baseline_tests::{reads_as_fixed, reads_as_new};
use crate::app::Signex;
use crate::app::command::project_name_tests::{child, project_app};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

/// Write the child sheet with one free wire, so it has findings of its own.
fn write_readable_child(path: &Path) {
    let mut sheet = child();
    sheet.grid_mm = 0.01;
    sheet.wires.push(Wire {
        uuid: Uuid::now_v7(),
        start: Point::new(100.0, 100.0),
        end: Point::new(110.16, 100.0),
        ..Default::default()
    });
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(path, text).expect("write the child");
}

fn check_erc(app: &mut Signex, top: &Path, extra: &[&str]) -> Value {
    let id = AppCommandId::new("check_erc").expect("a catalog id");
    let document = format!("document={}", top.display());
    let mut operands = vec![document.as_str()];
    operands.extend_from_slice(extra);
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands parse");
    let outcome = match app.run_query(&id, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    };
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

/// The keys of `report`'s findings filed under `sheet`.
fn keys_on(report: &Value, sheet: &Path) -> Vec<String> {
    let name = sheet.display().to_string();
    (report["findings"].as_array().expect("findings").iter())
        .filter(|f| f["sheet"] == name.as_str())
        .filter_map(|f| f["key"].as_str().map(str::to_string))
        .collect()
}

/// Complete before, the child unread now: its findings were not observed.
#[test]
fn an_erc_run_that_skips_a_sheet_never_reads_its_findings_as_fixed() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let (top, child) = (
        dir.path().join("top.snxsch"),
        dir.path().join("child.snxsch"),
    );
    write_readable_child(&child);
    let first = check_erc(&mut app, &top, &[]);
    let on_child = keys_on(&first, &child);
    assert_eq!(first["incomplete"], Value::Bool(false), "{first}");
    assert!(!on_child.is_empty(), "the child has findings: {first}");

    std::fs::write(&child, "not a sheet").expect("spoil the child");
    let second = check_erc(&mut app, &top, &["baseline=1"]);
    assert_eq!(second["incomplete"], Value::Bool(true), "{second}");
    let fixed: Vec<&String> = on_child
        .iter()
        .filter(|k| reads_as_fixed(&second, k))
        .collect();
    assert!(
        fixed.is_empty(),
        "unobserved findings read as fixed {fixed:?}: {second}"
    );
}

/// The child unread before, read now: its findings may be old ones.
#[test]
fn an_erc_baseline_that_skipped_a_sheet_never_establishes_its_findings_as_new() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let (top, child) = (
        dir.path().join("top.snxsch"),
        dir.path().join("child.snxsch"),
    );
    std::fs::write(&child, "not a sheet").expect("spoil the child");
    let first = check_erc(&mut app, &top, &[]);
    assert_eq!(first["incomplete"], Value::Bool(true), "{first}");

    write_readable_child(&child);
    let second = check_erc(&mut app, &top, &["baseline=1"]);
    assert_eq!(second["incomplete"], Value::Bool(false), "{second}");
    let on_child = keys_on(&second, &child);
    assert!(!on_child.is_empty(), "the child has findings: {second}");
    let new: Vec<&String> = on_child
        .iter()
        .filter(|k| reads_as_new(&second, k))
        .collect();
    assert!(
        new.is_empty(),
        "findings the baseline could not see read as new {new:?}: {second}"
    );
}
