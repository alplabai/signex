//! Each question about a picture a sheet still owes, with both answers.
//! `/w/foo` is a project's folder, `/x` a loose sheet's.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_engine::Engine;
use signex_types::image_asset::{ImageReadError, PendingImageCopy};
use signex_types::schematic::{Point, SchDrawing, SchImage, SchematicSheet};

use super::{AfterCopy, CopyEnd, SavedSheet, after_copy};
use crate::app::core::pasted_picture::PastedPicture;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::images::tests_symbol::sheet_with_part;
use crate::app::state::{AfterPastedRead, DocumentState, StepLease};

const SHEET: &str = "/w/foo/a.snxsch";
const OTHER: &str = "/w/foo/b.snxsch";
const LOOSE: &str = "/x/c.snxsch";
const PROJECT: &str = "/w/foo";

fn docs() -> DocumentState {
    app_workspace(PROJECT, &["a.snxsch", "b.snxsch"]).document_state
}

fn image(file: &str) -> SchImage {
    let at = Point::new(10.0, 10.0);
    SchImage::new(
        uuid::Uuid::now_v7(),
        at,
        (4.0, 2.0),
        file.into(),
        "h".into(),
    )
}

/// Open the sheet at `path` with an image of each of `files`.
fn open(docs: &mut DocumentState, path: &str, files: &[&str]) {
    let sheet = SchematicSheet {
        drawings: (files.iter())
            .map(|file| SchDrawing::Image(image(file)))
            .collect(),
        ..Default::default()
    };
    let engine = Engine::new(sheet).expect("the sheet opens");
    docs.engines.insert(path.into(), engine);
}

fn copy(root: &str, file: &str) -> PendingImageCopy {
    PendingImageCopy {
        root: root.into(),
        file: file.into(),
        hash: "h".into(),
        bytes: Arc::from([1_u8].as_slice()),
    }
}

fn pasted(sources: &[&str]) -> PastedPicture {
    PastedPicture {
        sheet: SHEET.into(),
        root: PROJECT.into(),
        file: "p.png".into(),
        hash: "h".into(),
        sources: (sources.iter())
            .map(|root| (PathBuf::from(root), PathBuf::from(LOOSE)))
            .collect(),
        started: true,
    }
}

fn saved<'a>(source: &'a str, root: &'a str) -> SavedSheet<'a> {
    SavedSheet {
        source: Path::new(source),
        root: Path::new(root),
    }
}

fn is_dirty(docs: &DocumentState, path: &str) -> bool {
    docs.is_document_dirty(Path::new(path))
}

#[test]
fn a_sheets_pictures_belong_to_its_project_or_to_its_own_folder() {
    let mut docs = docs();
    open(&mut docs, SHEET, &[]);
    open(&mut docs, LOOSE, &[]);

    assert_eq!(docs.image_root(Path::new(SHEET)), Path::new(PROJECT));
    assert_eq!(docs.image_root(Path::new(LOOSE)), Path::new("/x"));
    let roots = docs.image_roots();
    assert_eq!(roots[Path::new(SHEET)], Path::new(PROJECT));
    assert_eq!(roots[Path::new(LOOSE)], Path::new("/x"));
}

/// A Save As beside a listed sheet, in a folder of the project: its pictures
/// go to the project's folder, which the new file joins once it landed. Held,
/// the project does not follow, and they go beside the copy (#3275).
#[test]
fn a_save_as_beside_a_listed_sheet_takes_its_pictures_to_the_project() {
    let docs = app_workspace(PROJECT, &["sub/a.snxsch", "sub/b.snxsch"]).document_state;
    let source = Path::new("/w/foo/sub/a.snxsch");
    let target = Path::new("/w/foo/sub/new.snxsch");
    let root = |to: &Path, lease| docs.image_root_of_save(source, to, lease);

    let follows = docs.project_followed_by_save(source, target);
    assert_eq!(follows.map(|p| p.id), Some(docs.projects[0].id));
    assert_eq!(root(target, StepLease::Granted), Path::new(PROJECT));
    let beside = docs.image_root(target);
    assert_eq!(root(target, StepLease::Held), beside);
    assert_ne!(beside, Path::new(PROJECT), "control: not listed yet");
}

#[test]
fn a_save_that_changes_no_project_asks_for_none_and_follows_its_target() {
    let docs = docs();
    let source = Path::new(SHEET);
    for target in [SHEET, OTHER, LOOSE, "/w/foo/sub/a.snxsch"] {
        let target = Path::new(target);
        assert!(docs.project_followed_by_save(source, target).is_none());
        for lease in [StepLease::Granted, StepLease::Held] {
            let root = docs.image_root_of_save(source, target, lease);
            assert_eq!(root, docs.image_root(target), "{}", target.display());
        }
    }
    let unlisted = Path::new("/w/foo/loose.snxsch");
    let beside = Path::new("/w/foo/new.snxsch");
    assert!(docs.project_followed_by_save(unlisted, beside).is_none());
}

#[test]
fn a_save_takes_each_copy_its_sheet_names_once_and_into_its_own_folder() {
    let mut docs = docs();
    open(&mut docs, SHEET, &["a.png"]);
    docs.image_copies = vec![
        copy("/x", "a.png"),
        copy("/y", "a.png"),
        copy("/x", "z.png"),
    ];

    let taken = docs.image_copies_into(Path::new(SHEET), Path::new(PROJECT));
    assert_eq!(taken, [copy(PROJECT, "a.png")]);
    assert_eq!(docs.image_copies.len(), 3, "they wait until they landed");
    let closed = docs.image_copies_into(Path::new(OTHER), Path::new(PROJECT));
    assert!(closed.is_empty());
}

#[test]
fn a_project_copy_takes_what_its_open_sheets_name_as_it_waits() {
    let mut docs = docs();
    open(&mut docs, SHEET, &["a.png"]);
    open(&mut docs, OTHER, &["a.png", "b.png"]);
    docs.image_copies = vec![
        copy("/x", "a.png"),
        copy("/x", "b.png"),
        copy("/x", "z.png"),
    ];

    let taken = docs.image_copies_named_by(&[SHEET.into(), OTHER.into(), LOOSE.into()]);
    assert_eq!(taken, [copy("/x", "a.png"), copy("/x", "b.png")]);
}

#[test]
fn a_sheet_owes_a_waiting_copy_it_names_in_that_folder_only() {
    let mut docs = docs();
    open(&mut docs, SHEET, &["a.png"]);
    open(&mut docs, OTHER, &["b.png"]);
    let owes = |docs: &DocumentState, path: &str, root: &str| {
        docs.owes_image_copy(Path::new(path), Path::new(root))
    };
    assert!(!owes(&docs, SHEET, PROJECT), "nothing waits");

    docs.image_copies = vec![copy(PROJECT, "a.png")];
    assert!(owes(&docs, SHEET, PROJECT));
    assert!(!owes(&docs, SHEET, "/x"), "another folder");
    assert!(!owes(&docs, OTHER, PROJECT), "it names another picture");
    assert!(!owes(&docs, LOOSE, PROJECT), "not open");
}

#[test]
fn a_sheet_owes_a_pasted_picture_while_its_read_runs() {
    let mut docs = docs();
    open(&mut docs, SHEET, &["p.png"]);
    docs.pasted_pictures = vec![pasted(&[PROJECT])];
    assert!(docs.owes_image_copy(Path::new(SHEET), Path::new(PROJECT)));
    assert!(!docs.owes_image_copy(Path::new(SHEET), Path::new("/x")));
}

#[test]
fn a_written_sheet_stays_unsaved_only_while_it_owes_a_picture() {
    let mut docs = docs();
    open(&mut docs, SHEET, &["a.png"]);
    docs.keep_unsaved_while_copy_owed(Path::new(SHEET), Path::new(PROJECT));
    assert!(!is_dirty(&docs, SHEET));

    docs.image_copies = vec![copy(PROJECT, "a.png")];
    docs.keep_unsaved_while_copy_owed(Path::new(SHEET), Path::new(PROJECT));
    assert!(is_dirty(&docs, SHEET));
}

#[test]
fn a_copy_waits_once_and_leaves_alone() {
    let mut docs = docs();
    docs.owe_image_copy(copy(PROJECT, "a.png"));
    docs.owe_image_copy(copy(PROJECT, "a.png"));
    docs.owe_image_copy(copy("/x", "a.png"));
    assert_eq!(docs.image_copies.len(), 2);

    docs.forget_image_copy(&copy(PROJECT, "a.png"));
    assert_eq!(docs.image_copies, [copy("/x", "a.png")]);
}

#[test]
fn what_follows_a_copy_depends_on_whether_a_library_body_names_it() {
    let to = || "b.png".to_string();
    let ends = || {
        [
            CopyEnd::Written,
            CopyEnd::Renamed(to()),
            CopyEnd::NameTaken("taken"),
            CopyEnd::Failed("io"),
        ]
    };
    assert_eq!(
        ends().map(|end| after_copy(end, false)),
        [
            AfterCopy::Landed,
            AfterCopy::ImagesFollow(to()),
            AfterCopy::Owed("taken"),
            AfterCopy::Owed("io"),
        ]
    );
    assert_eq!(
        ends().map(|end| after_copy(end, true)),
        [
            AfterCopy::Landed,
            AfterCopy::NameHeld,
            AfterCopy::NameHeld,
            AfterCopy::Owed("io"),
        ]
    );
}

#[test]
fn the_saved_sheet_counts_in_the_folder_it_is_saved_into() {
    let mut docs = docs();
    open(&mut docs, SHEET, &["a.png"]);
    open(&mut docs, OTHER, &["a.png"]);
    let naming = |root: &str, of: &str| docs.sheets_naming(&saved(SHEET, root), &copy(of, "a.png"));

    let both = [PathBuf::from(SHEET), PathBuf::from(OTHER)];
    assert_eq!(naming(PROJECT, PROJECT), both);
    // A Save As of it into `/x`.
    assert_eq!(naming("/x", "/x"), [PathBuf::from(SHEET)]);
    assert_eq!(naming("/x", PROJECT), [PathBuf::from(OTHER)]);
}

#[test]
fn a_copy_that_stays_owed_makes_only_the_sheets_that_name_it_unsaved() {
    let mut docs = docs();
    open(&mut docs, SHEET, &["a.png"]);
    open(&mut docs, OTHER, &["b.png"]);
    docs.keep_image_copy_owed(&saved(SHEET, PROJECT), copy(PROJECT, "a.png"));

    assert_eq!(docs.image_copies, [copy(PROJECT, "a.png")]);
    assert!(is_dirty(&docs, SHEET));
    assert!(!is_dirty(&docs, OTHER));
}

#[test]
fn a_renamed_copy_is_owed_at_the_source_of_a_save_as_into_another_folder() {
    let mut docs = docs();
    open(&mut docs, SHEET, &["a.png"]);
    let owed = |root: &str, sheets: &[PathBuf]| {
        docs.copy_owed_at_source(&saved(SHEET, root), sheets, &copy(root, "a.png"), "b.png")
    };
    let followed = [PathBuf::from(SHEET)];
    assert_eq!(owed("/x", &followed), Some(copy(PROJECT, "b.png")));
    assert_eq!(owed(PROJECT, &followed), None, "its own folder");
    assert_eq!(owed("/x", &[OTHER.into()]), None, "its images stay");
}

#[test]
fn only_a_save_as_remembers_what_it_landed() {
    let mut docs = docs();
    let (from, to) = (Path::new(SHEET), Path::new(LOOSE));
    docs.note_save_as_landed(from, from, &copy(PROJECT, "a.png"), "a.png");
    assert!(docs.take_save_as_landed_copies(from).is_empty());

    docs.note_save_as_landed(from, to, &copy("/x", "a.png"), "b.png");
    assert_eq!(docs.take_save_as_landed_copies(to), [copy("/x", "b.png")]);
}

#[test]
fn a_landed_copy_is_owed_again_only_in_another_folder() {
    let mut docs = docs();
    let landed = vec![copy(PROJECT, "a.png"), copy("/x", "b.png")];
    docs.owe_landed_copies_at(landed, Path::new(PROJECT));
    assert_eq!(docs.image_copies, [copy(PROJECT, "b.png")]);
}

#[test]
fn only_a_library_bodys_picture_is_a_body_picture() {
    let mut docs = docs();
    open(&mut docs, SHEET, &["a.png"]);
    assert!(docs.body_pictures().is_empty());

    let engine = Engine::new(sheet_with_part(&image("p.png"), false)).expect("it opens");
    docs.engines.insert(OTHER.into(), engine);
    let bodies: Vec<_> = docs.body_pictures().into_iter().collect();
    assert_eq!(bodies, [("p.png".to_string(), "h".to_string())]);
    docs.image_copies = vec![copy(PROJECT, "p.png")];
    assert!(docs.owes_image_copy(Path::new(OTHER), Path::new(PROJECT)));
}

/// A sheet at `path` open with a part whose library body names `p.png`.
fn open_with_part(docs: &mut DocumentState, path: &str) {
    let engine = Engine::new(sheet_with_part(&image("p.png"), false)).expect("it opens");
    docs.engines.insert(path.into(), engine);
}

/// A part pasted from a sheet of another folder onto `SHEET`, which is open.
fn paste_onto_sheet(docs: &mut DocumentState) {
    open_with_part(docs, SHEET);
    let fragment = sheet_with_part(&image("p.png"), false);
    docs.note_pasted_pictures(&fragment, Path::new(SHEET));
}

#[test]
fn a_pasted_picture_is_read_from_its_own_project_first_and_noted_once() {
    let mut docs = docs();
    open_with_part(&mut docs, LOOSE);
    paste_onto_sheet(&mut docs);
    paste_onto_sheet(&mut docs);

    let [noted] = docs.pasted_pictures.as_slice() else {
        panic!("one read: {:?}", docs.pasted_pictures);
    };
    assert!(noted.owes(Path::new(PROJECT), "p.png", "h"));
    assert!(!noted.started);
    assert_eq!(
        noted.sources,
        [
            (PathBuf::from(PROJECT), PathBuf::from(SHEET)),
            (PathBuf::from("/x"), PathBuf::from(LOOSE)),
        ]
    );
    assert!(docs.image_copies.is_empty());
}

#[test]
fn a_pasted_picture_its_project_knows_needs_nothing() {
    let mut docs = docs();
    open_with_part(&mut docs, LOOSE);
    open_with_part(&mut docs, OTHER);
    paste_onto_sheet(&mut docs);
    assert!(docs.pasted_pictures.is_empty());
    assert!(docs.image_copies.is_empty());
}

#[test]
fn a_pasted_picture_still_owed_elsewhere_is_owed_here_with_no_read() {
    let mut docs = docs();
    docs.image_copies = vec![copy("/x", "p.png")];
    paste_onto_sheet(&mut docs);
    let owed = [copy("/x", "p.png"), copy(PROJECT, "p.png")];
    assert_eq!(docs.image_copies, owed);
    assert!(docs.pasted_pictures.is_empty());

    paste_onto_sheet(&mut docs);
    assert_eq!(docs.image_copies, owed, "once");
}

fn bytes() -> Arc<[u8]> {
    Arc::from([1_u8].as_slice())
}

/// A state with the sheet open and the read from `sources` running.
fn reading(sources: &[&str]) -> (DocumentState, PastedPicture) {
    let mut docs = docs();
    open(&mut docs, SHEET, &["p.png"]);
    let picture = pasted(sources);
    docs.pasted_pictures = vec![picture.clone()];
    (docs, picture)
}

#[test]
fn a_picture_read_from_another_project_is_owed_and_one_held_here_is_not() {
    let (mut docs, picture) = reading(&["/x"]);
    let after = docs.pasted_picture_landed(&picture, Ok(bytes()));
    assert!(matches!(after, AfterPastedRead::CopyOwed), "{after:?}");
    assert_eq!(docs.image_copies, [copy(PROJECT, "p.png")]);
    assert!(is_dirty(&docs, SHEET), "saved before the read landed");

    let (mut docs, picture) = reading(&[PROJECT, "/x"]);
    let after = docs.pasted_picture_landed(&picture, Ok(bytes()));
    assert!(matches!(after, AfterPastedRead::Nothing), "{after:?}");
    assert!(docs.image_copies.is_empty());
    assert!(docs.pasted_pictures.is_empty());
    assert!(!is_dirty(&docs, SHEET));
}

#[test]
fn a_failed_read_tries_the_next_source_and_then_is_missing() {
    let (mut docs, picture) = reading(&[PROJECT, "/x"]);
    let after = docs.pasted_picture_landed(&picture, Err(ImageReadError::Changed));
    assert!(matches!(after, AfterPastedRead::Nothing), "{after:?}");
    let next = &docs.pasted_pictures[0];
    assert!(!next.started, "it is read on the next request");
    assert_eq!(next.sources, pasted(&["/x"]).sources);

    let after = docs.pasted_picture_landed(&picture, Err(ImageReadError::Changed));
    let is_missing = matches!(after, AfterPastedRead::Missing(_, ImageReadError::Changed));
    assert!(is_missing, "{after:?}");
    assert!(docs.pasted_pictures.is_empty());
}

#[test]
fn a_read_for_a_closed_sheet_owes_nothing() {
    let (mut docs, picture) = reading(&["/x"]);
    docs.engines.remove(Path::new(SHEET));
    let after = docs.pasted_picture_landed(&picture, Ok(bytes()));
    assert!(matches!(after, AfterPastedRead::Nothing), "{after:?}");
    assert!(docs.image_copies.is_empty());
}
