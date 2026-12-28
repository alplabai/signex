//! #4383: which project face a board string is drawn in. The face is one
//! the app already ships; no font is added for the tests.

use std::path::Path;

use pcb_geom::{FaceLookup, FaceWanted};

use super::{BoardFaces, ProjectFace};

const ROBOTO: &[u8] = include_bytes!("../../../assets/fonts/Roboto-Regular.ttf");

fn wanted(family: &str, bold: bool) -> FaceWanted {
    FaceWanted {
        family: family.into(),
        bold,
        italic: false,
    }
}

fn faces_with_roboto(dir: &Path) -> BoardFaces {
    let mut faces = BoardFaces::default();
    let face = ProjectFace::checked(ROBOTO, 0, &[" Roboto ".to_string()]).expect("a font");
    faces.keep_read(dir, &[("r.ttf".into(), face)], ["r.ttf".to_string()]);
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
    faces.keep_read(dir, &[], Vec::<String>::new());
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

#[test]
fn a_missing_family_is_said_once_per_board() {
    let mut faces = BoardFaces::default();
    let board = Path::new("/p/b.snxpcb");
    assert!(faces.first_missing_note(board, "x"));
    assert!(!faces.first_missing_note(board, "x"));
    assert!(faces.first_missing_note(Path::new("/p/c.snxpcb"), "x"));
}
