//! #4408: restoring a project copy whose font list differs reads the
//! project's fonts again, as an undo of the list does, and the open board's
//! strings follow: drawn from a font the copy adds, back in the stroke font
//! for one it removes.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::pcb::{BoardText, PcbBoard, Point};
use signex_types::pcb_text_face::GlyphMiss;
use signex_types::project::{ProjectData, write_project};
use uuid::Uuid;

use crate::app::agent::journal::tests_support::bound_project;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::project_tab::spare_font;
use crate::app::{Message, Signex};

/// The family `spare_font('6')` names; no other test takes the tag.
pub(super) const FAMILY: &str = "Robot6";

fn board() -> PcbBoard {
    let mut board: PcbBoard =
        serde_json::from_value(json!({"uuid": Uuid::from_u128(1)})).expect("a board");
    let mut text = BoardText {
        uuid: Uuid::from_u128(0x4408),
        text: "AB".into(),
        position: Point::new(0.0, 0.0),
        layer: "TopSilkscreen".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        mirrored: None,
        drawn_glyphs: None,
    };
    text.face.font = Some(FAMILY.into());
    board.texts.push(text);
    board
}

/// A bound project on disk with its board open, a string in [`FAMILY`] on
/// it, and the font's file in the project's font folder, not listed.
pub(super) fn app() -> (Signex, PathBuf, tempfile::TempDir) {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    bound_project(&mut app, dir.path());
    let board_path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(board_path.clone(), "board".into(), board());
    settle(&mut app);
    (app, board_path, dir)
}

/// The font file's path as the font list names it, written to the
/// project's font folder.
pub(super) fn font_file(dir: &Path) -> String {
    let bytes = spare_font('6');
    let name = format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(&bytes)
    );
    let file = dir.join(&name);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the font folder");
    std::fs::write(&file, &bytes).expect("the font file");
    name
}

/// The project's data with the font list `fonts`.
pub(super) fn copy_with(app: &Signex, fonts: Option<serde_json::Value>) -> ProjectData {
    let mut copy = app.document_state.projects[0].data.clone();
    copy.restore_project_fonts_raw(fonts);
    copy
}

/// One update and every task it leaves, run to the end.
pub(super) fn settle(app: &mut Signex) {
    let task = app.update(Message::noop());
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

pub(super) fn restore(app: &mut Signex, copy: ProjectData) {
    let path = app.document_state.projects[0].path.clone();
    assert!(app.restore_project_copy(&path, copy));
    settle(app);
}

pub(super) fn miss(app: &Signex, board: &Path) -> Option<GlyphMiss> {
    let board = app.document_state.pcb_board(board).expect("the board");
    board.texts[0].glyph_miss().cloned()
}

pub(super) fn drawn(app: &Signex, board: &Path) -> bool {
    let board = app.document_state.pcb_board(board).expect("the board");
    board.texts[0].glyphs().is_some()
}

#[test]
fn a_restored_copy_with_another_font_list_reads_the_fonts_and_the_board_follows() {
    let (mut app, board, dir) = app();
    let project_dir = dir.path().to_path_buf();
    assert_eq!(
        miss(&app, &board),
        Some(GlyphMiss::NotInProject),
        "control: the family is not listed yet"
    );

    let listed = json!([{
        "family": FAMILY,
        "files": [{"path": font_file(&project_dir), "embedding": "installable"}]
    }]);
    let added = copy_with(&app, Some(listed));
    restore(&mut app, added);
    assert_eq!(
        crate::fonts::project_fonts::of_project(&project_dir),
        [FAMILY],
        "the restore read the font it lists"
    );
    assert!(drawn(&app, &board), "{:?}", miss(&app, &board));

    let removed = copy_with(&app, None);
    restore(&mut app, removed);
    assert!(crate::fonts::project_fonts::of_project(&project_dir).is_empty());
    assert_eq!(miss(&app, &board), Some(GlyphMiss::NotInProject));
    crate::fonts::project_fonts::forget(&project_dir);
}

#[test]
fn a_restored_copy_with_the_same_font_list_owes_no_font_read() {
    let (mut app, _board, _dir) = app();
    let path = app.document_state.projects[0].path.clone();
    let mut copy = app.document_state.projects[0].data.clone();
    copy.description = Some("restored".into());
    assert!(app.restore_project_copy(&path, copy));
    assert!(app.document_state.take_owed_font_reads().is_empty());

    let id = app.document_state.projects[0].id;
    let other = copy_with(&app, Some(json!([])));
    assert!(app.restore_project_copy(&path, other));
    assert_eq!(app.document_state.take_owed_font_reads(), [id]);
}
