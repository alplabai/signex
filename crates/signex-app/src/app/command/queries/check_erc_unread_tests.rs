//! #3887: a child sheet `check_erc` cannot read is a warning of its report,
//! and Validate, which runs the same check, fails the ERC for it.

use std::path::PathBuf;

use serde_json::Value;
use signex_types::check::Severity;

use crate::app::Signex;
use crate::app::command::project_name_tests::project_app;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

/// [`project_app`] with its closed child sheet overwritten by bytes that do
/// not read as a sheet; the app, the top sheet and the child.
fn unreadable_child(dir: &tempfile::TempDir) -> (Signex, PathBuf, PathBuf) {
    let app = project_app(dir);
    let child = dir.path().join("child.snxsch");
    std::fs::write(&child, "not a sheet").expect("write the child");
    (app, dir.path().join("top.snxsch"), child)
}

fn check_erc(app: &mut Signex, sheet: &std::path::Path) -> Value {
    let id = AppCommandId::new("check_erc").expect("a catalog id");
    let document = format!("document={}", sheet.display());
    let args = CommandArgs::parse_operands(&id, &[document.as_str()]).expect("operands parse");
    let outcome = match app.run_query(&id, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    };
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

#[test]
fn check_erc_names_a_child_sheet_it_cannot_read_among_its_warnings() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = unreadable_child(&dir);

    let report = check_erc(&mut app, &top);

    let name = child.display().to_string();
    let warnings = report["warnings"].as_array().expect("warnings");
    assert!(
        warnings
            .iter()
            .filter_map(Value::as_str)
            .any(|w| w.starts_with("ERC: sheet ") && w.contains(&name)),
        "{report}"
    );
}

/// #3887 (Caner, 2026-12-13): the answer of a check that skipped a child
/// sheet is `incomplete`; the same project with a readable child is not.
#[test]
fn check_erc_is_incomplete_only_when_it_skips_a_child_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = dir.path().join("top.snxsch");
    let full = check_erc(&mut app, &top);
    assert_eq!(full["incomplete"], Value::Bool(false), "{full}");

    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, _child) = unreadable_child(&dir);
    let skipped = check_erc(&mut app, &top);
    assert_eq!(skipped["incomplete"], Value::Bool(true), "{skipped}");
}

/// A child sheet whose file has no sheet's name is left out, although its
/// text is a sheet: the check says so, and Validate fails.
#[test]
fn a_child_sheet_without_a_sheets_name_makes_the_check_incomplete() {
    let dir = tempfile::tempdir().unwrap();
    drop(project_app(&dir));
    let top = dir.path().join("top.snxsch");
    let child = dir.path().join("child.txt");
    std::fs::rename(dir.path().join("child.snxsch"), &child).expect("rename the child");
    let text = std::fs::read_to_string(&top).expect("read the top sheet");
    let placing = text.replace("child.snxsch", "child.txt");
    assert_ne!(placing, text, "the top sheet places the child");
    std::fs::write(&top, placing).expect("write the top sheet");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch"]);
    assert!(app.open_or_focus_sheet_path(top.clone()));

    let report = check_erc(&mut app, &top);

    assert_eq!(report["incomplete"], Value::Bool(true), "{report}");
    let said = format!("{} is not read: its extension is .txt", child.display());
    let warnings = report["warnings"].as_array().expect("warnings");
    assert!(
        (warnings.iter().filter_map(Value::as_str)).any(|warning| warning.contains(&said)),
        "{report}"
    );
    let outcome = app.validate_job(&top, None, (0, 0)).run();
    assert!(outcome.failing.contains(&"erc"), "{outcome:?}");
}

/// The check's warnings are errors of Validate: `erc` is failing however
/// many errors its findings hold, and each warning adds one error and one
/// line ahead of the findings'.
#[test]
fn validate_fails_the_erc_for_a_child_sheet_it_cannot_read() {
    let dir = tempfile::tempdir().unwrap();
    let (app, top, child) = unreadable_child(&dir);
    let report = app.erc_check_job(&top, app.document_state.document_project(&top))();
    assert!(!report.warnings.is_empty(), "{:?}", report.findings);
    let error_findings = report
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();

    let outcome = app.validate_job(&top, None, (0, 0)).run();

    assert!(outcome.failing.contains(&"erc"), "{outcome:?}");
    assert_eq!(
        outcome.errors,
        error_findings + report.warnings.len(),
        "{outcome:?}"
    );
    let name = child.display().to_string();
    assert!(
        outcome.lines[..report.warnings.len()]
            .iter()
            .any(|line| line.starts_with("ERC: sheet ") && line.contains(&name)),
        "{outcome:?}"
    );
}
