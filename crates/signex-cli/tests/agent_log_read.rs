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

/// The window binds and journals in the folder of the project path as
/// opened, so a linked `.snxprj` reads the journal beside the link, never
/// the one beside its target.
#[cfg(unix)]
#[test]
fn a_linked_project_file_reads_the_journal_of_the_folder_it_is_named_in() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let named = root.join("named");
    std::fs::create_dir(&named).unwrap();
    std::os::unix::fs::symlink(&fx.project, named.join("demo.snxprj")).unwrap();
    with_journal(&named);
    let before = run_cli(
        &["agent-log", named.join("demo.snxprj").to_str().unwrap()],
        "",
    );

    std::fs::create_dir_all(fx.dir.join(".signex")).unwrap();
    std::fs::write(
        fx.dir.join(".signex/agent-edits.jsonl"),
        format!("{}\n", LINE.replace("color_net", "the_targets_own")),
    )
    .unwrap();
    let after = run_cli(
        &["agent-log", named.join("demo.snxprj").to_str().unwrap()],
        "",
    );

    assert_eq!(before.code, Some(0), "{}", before.stderr);
    assert!(before.stdout.contains("color_net"), "{}", before.stdout);
    assert_eq!(after.code, Some(0), "{}", after.stderr);
    assert!(after.stdout.contains("color_net"), "{}", after.stdout);
    assert!(
        !after.stdout.contains("the_targets_own"),
        "{}",
        after.stdout
    );
}

/// A bare file name is a project in the current folder.
#[test]
fn a_bare_project_file_name_reads_the_current_folder() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    with_journal(&fx.dir);

    let (runtime, home) = (temp_root(), temp_root());
    let out = support::cli_command(&runtime.1, &home.1)
        .args(["agent-log", "demo.snxprj"])
        .current_dir(&fx.dir)
        .output()
        .expect("signex-cli runs");
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("color_net"), "{stdout}");
}

#[cfg(unix)]
#[test]
fn a_linked_signex_folder_exits_2_with_nothing_printed() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let outside = root.join("outside");
    with_journal(&outside);
    std::os::unix::fs::symlink(outside.join(".signex"), fx.dir.join(".signex")).unwrap();

    let out = run_cli(&["agent-log", fx.project.to_str().unwrap()], "");

    assert_eq!(out.code, Some(2), "{}", out.stderr);
    assert!(out.stdout.is_empty(), "{}", out.stdout);
}

/// A journal larger than the read cap is refused, never read as empty.
/// The file is sparse, so the test writes no data.
#[test]
fn a_journal_over_the_read_cap_exits_2_with_nothing_printed() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    std::fs::create_dir_all(fx.dir.join(".signex")).unwrap();
    let journal = std::fs::File::create(fx.dir.join(".signex/agent-edits.jsonl")).unwrap();
    // One byte over `signex_io::JOURNAL_MAX_READ_BYTES` (512 MiB).
    journal.set_len(512 * 1024 * 1024 + 1).unwrap();

    let out = run_cli(&["agent-log", fx.project.to_str().unwrap()], "");

    assert_eq!(out.code, Some(2), "{}", out.stderr);
    assert!(out.stdout.is_empty(), "{}", out.stdout);
}

/// A linked project folder named on the command line: the folder the
/// person named is resolved and its own journal read.
#[cfg(unix)]
#[test]
fn a_linked_project_folder_reads_the_journal_of_the_folder_it_names() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    with_journal(&fx.dir);
    let link = root.join("linked");
    std::os::unix::fs::symlink(&fx.dir, &link).unwrap();

    let out = run_cli(&["agent-log", link.to_str().unwrap()], "");

    assert_eq!(out.code, Some(0), "{}", out.stderr);
    assert!(out.stdout.contains("color_net"), "{}", out.stdout);
}

#[test]
fn a_folder_at_the_journal_exits_2_with_nothing_printed() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    std::fs::create_dir_all(fx.dir.join(".signex/agent-edits.jsonl")).unwrap();

    let out = run_cli(&["agent-log", fx.project.to_str().unwrap()], "");

    assert_eq!(out.code, Some(2), "{}", out.stderr);
    assert!(out.stdout.is_empty(), "{}", out.stdout);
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
