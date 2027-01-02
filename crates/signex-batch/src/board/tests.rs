//! Loading the project's board through the in-memory port.

use std::path::{Path, PathBuf};

use signex_types::format::SnxPcb;
use signex_types::pcb::PcbBoard;
use signex_types::project::SetupProfile;

use super::{BoardLoadError, load_board};
use crate::files::FileError;
use crate::project::{Project, load_project};
use crate::testing::{MemoryFiles, project_file, sheet_file, shown};

fn board() -> PcbBoard {
    let mut board = SetupProfile::Standard.pcb(2).new_board();
    board.generator = "board-load-test".into();
    board
}

fn board_text() -> String {
    SnxPcb::new(board())
        .write_string()
        .expect("a board encodes")
}

fn files_with_board(
    pcb_file: Option<&str>,
    name: &str,
    bytes: impl Into<Vec<u8>>,
) -> (MemoryFiles, Project) {
    let files = MemoryFiles::new()
        .with("/work/p/p.snxprj", project_file(&["root.snxsch"], None))
        .with("/work/p/root.snxsch", sheet_file(&Default::default()))
        .with(name, bytes);
    let mut project = load_project(&files, Path::new("p/p.snxprj")).expect("loads");
    project.data.pcb_file = pcb_file.map(str::to_string);
    (files, project)
}

fn board_path() -> PathBuf {
    PathBuf::from("/work/p/board.snxpcb")
}

#[test]
fn a_project_with_no_board_has_none() {
    let (files, project) = files_with_board(None, "/work/p/board.snxpcb", board_text());

    let loaded = load_board(&files, &project).expect("no error");

    assert!(loaded.is_none());
    assert!(files.asked_to_read().iter().all(|p| p != &board_path()));
}

#[test]
fn a_blank_board_entry_is_no_board() {
    let (files, project) = files_with_board(Some("  "), "/work/p/board.snxpcb", board_text());

    assert!(load_board(&files, &project).expect("no error").is_none());
}

#[test]
fn the_declared_board_is_read_and_parsed() {
    let written = board();
    let text = SnxPcb::new(written.clone())
        .write_string()
        .expect("a board encodes");
    let (files, project) = files_with_board(Some(" board.snxpcb "), "/work/p/board.snxpcb", text);

    let loaded = load_board(&files, &project)
        .expect("no error")
        .expect("a board");

    assert_eq!(loaded.path, board_path());
    assert_eq!(loaded.board.generator, "board-load-test");
    assert_eq!(loaded.board.uuid, written.uuid);
    assert_eq!(loaded.note, None);
}

#[test]
fn a_board_in_a_folder_of_the_project_is_read() {
    let (files, project) = files_with_board(
        Some("pcb/board.snxpcb"),
        "/work/p/pcb/board.snxpcb",
        board_text(),
    );

    let loaded = load_board(&files, &project)
        .expect("no error")
        .expect("a board");

    assert_eq!(loaded.path, PathBuf::from("/work/p/pcb/board.snxpcb"));
}

#[test]
fn a_declared_board_that_is_not_there_is_an_error_as_in_the_app() {
    let (files, project) =
        files_with_board(Some("gone.snxpcb"), "/work/p/board.snxpcb", board_text());

    let error = load_board(&files, &project).err().expect("an error");

    assert_eq!(
        error,
        BoardLoadError::Unreadable {
            path: PathBuf::from("/work/p/gone.snxpcb"),
            why: FileError::NotFound,
        }
    );
    assert_eq!(
        error.to_string(),
        format!(
            "{} could not be read: not found",
            shown("/work/p/gone.snxpcb")
        )
    );
}

#[test]
fn an_oversized_board_is_unreadable() {
    let (mut files, project) =
        files_with_board(Some("board.snxpcb"), "/work/p/board.snxpcb", board_text());
    files = files.with("/work/p/board.snxpcb", vec![b'x'; 65 * 1024 * 1024]);

    let error = load_board(&files, &project).err().expect("an error");

    let BoardLoadError::Unreadable { path, why } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(path, &board_path());
    assert!(matches!(why, FileError::TooLarge { .. }), "{why:?}");
}

#[test]
fn a_board_through_a_link_out_of_the_project_is_refused_and_never_read() {
    let (files, project) = files_with_board(
        Some("link/board.snxpcb"),
        "/work/p/link/board.snxpcb",
        board_text(),
    );
    let files = files.escaping("/work/p/link");

    let error = load_board(&files, &project).err().expect("an error");

    assert!(matches!(error, BoardLoadError::Refused { .. }), "{error:?}");
    assert!(error.to_string().contains("through a link"), "{error}");
    assert!(
        files
            .asked_to_read()
            .iter()
            .all(|p| p != Path::new("/work/p/link/board.snxpcb"))
    );
}

#[test]
fn a_board_that_climbs_out_of_the_folder_is_refused_and_never_read() {
    let (files, project) = files_with_board(
        Some("../outside.snxpcb"),
        "/work/outside.snxpcb",
        board_text(),
    );

    let error = load_board(&files, &project).err().expect("an error");

    assert!(matches!(error, BoardLoadError::Refused { .. }), "{error:?}");
    assert!(error.to_string().contains("outside.snxpcb"));
    assert!(error.to_string().contains(&shown("/work/p")));
    assert!(
        files
            .asked_to_read()
            .iter()
            .all(|p| p != Path::new("/work/outside.snxpcb"))
    );
}

#[test]
fn an_absolute_board_entry_is_refused_and_never_read() {
    let (files, project) = files_with_board(
        Some("/work/outside.snxpcb"),
        "/work/outside.snxpcb",
        board_text(),
    );

    let error = load_board(&files, &project).err().expect("an error");

    assert!(matches!(error, BoardLoadError::Refused { .. }), "{error:?}");
    assert!(
        files
            .asked_to_read()
            .iter()
            .all(|p| p != Path::new("/work/outside.snxpcb"))
    );
}

/// The text is a board; the name is no board's, so nothing asks for it.
#[test]
fn a_board_without_a_boards_name_is_refused_and_never_read() {
    let (files, project) = files_with_board(Some("main.txt"), "/work/p/main.txt", board_text());

    let error = load_board(&files, &project).err().expect("an error");

    assert!(
        matches!(error, BoardLoadError::Misnamed { .. }),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        format!(
            "{} is not read: its extension is .txt, and a board file has the extension .snxpcb",
            shown("/work/p/main.txt")
        )
    );
    assert!(
        files
            .asked_to_read()
            .iter()
            .all(|p| p != Path::new("/work/p/main.txt"))
    );
}

#[test]
fn a_boards_name_in_capital_letters_is_read() {
    let (files, project) =
        files_with_board(Some("MAIN.SNXPCB"), "/work/p/MAIN.SNXPCB", board_text());

    assert!(load_board(&files, &project).expect("no error").is_some());
}

#[test]
fn a_board_that_is_not_utf8_is_named() {
    let (files, project) = files_with_board(
        Some("board.snxpcb"),
        "/work/p/board.snxpcb",
        vec![0xff, 0xfe, 0x00],
    );

    let error = load_board(&files, &project).err().expect("an error");

    assert_eq!(error, BoardLoadError::NotUtf8 { path: board_path() });
    assert_eq!(
        error.to_string(),
        format!("{} is not UTF-8 text", shown("/work/p/board.snxpcb"))
    );
}

#[test]
fn a_board_that_does_not_parse_is_named() {
    let (files, project) = files_with_board(
        Some("board.snxpcb"),
        "/work/p/board.snxpcb",
        "this is not a board",
    );

    let error = load_board(&files, &project).err().expect("an error");

    assert!(
        matches!(error, BoardLoadError::Unparsable { .. }),
        "{error:?}"
    );
    let said = error.to_string();
    assert!(
        said.starts_with(&format!(
            "{} could not be parsed: ",
            shown("/work/p/board.snxpcb")
        )),
        "{said}"
    );
}

#[test]
fn a_board_saved_by_a_newer_signex_loads_with_a_note() {
    let text = board_text();
    let header = text
        .lines()
        .find(|line| line.starts_with("format = "))
        .expect("a format line")
        .to_string();
    let newer = text.replacen(&header, "format = \"snxpcb/1.99\"", 1);
    let (files, project) = files_with_board(Some("board.snxpcb"), "/work/p/board.snxpcb", newer);

    let loaded = load_board(&files, &project)
        .expect("no error")
        .expect("a board");

    assert_eq!(loaded.board.generator, "board-load-test");
    let note = loaded.note.expect("a note");
    assert!(note.starts_with(&shown("/work/p/board.snxpcb")), "{note}");
    assert!(note.contains("snxpcb/1.99"), "{note}");
    assert!(note.contains("newer Signex"), "{note}");
}
