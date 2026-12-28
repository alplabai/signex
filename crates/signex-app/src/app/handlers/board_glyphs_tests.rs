//! #4383: board strings in a project font get their glyphs at the end of
//! update, from the faces the project's font read kept; a family the
//! project does not carry draws in the stroke font and is said once. The
//! face is one the app already ships; no font is added for the tests.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use signex_types::pcb::{BoardText, PcbBoard, Point};
use signex_types::pcb_text_face::GlyphMiss;
use uuid::Uuid;

use crate::app::agent::tests::app_at_work;
use crate::app::{Message, Signex};

const ROBOTO: &[u8] = include_bytes!("../../../assets/fonts/Roboto-Regular.ttf");
const TEXT: u128 = 0x40;

/// Roboto's file as Add font file names it.
fn font_file() -> String {
    format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(ROBOTO)
    )
}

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

/// The fixture project with `family` on a board string, open in its tab
/// as the board `stem`.
fn app_with_text(family: &str, stem: &str) -> (Signex, PathBuf) {
    let mut app = app_at_work();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let file = format!("{stem}.snxpcb");
    let path = dir.join(&file);
    app.document_state.projects[0].data.pcb_file = Some(file);
    app.open_pcb_tab(path.clone(), "board".into(), board(family));
    (app, path)
}

/// The project lists Roboto's file under `family` and its font read kept
/// the file's faces.
fn carry_font(app: &mut Signex, family: &str) {
    let list = json!([{
        "family": family,
        "files": [{"path": font_file(), "embedding": "installable"}]
    }]);
    let project = &mut app.document_state.projects[0];
    project.data.restore_project_fonts_raw(Some(list));
    let dir = project.dir().to_path_buf();
    let faces = vec![(
        font_file(),
        pcb_geom::project_faces(&font_file(), Arc::new(ROBOTO.to_vec())),
    )];
    let read = crate::app::core::board_faces::ListedRead::Verified;
    let listing = [(font_file(), (vec![pcb_geom::listed_family(family)], read))];
    (app.document_state).keep_board_faces(&dir, &faces, listing.into_iter().collect());
}

fn glyphs_drawn(app: &Signex, path: &Path) -> bool {
    let board = app.document_state.pcb_board(path).expect("the board");
    board.texts[0].glyphs().is_some()
}

fn miss(app: &Signex, path: &Path) -> Option<GlyphMiss> {
    let board = app.document_state.pcb_board(path).expect("the board");
    board.texts[0].glyph_miss().cloned()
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
    let (mut app, path) = app_with_text("Roboto", "fill");
    carry_font(&mut app, "Roboto");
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
    let (mut app, path) = app_with_text("Roboto", "once");
    carry_font(&mut app, "Roboto");
    let _task = app.update(Message::noop());
    let after = revision(&app, &path);

    let _task = app.update(Message::noop());

    assert_eq!(revision(&app, &path), after);
}

/// Review #4383 round 2, R5: a string whose ink the geometry refuses (an
/// inverted margin out of bounds, read from a file) draws nothing, so
/// Messages says why, once.
#[test]
fn a_string_whose_ink_is_refused_is_said_once_in_messages() {
    let mark = mark();
    let mut app = app_at_work();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let path = dir.join("refused.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("refused.snxpcb".into());
    let mut board = board("unused");
    let text = &mut board.texts[0];
    text.face.font = None;
    text.face.inverted = true;
    text.face.inverted_margin = Some(500.0);
    app.open_pcb_tab(path, "board".into(), board);

    let _task = app.update(Message::noop());
    let _task = app.sync_board_glyphs();
    let _task = app.update(Message::noop());

    let id = Uuid::from_u128(TEXT).to_string();
    let lines = (crate::diagnostics::entries_since(mark).entries.iter())
        .filter(|entry| {
            entry.message.contains(&id)
                && entry.message.contains("is not drawn")
                && entry.message.contains("inverted margin")
        })
        .count();
    assert_eq!(lines, 1);
}

/// Review #4383 round 4, U2: a string placed where its line reaches past
/// the coordinate range is said in Messages, not left to draw nothing.
#[test]
fn a_string_reaching_past_the_range_is_said_in_messages() {
    let mark = mark();
    let mut app = app_at_work();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let path = dir.join("far.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("far.snxpcb".into());
    let mut board = board("unused");
    let text = &mut board.texts[0];
    text.face.font = None;
    text.position.x = 999_999.0;
    app.open_pcb_tab(path, "board".into(), board);

    let _task = app.update(Message::noop());
    let _task = app.sync_board_glyphs();
    let _task = app.update(Message::noop());

    let id = Uuid::from_u128(TEXT).to_string();
    let lines = (crate::diagnostics::entries_since(mark).entries.iter())
        .filter(|entry| entry.message.contains(&id) && entry.message.contains("coordinate range"))
        .count();
    assert_eq!(lines, 1);
}

#[test]
fn a_family_the_project_does_not_carry_draws_in_the_stroke_font_said_once() {
    let mark = mark();
    let (mut app, path) = app_with_text("GlyphAbsentSans", "absent");

    let _task = app.update(Message::noop());
    let _task = app.sync_board_glyphs();
    let _task = app.update(Message::noop());

    assert!(!glyphs_drawn(&app, &path));
    assert_eq!(miss(&app, &path), Some(GlyphMiss::NotInProject));
    assert_eq!(lines_naming(mark, "GlyphAbsentSans"), 1);
}

#[test]
fn a_project_font_read_not_landed_yet_is_waited_for_quietly() {
    let mark = mark();
    let (mut app, path) = app_with_text("Roboto", "late");
    let list = json!([{
        "family": "Roboto",
        "files": [{"path": font_file(), "embedding": "installable"}]
    }]);
    (app.document_state.projects[0].data).restore_project_fonts_raw(Some(list));

    let _task = app.update(Message::noop());

    assert!(!glyphs_drawn(&app, &path));
    assert_eq!(miss(&app, &path), Some(GlyphMiss::FontsLoading));
    assert_eq!(
        lines_naming(mark, "Board strings in Roboto"),
        0,
        "not missing: owed"
    );
    carry_font(&mut app, "Roboto");
    let _task = app.update(Message::noop());
    assert!(glyphs_drawn(&app, &path));
}

/// Review #4383 item 3: a file listed under a name it does not register
/// itself is not drawn from, whatever the list says.
#[test]
fn a_file_listed_under_a_name_it_does_not_register_is_not_drawn_from() {
    let (mut app, path) = app_with_text("GlyphRenamedSans", "renamed");
    carry_font(&mut app, "GlyphRenamedSans");

    let _task = app.update(Message::noop());

    assert!(!glyphs_drawn(&app, &path));
    assert_eq!(miss(&app, &path), Some(GlyphMiss::NotInProject));
}

/// Review #4383 item 2: a font that leaves the project while the board is
/// open takes its glyphs with it on the next pass.
#[test]
fn a_font_removed_while_the_board_is_open_draws_in_the_stroke_font() {
    let (mut app, path) = app_with_text("Roboto", "removed");
    carry_font(&mut app, "Roboto");
    let _task = app.update(Message::noop());
    assert!(glyphs_drawn(&app, &path));

    // The project's font list no longer has the file: the next read lands
    // with nothing on disk for it.
    let dir = app.document_state.projects[0].dir().to_path_buf();
    (app.document_state).keep_board_faces(&dir, &[], Default::default());
    let _task = app.update(Message::noop());

    assert!(!glyphs_drawn(&app, &path));
    assert_eq!(miss(&app, &path), Some(GlyphMiss::NotInProject));
}

/// Review #4383 item 7: the glyph pass changes no content, so a save
/// taken before it lands clean and the board is not left dirty.
#[test]
fn a_save_taken_before_the_glyph_pass_lands_clean() {
    let (mut app, path) = app_with_text("Roboto", "saved");
    carry_font(&mut app, "Roboto");
    let taken = (app.document_state.pcb_revisions.get(&path).copied()).unwrap_or(0);

    let _task = app.update(Message::noop());
    assert!(glyphs_drawn(&app, &path));

    assert!(app.document_state.board_save_landed(&path, taken));
}
