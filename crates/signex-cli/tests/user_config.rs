//! #3686, end to end through the real `signex-cli` binary: a command whose
//! catalog row writes the person's own config (`writes_user_config`) keeps
//! `read` as its group, yet a run needs `save` for it. Under `--allow read`
//! or in Plan mode it is refused with a reason that names the person's
//! config and nothing is written; Auto-edit with `--allow save` runs it.

use crate::support;

use std::path::Path;

use serde_json::json;
use support::{fixture, jsonl, run_cli, snapshot, temp_root};

/// A two-layer board with nothing on it.
fn write_board(path: &Path) {
    let board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode");
    std::fs::write(path, text).expect("write board");
}

/// List `filename` as the fixture project's board.
fn set_board(project: &Path, filename: &str) {
    let mut data = signex_types::project::parse_project(project).expect("project");
    data.pcb_file = Some(filename.into());
    signex_types::project::write_project(project, &data).expect("project");
}

const CONFIG: &str = "writes the person's own config, shared by all their projects, so it needs the `save` capability";

/// The issue's repro: `delete_layer_set` under `--allow read`, and in Plan
/// mode, is refused before the app sees it, naming the person's config.
#[test]
fn a_user_config_write_is_refused_to_a_read_only_or_plan_run() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let project = fx.project.to_str().unwrap();
    let before = snapshot(&root);
    let delete = jsonl(&[json!({"id": "delete_layer_set", "args": {"name": "X"}})]);

    let read = run_cli(&["run", project, "--allow", "read"], &delete);
    assert_eq!(read.lines[0]["status"], "refused", "{}", read.stdout);
    let why = read.lines[0]["reason"].as_str().unwrap_or_default();
    assert_eq!(
        why,
        format!("`delete_layer_set` {CONFIG}; pass --save (--mode full-auto)")
    );

    let plan = run_cli(&["run", project, "--mode", "plan"], &delete);
    assert_eq!(plan.lines[0]["status"], "refused", "{}", plan.stdout);
    let why = plan.lines[0]["reason"].as_str().unwrap_or_default();
    assert_eq!(
        why,
        format!(
            "`delete_layer_set` {CONFIG}; the run's mode is plan, which only reads; pass --save (--mode full-auto)"
        )
    );

    assert_eq!(snapshot(&root), before, "nothing was written");
}

/// The same command runs in Auto-edit with the `save` grant: a layer set
/// saved on the board is deleted again.
#[test]
fn a_user_config_write_runs_with_the_save_grant() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    write_board(&fx.dir.join("board.snxpcb"));
    set_board(&fx.project, "board.snxpcb");
    let project = fx.project.to_str().unwrap();
    let out = run_cli(
        &[
            "run",
            project,
            "--mode",
            "auto-edit",
            "--allow",
            "save",
            "--keep-going",
        ],
        jsonl(&[
            json!({"id": "open_document", "args": {"path": "board.snxpcb"}}),
            json!({"id": "save_layer_set", "args": {"name": "Mine", "document": "board.snxpcb"}}),
            json!({"id": "delete_layer_set", "args": {"name": "Mine"}}),
        ]),
    );
    assert_eq!(
        out.lines[2]["status"], "ran",
        "{}\n{}",
        out.stdout, out.stderr
    );
}
