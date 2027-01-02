//! #2470 end to end: a new board and the numbering commands run from their
//! operands through the real `signex-cli` binary, with the default `edit`
//! capability, answer with JSON and write no file.

use crate::support;

use std::path::Path;

use serde_json::{Value, json};
use signex_types::format::SnxSchematic;
use signex_types::schematic::ChildSheet;
use support::{fixture, jsonl, run_cli, snapshot, temp_root};

fn statuses(lines: &[Value]) -> Vec<&str> {
    lines
        .iter()
        .map(|l| l["status"].as_str().unwrap())
        .collect()
}

#[test]
fn a_new_board_and_the_numbering_commands_answer_without_save() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let before = snapshot(&root);
    let project = fx.project.to_str().unwrap();
    let board = fx.dir.join("Main.snxpcb");
    let board_text = board.display().to_string();

    let out = run_cli(
        &["run", project, "--keep-going"],
        jsonl(&[
            json!({"id": "open_document", "args": {"path": "main.snxsch"}}),
            json!({"id": "new_pcb_document", "args": {"document": "demo.snxprj", "name": "Main"}}),
            json!({"id": "annotate_schematic_quietly", "args": {"document": "main.snxsch"}}),
            json!({"id": "force_annotate_all_schematics", "args": {"document": "main.snxsch"}}),
            json!({"id": "reannotate_board", "args": {"document": "Main.snxpcb"}}),
            json!({"id": "back_annotate_schematics", "args": {"document": "Main.snxpcb", "dry_run": true}}),
        ]),
    );

    assert_eq!(
        statuses(&out.lines),
        [
            "answered", "answered", "answered", "answered", "answered", "answered"
        ],
        "{}\n{}",
        out.stdout,
        out.stderr
    );
    let made = &out.lines[1]["data"];
    assert_eq!(made["kind"], "pcb", "{made}");
    assert_eq!(made["path"], json!(board_text), "{made}");
    assert!(out.lines[2]["data"]["changes"].is_array());
    assert_eq!(out.lines[3]["data"]["mode"], "reset_and_renumber");
    assert_eq!(out.lines[4]["data"]["applied"], false, "an empty board");
    assert!(out.lines[5]["data"]["rows"].is_array());
    assert_eq!(out.lines[5]["data"]["applied"], false);
    assert!(!board.exists(), "the board stays unsaved");
    assert_eq!(snapshot(&root), before, "`edit` writes nothing");
}

/// Give the sheet an unnumbered part and the child sheet `child.snxsch`, which
/// is not written.
fn place_a_child(sheet: &Path) {
    let text = std::fs::read_to_string(sheet).expect("the sheet");
    let mut content = SnxSchematic::parse(&text).expect("the sheet reads").sheet;
    content.symbols[0].reference = "R?".into();
    let child: ChildSheet = serde_json::from_value(json!({
        "uuid": uuid::Uuid::now_v7(), "name": "child", "filename": "child.snxsch",
        "position": {"x": 0.0, "y": 0.0}, "size": [20.0, 10.0]
    }))
    .expect("a child sheet");
    content.child_sheets = vec![child];
    let text = SnxSchematic::new(content).write_string().expect("encode");
    std::fs::write(sheet, text).expect("write the sheet");
}

/// Without `document` the run is over the project of the sheet in view. It
/// numbers what it read and its answer names the sheet it did not read, by
/// the reason word alone.
#[test]
fn a_numbering_run_without_a_document_answers_with_the_sheets_it_did_not_read() {
    let damaged = "not a sheet";
    for (id, child, reason) in [
        ("annotate_schematic_quietly", None, "missing"),
        ("force_annotate_all_schematics", None, "missing"),
        ("annotate_schematic_quietly", Some(damaged), "not_a_sheet"),
    ] {
        let (_guard, root) = temp_root();
        let fx = fixture(&root);
        place_a_child(&fx.sheet);
        if let Some(text) = child {
            std::fs::write(fx.dir.join("child.snxsch"), text).expect("the child");
        }

        let out = run_cli(
            &["run", fx.project.to_str().unwrap(), "--keep-going"],
            jsonl(&[
                json!({"id": "open_document", "args": {"path": "main.snxsch"}}),
                json!({"id": id}),
            ]),
        );

        let line = &out.lines[1];
        assert_eq!(line["status"], "answered", "{id}: {}", out.stdout);
        assert!(line.get("reason").is_none(), "{id}: {line}");
        let data = &line["data"];
        assert_eq!(data["changes"][0]["new"], "R1", "{id}: {line}");
        let unread = data["unread_sheets"].as_array().expect("the sheets");
        assert_eq!(unread.len(), 1, "{id}: {line}");
        assert_eq!(unread[0]["reason"], reason, "{id}: {line}");
        let path = unread[0]["path"].as_str().expect("its path");
        assert!(path.ends_with("child.snxsch"), "{id}: {line}");
        let error = SnxSchematic::parse(damaged).expect_err("no sheet");
        // One line of it: JSON escapes the line breaks.
        let error = error.to_string();
        let line_of_it = error.lines().next().expect("a line");
        assert!(!data.to_string().contains(line_of_it), "{line}");
    }
}

/// A forced run without `document` is refused over a sheet it cannot read,
/// with the reason word and not the reader's text.
#[test]
fn a_forced_run_without_a_document_fails_over_a_damaged_sheet() {
    let damaged = "not a sheet";
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    place_a_child(&fx.sheet);
    std::fs::write(fx.dir.join("child.snxsch"), damaged).expect("the child");

    let out = run_cli(
        &["run", fx.project.to_str().unwrap(), "--keep-going"],
        jsonl(&[
            json!({"id": "open_document", "args": {"path": "main.snxsch"}}),
            json!({"id": "force_annotate_all_schematics"}),
        ]),
    );

    let line = &out.lines[1];
    assert_eq!(line["status"], "failed", "{}", out.stdout);
    let reason = line["reason"].as_str().expect("a reason");
    let named = "child.snxsch (it could not be read: not_a_sheet)";
    assert!(reason.contains(named), "{reason}");
    let error = SnxSchematic::parse(damaged).expect_err("no sheet");
    let error = error.to_string();
    let line_of_it = error.lines().next().expect("a line");
    assert!(!reason.contains(line_of_it), "{reason}");
}

/// New PCB has no `dry_run` operand, so `--dry-run` refuses it rather than
/// make a board it was told not to.
#[test]
fn a_dry_run_refuses_new_pcb() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let project = fx.project.to_str().unwrap();

    let out = run_cli(
        &["run", project, "--dry-run"],
        jsonl(&[json!({"id": "new_pcb_document", "args": {"document": "demo.snxprj"}})]),
    );

    assert_eq!(
        statuses(&out.lines),
        ["refused"],
        "{}\n{}",
        out.stdout,
        out.stderr
    );
}
