//! `run_erc document=<sheet>` (#4008): Run ERC from the named sheet, so the
//! ERC panel and the canvas markers catch up with what `check_erc` answers
//! after a command client fixed its findings.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use signex_erc::{RuleId, RuleKind, Severity, Violation};
use signex_i18n::RenderTranslatable;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{Point, SchematicSheet};

use super::project_name_tests::{project_app, project_app_listing};
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::menu::export::settle;
use crate::keymap::AppCommandId;

/// Where the stale finding sits: no real finding of the fixture is there.
const STALE_AT: (f64, f64) = (123.0, 77.0);

fn command(id: &str) -> AppCommandId {
    AppCommandId::new(id).expect("a catalog id")
}

/// `run_erc` with `operands`, its run driven to the end.
fn run_erc(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let args = CommandArgs::parse_operands(&command("run_erc"), operands).expect("operands parse");
    let (outcome, task) = app.run_operands(&command("run_erc"), &args);
    settle(app, task);
    outcome
}

/// The number of findings `check_erc` of `sheet` answers on each sheet.
fn check_erc_counts(app: &mut Signex, sheet: &Path) -> BTreeMap<String, usize> {
    let id = command("check_erc");
    let document = format!("document={}", sheet.display());
    let args = CommandArgs::parse_operands(&id, &[&document]).expect("operands parse");
    let outcome = match app.run_query(&id, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    };
    let CommandOutcome::Answered(report) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    let mut counts = BTreeMap::new();
    for finding in report["findings"].as_array().expect("findings") {
        let sheet = finding["sheet"].as_str().expect("a sheet").to_string();
        *counts.entry(sheet).or_insert(0) += 1;
    }
    counts
}

/// The number of findings the ERC panel holds on each sheet.
fn panel_counts(app: &Signex) -> BTreeMap<String, usize> {
    (app.document_state.erc.violations_by_path.iter())
        .filter(|(_, list)| !list.is_empty())
        .map(|(path, list)| (path.display().to_string(), list.len()))
        .collect()
}

fn stale_marker_shown(app: &Signex) -> bool {
    let markers = &app.interaction_state.active_canvas().erc_markers;
    markers.iter().any(|m| (m.x, m.y) == STALE_AT)
}

/// #4008: the last Run ERC left a cross on the sheet in view that a fix has
/// since cleared, so `check_erc` no longer finds it. `run_erc document=..`
/// runs ERC on that sheet's project: the stale cross goes, and the ERC panel
/// then holds what `check_erc` answers, sheet by sheet. On the base code
/// `run_erc` declares no operand, so `document` does not even parse.
#[test]
fn run_erc_from_a_named_sheet_repaints_what_check_erc_finds() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = dir.path().join("top.snxsch");
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(top.as_path())
    );
    let stale = Violation::new(
        RuleId::builtin(RuleKind::UnusedPin),
        RuleKind::UnusedPin,
        Severity::Warning,
        "fixed since the last run",
        Point::new(STALE_AT.0, STALE_AT.1),
    );
    let erc = &mut app.document_state.erc;
    erc.violations_by_path.insert(top.clone(), vec![stale]);
    app.refresh_active_erc_from_cache(Some(&top));
    assert!(stale_marker_shown(&app), "the last run's cross is drawn");

    let named = format!("document={}", top.display());
    let outcome = run_erc(&mut app, &[&named]);

    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(!app.document_state.erc.running, "the run landed");
    assert!(!stale_marker_shown(&app), "the stale cross is gone");
    let checked = check_erc_counts(&mut app, &top);
    assert!(!checked.is_empty(), "the fixture has findings");
    assert_eq!(panel_counts(&app), checked, "the panel and check_erc agree");
}

/// #4008: with another sheet in view, `run_erc document=<top>` runs ERC on
/// top's project, so it reaches the project's closed child sheet, and the
/// sheet in view stays in view. Without `document` it runs from the sheet in
/// view, a loose one that reaches no child. A document that is not open or
/// referenced is refused.
#[test]
fn run_erc_runs_the_named_sheets_project_while_another_sheet_is_in_view() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = dir.path().join("top.snxsch");
    let child: PathBuf = dir.path().join("child.snxsch");
    let elsewhere = tempfile::tempdir().unwrap();
    let loose = elsewhere.path().join("loose.snxsch");
    let text = SnxSchematic::new(SchematicSheet::default())
        .write_string()
        .expect("encode");
    std::fs::write(&loose, text).expect("write the loose sheet");
    assert!(app.open_or_focus_sheet_path(loose.clone()), "loose in view");

    let named = format!("document={}", top.display());
    let outcome = run_erc(&mut app, &[&named]);

    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    let cache = &app.document_state.erc.violations_by_path;
    assert!(
        cache.get(&child).is_some_and(|list| !list.is_empty()),
        "the closed child was checked as part of top's project: {:?}",
        cache.keys().collect::<Vec<_>>()
    );
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(loose.as_path()),
        "the sheet in view did not change"
    );

    let outcome = run_erc(&mut app, &[]);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(
        !app.document_state
            .erc
            .violations_by_path
            .contains_key(&child),
        "from the loose sheet in view, the child is not reached"
    );

    let unknown = format!("document={}", dir.path().join("nope.snxsch").display());
    match run_erc(&mut app, &[&unknown]) {
        CommandOutcome::Disabled { reason } => {
            let reason = reason.render_en_us();
            assert!(
                reason.contains("not an open or referenced document"),
                "{reason}"
            );
        }
        other => panic!("not refused: {other:?}"),
    }
    assert!(!app.document_state.erc.running, "a refusal starts no run");
}

/// #4008: `run_erc document=..` leaves an open ERC dialog open, where F8
/// from the window closes it (DECISIONS, 2026-12-21).
#[test]
fn run_erc_with_a_named_sheet_keeps_the_erc_dialog_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = dir.path().join("top.snxsch");
    app.ui_state.erc_dialog_open = true;

    let named = format!("document={}", top.display());
    let outcome = run_erc(&mut app, &[&named]);

    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(!app.document_state.erc.running, "the run landed");
    assert!(app.ui_state.erc_dialog_open, "the ERC dialog stays open");
}

/// #4008: a closed sheet of an open project is accepted: the run starts
/// from it, its findings are filed for when it opens, and it stays closed
/// with the sheet in view unchanged (DECISIONS, 2026-12-21). The project
/// file lists the child, so the child is a referenced document.
#[test]
fn run_erc_runs_a_closed_sheet_of_an_open_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app_listing(&dir, &["top.snxsch", "child.snxsch"]);
    let top = dir.path().join("top.snxsch");
    let child = dir.path().join("child.snxsch");
    assert!(!app.document_state.engines.contains_key(&child), "closed");

    let named = format!("document={}", child.display());
    let outcome = run_erc(&mut app, &[&named]);

    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(!app.document_state.erc.running, "the run landed");
    let cache = &app.document_state.erc.violations_by_path;
    assert!(
        cache.get(&child).is_some_and(|list| !list.is_empty()),
        "the closed sheet's findings are filed: {:?}",
        cache.keys().collect::<Vec<_>>()
    );
    assert!(
        !app.document_state.engines.contains_key(&child),
        "still closed"
    );
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(top.as_path()),
        "the sheet in view did not change"
    );
}

/// #4008: a closed child reached only through a sheet symbol and not listed
/// in the project file is no open or referenced document: refused as
/// `check_erc` refuses it, and no run starts (DECISIONS, 2026-12-22).
#[test]
fn run_erc_refuses_a_closed_child_the_project_file_does_not_list() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let child = dir.path().join("child.snxsch");
    assert!(!app.document_state.engines.contains_key(&child), "closed");

    let named = format!("document={}", child.display());
    let reason = match run_erc(&mut app, &[&named]) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    };

    let wanted = format!("not an open or referenced document: {}", child.display());
    assert_eq!(reason, wanted);
    assert!(!app.document_state.erc.running, "a refusal starts no run");
    let cache = &app.document_state.erc.violations_by_path;
    assert!(
        !cache.contains_key(&child),
        "{:?}",
        cache.keys().collect::<Vec<_>>()
    );
    assert!(
        !app.document_state.engines.contains_key(&child),
        "still closed"
    );
}
