//! #2692: Command Log rows copied as one script replay on a fresh copy of
//! the project and make the same edits. The script is fed back the way
//! `signex-cli run <project> < script.jsonl` runs it: each line as a command
//! of a headless run, a relative path read against the copy's folder.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_commands::agent::operand_text;

use super::{app_in, call};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;
use crate::panels::command_log::{CommandLogMsg, CopyTarget, LeftOut};

/// A project folder of its own under the temp dir, so it is absolute on
/// every host. Nothing is written there: the sheets live in memory.
fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(name)
}

/// Place a junction at `at` on `file` through `apply_edits`, as an agent
/// does: checked against the revision the sheet is at now.
fn junction_at(app: &mut Signex, file: &Path, at: [f64; 2]) -> Value {
    let started = app.document_state.engines[file].revision();
    call(
        app,
        "apply_edits",
        json!({
            "document": file.display().to_string(),
            "expect_revision": started,
            "edits": [{"id": "place_junction", "args": {"at": at}}],
        }),
    )
}

/// What the edits change on `file`, whatever ids they minted: its junctions
/// by place (to the micrometre, sorted) and what else it holds. Not its
/// revision: revisions come from one counter per process, so two engines
/// never share one.
fn shape(app: &Signex, file: &Path) -> (Vec<(i64, i64)>, [usize; 4]) {
    let sheet = app.document_state.engines[file].document();
    let micrometres = |mm: f64| (mm * 1000.0).round() as i64;
    let mut junctions: Vec<(i64, i64)> = sheet
        .junctions
        .iter()
        .map(|j| (micrometres(j.position.x), micrometres(j.position.y)))
        .collect();
    junctions.sort_unstable();
    let counts = [
        sheet.symbols.len(),
        sheet.wires.len(),
        sheet.labels.len(),
        sheet.no_connects.len(),
    ];
    (junctions, counts)
}

/// Run each line of `script` on `app` as a headless `signex-cli run` does: a
/// relative `document` or `path` is read against the folder of the project
/// it runs on (`signex-cli/src/policy.rs`, `is_path_operand`), and the
/// arguments are taken as the CLI takes them. Every line must run.
fn run_script(app: &mut Signex, script: &str, project_folder: &Path) {
    for text in script.lines() {
        let request: Value = serde_json::from_str(text).expect("a JSON line");
        let id = request["id"].as_str().expect("an id");
        let command = AppCommandId::new(id).expect("a catalog id");
        let operands: Vec<String> = request["args"]
            .as_object()
            .expect("args")
            .iter()
            .map(|(name, value)| {
                let mut value = value.clone();
                if matches!(name.as_str(), "document" | "path")
                    && let Some(given) = value.as_str()
                    && Path::new(given).is_relative()
                {
                    value = json!(project_folder.join(given).display().to_string());
                }
                let given = operand_text(name, &value).expect("an operand the CLI takes");
                format!("{name}={given}")
            })
            .collect();
        let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        let (outcome, _task) = app.run_headless_command_in_test(&command, args);
        assert!(
            matches!(outcome, CommandOutcome::Ran | CommandOutcome::Answered(_)),
            "`{text}` did not run: {outcome:?}"
        );
    }
}

/// #4132: the row of an `apply_edits` call lists the step id of each edit
/// in its result line, beside the count.
#[test]
fn the_log_line_lists_the_step_ids() {
    let project = folder("snx-4132-log");
    let sheet = project.join("a.snxsch");
    let mut app = app_in(&project);
    let before = app.ui_state.command_log.log.rows().count();
    let reply = junction_at(&mut app, &sheet, [20.32, 20.32]);
    assert_eq!(reply["status"], "answered", "{reply}");
    let step = reply["data"]["edit_steps"][0]["step_id"]
        .as_str()
        .expect("a step id")
        .to_string();
    let row = (app.ui_state.command_log.log.rows())
        .nth(before)
        .expect("the call's row");
    let line = row.result_line.as_deref().unwrap_or_default();
    assert!(line.contains("edits=1"), "{line}");
    assert!(line.contains(&format!("steps={step}")), "{line}");
}

/// Done when (#2692): replaying the copied script on a fresh copy of the
/// document reproduces the same edits.
#[test]
fn a_copied_script_replayed_on_a_fresh_copy_makes_the_same_edits() {
    let original = folder("snx-2692-original");
    let sheet = original.join("a.snxsch");
    let mut app = app_in(&original);
    let copy_folder = folder("snx-2692-copy");
    let copy_sheet = copy_folder.join("a.snxsch");
    let mut copy = app_in(&copy_folder);

    // Both sheets take the same edit first, each at its own revision, so
    // they start equal and the original's revisions are not the copy's.
    for (target, file) in [(&mut app, &sheet), (&mut copy, &copy_sheet)] {
        let before = junction_at(target, file, [10.16, 10.16]);
        assert_eq!(before["status"], "answered", "{before}");
    }
    assert_eq!(shape(&copy, &copy_sheet), shape(&app, &sheet));
    let before = app.ui_state.command_log.log.rows().count();

    let first = junction_at(&mut app, &sheet, [20.32, 20.32]);
    assert_eq!(first["status"], "answered", "{first}");
    let read = call(
        &mut app,
        "read_document",
        json!({"document": sheet.display().to_string()}),
    );
    assert_eq!(read["status"], "answered", "{read}");
    // An id the catalog does not have is refused: a failed row, which the
    // script leaves out.
    let refused = call(&mut app, "no_such_command", json!({"at": [1, 1]}));
    assert_eq!(refused["status"], "refused", "{refused}");
    let second = junction_at(&mut app, &sheet, [40.64, 20.32]);
    assert_eq!(second["status"], "answered", "{second}");

    let seqs: Vec<u64> = app
        .ui_state
        .command_log
        .log
        .rows()
        .skip(before)
        .map(|row| row.seq)
        .collect();
    assert_eq!(seqs.len(), 4, "one row per request");

    // The result that matters is printed under the edit's command.
    let edit = app
        .ui_state
        .command_log
        .log
        .row(seqs[0])
        .expect("the first edit");
    assert!(
        edit.result_line
            .as_deref()
            .is_some_and(|line| line.contains("edits=1")),
        "{:?}",
        edit.result_line
    );

    // Picked newest first with Ctrl+click; the script is still in log order.
    let _ = app.handle_command_log_message(CommandLogMsg::RowSelected(seqs[3]));
    for seq in seqs.iter().rev().skip(1) {
        let _ = app.handle_command_log_message(CommandLogMsg::RowToggled(*seq));
    }
    let script = app.ui_state.command_log.script(app.commands.catalog());
    let shown = &app.document_view.panel_ctx.command_log.picked_script;
    assert_eq!(*shown, script, "the panel shows what is copied");
    assert_eq!(script.commands, 3, "{}", script.text);
    assert_eq!(script.left_out, [(seqs[2], LeftOut::Failed)]);
    let ids: Vec<String> = script
        .text
        .lines()
        .map(|text| {
            let request: Value = serde_json::from_str(text).expect("a JSON line");
            request["id"].as_str().unwrap_or_default().to_string()
        })
        .collect();
    assert_eq!(
        ids,
        [
            "open_document",
            "place_junction",
            "read_document",
            "place_junction"
        ]
    );
    // The document is named from the project folder, not this machine's
    // path, and no line carries a revision of this session.
    assert!(
        script.text.contains("\"document\":\"a.snxsch\""),
        "{}",
        script.text
    );
    assert!(!script.text.contains("revision"), "{}", script.text);

    // Copy as script puts it on the clipboard and says so on its button.
    let _ = app.handle_command_log_message(CommandLogMsg::CopyScriptRequested);
    assert!(matches!(
        app.ui_state.command_log.copied,
        Some((CopyTarget::Script, _))
    ));

    assert_ne!(
        shape(&copy, &copy_sheet),
        shape(&app, &sheet),
        "the copy starts without the scripted edits"
    );

    run_script(&mut copy, &script.text, &copy_folder);

    assert_eq!(
        shape(&copy, &copy_sheet),
        shape(&app, &sheet),
        "the script made the same edits on the copy"
    );
}
