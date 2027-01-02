//! The order the end of a document's save is settled in. `/w/foo` is a
//! project's folder that lists two sheets in `sub`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use signex_engine::Engine;
use signex_types::image_asset::PendingImageCopy;
use signex_types::schematic::{Point, SchDrawing, SchImage, SchematicSheet};

use super::{DocumentLanding, LandingAnswers, WrittenDocument};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{CommitBytes, DocumentState, SaveEnd, StepLease};
use crate::persist::{ContentHash, DiskDrift, SaveOutcome};

const PROJECT: &str = "/w/foo";
const SHEET: &str = "/w/foo/sub/a.snxsch";
const NEW: &str = "/w/foo/sub/new.snxsch";

/// The sheet [`SHEET`], read from its file and unsaved since, which shows the
/// picture `p.png`.
struct Scene {
    docs: DocumentState,
    lease: StepLease,
    /// The documents the lease was asked about.
    asked: RefCell<Vec<PathBuf>>,
}

fn scene() -> Scene {
    let listed = ["sub/a.snxsch", "sub/b.snxsch"];
    let mut docs = app_workspace(PROJECT, &listed).document_state;
    let at = Point::new(10.0, 10.0);
    let id = uuid::Uuid::now_v7();
    let image = SchImage::new(id, at, (4.0, 2.0), "p.png".into(), "h".into());
    let sheet = SchematicSheet {
        drawings: vec![SchDrawing::Image(image)],
        ..Default::default()
    };
    let engine = Engine::new(sheet).expect("the sheet opens");
    docs.insert_engine(SHEET.into(), engine);
    docs.mark_installed_engine_saved(Path::new(SHEET), true);
    docs.mark_document_dirty(Path::new(SHEET));
    let scene = Scene {
        docs,
        lease: StepLease::Granted,
        asked: RefCell::default(),
    };
    assert!(scene.is_at_save_point() && scene.is_unsaved());
    scene
}

fn picture(root: &str) -> PendingImageCopy {
    PendingImageCopy {
        root: root.into(),
        file: "p.png".into(),
        hash: "h".into(),
        bytes: Arc::from([1_u8].as_slice()),
    }
}

fn written() -> Result<SaveOutcome, String> {
    Ok(SaveOutcome::Written)
}

impl Scene {
    fn revision(&self) -> u64 {
        self.docs.engines[Path::new(SHEET)].revision()
    }

    fn land_at(
        &mut self,
        revision: u64,
        save_as_to: Option<&str>,
        result: Result<SaveOutcome, String>,
    ) -> DocumentLanding {
        let path = Path::new(save_as_to.unwrap_or(SHEET));
        let job = self.docs.begin_store_job(path, b"new".to_vec(), None);
        let written = WrittenDocument {
            path: path.to_path_buf(),
            save_as_from: save_as_to.map(|_| SHEET.into()),
            revision,
            saved: CommitBytes {
                bytes: Arc::new(b"new".to_vec()),
                sequence: job.sequence(),
                asked_by: None,
            },
        };
        let (asked, answer) = (&self.asked, self.lease);
        let lease = |_: &DocumentState, path: &Path| {
            asked.borrow_mut().push(path.to_path_buf());
            answer
        };
        let answers = LandingAnswers {
            now: SystemTime::UNIX_EPOCH,
            lease: &lease,
            undocked: &HashSet::from([PathBuf::from(SHEET)]),
        };
        self.docs.land_document_save(&written, result, &answers)
    }

    fn land(&mut self, result: Result<SaveOutcome, String>) -> DocumentLanding {
        self.land_at(self.revision(), None, result)
    }

    fn is_unsaved(&self) -> bool {
        self.docs.is_document_dirty(Path::new(SHEET))
    }

    /// Whether an undo back to here would read clean.
    fn is_at_save_point(&self) -> bool {
        self.docs.engines[Path::new(SHEET)].is_at_save_point()
    }

    fn baseline(&self) -> Option<ContentHash> {
        self.docs.document_saves.baseline(Path::new(SHEET))
    }
}

/// Whether a plain save landed, clean or not, and what it left unwritten.
fn saved(landing: DocumentLanding) -> (bool, Vec<PathBuf>) {
    match landing {
        DocumentLanding::Saved {
            is_clean,
            unwritten,
        } => (is_clean, unwritten),
        _ => panic!("it is in its own file"),
    }
}

#[test]
fn a_save_that_landed_as_the_sheet_is_leaves_it_clean() {
    let mut s = scene();
    let engine = s.docs.engines.get_mut(Path::new(SHEET));
    engine.expect("open").forget_save_point();
    let landing = s.land(written());
    assert_eq!(saved(landing), (true, vec![]));
    assert!(!s.is_unsaved());
    assert!(s.is_at_save_point());
    assert_eq!(s.baseline(), Some(ContentHash::of(b"new")));
    assert!(s.asked.borrow().is_empty(), "no project follows it");
}

/// Later saves compare with the file as it is now, whatever the sheet holds.
#[test]
fn a_sheet_edited_while_it_was_written_stays_unsaved() {
    let mut s = scene();
    let landing = s.land_at(s.revision() + 1, None, written());
    assert_eq!(saved(landing), (false, vec![]));
    assert!(s.is_unsaved());
    assert!(!s.is_at_save_point(), "no step leads back to the file");
    assert_eq!(s.baseline(), Some(ContentHash::of(b"new")));
}

/// Should the mark have been cleared during the write, the landing of an older
/// snapshot sets it again.
#[test]
fn the_landing_of_an_older_snapshot_marks_a_clean_sheet_unsaved_again() {
    let mut s = scene();
    s.docs.mark_document_clean(Path::new(SHEET));
    assert!(!s.is_unsaved());
    let landing = s.land_at(s.revision() + 1, None, written());
    assert_eq!(saved(landing), (false, vec![]));
    assert!(s.is_unsaved());
}

/// It is what was written, so its history records it; it is no saved work
/// while the picture is missing beside it.
#[test]
fn a_sheet_that_owes_a_picture_is_recorded_and_stays_unsaved() {
    let mut s = scene();
    s.docs.owe_image_copy(picture(PROJECT));
    let landing = s.land(written());
    assert_eq!(saved(landing), (true, vec![]));
    assert!(s.is_unsaved());
}

/// The mark a landed save clears is set again by what the sheet still owes.
#[test]
fn a_sheet_marked_clean_is_unsaved_again_for_the_picture_it_owes() {
    let mut s = scene();
    s.docs.mark_document_clean(Path::new(SHEET));
    s.docs.owe_image_copy(picture(PROJECT));
    drop(s.land(written()));
    assert!(s.is_unsaved());
}

#[test]
fn a_save_a_newer_one_passed_names_the_spelling_it_left_unwritten() {
    let mut s = scene();
    let DocumentLanding::NotWritten { end, unwritten } = s.land(Ok(SaveOutcome::Superseded)) else {
        panic!("nothing of it is on disk");
    };
    assert!(matches!(end, SaveEnd::Superseded));
    assert_eq!(unwritten, [PathBuf::from(SHEET)]);
    assert!(s.is_unsaved());
    assert_eq!(s.baseline(), None);
}

/// The sheet is marked clean first: a loser of the same sheet is named only
/// while it is still modified.
#[test]
fn a_loser_its_winner_saved_is_not_named() {
    let mut s = scene();
    (s.docs.document_saves).defer_superseded(SHEET.into());
    let landing = s.land(written());
    assert_eq!(saved(landing), (true, vec![]));

    let mut s = scene();
    (s.docs.document_saves).defer_superseded(SHEET.into());
    let landing = s.land_at(s.revision() + 1, None, written());
    assert_eq!(saved(landing), (false, vec![PathBuf::from(SHEET)]));
}

#[test]
fn a_save_that_did_not_land_changes_neither_the_mark_nor_the_comparison() {
    for result in [
        Ok(SaveOutcome::DiskChanged(DiskDrift::Changed)),
        Err("disk full".to_string()),
    ] {
        let mut s = scene();
        let landing = s.land(result);
        let DocumentLanding::NotWritten { unwritten, .. } = landing else {
            panic!("nothing of it is on disk");
        };
        assert!(unwritten.is_empty());
        assert!(s.is_unsaved());
        assert!(s.is_at_save_point(), "the file is as it was");
        assert_eq!(s.baseline(), None);
        assert!((s.docs.document_saves.failure(Path::new(SHEET))).is_some());
    }
}

/// Released whether or not the copy was written: a later Save As to the same
/// file must not find them.
#[test]
fn a_save_as_releases_the_pictures_it_landed_whatever_its_end() {
    for result in [written(), Err("disk full".to_string())] {
        let mut s = scene();
        (s.docs).keep_save_as_landed_copy(NEW.into(), picture(PROJECT));
        let is_written = result.is_ok();
        let landing = s.land_at(s.revision(), Some(NEW), result);
        let released = match landing {
            DocumentLanding::Copied { pictures, .. } => Some(pictures),
            _ => None,
        };
        assert_eq!(released, is_written.then(|| vec![picture(PROJECT)]));
        assert!(s.docs.save_as_landed_copies.is_empty());
    }
}

/// Their folder is taken before the project's entry moves, from one answer
/// for the project file alone; a copy that was not written asks nothing.
#[test]
fn a_save_as_takes_the_folder_of_its_pictures_while_the_project_lists_the_sheet() {
    let beside = Path::new("/w/foo/sub");
    for (lease, want) in [
        (StepLease::Granted, Path::new(PROJECT)),
        (StepLease::Held, beside),
    ] {
        let mut s = scene();
        s.lease = lease;
        let landing = s.land_at(s.revision(), Some(NEW), written());
        let DocumentLanding::Copied { picture_root, .. } = landing else {
            panic!("the copy is on disk");
        };
        assert_eq!(picture_root, want);
        assert_eq!(s.asked.take(), [s.docs.projects[0].path.clone()]);
        assert!(s.is_unsaved(), "its kind says what the open sheet does");
    }

    let mut s = scene();
    drop(s.land_at(s.revision(), Some(NEW), Err("disk full".into())));
    assert!(s.asked.borrow().is_empty());
}

#[test]
fn a_save_as_that_owes_a_picture_leaves_the_sheet_unsaved() {
    let mut s = scene();
    let sheet = Path::new(SHEET);
    s.docs.mark_document_clean(sheet);
    s.docs.owe_image_copy(picture("/w/foo/sub"));
    let elsewhere = s.docs.settle_landed_save(sheet, Path::new(PROJECT));
    assert!(elsewhere.is_empty());
    assert!(!s.is_unsaved(), "it is owed in another folder");
    drop(s.docs.settle_landed_save(sheet, Path::new("/w/foo/sub")));
    assert!(s.is_unsaved());
}
