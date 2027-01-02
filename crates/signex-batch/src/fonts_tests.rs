//! #4383: a batch run draws board strings in the project's fonts as the
//! app does, through the in-memory port. The face is one the app already
//! ships; no font is added for the tests.

use std::path::Path;

use serde_json::json;
use signex_types::pcb::{BoardText, PcbBoard, Point};
use signex_types::project::SetupProfile;
use uuid::Uuid;

use super::fill_board_glyphs;
use crate::project::{Project, load_project};
use crate::testing::{MemoryFiles, project_file, sheet_file};

const ROBOTO: &[u8] = include_bytes!("../../signex-app/assets/fonts/Roboto-Regular.ttf");

/// Roboto's file as Add font file names it: by its content hash.
fn font_file() -> String {
    format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(ROBOTO)
    )
}

fn board(family: &str) -> PcbBoard {
    let mut board = SetupProfile::Standard.pcb(2).new_board();
    let mut text = BoardText {
        uuid: Uuid::from_u128(7),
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
    text.face.font = Some(family.into());
    board.texts.push(text);
    board
}

/// A project listing Roboto, with its font file when `with_file`.
fn project(with_file: bool) -> (MemoryFiles, Project) {
    let mut files = MemoryFiles::new()
        .with("/work/p/p.snxprj", project_file(&["root.snxsch"], None))
        .with("/work/p/root.snxsch", sheet_file(&Default::default()));
    if with_file {
        files = files.with(&format!("/work/p/{}", font_file()), ROBOTO);
    }
    let mut project = load_project(&files, Path::new("p/p.snxprj")).expect("loads");
    let list = json!([{
        "family": "Roboto",
        "files": [{"path": font_file(), "embedding": "installable"}]
    }]);
    project.data.restore_project_fonts_raw(Some(list));
    (files, project)
}

#[test]
fn probe_a_listed_otf_is_drawn_from_its_cff_outlines() {
    let otf: &[u8] = include_bytes!("../../signex-notebook/fonts/LibertinusSerif-Regular.otf");
    let file = format!(
        "assets/fonts/{}.otf",
        signex_types::image_asset::content_hash(otf)
    );
    let (files, mut project) = project(true);
    let files = files.with(&format!("/work/p/{file}"), otf);
    project.data.restore_project_fonts_raw(Some(json!([{
        "family": "Libertinus Serif",
        "files": [{"path": file, "embedding": "installable"}]
    }])));
    let mut board = board("Libertinus Serif");
    let mut notes = Vec::new();

    fill_board_glyphs(&files, &project, &mut board, &mut notes);

    assert!(board.texts[0].glyphs().is_some());
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_string_in_a_project_font_is_drawn() {
    let (files, project) = project(true);
    let mut board = board("roboto");
    let mut notes = Vec::new();

    fill_board_glyphs(&files, &project, &mut board, &mut notes);

    assert!(board.texts[0].glyphs().is_some());
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_family_the_project_does_not_carry_is_noted_in_its_own_spelling() {
    let (files, project) = project(true);
    let mut board = board("Other Sans");
    let mut notes = Vec::new();

    fill_board_glyphs(&files, &project, &mut board, &mut notes);

    assert!(board.texts[0].glyphs().is_none());
    assert_eq!(notes.len(), 1);
    assert!(
        notes[0].contains("Other Sans") && notes[0].contains("stroke font"),
        "{notes:?}"
    );
}

#[test]
fn a_listed_font_file_that_is_not_there_draws_in_the_stroke_font() {
    let (files, project) = project(false);
    let mut board = board("Roboto");
    let mut notes = Vec::new();

    fill_board_glyphs(&files, &project, &mut board, &mut notes);

    assert!(board.texts[0].glyphs().is_none());
    assert_eq!(notes.len(), 1, "{notes:?}");
}

/// Review #4383 item 4: strings past one pass's point budget are drawn by
/// the next passes, with no note.
#[test]
fn strings_past_one_passs_budget_are_drawn_by_the_next() {
    let (files, project) = project(true);
    let mut board = board("Roboto");
    let first = board.texts[0].clone();
    board.texts.clear();
    for i in 0..60u128 {
        let mut text = first.clone();
        text.uuid = Uuid::from_u128(100 + i);
        text.text = "W".repeat(400);
        board.texts.push(text);
    }
    let mut notes = Vec::new();

    fill_board_glyphs(&files, &project, &mut board, &mut notes);

    assert!(board.texts.iter().all(|t| t.glyphs().is_some()));
    assert!(notes.is_empty(), "{notes:?}");
}

/// Review #4383 round 2, R2: a board that takes several passes says a
/// missing family once, not once per pass.
#[test]
fn a_missing_family_is_noted_once_over_several_passes() {
    let (files, project) = project(true);
    let mut board = board("Other Sans");
    let first = board.texts[0].clone();
    for i in 0..60u128 {
        let mut text = first.clone();
        text.uuid = Uuid::from_u128(100 + i);
        text.text = "W".repeat(400);
        text.face.font = Some("Roboto".into());
        board.texts.push(text);
    }
    let mut notes = Vec::new();

    fill_board_glyphs(&files, &project, &mut board, &mut notes);

    assert!(board.texts[1..].iter().all(|t| t.glyphs().is_some()));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("Other Sans"), "{notes:?}");
}
