//! #4383: which project face a board string is drawn in. The face is one
//! the app already ships; no font is added for the tests.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use pcb_geom::{FaceLookup, FaceWanted};

use super::{BoardFaces, ListedRead, Listing};

const ROBOTO: &[u8] = include_bytes!("../../../../assets/fonts/Roboto-Regular.ttf");

/// Roboto's file as Add font file names it.
fn roboto_file() -> String {
    format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(ROBOTO)
    )
}

/// The project's listing: `file` under `family`.
fn listing(file: &str, family: &str, read: ListedRead) -> Listing {
    let families = vec![pcb_geom::listed_family(family)];
    BTreeMap::from([(file.to_string(), (families, read))])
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
    let listed = listing(&file, " Roboto ", ListedRead::Verified);
    faces.keep_read(dir, &[(file.clone(), of_file)], listed);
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
    faces.keep_read(
        dir,
        &[],
        listing(&roboto_file(), "Roboto", ListedRead::Kept),
    );
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("roboto", false)),
        FaceLookup::Ready(_)
    ));
}

/// Another project's file under the same hash name that gives no faces
/// (it fails the hash check) cannot replace the faces already kept, nor
/// borrow them (review #4383 round 3, T2): that project draws in the
/// stroke font, on this read and on the next, which does not read the
/// refused file again.
#[test]
fn a_file_failing_its_hash_in_another_project_neither_replaces_nor_borrows() {
    let dir = Path::new("/p");
    let mut faces = faces_with_roboto(dir);
    let other = Path::new("/q");
    let file = roboto_file();
    faces.keep_read(
        other,
        &[(file.clone(), Vec::new())],
        listing(&file, "Roboto", ListedRead::Faceless),
    );
    assert!(matches!(roboto_in(&faces, dir), FaceLookup::Ready(_)));
    assert!(matches!(roboto_in(&faces, other), FaceLookup::Missing));
    faces.keep_read(other, &[], listing(&file, "Roboto", ListedRead::Unread));
    assert!(matches!(roboto_in(&faces, other), FaceLookup::Missing));
}

/// What a board of the project at `project` finds for regular Roboto.
fn roboto_in<'f>(faces: &'f BoardFaces, project: &Path) -> FaceLookup<'f> {
    faces.lookup(Some(project), &wanted("roboto", false))
}

/// A file this project verified before and does not read again (refused
/// by the fonts tab for a held name, say) still draws.
#[test]
fn a_file_verified_by_an_earlier_read_still_draws_unread() {
    let dir = Path::new("/p");
    let mut faces = faces_with_roboto(dir);
    faces.keep_read(
        dir,
        &[],
        listing(&roboto_file(), "Roboto", ListedRead::Unread),
    );
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("roboto", false)),
        FaceLookup::Ready(_)
    ));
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

/// #4408: from a font added to the list until the read of the new list
/// lands, the project's families are not known yet (not missing), for the
/// boards and for a board read from disk; every board is due again when the
/// list moves; a read of the new list ends the wait.
#[test]
fn a_family_just_added_waits_for_the_read_of_the_new_list() {
    use super::{DiskBoardFaces, ListedFonts};
    let dir = Path::new("/p");
    let mut faces = faces_with_roboto(dir);
    let roboto: ListedFonts = [("roboto".to_string(), roboto_file())].into();
    faces.note_read_for(dir, roboto.clone());
    faces.note_listed(dir, roboto.clone());
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("house", false)),
        FaceLookup::Missing
    ));
    faces.note_synced(Path::new("/p/b.snxpcb"), 1);

    let mut added = roboto.clone();
    added.insert(("house".to_string(), "assets/fonts/house.ttf".to_string()));
    faces.note_listed(dir, added.clone());
    assert!(
        faces.is_due(Path::new("/p/b.snxpcb"), 1),
        "boards are due again"
    );
    for family in ["house", "roboto"] {
        assert!(
            matches!(
                faces.lookup(Some(dir), &wanted(family, false)),
                FaceLookup::Unknown
            ),
            "{family} waits for the read"
        );
    }
    assert!(matches!(faces.capture(Some(dir)), DiskBoardFaces::Unread));

    // The read of the new list landed, without the new file's faces.
    faces.keep_read(
        dir,
        &[],
        listing(&roboto_file(), "Roboto", ListedRead::Kept),
    );
    faces.note_read_for(dir, added);
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("house", false)),
        FaceLookup::Missing
    ));
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("roboto", false)),
        FaceLookup::Ready(_)
    ));
    assert!(matches!(faces.capture(Some(dir)), DiskBoardFaces::Read(_)));
}

/// #4408 review: a list emptied while its boards draw from no file starts
/// no read, so it does not wait; emptied while they still draw from one,
/// it waits for the read that forgets the faces.
#[test]
fn an_emptied_list_waits_only_while_its_boards_draw_from_a_file() {
    use super::ListedFonts;
    let dir = Path::new("/p");
    let gone: ListedFonts = [("house".to_string(), "assets/fonts/x.ttf".to_string())].into();
    let mut faces = BoardFaces::default();
    faces.keep_read(dir, &[], Listing::new());
    faces.note_read_for(dir, gone.clone());
    faces.note_listed(dir, gone.clone());
    faces.note_listed(dir, ListedFonts::new());
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("house", false)),
        FaceLookup::Missing
    ));

    let mut drawing = faces_with_roboto(dir);
    let roboto: ListedFonts = [("roboto".to_string(), roboto_file())].into();
    drawing.note_read_for(dir, roboto.clone());
    drawing.note_listed(dir, roboto);
    drawing.note_listed(dir, ListedFonts::new());
    assert!(matches!(
        drawing.lookup(Some(dir), &wanted("roboto", false)),
        FaceLookup::Unknown
    ));
}

/// #4408: a project whose list never moved past a read, or that has had
/// no read with the list recorded, does not wait.
#[test]
fn a_list_with_no_read_recorded_does_not_wait() {
    let dir = Path::new("/p");
    let mut faces = faces_with_roboto(dir);
    faces.note_listed(dir, [("house".to_string(), "x".to_string())].into());
    assert!(matches!(
        faces.lookup(Some(dir), &wanted("roboto", false)),
        FaceLookup::Ready(_)
    ));
}
