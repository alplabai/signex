//! #4383: Compare with board draws a TrueType string of the board it reads
//! from disk from the project's fonts, as the open board does.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_gerber::DifferenceKind;
use signex_types::pcb::{BoardText, PcbBoard, Point};
use uuid::Uuid;

use super::fixtures_tests::{BOARD_NAME, package_of, save_board, written_board};
use super::run::{self, BoardSource, CompareFailure, CompareRun};
use super::update::{candidate_faces, job_of};
use crate::app::Signex;
use crate::app::command::project_name_tests::project_app;
use crate::app::gerber_viewer::state::OpenPackage;

const ROBOTO: &[u8] = include_bytes!("../../../../assets/fonts/Roboto-Regular.ttf");

/// The written board with "WWWW" in Roboto on top copper.
fn board_with_string() -> PcbBoard {
    let mut board = written_board();
    let mut text = BoardText {
        uuid: Uuid::from_u128(0x40),
        text: "WWWW".into(),
        position: Point::new(15.0, 5.0),
        layer: "TopCopper".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        mirrored: None,
        drawn_glyphs: None,
    };
    text.face.font = Some("Roboto".into());
    board.texts.push(text);
    board
}

/// The project at `dir` lists Roboto and `board_with_string`, saved there.
fn app_with_board(dir: &tempfile::TempDir) -> (Signex, PathBuf) {
    let mut app = project_app(dir);
    let path = save_board(dir.path(), &board_with_string());
    let file = format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(ROBOTO)
    );
    let project = &mut app.document_state.projects[0];
    project.data.pcb_file = Some(format!("{BOARD_NAME}.snxpcb"));
    project
        .data
        .restore_project_fonts_raw(Some(serde_json::json!([{
            "family": "Roboto",
            "files": [{"path": file, "embedding": "installable"}]
        }])));
    (app, path)
}

/// The project's font read lands.
fn read_fonts(app: &mut Signex) {
    let file = format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(ROBOTO)
    );
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let faces = vec![(
        file.clone(),
        pcb_geom::project_faces(&file, Arc::new(ROBOTO.to_vec())),
    )];
    let read = crate::app::core::board_faces::ListedRead::Verified;
    let listing = [(file, (vec![pcb_geom::listed_family("Roboto")], read))];
    (app.document_state).keep_board_faces(&dir, &faces, listing.into_iter().collect());
}

/// The compare of `package_of(written)` with the board at `path`, with the
/// faces the app would hand the worker.
fn compare(app: &Signex, written: &PcbBoard, path: &Path) -> Result<CompareRun, CompareFailure> {
    let open = OpenPackage::new(package_of(written), Vec::new());
    let candidates = vec![path.to_path_buf()];
    let faces = candidate_faces(&app.document_state, &candidates);
    let mut job = job_of(&open, BoardSource::search(candidates), Default::default());
    job.faces = faces;
    run::run(job)
}

#[test]
fn a_compared_boards_truetype_string_is_drawn_from_the_project_fonts() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, path) = app_with_board(&dir);
    read_fonts(&mut app);
    // The package as the open board writes it: with the glyphs.
    let mut written = board_with_string();
    let project = app.document_state.projects.first();
    app.document_state
        .disk_board_faces(project)
        .fill(&mut written);
    assert!(written.texts[0].glyphs().is_some(), "control: drawn");

    let run = compare(&app, &written, &path).expect("compared");

    assert!(run.board.board.texts[0].glyphs().is_some());
    let differences: Vec<DifferenceKind> = (run.comparison.differences.iter())
        .map(|d| d.kind)
        .filter(|kind| *kind != DifferenceKind::UnmatchedLayer)
        .collect();
    assert!(differences.is_empty(), "{differences:?}");
}

#[test]
fn a_compare_before_the_fonts_are_read_compares_nothing() {
    let dir = tempfile::tempdir().expect("a folder");
    let (app, path) = app_with_board(&dir);
    let result = compare(&app, &board_with_string(), &path);
    assert!(
        matches!(result, Err(CompareFailure::FontsNotRead { .. })),
        "{result:?}"
    );
}

/// #4408: a board in no open project has no project fonts, so a compare of
/// its TrueType strings would compare stroke text: it is refused, and the
/// sentence names the board and the reason. A loose board with only stroke
/// strings still compares.
#[test]
fn a_board_in_no_open_project_with_a_truetype_string_is_refused() {
    let dir = tempfile::tempdir().expect("a folder");
    let app = project_app(&dir);
    let loose = tempfile::tempdir().expect("a folder");
    let path = save_board(loose.path(), &board_with_string());
    assert!(
        app.document_state.board_project(&path, None).is_none(),
        "control: the board is in no open project"
    );

    let result = compare(&app, &board_with_string(), &path);

    let Err(CompareFailure::NotInProject { path: refused }) = &result else {
        panic!("refused for its project: {result:?}");
    };
    assert_eq!(refused, &path);
    let words = run::no_project_failure(refused).render(&app.ui_state.i18n);
    assert!(words.contains(BOARD_NAME), "{words}");
    assert!(words.contains("in no open project"), "{words}");

    let stroke = written_board();
    let path = save_board(loose.path(), &stroke);
    assert!(
        compare(&app, &stroke, &path).is_ok(),
        "stroke text compares"
    );
}
