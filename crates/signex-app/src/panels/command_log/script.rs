//! Copy as script (#2692): picked rows as one JSON Lines script for
//! `signex-cli run <project> < script.jsonl` (`docs/CLI.md`, "JSON Lines"),
//! oldest first, that makes the same edits on a fresh copy of the project.
//! Rules: `docs/COMMAND_LOG.md`, "Copy as script".

use std::path::Path;

use serde_json::{Map, Value, json};
use signex_commands::DocumentTarget;

use super::model::{LogRow, LogSource};
use crate::command::catalog::InstalledCatalog;

/// Why a picked row is not in the script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOut {
    /// It failed: it changed nothing to repeat.
    Failed,
    /// An undo (or an agent's revert) took it back.
    Undone,
    /// An undo, redo or revert: the script keeps only the rows still in
    /// effect, so what it took back is left out already (and what a redo
    /// did again is back in).
    UndoStep,
    /// A GUI command with no operands of its own: it acted on what the
    /// window showed (its selection, its tool), which a script cannot name.
    /// Or a command that only works in a window, which the CLI refuses.
    Window,
    /// An extension's command, which the CLI does not run.
    Extension,
}

/// The script of some rows, and the rows it leaves out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Script {
    /// The JSON lines, each ending in a newline.
    pub text: String,
    /// How many picked rows it repeats.
    pub commands: usize,
    /// The rows left out, by number, oldest first.
    pub left_out: Vec<(u64, LeftOut)>,
}

/// One line of the script, and the document it acts on when that is known
/// as a path (from the project folder, or absolute outside it).
struct Request {
    line: Value,
    acts_on: Option<String>,
}

/// The script of `rows`, taken oldest first whatever order they come in; what
/// each command is, the installed `catalog` says. A fresh run has nothing
/// open, so an `open_document` line comes before the first line of each
/// document, and again whenever the document changes, which also brings it to
/// the front for a command that names none.
pub fn script_of(catalog: &InstalledCatalog, rows: &[&LogRow]) -> Script {
    let mut rows = rows.to_vec();
    rows.sort_by_key(|row| row.seq);
    let mut script = Script::default();
    let mut open: Option<String> = None;
    for row in rows {
        if let Some(why) = left_out(catalog, row) {
            script.left_out.push((row.seq, why));
            continue;
        }
        for request in requests_of(catalog, row) {
            if let Some(path) = request.acts_on
                && open.as_ref() != Some(&path)
            {
                push_line(
                    &mut script.text,
                    &json!({"id": "open_document", "args": {"path": path}}),
                );
                open = Some(path);
            }
            push_line(&mut script.text, &request.line);
        }
        script.commands += 1;
    }
    script
}

fn push_line(text: &mut String, line: &Value) {
    text.push_str(&line.to_string());
    text.push('\n');
}

/// Why `row` stays out of a script; `None` when it goes in.
fn left_out(catalog: &InstalledCatalog, row: &LogRow) -> Option<LeftOut> {
    if row.outcome.is_failed() {
        Some(LeftOut::Failed)
    } else if row.undone_at.is_some() {
        Some(LeftOut::Undone)
    } else if matches!(
        row.command.as_str(),
        "undo" | "redo" | "revert" | "restore_revisions"
    ) {
        Some(LeftOut::UndoStep)
    } else if matches!(row.source, LogSource::Extension { .. }) {
        Some(LeftOut::Extension)
    } else if needs_a_window(catalog, &row.command)
        || (matches!(row.source, LogSource::Gui { .. }) && !row.has_given_operands())
    {
        Some(LeftOut::Window)
    } else {
        None
    }
}

fn needs_a_window(catalog: &InstalledCatalog, id: &str) -> bool {
    (catalog.row(id)).is_some_and(|meta| meta.window_only_refusal().is_some())
}

/// The lines that repeat `row`. A path in the project folder is written from
/// it, which `signex-cli` reads against the project it runs on. An
/// `apply_edits` call becomes one line per edit: its `expect_revision` names
/// a revision of this session, which a fresh copy never has.
fn requests_of(catalog: &InstalledCatalog, row: &LogRow) -> Vec<Request> {
    let folder = row.project.as_deref().and_then(Path::parent);
    let document = row
        .document
        .as_deref()
        .map(|document| path_text(document, folder));
    let mut args = row.given_operands();
    relative_paths(&mut args, folder);
    if args.contains_key("document")
        && let Some(document) = &document
    {
        args.insert("document".to_string(), Value::String(document.clone()));
    }
    if row.command == "apply_edits"
        && let Some(edits) = edit_list(&args)
    {
        return edits
            .iter()
            .map(|edit| edit_request(catalog, edit, document.as_deref(), folder))
            .collect();
    }
    vec![Request {
        line: json!({ "id": row.command, "args": args }),
        acts_on: document,
    }]
}

/// The edits of an `apply_edits` call, given as a JSON list or as its text;
/// `None` when they are neither.
fn edit_list(args: &Map<String, Value>) -> Option<Vec<Value>> {
    match args.get("edits")? {
        Value::Array(items) => Some(items.clone()),
        Value::String(text) => match serde_json::from_str(text) {
            Ok(Value::Array(items)) => Some(items),
            _ => None,
        },
        _ => None,
    }
}

/// One edit of an `apply_edits` call as a command of its own, on the sheet
/// it names or else the call's, which is filled in where the command takes
/// a `document`, as the call fills it.
fn edit_request(
    catalog: &InstalledCatalog,
    edit: &Value,
    call_document: Option<&str>,
    folder: Option<&Path>,
) -> Request {
    let id = edit.get("id").and_then(Value::as_str).unwrap_or_default();
    let mut args = edit
        .get("args")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    relative_paths(&mut args, folder);
    let named = args
        .get("document")
        .and_then(Value::as_str)
        .map(str::to_string);
    let acts_on = match named {
        // A document id names a document of this session only: no path to open.
        Some(text) => {
            let is_id = matches!(DocumentTarget::parse(&text), Ok(DocumentTarget::Id(_)));
            (!is_id).then_some(text)
        }
        None => {
            if takes_document(catalog, id)
                && let Some(document) = call_document
            {
                args.insert("document".to_string(), Value::String(document.to_string()));
            }
            call_document.map(str::to_string)
        }
    };
    Request {
        line: json!({ "id": id, "args": args }),
        acts_on,
    }
}

fn takes_document(catalog: &InstalledCatalog, id: &str) -> bool {
    (catalog.row(id)).is_some_and(|meta| meta.operands.iter().any(|op| op.name == "document"))
}

/// Each `document` and `path` operand that lies in `folder`, written from it
/// instead. The folder test alone decides: `Path::is_absolute` would refuse a
/// rooted path without a drive letter on Windows.
fn relative_paths(args: &mut Map<String, Value>, folder: Option<&Path>) {
    for name in ["document", "path"] {
        if let Some(Value::String(text)) = args.get_mut(name) {
            let relative = path_text(Path::new(text.as_str()), folder);
            *text = relative;
        }
    }
}

/// `path` from `folder`, `/` apart, when it lies inside it; else as it is.
fn path_text(path: &Path, folder: Option<&Path>) -> String {
    folder
        .and_then(|folder| path.strip_prefix(folder).ok())
        .and_then(slash_path)
        .unwrap_or_else(|| path.display().to_string())
}

/// `path` with `/` between its parts; `None` when it is empty or climbs.
fn slash_path(path: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            std::path::Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::command::catalog::{
        CommandFlags, CommandMetadata, Operand, OperandKind, built_in_rows,
    };
    use crate::panels::command_log::model::{CommandLog, LogOutcome, RECORDED_TARGETS};

    /// Rows only a test's catalog holds.
    static SHOWS: CommandMetadata = CommandMetadata {
        id: "show_from_outside",
        flags: CommandFlags::GUI_ONLY,
        ..CommandMetadata::DEFAULT
    };
    static EDITS: CommandMetadata = CommandMetadata {
        id: "edit_from_outside",
        flags: CommandFlags::MUTATES,
        operands: &[Operand {
            name: "document",
            kind: OperandKind::Text,
            required: false,
        }],
        ..CommandMetadata::DEFAULT
    };

    fn installed() -> InstalledCatalog {
        InstalledCatalog::new([&SHOWS, &EDITS]).expect("each id once")
    }

    /// The script by the built-in rows.
    fn script_of(rows: &[&LogRow]) -> Script {
        super::script_of(built_in_rows(), rows)
    }

    fn row(seq: u64, command: &str, source: LogSource, args: Value) -> LogRow {
        LogRow {
            seq,
            at: chrono::Local::now(),
            source,
            command: command.to_string(),
            label: command.to_string(),
            operands: args.as_object().cloned().unwrap_or_default(),
            outcome: LogOutcome::Ok(None),
            took: Duration::ZERO,
            document: Some(PathBuf::from("/work/P/sheets/a.snxsch")),
            project: Some(PathBuf::from("/work/P/P.snxprj")),
            undoable: true,
            view_only: false,
            undone_at: None,
            result_line: None,
        }
    }

    fn agent() -> LogSource {
        LogSource::of_agent(Some("bot".to_string()), None)
    }

    fn lines(script: &Script) -> Vec<Value> {
        script
            .text
            .lines()
            .map(|line| serde_json::from_str(line).expect("a JSON line"))
            .collect()
    }

    /// The lines less the `open_document` lines the script adds.
    fn commands(script: &Script) -> Vec<Value> {
        lines(script)
            .into_iter()
            .filter(|line| line["id"] != "open_document")
            .collect()
    }

    fn open(path: &str) -> Value {
        json!({"id": "open_document", "args": {"path": path}})
    }

    /// #2692: the picked rows are one script in log order, one request line
    /// each, whatever order they were picked in, after the line that opens
    /// their document.
    #[test]
    fn picked_rows_are_one_script_oldest_first() {
        let first = row(
            3,
            "color_net",
            agent(),
            json!({"at": [5, 0], "color": "#336699"}),
        );
        let second = row(7, "place_junction", agent(), json!({"at": [5.08, 0]}));
        let script = script_of(&[&second, &first]);
        assert_eq!(script.commands, 2);
        assert!(script.left_out.is_empty());
        assert!(script.text.ends_with('\n'));
        assert_eq!(
            lines(&script),
            [
                open("sheets/a.snxsch"),
                json!({"id": "color_net", "args": {"at": [5, 0], "color": "#336699"}}),
                json!({"id": "place_junction", "args": {"at": [5.08, 0]}}),
            ]
        );
    }

    /// The document is named from the project folder, so the script runs on
    /// a copy of the project elsewhere; one outside the folder stays as given.
    #[test]
    fn a_document_is_named_from_its_project_folder() {
        let inside = row(
            1,
            "color_net",
            agent(),
            json!({"document": "/work/P/sheets/a.snxsch", "at": [5, 0], "color": "#336699"}),
        );
        let script = script_of(&[&inside]);
        assert_eq!(commands(&script)[0]["args"]["document"], "sheets/a.snxsch");

        let mut outside = inside.clone();
        outside.document = Some(PathBuf::from("/elsewhere/b.snxsch"));
        outside
            .operands
            .insert("document".into(), json!("/elsewhere/b.snxsch"));
        let script = script_of(&[&outside]);
        assert_eq!(
            commands(&script)[0]["args"]["document"],
            "/elsewhere/b.snxsch"
        );
        assert_eq!(lines(&script)[0], open("/elsewhere/b.snxsch"));

        let without = row(2, "place_junction", agent(), json!({"at": [1, 2]}));
        let script = script_of(&[&without]);
        assert!(commands(&script)[0]["args"].get("document").is_none());
    }

    /// Done when #4 (#2692): an `apply_edits` call is repeated as its edits,
    /// one line each, never with the revisions it was checked against, which
    /// a fresh copy never has. Each edit names its sheet from the project
    /// folder: its own `document`, or the call's where the command takes one.
    #[test]
    fn an_apply_edits_call_is_one_line_per_edit_without_its_revisions() {
        let edits = json!([
            {"id": "place_junction", "args": {"at": [1, 2]}},
            {"id": "place_no_connect", "args": {"at": [3, 4], "document": "/work/P/sheets/b.snxsch"}},
        ]);
        let expected = [
            open("sheets/a.snxsch"),
            json!({"id": "place_junction", "args": {"at": [1, 2], "document": "sheets/a.snxsch"}}),
            open("sheets/b.snxsch"),
            json!({"id": "place_no_connect", "args": {"at": [3, 4], "document": "sheets/b.snxsch"}}),
        ];
        // As an agent sends the list, and as its text (a CLI or GUI row).
        for given in [edits.clone(), json!(edits.to_string())] {
            let call = row(
                1,
                "apply_edits",
                agent(),
                json!({
                    "document": "/work/P/sheets/a.snxsch",
                    "expect_revision": 41,
                    "expect_revisions": {"/work/P/sheets/b.snxsch": 12},
                    "edits": given,
                    "summary": "two marks",
                }),
            );
            let script = script_of(&[&call]);
            assert_eq!(script.commands, 1);
            assert_eq!(lines(&script), expected);
            assert!(!script.text.contains("revision"), "{}", script.text);
        }
        // Whether a command takes a document, its installed row says.
        let edits = json!([{"id": EDITS.id, "args": {}}]);
        let call = row(1, "apply_edits", agent(), json!({ "edits": edits }));
        let script = super::script_of(&installed(), &[&call]);
        assert_eq!(
            commands(&script)[0]["args"],
            json!({"document": "sheets/a.snxsch"})
        );
    }

    /// A failed, undone, undo-step, window-only or extension row changes
    /// nothing a script could repeat: each is left out with its reason.
    #[test]
    fn rows_a_script_cannot_repeat_are_left_out_with_why() {
        let failed = LogRow {
            outcome: LogOutcome::Failed("refused".into()),
            ..row(1, "undo", agent(), json!({"document": "a.snxsch"}))
        };
        let undone = LogRow {
            undone_at: Some(chrono::Local::now()),
            ..row(2, "place_junction", agent(), json!({"at": [1, 2]}))
        };
        let window = row(
            3,
            "delete_selection",
            LogSource::Gui { window: None },
            json!({ RECORDED_TARGETS: ["Symbol 1"] }),
        );
        let extension = row(
            4,
            "ext.sample.say_hello",
            LogSource::of_extension_command("ext.sample.say_hello").expect("an extension id"),
            json!({}),
        );
        let kept = row(5, "place_junction", agent(), json!({"at": [3, 4]}));
        let revert = row(6, "revert", agent(), json!({"group": "g1"}));
        let script = script_of(&[&failed, &undone, &window, &extension, &kept, &revert]);
        assert_eq!(script.commands, 1);
        assert_eq!(
            script.left_out,
            [
                (1, LeftOut::Failed),
                (2, LeftOut::Undone),
                (3, LeftOut::Window),
                (4, LeftOut::Extension),
                (6, LeftOut::UndoStep),
            ]
        );
        assert_eq!(commands(&script)[0]["args"], json!({"at": [3, 4]}));
    }

    /// A headless run refuses a command that only works in a window and stops
    /// there, so an agent's row of one stays out and the edit after it goes in.
    #[test]
    fn a_command_that_only_works_in_a_window_is_left_out() {
        let dock = json!({"panel": "messages", "state": "open"});
        let shown = row(1, "set_dock_panel", agent(), dock);
        let edit = row(2, "place_junction", agent(), json!({"at": [1, 2]}));
        let script = script_of(&[&shown, &edit]);
        assert_eq!(script.left_out, [(1, LeftOut::Window)]);
        assert_eq!(
            commands(&script),
            [json!({"id": "place_junction", "args": {"at": [1, 2]}})]
        );
        // So does an installed row that is no built-in one.
        let outside = row(3, SHOWS.id, agent(), json!({}));
        let script = super::script_of(&installed(), &[&outside]);
        assert_eq!(script.left_out, [(3, LeftOut::Window)]);
    }

    /// An edit picked with the undo that took it back: both are left out, so
    /// the script does not undo another edit on the copy. After a redo the
    /// edit is in effect again and goes in, without the undo or the redo.
    #[test]
    fn an_edit_picked_with_its_undo_is_left_out_with_it() {
        let step = |command: &str, args: Value| row(0, command, agent(), args);
        let sheet = json!({"document": "sheets/a.snxsch"});
        let mut log = CommandLog::default();
        let kept = log.record(step("place_junction", json!({"at": [1.0, 2.0]})));
        let taken = log.record(step("place_no_connect", json!({"at": [3.0, 4.0]})));
        let undo = log.record(step("undo", sheet.clone()));
        let (kept, taken, undo) = (kept.unwrap(), taken.unwrap(), undo.unwrap());
        let picked: Vec<&LogRow> = log.rows().collect();
        let script = script_of(&picked);
        assert_eq!(script.commands, 1);
        assert_eq!(
            script.left_out,
            [(taken, LeftOut::Undone), (undo, LeftOut::UndoStep)]
        );
        assert_eq!(
            commands(&script),
            [json!({"id": "place_junction", "args": {"at": [1.0, 2.0]}})]
        );
        assert_eq!(log.row(kept).and_then(|r| r.undone_at), None);

        let redo = log.record(step("redo", sheet)).expect("logged");
        let picked: Vec<&LogRow> = log.rows().collect();
        let script = script_of(&picked);
        assert_eq!(script.commands, 2);
        assert_eq!(
            script.left_out,
            [(undo, LeftOut::UndoStep), (redo, LeftOut::UndoStep)]
        );
        let ids: Vec<Value> = commands(&script).iter().map(|l| l["id"].clone()).collect();
        assert_eq!(ids, ["place_junction", "place_no_connect"]);
    }

    /// The document is opened again whenever the script turns to another,
    /// so a command that names none acts on the right one.
    #[test]
    fn the_document_is_opened_again_when_the_script_turns_to_it() {
        let on = |seq: u64, sheet: &str| LogRow {
            document: Some(PathBuf::from(format!("/work/P/{sheet}"))),
            ..row(seq, "place_junction", agent(), json!({"at": [1, 1]}))
        };
        let (a1, b, a2) = (on(1, "a.snxsch"), on(2, "b.snxsch"), on(3, "a.snxsch"));
        let script = script_of(&[&a1, &b, &a2]);
        let opened: Vec<Value> = lines(&script)
            .into_iter()
            .filter(|line| line["id"] == "open_document")
            .map(|line| line["args"]["path"].clone())
            .collect();
        assert_eq!(opened, ["a.snxsch", "b.snxsch", "a.snxsch"]);
        assert_eq!(commands(&script).len(), 3);
    }

    /// A GUI row that ran with operands (a replayed operand row) goes in with
    /// them, and never with its recorded targets.
    #[test]
    fn a_gui_row_with_operands_goes_in_without_its_records() {
        let gui = row(
            1,
            "place_junction",
            LogSource::Gui { window: None },
            json!({"at": [1, 2], RECORDED_TARGETS: ["Symbol 1"]}),
        );
        let script = script_of(&[&gui]);
        assert_eq!(commands(&script)[0]["args"], json!({"at": [1, 2]}));
    }
}
