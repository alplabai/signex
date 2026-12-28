//! #4383: which project face a board string is drawn in. The face is one
//! the app already ships; no font is added for the tests.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use pcb_geom::{FaceLookup, FaceWanted};

use super::BoardFaces;

const ROBOTO: &[u8] = include_bytes!("../../../assets/fonts/Roboto-Regular.ttf");

/// Roboto's file as Add font file names it.
fn roboto_file() -> String {
    format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(ROBOTO)
    )
}

/// The project's listing: `file` under `family`.
fn listing(file: &str, family: &str) -> BTreeMap<String, Vec<String>> {
    BTreeMap::from([(file.to_string(), vec![pcb_geom::listed_family(family)])])
}

fn wanted(family: &str, bold: bool) -> FaceWanted {
    FaceWanted {
        family: family.into(),
        bold,
        italic: false,
    }
}

fn faces_with_roboto(dir: &Path) -> BoardFaces {
    let mut faces = BoardFaces::default();
    let file = roboto_file();
    let of_file = pcb_geom::project_faces(&file, Arc::new(ROBOTO.to_vec()));
    faces.keep_read(dir, &[(file.clone(), of_file)], listing(&file, " Roboto "));
    faces
}

#[test]
fn a_project_face_is_found_by_its_family_in_any_case() {
    let dir = Path::new("/p");
    let faces = faces_with_roboto(dir);
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("roboto", false)),
        FaceLookup::Ready(_)
    ));
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("other", false)),
        FaceLookup::Missing
    ));
}

#[test]
fn a_bold_string_with_only_a_regular_face_draws_in_the_regular_one() {
    let dir = Path::new("/p");
    let faces = faces_with_roboto(dir);
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("roboto", true)),
        FaceLookup::Ready(_)
    ));
}

#[test]
fn a_project_whose_read_has_not_landed_is_waited_for_and_a_loose_board_has_none() {
    let faces = faces_with_roboto(Path::new("/p"));
    let other = Path::new("/q");
    assert!(matches!(
        faces.lookup(Some(other), &wanted("roboto", false)),
        FaceLookup::Unknown
    ));
    assert!(matches!(
        faces.lookup(None, &wanted("roboto", false)),
        FaceLookup::Missing
    ));
}

#[test]
fn a_file_the_project_no_longer_has_is_not_drawn_from() {
    let dir = Path::new("/p");
    let mut faces = faces_with_roboto(dir);
    faces.keep_read(dir, &[], BTreeMap::new());
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("roboto", false)),
        FaceLookup::Missing
    ));
}

#[test]
fn new_faces_make_every_board_due_again() {
    let dir = Path::new("/p");
    let mut faces = faces_with_roboto(dir);
    let board = Path::new("/p/b.snxpcb");
    faces.note_synced(board, 7);
    assert!(!faces.is_due(board, 7));
    assert!(faces.is_due(board, 8));
    faces.forget_project(dir);
    assert!(faces.is_due(board, 7));
}

/// Maintainer decision of 2026-12-28: the project's file is drawn from
/// even when the family is installed or another project holds the name;
/// the faces stay with the file when its project closes, so a reopened
/// project, which reads no file again, still finds them.
#[test]
fn a_reopened_project_draws_from_the_faces_its_files_gave() {
    let dir = Path::new("/p");
    let mut faces = faces_with_roboto(dir);
    faces.forget_project(dir);
    // The second read finds the file loaded and hands no new faces.
    faces.keep_read(dir, &[], listing(&roboto_file(), "Roboto"));
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("roboto", false)),
        FaceLookup::Ready(_)
    ));
}

/// Another project's file under the same hash name that gives no faces
/// (it fails the hash check) cannot replace the faces already kept.
#[test]
fn a_file_failing_its_hash_in_another_project_keeps_the_kept_faces() {
    let dir = Path::new("/p");
    let mut faces = faces_with_roboto(dir);
    let other = Path::new("/q");
    faces.keep_read(
        other,
        &[(roboto_file(), Vec::new())],
        listing(&roboto_file(), "Roboto"),
    );
    for project in [dir, other] {
        assert!(matches!(
            faces.lookup(Some(project), &wanted("roboto", false)),
            FaceLookup::Ready(_)
        ));
    }
}

#[test]
fn a_missing_family_is_said_once_per_board() {
    let mut faces = BoardFaces::default();
    let board = Path::new("/p/b.snxpcb");
    assert!(faces.first_missing_note(board, "x"));
    assert!(!faces.first_missing_note(board, "x"));
    assert!(faces.first_missing_note(Path::new("/p/c.snxpcb"), "x"));
}

/// Review #4383 round 3, T1: a note forgotten once its string draws again
/// is said again when the string is refused again.
#[test]
fn a_forgotten_note_is_said_again() {
    let mut faces = BoardFaces::default();
    let board = Path::new("/p/b.snxpcb");
    assert!(faces.first_missing_note(board, "ink:1"));
    faces.forget_note(board, "ink:1");
    assert!(faces.first_missing_note(board, "ink:1"));
    assert!(!faces.first_missing_note(board, "ink:1"));
}
