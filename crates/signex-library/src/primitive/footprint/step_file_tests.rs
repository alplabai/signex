//! The STEP file the footprint editor attaches (#3132).

use super::step_file::{has_step_header, refuse_size};
use super::*;

const STEP: &[u8] = b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";

fn write(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn a_step_file_is_read_whole_under_either_extension_in_any_case() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["body.step", "body.stp", "BODY.STEP", "Body.Stp"] {
        let path = write(&dir, name, STEP);
        assert_eq!(
            read_step_file_to_attach(&path).as_deref(),
            Ok(STEP),
            "{name}"
        );
    }
}

#[test]
fn another_extension_is_not_a_step_file_whatever_it_holds() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["body.wrl", "body.txt", "body", "body.step.bak"] {
        let path = write(&dir, name, STEP);
        assert_eq!(
            read_step_file_to_attach(&path),
            Err(StepFileRefusal::NotStep),
            "{name}"
        );
    }
}

#[test]
fn a_step_name_on_other_text_is_not_a_step_file() {
    let dir = tempfile::tempdir().unwrap();
    for body in [&b"solid cube\nendsolid\n"[..], b"", b"\0\x01\x02"] {
        let path = write(&dir, "body.step", body);
        assert_eq!(
            read_step_file_to_attach(&path),
            Err(StepFileRefusal::NotStep)
        );
    }
}

#[test]
fn a_byte_order_mark_and_leading_blank_lines_are_allowed() {
    assert!(has_step_header(b"\xEF\xBB\xBFISO-10303-21;\n"));
    assert!(has_step_header(b"\r\n  ISO-10303-21;\n"));
    assert!(!has_step_header(b"HEADER;\nISO-10303-21;\n"));
}

#[test]
fn a_folder_named_like_a_step_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("models.step");
    std::fs::create_dir(&folder).unwrap();
    assert!(read_step_file_to_attach(&folder).is_err());
}

/// A FIFO named like a STEP file is refused without being opened, which
/// would block the reading thread until something writes to it.
#[cfg(unix)]
#[test]
fn a_fifo_named_like_a_step_file_is_refused_without_blocking() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("x.step");
    // No io_ports route makes a FIFO; the test spawns mkfifo itself.
    #[allow(clippy::disallowed_methods)]
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success(), "mkfifo");
    let (sent, got) = std::sync::mpsc::channel();
    let path = fifo.clone();
    std::thread::spawn(move || {
        let _ = sent.send(read_step_file_to_attach(&path));
    });
    let read = got
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the read returns instead of blocking on the FIFO");
    assert_eq!(read, Err(StepFileRefusal::NotStep));
}

#[test]
fn a_missing_file_is_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gone.step");
    assert!(matches!(
        read_step_file_to_attach(&path),
        Err(StepFileRefusal::Unreadable(_))
    ));
}

/// The size check is the model limit the file format already has.
#[test]
fn a_size_over_the_model_limit_is_refused_with_its_size() {
    assert_eq!(refuse_size(MAX_MODEL_BYTES), Ok(()));
    assert_eq!(
        refuse_size(MAX_MODEL_BYTES + 1),
        Err(StepFileRefusal::TooLarge {
            size: MAX_MODEL_BYTES + 1
        })
    );
}
