//! #4068: `set_object_text` judges a rename on the whole project. A power
//! port renamed on sheet A can join or split a net through sheet B, which the
//! check of sheet A alone does not see; a project that cannot be read whole
//! is said, not taken for one where nothing is joined.

use std::path::Path;

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_net::join_cases::label_port_join::{PWR1, SHEET_A, SHEET_B, one_sheet, port_sheet};
use signex_types::format::SnxSchematic;
use signex_types::schematic::SchematicSheet;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

/// Sheet A with R1.2 on its only port, named `port`; R2.2 and R3.2 unnamed.
fn sheet_a(port: &str) -> SchematicSheet {
    let mut sheet = one_sheet();
    sheet.labels.clear();
    let found = sheet.symbols.iter_mut().find(|s| s.uuid == PWR1);
    found.expect("the fixture port").value = port.into();
    sheet
}

fn write(path: &Path, sheet: SchematicSheet) {
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(path, text).expect("write sheet");
}

/// The project of pages A and B (R4.2 on B's GND port), sheet A open and
/// the edit target, sheet B closed.
fn project_app(dir: &tempfile::TempDir, a: SchematicSheet) -> Signex {
    let _ = crate::diagnostics::init_logging();
    write(&dir.path().join(SHEET_A), a);
    write(&dir.path().join(SHEET_B), port_sheet());
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[SHEET_A, SHEET_B]);
    app.open_or_focus_sheet_path(dir.path().join(SHEET_A));
    app.refresh_panel_ctx();
    app
}

fn doc(app: &Signex) -> &SchematicSheet {
    let engine = app.document_state.active_engine().expect("engine");
    engine.document()
}

fn snapshot(app: &Signex) -> Value {
    serde_json::to_value(doc(app)).expect("the sheet serializes")
}

fn port_value(app: &Signex) -> String {
    let port = doc(app).symbols.iter().find(|s| s.uuid == PWR1);
    port.expect("the port").value.clone()
}

fn rename(app: &mut Signex, value: &str, allow_merge: bool) -> CommandOutcome {
    let mut operands = vec![
        format!("id={PWR1}"),
        "field=value".to_string(),
        format!("value={value}"),
    ];
    if allow_merge {
        operands.push("allow_merge=true".into());
    }
    let command = AppCommandId::new("set_object_text").expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands");
    app.run_operands_settled(&command, &args).0
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn undo(app: &mut Signex) {
    let _ = app.update(crate::app::Message::Edit(crate::app::EditMsg::Undo));
}

/// Sheet A's VCC port renamed GND joins R1.2 to B's GND net: refused without
/// `allow_merge`, naming both nets and both sheets, with nothing changed;
/// with it, one undo step whose answer names the same.
#[test]
fn a_port_rename_that_joins_a_net_of_another_sheet_needs_allow_merge() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(&dir, sheet_a("VCC"));
    let before = snapshot(&app);
    let reason = refusal(rename(&mut app, "GND", false));
    assert!(
        reason.contains("join the nets {GND} and {VCC} of the project")
            && reason.contains("a.snxsch, b.snxsch")
            && reason.contains("allow_merge=true"),
        "{reason}"
    );
    assert_eq!(snapshot(&app), before, "the refused rename changed nothing");

    let answer = answered(rename(&mut app, "GND", true));
    assert_eq!(port_value(&app), "GND");
    assert_eq!(
        answer["regrouped"],
        json!({"joined": [[["GND"], ["VCC"]]], "split": [], "sheets": ["a.snxsch", "b.snxsch"]}),
        "{answer}"
    );
    undo(&mut app);
    assert_eq!(snapshot(&app), before, "one undo step");
}

/// Sheet A's GND port renamed AGND takes R1.2 off the GND net it shares with
/// B's port: a split the sheet alone does not show.
#[test]
fn a_port_rename_that_splits_a_rail_through_another_sheet_needs_allow_merge() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(&dir, sheet_a("GND"));
    let before = snapshot(&app);
    let reason = refusal(rename(&mut app, "AGND", false));
    assert!(
        reason.contains("split the net {GND} into {AGND} and {GND} of the project")
            && reason.contains("a.snxsch, b.snxsch"),
        "{reason}"
    );
    assert_eq!(snapshot(&app), before, "the refused rename changed nothing");

    let answer = answered(rename(&mut app, "AGND", true));
    assert_eq!(port_value(&app), "AGND");
    assert_eq!(
        answer["regrouped"]["split"],
        json!([{"net": ["GND"], "into": [["AGND"], ["GND"]]}]),
        "{answer}"
    );
    assert_eq!(
        answer["regrouped"]["sheets"],
        json!(["a.snxsch", "b.snxsch"])
    );
    undo(&mut app);
    assert_eq!(snapshot(&app), before, "one undo step");
}

/// A name no net of the project has runs without `allow_merge`, and the
/// answer has no `regrouped`.
#[test]
fn a_port_rename_to_a_name_the_project_does_not_use_runs_without_allow_merge() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(&dir, sheet_a("VCC"));
    let answer = answered(rename(&mut app, "V3", false));
    assert_eq!(port_value(&app), "V3");
    assert!(answer.get("regrouped").is_none(), "{answer}");
}

/// With sheet B missing, what the rename does to the nets is unknown: it is
/// refused with the reason, not run as if nothing were joined; `allow_merge`
/// renames anyway.
#[test]
fn a_project_that_cannot_be_read_whole_is_said_unless_allow_merge() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(&dir, sheet_a("GND"));
    std::fs::remove_file(dir.path().join(SHEET_B)).expect("remove sheet B");
    let before = snapshot(&app);
    let reason = refusal(rename(&mut app, "AGND", false));
    assert!(
        reason.contains("cannot be read completely")
            && reason.contains("b.snxsch is missing")
            && reason.contains("rename it anyway"),
        "{reason}"
    );
    assert_eq!(snapshot(&app), before, "the refused rename changed nothing");

    answered(rename(&mut app, "AGND", true));
    assert_eq!(port_value(&app), "AGND");
}
