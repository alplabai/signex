//! #2692: Command Log rows copied as one script replay on a fresh copy of
//! the project and make the same edits. The script is fed back the way
//! `signex-cli run <project> < script.jsonl` sends it to a running Signex:
//! one request per line on the agent channel.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{app_in, call};
use crate::app::Signex;
use crate::panels::command_log::{CommandLogMsg, CopyTarget, LeftOut};

/// A project folder of its own under the temp dir, so it is absolute on
/// every host. Nothing is written there: the sheets live in memory.
fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(name)
}

/// Place a junction at `at` on `file` through `apply_edits`, as an agent
/// does.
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
/// by place (to the micrometre, sorted), its revision and what else it holds.
fn shape(app: &Signex, file: &Path) -> (Vec<(i64, i64)>, u64, [usize; 4]) {
    let engine = &app.document_state.engines[file];
    let sheet = engine.document();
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
    (junctions, engine.revision(), counts)
}

/// Run each line of `script` on `app` as `signex-cli` would: a relative
/// `document` is read against the folder of the project it runs on
/// (`signex-cli/src/policy.rs`, `is_path_operand`). Every line must run.
fn run_script(app: &mut Signex, script: &str, project_folder: &Path) {
    for text in script.lines() {
        let request: Value = serde_json::from_str(text).expect("a JSON line");
        let id = request["id"].as_str().expect("an id").to_string();
        let mut args = request["args"].clone();
        if let Some(document) = args.get("document").and_then(Value::as_str)
            && Path::new(document).is_relative()
        {
            let joined = project_folder.join(document).display().to_string();
            args["document"] = json!(joined);
        }
        let reply = call(app, &id, args);
        assert!(
            matches!(reply["status"].as_str(), Some("ran" | "answered")),
            "`{text}` did not run: {reply}"
        );
    }
}

/// Done when (#2692): replaying the copied script on a fresh copy of the
/// document reproduces the same edits.
#[test]
fn a_copied_script_replayed_on_a_fresh_copy_makes_the_same_edits() {
    let original = folder("snx-2692-original");
    let sheet = original.join("a.snxsch");
    let mut app = app_in(&original);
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
    let script = app.ui_state.command_log.script();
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
    assert_eq!(ids, ["apply_edits", "read_document", "apply_edits"]);
    // The document is named from the project folder, not this machine's path.
    assert!(
        script.text.contains("\"document\":\"a.snxsch\""),
        "{}",
        script.text
    );

    // Copy as script puts it on the clipboard and says so on its button.
    let _ = app.handle_command_log_message(CommandLogMsg::CopyScriptRequested);
    assert!(matches!(
        app.ui_state.command_log.copied,
        Some((CopyTarget::Script, _))
    ));

    // A fresh copy of the project, elsewhere, before any edit.
    let copy_folder = folder("snx-2692-copy");
    let copy_sheet = copy_folder.join("a.snxsch");
    let mut copy = app_in(&copy_folder);
    assert_ne!(
        shape(&copy, &copy_sheet),
        shape(&app, &sheet),
        "the copy starts without the edits"
    );

    run_script(&mut copy, &script.text, &copy_folder);

    assert_eq!(
        shape(&copy, &copy_sheet),
        shape(&app, &sheet),
        "the script made the same edits on the copy"
    );
}
