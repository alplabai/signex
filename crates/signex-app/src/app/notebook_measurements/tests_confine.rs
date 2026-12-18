//! An agent's measurement commands on a notebook the person's tab holds or
//! one reached through links (#3080 review): the held notebook file is used
//! only from inside the project, a refused write leaves no copy behind,
//! and a FIFO is never read.

#![cfg(unix)]

use super::tests::{answer, project, refusal, run};
use crate::app::notebook_tab::NotebookMsg;
use crate::app::{Message, Signex};
use crate::task_driver::TaskDriver;

/// A notebook file with a reading of its own, kept outside the project.
const SECRET: &str = "+++\nformat = \"snxnbk/1\"\n+++\n#import \"@signex/notebook:0.1.0\": *\n= Outside\n\n#measurement(id: \"MEAS-SECRET\", target: net(\"+3V3\"), quantity: \"ripple\", value: 9.0, unit: \"mV\")\n";

fn open_tab(app: &mut Signex) {
    let id = app.document_state.projects[0].id;
    TaskDriver::new()
        .send(
            app,
            Message::from(NotebookMsg::OpenRequested { project: Some(id) }),
        )
        .expect("settled");
    assert!(app.notebook_tab_file_text(id).is_some(), "the tab holds it");
}

/// The files in the project's attachments folder, any depth.
fn attachments(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    fn walk(at: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(at) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(&dir.join("notebook/attachments"), &mut found);
    found
}

/// The notebook file is a link out of the project and the person opened
/// it in the tab: an agent's measurement command does not answer from the
/// tab's text, while the person's does.
#[test]
fn an_agents_measurements_do_not_read_a_held_notebook_linked_out() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = project(&dir);
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("design.snxnbk");
    std::fs::write(&secret, SECRET).unwrap();
    let main = dir.path().join("notebook/design.snxnbk");
    std::fs::remove_file(&main).unwrap();
    std::os::unix::fs::symlink(&secret, &main).unwrap();
    open_tab(&mut app);
    let sheet = dir.path().join("top.snxsch");
    let person = answer(run(&mut app, &sheet, "notebook_measurements", &[]));
    assert!(person.to_string().contains("MEAS-SECRET"), "{person}");
    app.agent.serving = true;
    for (command, operands) in [
        ("notebook_measurements", &[][..]),
        ("notebook_timeline", &["net=+3V3"][..]),
    ] {
        let reason = refusal(run(&mut app, &sheet, command, operands));
        assert!(reason.contains("outside the project folder"), "{reason}");
        assert!(!reason.contains("MEAS-SECRET"), "{reason}");
    }
}

/// The notebook file is a link (to a file inside the project), so the
/// agent's write of it is refused: the copy of the attached file is not
/// made either, so no copy is left with no figure naming it.
#[test]
fn an_agents_refused_attach_leaves_no_copy_behind() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = project(&dir);
    let notebook = dir.path().join("notebook");
    std::fs::rename(notebook.join("design.snxnbk"), notebook.join("real.snxnbk")).unwrap();
    std::os::unix::fs::symlink(notebook.join("real.snxnbk"), notebook.join("design.snxnbk"))
        .unwrap();
    let source = tempfile::tempdir().unwrap();
    let capture = source.path().join("ripple.csv");
    std::fs::write(&capture, "t,v\n0,1\n").unwrap();
    let path = format!("path={}", capture.display());
    let sheet = dir.path().join("top.snxsch");
    app.agent.serving = true;
    for _ in 0..2 {
        let reason = refusal(run(
            &mut app,
            &sheet,
            "attach_notebook_file",
            &[path.as_str(), "part=C15"],
        ));
        assert!(reason.contains("so it is not written"), "{reason}");
    }
    assert_eq!(attachments(dir.path()), Vec::<std::path::PathBuf>::new());
}

/// `notebook/attachments` is a link out of the project: an agent's attach
/// is refused, no copy lands in the outside folder and the notebook file
/// names no figure. A person's attach goes through the link.
#[test]
fn an_agents_attach_is_not_copied_through_an_attachments_folder_linked_out() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = project(&dir);
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("notebook/attachments")).unwrap();
    let source = tempfile::tempdir().unwrap();
    let capture = source.path().join("ripple.csv");
    std::fs::write(&capture, "t,v\n0,1\n").unwrap();
    let path = format!("path={}", capture.display());
    let operands = [path.as_str(), "part=C15"];
    let sheet = dir.path().join("top.snxsch");
    let main = dir.path().join("notebook/design.snxnbk");
    let before = std::fs::read_to_string(&main).unwrap();
    app.agent.serving = true;
    let reason = refusal(run(&mut app, &sheet, "attach_notebook_file", &operands));
    assert!(reason.contains("so it is not written"), "{reason}");
    let left: Vec<_> = std::fs::read_dir(outside.path()).unwrap().collect();
    assert!(left.is_empty(), "nothing lands outside: {left:?}");
    assert_eq!(std::fs::read_to_string(&main).unwrap(), before, "no figure");
    app.agent.serving = false;
    let person = answer(run(&mut app, &sheet, "attach_notebook_file", &operands));
    assert!(
        outside.path().join("scope/ripple.csv").is_file(),
        "{person}"
    );
}

/// An agent's attach of a FIFO is refused before it is read: the read
/// would wait for a writer. Should the check go, a writer opens the FIFO
/// after a while, so the test fails instead of hanging.
#[test]
fn an_agents_attach_does_not_read_a_fifo() {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = project(&dir);
    let source = tempfile::tempdir().unwrap();
    let fifo = source.path().join("scope.csv");
    let name = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
    // SAFETY: `name` is a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    let writer = fifo.clone();
    // ast-grep-ignore: no-raw-spawn (test only: the FIFO's writer, so the test fails instead of hanging)
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        for _ in 0..200 {
            let opened = std::fs::OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&writer);
            if let Ok(mut file) = opened {
                let _ = std::io::Write::write_all(&mut file, b"t,v\n");
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    });
    let path = format!("path={}", fifo.display());
    let sheet = dir.path().join("top.snxsch");
    app.agent.serving = true;
    let reason = refusal(run(
        &mut app,
        &sheet,
        "attach_notebook_file",
        &[path.as_str(), "part=C15"],
    ));
    assert!(reason.contains("not a regular file"), "{reason}");
    assert_eq!(attachments(dir.path()), Vec::<std::path::PathBuf>::new());
}

/// A sheet the person opened through a link out of the project gives an
/// agent no part values; the person's read takes it as held.
#[test]
fn an_open_sheet_linked_out_gives_a_confined_read_no_values() {
    let dir = tempfile::tempdir().unwrap();
    let (app, _) = project(&dir);
    let loaded = &app.document_state.projects[0];
    let top = dir.path().join("top.snxsch");
    let outside = tempfile::tempdir().unwrap();
    let moved = outside.path().join("top.snxsch");
    std::fs::rename(&top, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &top).unwrap();
    let mut held = signex_types::schematic::SchematicSheet::default();
    held.symbols.push(super::tests::part("R9", "1k"));
    let open = std::collections::HashMap::from([(top, held)]);
    let person = super::DesignInputs::of(loaded, open.clone()).expect("a design");
    assert_eq!(person.values().get("R9"), Some("1k"));
    let confined = super::DesignInputs::of(loaded, open)
        .expect("a design")
        .confined(Some(dir.path().to_path_buf()));
    assert!(
        confined.values().is_empty(),
        "the linked sheet is not taken"
    );
}
