//! Copy as script (#2692): picked rows as one JSON Lines script for
//! `signex-cli run <project> < script.jsonl` (`docs/CLI.md`, "JSON Lines"),
//! one `{"id", "args"}` line per command, oldest first. Rules:
//! `docs/COMMAND_LOG.md`, "Copy as script".

use std::path::Path;

use serde_json::{Map, Value, json};

use super::model::{LogRow, LogSource};

/// Why a picked row is not in the script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOut {
    /// It failed: it changed nothing to repeat.
    Failed,
    /// An undo took it back.
    Undone,
    /// A GUI command with no operands of its own: it acted on what the
    /// window showed (its selection, its tool), which a script cannot name.
    Window,
    /// An extension's command, which the CLI does not run.
    Extension,
}

/// The script of some rows, and the rows it leaves out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Script {
    /// One JSON line per command, each ending in a newline.
    pub text: String,
    /// How many commands it holds.
    pub commands: usize,
    /// The rows left out, by number, oldest first.
    pub left_out: Vec<(u64, LeftOut)>,
}

/// The script of `rows`, taken oldest first whatever order they come in.
pub fn script_of(rows: &[&LogRow]) -> Script {
    let mut rows = rows.to_vec();
    rows.sort_by_key(|row| row.seq);
    let mut script = Script::default();
    for row in rows {
        match left_out(row) {
            Some(why) => script.left_out.push((row.seq, why)),
            None => {
                script.text.push_str(&line_of(row).to_string());
                script.text.push('\n');
                script.commands += 1;
            }
        }
    }
    script
}

/// Why `row` stays out of a script; `None` when it goes in.
fn left_out(row: &LogRow) -> Option<LeftOut> {
    if row.outcome.is_failed() {
        Some(LeftOut::Failed)
    } else if row.undone_at.is_some() {
        Some(LeftOut::Undone)
    } else if matches!(row.source, LogSource::Extension { .. }) {
        Some(LeftOut::Extension)
    } else if matches!(row.source, LogSource::Gui { .. }) && !row.has_given_operands() {
        Some(LeftOut::Window)
    } else {
        None
    }
}

/// The request line of `row`: its id and the operands it was given. A
/// `document` operand names the document by its path from the project
/// folder, which `signex-cli` reads against the project it runs on, so the
/// script runs on a copy of the project wherever it lies.
fn line_of(row: &LogRow) -> Value {
    let mut args: Map<String, Value> = row.given_operands();
    if args.contains_key("document")
        && let Some(relative) = project_relative_document(row)
    {
        args.insert("document".to_string(), Value::String(relative));
    }
    json!({ "id": row.command, "args": args })
}

/// The row's document as a path from its project's folder, `/` apart;
/// `None` when it has no document or project, or lies outside the folder.
fn project_relative_document(row: &LogRow) -> Option<String> {
    let document = row.document.as_deref()?;
    let folder = row.project.as_deref()?.parent()?;
    let relative = document.strip_prefix(folder).ok()?;
    slash_path(relative)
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
    use crate::panels::command_log::model::{LogOutcome, RECORDED_TARGETS};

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

    /// #2692: the picked rows are one script in log order, one request line
    /// each, whatever order they were picked in.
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
            "apply_edits",
            agent(),
            json!({"document": "/work/P/sheets/a.snxsch", "edits": []}),
        );
        let script = script_of(&[&inside]);
        assert_eq!(lines(&script)[0]["args"]["document"], "sheets/a.snxsch");

        let mut outside = inside.clone();
        outside.document = Some(PathBuf::from("/elsewhere/b.snxsch"));
        outside
            .operands
            .insert("document".into(), json!("/elsewhere/b.snxsch"));
        let script = script_of(&[&outside]);
        assert_eq!(lines(&script)[0]["args"]["document"], "/elsewhere/b.snxsch");

        let without = row(2, "place_junction", agent(), json!({"at": [1, 2]}));
        let script = script_of(&[&without]);
        assert!(lines(&script)[0]["args"].get("document").is_none());
    }

    /// A failed, undone, window-only or extension row changes nothing a
    /// script could repeat: each is left out with its reason.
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
        let script = script_of(&[&failed, &undone, &window, &extension, &kept]);
        assert_eq!(script.commands, 1);
        assert_eq!(
            script.left_out,
            [
                (1, LeftOut::Failed),
                (2, LeftOut::Undone),
                (3, LeftOut::Window),
                (4, LeftOut::Extension),
            ]
        );
        assert_eq!(lines(&script)[0]["args"], json!({"at": [3, 4]}));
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
        assert_eq!(lines(&script)[0]["args"], json!({"at": [1, 2]}));
    }
}
