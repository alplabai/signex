//! S5a: `signex-cli agent-log` reads the journal through the journal reader
//! port, under a bind of the named folder alone. A path that does not exist
//! exits 2 and never falls back to its parent; a journal that is a link is
//! refused; nothing is ever made in the folder.

use crate::support;

use support::{fixture, run_cli, snapshot, temp_root};

const LINE: &str = r#"{"v":1,"ts":"2026-11-10T12:00:00.000Z","pid":7,"client":"a","document":null,"path":"/p/x.snxsch","command":"color_net","operands":{},"revision_before":1,"revision_after":2,"group":3,"outcome":"ran","reason":null,"truncated":false,"replayable":true}"#;

fn with_journal(dir: &std::path::Path) {
    std::fs::create_dir_all(dir.join(".signex")).unwrap();
    std::fs::write(dir.join(".signex/agent-edits.jsonl"), format!("{LINE}\n")).unwrap();
}

#[test]
fn a_missing_folder_exits_2_and_its_parents_journal_is_not_printed() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    with_journal(&fx.dir);

    let out = run_cli(&["agent-log", fx.dir.join("missing").to_str().unwrap()], "");

    assert_eq!(out.code, Some(2), "{}", out.stderr);
    assert!(out.stdout.is_empty(), "{}", out.stdout);
}

#[test]
fn a_mistyped_project_file_exits_2() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    with_journal(&fx.dir);

    let out = run_cli(
        &["agent-log", fx.dir.join("demo.snxprjj").to_str().unwrap()],
        "",
    );

    assert_eq!(out.code, Some(2), "{}", out.stderr);
    assert!(out.stdout.is_empty(), "{}", out.stdout);
}

#[test]
fn the_project_file_and_its_folder_print_the_same_journal() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    with_journal(&fx.dir);

    let by_file = run_cli(&["agent-log", fx.project.to_str().unwrap()], "");
    let by_folder = run_cli(&["agent-log", fx.dir.to_str().unwrap()], "");

    assert_eq!(by_file.code, Some(0), "{}", by_file.stderr);
    assert!(by_file.stdout.contains("color_net"), "{}", by_file.stdout);
    assert_eq!(by_file.stdout, by_folder.stdout);
}

#[test]
fn a_folder_with_no_journal_prints_an_empty_table_and_makes_nothing() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let before = snapshot(&fx.dir);

    let out = run_cli(&["agent-log", fx.project.to_str().unwrap()], "");
    let access = run_cli(&["agent-log", fx.project.to_str().unwrap(), "--access"], "");

    assert_eq!(
        (out.code, access.code),
        (Some(0), Some(0)),
        "{}",
        out.stderr
    );
    assert_eq!(snapshot(&fx.dir), before, "agent-log made something");
    assert!(!fx.dir.join(".signex").exists(), "no .signex");
}

#[cfg(unix)]
#[test]
fn a_journal_that_is_a_link_exits_2_with_nothing_printed() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let outside = root.join("outside.jsonl");
    std::fs::write(&outside, format!("{LINE}\n")).unwrap();
    std::fs::create_dir_all(fx.dir.join(".signex")).unwrap();
    std::os::unix::fs::symlink(&outside, fx.dir.join(".signex/agent-edits.jsonl")).unwrap();

    let out = run_cli(&["agent-log", fx.project.to_str().unwrap()], "");

    assert_eq!(out.code, Some(2), "{}", out.stderr);
    assert!(out.stdout.is_empty(), "{}", out.stdout);
    assert!(out.stderr.contains("symbolic link"), "{}", out.stderr);
}
