//! The exit codes of the built `signex-batch` binary (#1304 U7), end to end:
//! the process is run on the parity fixtures and its status read, the way a
//! CI job reads it. 0 is clean, 1 an unwaived finding at or above `--fail-on`
//! or a refused export, 2 a usage error or an unreadable project.
//!
//! Spawning the built binary through `CARGO_BIN_EXE_*` is what
//! `signex-cli`'s tests already do. The fixtures are only read: `erc` without
//! `--out` writes nothing, and the usage cases stop before any file is read.

#![allow(
    clippy::disallowed_methods,
    reason = "the tests run the signex-batch binary as a child process"
)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture(project: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(project)
        .join(format!("{project}.snxprj"))
}

/// The exit code and standard error of `signex-batch <args>`.
fn run(args: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_signex-batch"))
        .args(args)
        .output()
        .expect("signex-batch runs");
    let code = output
        .status
        .code()
        .expect("the process exited, not killed");
    (code, String::from_utf8_lossy(&output.stderr).into_owned())
}

fn erc(project: &str, extra: &[&str]) -> (i32, String) {
    let path = fixture(project);
    let mut args = vec!["erc", path.to_str().expect("a UTF-8 path")];
    args.extend_from_slice(extra);
    run(&args)
}

#[test]
fn an_unwaived_error_exits_one() {
    let (code, stderr) = erc("erc_error", &[]);
    assert_eq!(code, 1, "{stderr}");
}

#[test]
fn a_waived_error_exits_zero() {
    let (code, stderr) = erc("erc_waived", &[]);
    assert_eq!(code, 0, "{stderr}");
}

#[test]
fn a_warning_exits_zero_until_fail_on_warning_tightens_it() {
    let (default, stderr) = erc("flat", &[]);
    assert_eq!(default, 0, "{stderr}");
    let (tightened, stderr) = erc("flat", &["--fail-on", "warning"]);
    assert_eq!(tightened, 1, "{stderr}");
}

/// The table in `tests/fixtures/README.md`, "Exit codes the `erc` subcommand
/// must give".
#[test]
fn every_fixture_exits_as_the_readme_says() {
    let table = [
        ("flat", 0, 1),
        ("hier", 0, 0),
        ("variant", 0, 0),
        ("erc_error", 1, 1),
        ("erc_waived", 0, 0),
        ("erc_image", 0, 1),
        ("erc_layout", 0, 1),
    ];
    for (project, on_error, on_warning) in table {
        let (code, stderr) = erc(project, &["--fail-on", "error"]);
        assert_eq!(code, on_error, "{project} --fail-on error: {stderr}");
        let (code, stderr) = erc(project, &["--fail-on", "warning"]);
        assert_eq!(code, on_warning, "{project} --fail-on warning: {stderr}");
    }
}

/// The `erc_policy` row of the same table (#3666): its layout policy
/// findings warn, so it fails only `--fail-on warning`.
#[test]
fn the_layout_policy_fixture_exits_as_the_readme_says() {
    let (code, stderr) = erc("erc_policy", &["--fail-on", "error"]);
    assert_eq!(code, 0, "erc_policy --fail-on error: {stderr}");
    let (code, stderr) = erc("erc_policy", &["--fail-on", "warning"]);
    assert_eq!(code, 1, "erc_policy --fail-on warning: {stderr}");
}

#[test]
fn a_project_that_is_not_there_exits_two() {
    let missing = fixture("none");
    let (code, stderr) = run(&["erc", missing.to_str().expect("a UTF-8 path")]);
    assert_eq!(code, 2, "{stderr}");
}

#[test]
fn a_flag_it_does_not_know_exits_two() {
    let (code, stderr) = erc("flat", &["--no-such-flag"]);
    assert_eq!(code, 2, "{stderr}");
}

#[test]
fn pdf_without_out_exits_two() {
    let path = fixture("flat");
    let (code, stderr) = run(&["pdf", path.to_str().expect("a UTF-8 path")]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("--out"), "{stderr}");
}

#[test]
fn netlist_with_a_variant_exits_two() {
    let path = fixture("variant");
    let (code, stderr) = run(&[
        "netlist",
        path.to_str().expect("a UTF-8 path"),
        "--variant",
        "Lite",
    ]);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.contains("no variants"), "{stderr}");
}
