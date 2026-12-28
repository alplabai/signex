//! #4383: board strings in a project font get their glyphs at the end of
//! update, from the faces the project's font read kept; a family the
//! project does not carry draws in the stroke font and is said once. The
//! face is one the app already ships; no font is added for the tests.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::pcb::{BoardText, PcbBoard, Point};
use uuid::Uuid;

use crate::app::agent::tests::app_at_work;
use crate::app::state::board_faces::ProjectFace;
use crate::app::{Message, Signex};

const ROBOTO: &[u8] = include_bytes!("../../../assets/fonts/Roboto-Regular.ttf");
const FONT_FILE: &str = "assets/fonts/roboto.ttf";
const TEXT: u128 = 0x40;

fn board(family: &str) -> PcbBoard {
    let mut board: PcbBoard =
        serde_json::from_value(json!({"uuid": Uuid::from_u128(1)})).expect("a board");
    let mut text = BoardText {
        uuid: Uuid::from_u128(TEXT),
        text: "AB".into(),
        position: Point::new(0.0, 0.0),
        layer: "TopSilkscreen".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        drawn_glyphs: None,
    };
    text.face.font = Some(family.into());
    board.texts.push(text);
    board
}

/// The fixture project with `family` on a board string, open in its tab.
fn app_with_text(family: &str) -> (Signex, PathBuf) {
    let mut app = app_at_work();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let file = format!("{}.snxpcb", family.to_lowercase());
    let path = dir.join(&file);
    app.document_state.projects[0].data.pcb_file = Some(file);
    app.open_pcb_tab(path.clone(), "board".into(), board(family));
    (app, path)
}

/// The project lists `family` in its fonts and its font read kept the face.
fn carry_font(app: &mut Signex, family: &str) {
    let list = json!([{
        "family": family,
        "files": [{"path": FONT_FILE, "embedding": "installable"}]
    }]);
    let project = &mut app.document_state.projects[0];
    project.data.restore_project_fonts_raw(Some(list));
    let dir = project.dir().to_path_buf();
    let face = ProjectFace::checked(ROBOTO, 0, &[family.to_string()]).expect("a font");
    let faces = [(FONT_FILE.to_string(), face)];
    (app.document_state.board_faces).keep_read(&dir, &faces, [FONT_FILE.to_string()]);
}

fn glyphs_drawn(app: &Signex, path: &Path) -> bool {
    let board = app.document_state.pcb_board(path).expect("the board");
    board.texts[0].glyphs().is_some()
}

fn revision(app: &Signex, path: &Path) -> u64 {
    app.document_state
        .board_engine(path)
        .expect("open")
        .revision()
}

fn lines_naming(mark: Option<u64>, family: &str) -> usize {
    (crate::diagnostics::entries_since(mark).entries.iter())
        .filter(|entry| entry.message.contains(family) && entry.message.contains("stroke font"))
        .count()
}

fn mark() -> Option<u64> {
    crate::diagnostics::entries_since(None)
        .entries
        .last()
        .map(|e| e.id)
}

#[test]
fn a_string_in_a_project_font_is_drawn_at_the_end_of_update_without_dirt() {
    let (mut app, path) = app_with_text("GlyphFillSans");
    carry_font(&mut app, "GlyphFillSans");
    let before = revision(&app, &path);

    let _task = app.update(Message::noop());

    assert!(glyphs_drawn(&app, &path));
    assert!(
        revision(&app, &path) > before,
        "the board's copper is worked out again"
    );
    let engine = app.document_state.board_engine(&path).unwrap();
    assert!(engine.is_at_save_point(), "glyphs are never an edit");
    assert_eq!(engine.undo_len(), 0);
}

#[test]
fn an_update_that_changed_nothing_draws_nothing_again() {
    let (mut app, path) = app_with_text("GlyphOnceSans");
    carry_font(&mut app, "GlyphOnceSans");
    let _task = app.update(Message::noop());
    let after = revision(&app, &path);

    let _task = app.update(Message::noop());

    assert_eq!(revision(&app, &path), after);
}

#[test]
fn a_family_the_project_does_not_carry_draws_in_the_stroke_font_said_once() {
    let mark = mark();
    let (mut app, path) = app_with_text("GlyphAbsentSans");

    let _task = app.update(Message::noop());
    app.sync_board_glyphs();
    let _task = app.update(Message::noop());

    assert!(!glyphs_drawn(&app, &path));
    assert_eq!(lines_naming(mark, "GlyphAbsentSans"), 1);
}

#[test]
fn a_project_font_read_not_landed_yet_is_waited_for_quietly() {
    let mark = mark();
    let (mut app, path) = app_with_text("GlyphLateSans");
    let list = json!([{
        "family": "GlyphLateSans",
        "files": [{"path": FONT_FILE, "embedding": "installable"}]
    }]);
    (app.document_state.projects[0].data).restore_project_fonts_raw(Some(list));

    let _task = app.update(Message::noop());

    assert!(!glyphs_drawn(&app, &path));
    assert_eq!(lines_naming(mark, "GlyphLateSans"), 0, "not missing: owed");
    carry_font(&mut app, "GlyphLateSans");
    let _task = app.update(Message::noop());
    assert!(glyphs_drawn(&app, &path));
}
