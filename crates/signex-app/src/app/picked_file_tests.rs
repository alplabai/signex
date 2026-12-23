//! A file picked in a save dialog, written through the app's own route: it
//! lands anywhere for the window's person, and a link at its name is kept.

use crate::app::Signex;

fn window_app() -> Signex {
    let (app, _boot) = Signex::new();
    app
}

#[test]
fn a_file_picked_outside_any_project_lands_over_the_one_there() {
    let dir = tempfile::tempdir().expect("tempdir");
    let picked = dir.path().join("report.csv");
    std::fs::write(&picked, b"old").expect("an old report");
    let app = window_app();

    let written = app.admit_picked_file(&picked).write(b"new");

    assert_eq!(written, Ok(()));
    assert_eq!(std::fs::read(&picked).expect("read"), b"new");
}

#[test]
fn a_headless_run_gets_no_picked_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let picked = dir.path().join("report.csv");
    let mut app = window_app();
    app.configure_headless(Default::default());

    let written = app.admit_picked_file(&picked).write(b"new");

    assert!(written.is_err(), "{written:?}");
    assert!(!picked.exists(), "nothing written");
}

/// Data loss: an export picked onto a link to a design file leaves both the
/// link and the design as they were, and says why.
#[cfg(unix)]
#[test]
fn an_export_onto_a_link_keeps_the_link_and_the_design_behind_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let design = dir.path().join("board.snxpcb");
    std::fs::write(&design, b"design").expect("a design");
    let picked = dir.path().join("board.pdf");
    std::os::unix::fs::symlink(&design, &picked).expect("a link");
    let app = window_app();

    let refused = app.admit_picked_file(&picked).write(b"%PDF");

    let why = refused.expect_err("a link is refused");
    assert!(why.contains("link"), "{why}");
    assert_eq!(std::fs::read(&design).expect("read"), b"design");
    assert_eq!(std::fs::read_link(&picked).expect("a link"), design);
}
