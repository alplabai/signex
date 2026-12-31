//! #4383: which project face a board string is drawn in. The face is one
//! the app already ships; no font is added for the tests.

use std::collections::{BTreeMap, BTreeSet};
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
    // The export checks the font read makes of each face (#4410).
    let checks: Vec<_> = (of_file.iter())
        .map(|face| {
            (
                face.face.id().clone(),
                signex_output::check_export_face(&face.face),
            )
        })
        .collect();
    let listed = listing(&file, " Roboto ", ListedRead::Verified);
    faces.keep_read(dir, &[(file.clone(), of_file)], listed);
    faces.keep_export_checks(&checks);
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

/// #4410: a schematic export draws only from a file the fonts tab
/// accepted for the family; one it refused (Roboto is bundled) is not used.
#[test]
fn a_schematic_export_draws_only_from_files_the_fonts_tab_accepted() {
    let dir = Path::new("/p");
    let faces = faces_with_roboto(dir);
    let accepted = |files: &[String]| -> BTreeMap<String, BTreeSet<String>> {
        BTreeMap::from([(
            pcb_geom::listed_family("Roboto"),
            files.iter().cloned().collect(),
        )])
    };

    // Every family counts as used here.
    let all = |_: &str| true;
    let refused = faces.export_faces(dir, &BTreeMap::new(), all);
    assert!(refused.is_empty(), "a refused file is not drawn");
    assert_eq!(refused.undrawn("Roboto"), None, "nor reported");
    assert!(faces.export_faces(dir, &accepted(&[]), all).is_empty());
    assert!(
        !faces
            .export_faces(dir, &accepted(&[roboto_file()]), all)
            .is_empty()
    );
    assert!(
        (faces.export_faces(Path::new("/q"), &accepted(&[roboto_file()]), all)).is_empty(),
        "a project whose read has not landed exports as before"
    );
}

/// #4410: a face whose export check the read has not kept yet is not
/// drawn: the export draws as before rather than check it in `update`.
#[test]
fn a_face_with_no_stored_export_check_is_not_drawn() {
    let dir = Path::new("/p");
    let mut faces = BoardFaces::default();
    let file = roboto_file();
    let of_file = pcb_geom::project_faces(&file, Arc::new(ROBOTO.to_vec()));
    let listed = listing(&file, "Roboto", ListedRead::Verified);
    faces.keep_read(dir, &[(file.clone(), of_file)], listed);
    let accepted = BTreeMap::from([(pcb_geom::listed_family("Roboto"), BTreeSet::from([file]))]);

    let unchecked = faces.export_faces(dir, &accepted, |_| true);
    assert!(unchecked.is_empty());
    assert_eq!(unchecked.undrawn("Roboto"), None, "nor said");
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
