//! End to end: the real program alone, and as the driver of a real `git diff`.

#![allow(
    clippy::disallowed_methods,
    reason = "the tests run the program and git as child processes"
)]

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use signex_library::import_snapshot::{
    FOOTPRINT_DIFF_ATTRIBUTE, FOOTPRINT_TEXTCONV_KEY, textconv_program_command,
};
use signex_library::{Footprint, FootprintFile, textconv_footprint_text};

const PROGRAM: &str = env!("CARGO_BIN_EXE_signex-textconv");

/// A footprint file with an embedded model of `len` bytes.
fn footprint(len: usize) -> String {
    let mut file = FootprintFile::from_footprint(Footprint::empty("SOIC-8"));
    let uuid = file.footprints[0].uuid;
    file.attach_step_model(uuid, "SOIC-8.step", &vec![b'x'; len])
        .unwrap();
    file.to_toml_string().unwrap()
}

fn run(args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(PROGRAM)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

/// `git <args>` in `root`, without the developer's own configuration.
fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", root.join("no-global-config"))
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// What `git diff` shows of a changed model when the driver is `program`.
fn model_diff(program: &Path) -> String {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    std::fs::write(
        root.join(".gitattributes"),
        format!("* -text\n{FOOTPRINT_DIFF_ATTRIBUTE}\n"),
    )
    .unwrap();
    git2::Repository::open(root)
        .unwrap()
        .config()
        .unwrap()
        .open_level(git2::ConfigLevel::Local)
        .unwrap()
        .set_str(FOOTPRINT_TEXTCONV_KEY, &textconv_program_command(program))
        .unwrap();
    std::fs::write(root.join("a.snxfpt"), footprint(100)).unwrap();
    git(root, &["add", "a.snxfpt"]);
    std::fs::write(root.join("a.snxfpt"), footprint(200)).unwrap();
    git(root, &["--no-pager", "diff"])
}

#[test]
fn a_footprint_is_printed_as_the_cli_verb_prints_it() {
    let text = footprint(5000);
    let out = run(&[], text.as_bytes());
    assert!(out.status.success());
    let shown = String::from_utf8(out.stdout).unwrap();
    assert_eq!(shown, textconv_footprint_text(&text));
    assert!(
        shown.contains("data = <deflate+base64, 5000 bytes"),
        "{shown}"
    );
}

#[test]
fn a_file_that_is_no_text_is_printed_byte_for_byte() {
    let out = run(&[], b"\xff\x00\r\n\xfe");
    assert!(out.status.success());
    assert_eq!(out.stdout, b"\xff\x00\r\n\xfe");
}

#[test]
fn an_argument_is_a_usage_error() {
    let out = run(&["a.snxfpt"], b"");
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn git_diff_shows_a_changed_model_as_its_summary() {
    let shown = model_diff(Path::new(PROGRAM));
    assert!(
        shown.contains("-data = <deflate+base64, 100 bytes"),
        "{shown}"
    );
    assert!(
        shown.contains("+data = <deflate+base64, 200 bytes"),
        "{shown}"
    );
}

/// Signex was removed or moved: git would fail the whole diff on a driver it
/// cannot start.
#[test]
fn git_diff_shows_the_plain_text_once_the_program_is_gone() {
    let gone = tempfile::tempdir().unwrap();
    let shown = model_diff(&gone.path().join("it's gone").join("signex-textconv"));
    assert!(shown.contains("data = '''"), "{shown}");
    assert!(!shown.contains("<deflate+base64"), "{shown}");
}
