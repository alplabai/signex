//! The order a sheet's save asks its questions in, and what each answer
//! leaves as it was. The project's folder is a real one, bound; nothing is
//! written to it.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_commands::admission::Subject;
use signex_types::image_asset::{PendingImageCopy, content_hash};
use signex_types::object_id::SequentialIds;
use signex_types::schematic::{LibSymbol, Point, SchDrawing, SchImage, SchematicSheet, Symbol};
use uuid::Uuid;

use super::{PlannedSheetSave, SaveAnswers, SheetSaveWrite, copies_then_write};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::core::case_probe::CaseProbeOutcome;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::path_ops::PathOpId;
use crate::app::state::{
    CaseFold, DiskCheck, DocumentState, LeftFolders, MovedProjectDir, SaveExpect, SaveRequest,
    SaveStep, SaveTurn, StepLease, StoreAnswers,
};
use crate::persist::ContentHash;

const PICTURE: &str = "assets/images/logo.png";
const LOOSE: &str = "/loose/spellings";

/// A bound project with its sheet `a.snxsch`, which places one part whose
/// body it holds and shows one picture still waiting to be copied.
struct Scene {
    docs: DocumentState,
    asked_by: Subject,
    sheet: PathBuf,
    dir: tempfile::TempDir,
}

/// What the app answers, and which files the lease hook was asked about.
struct Answers {
    has_store: bool,
    is_binding: bool,
    left: Option<MovedProjectDir>,
    lease: StepLease,
    asked: RefCell<Vec<PathBuf>>,
}

impl Default for Answers {
    fn default() -> Self {
        Self {
            has_store: true,
            is_binding: false,
            left: None,
            lease: StepLease::Granted,
            asked: RefCell::default(),
        }
    }
}

fn sheet_with_body_and_picture() -> SchematicSheet {
    let body: LibSymbol = serde_json::from_value(serde_json::json!({
        "id": "L:A",
        "pin_name_offset": 0.5,
    }))
    .expect("lib symbol");
    let mut sheet = SchematicSheet::default();
    let key = sheet.embed_body(body).expect("embed");
    sheet.symbols.push(Symbol {
        uuid: Uuid::from_u128(9),
        lib_id: "L:A".into(),
        body_ref: key,
        reference: "U1".into(),
        ..Default::default()
    });
    sheet.drawings.push(SchDrawing::Image(SchImage::new(
        Uuid::from_u128(10),
        Point::new(10.0, 10.0),
        (4.0, 2.0),
        PICTURE.into(),
        content_hash(&[1]),
    )));
    sheet
}

fn scene() -> Scene {
    let dir = tempfile::tempdir().expect("dir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    bound_project(&mut app, dir.path());
    let asked_by = app.window_subject();
    let sheet = dir.path().join("a.snxsch");
    let mut docs = app.document_state;
    open_with(&mut docs, &sheet, sheet_with_body_and_picture());
    docs.image_copies.push(PendingImageCopy {
        root: dir.path().to_path_buf(),
        file: PICTURE.into(),
        hash: content_hash(&[1]),
        bytes: Arc::from([1_u8].as_slice()),
    });
    Scene {
        docs,
        asked_by,
        sheet,
        dir,
    }
}

impl Scene {
    fn plain(&self, turn: SaveTurn) -> SaveRequest {
        SaveRequest::plain(self.sheet.clone(), self.asked_by.clone(), turn)
    }

    fn project_file(&self) -> PathBuf {
        self.docs.projects[0].path.clone()
    }

    /// Nothing of the project, the sheet or its pictures changed.
    fn assert_untouched(&self) {
        let project = &self.docs.projects[0];
        assert_eq!(project.data.lib_symbols.refs().count(), 0, "the table");
        assert!(!self.docs.is_document_dirty(&project.path), "the project");
        assert_eq!(self.docs.image_copies.len(), 1, "the waiting picture");
    }
}

fn plan(docs: &mut DocumentState, request: SaveRequest, answers: &Answers) -> PlannedSheetSave {
    docs.plan_sheet_save(
        request,
        SaveAnswers {
            store: StoreAnswers {
                has_store: answers.has_store,
                is_binding: &|_| answers.is_binding,
            },
            left: LeftFolders {
                source: answers.left.clone(),
                target: answers.left.clone(),
            },
            lease: &|_, path| {
                answers.asked.borrow_mut().push(path.to_path_buf());
                answers.lease
            },
            ids: &mut SequentialIds::default(),
            measure: &mut |_| None,
        },
    )
}

fn step(
    docs: &mut DocumentState,
    request: SaveRequest,
    answers: &Answers,
) -> SaveStep<SheetSaveWrite> {
    let planned = plan(docs, request, answers);
    assert!(planned.collision.is_none());
    planned.next.expect("not refused")
}

fn refusal(docs: &mut DocumentState, request: SaveRequest, answers: &Answers) -> String {
    let next = plan(docs, request, answers).next;
    format!("{:#}", next.err().expect("refused"))
}

fn write(docs: &mut DocumentState, request: SaveRequest, answers: &Answers) -> SheetSaveWrite {
    match step(docs, request, answers) {
        SaveStep::Write(write) => *write,
        _ => panic!("it is written now"),
    }
}

#[test]
fn a_refused_save_changes_nothing_and_asks_no_lease() {
    let mut s = scene();
    let moved = Answers {
        left: Some(MovedProjectDir {
            old: s.dir.path().into(),
            new: "/w/moved".into(),
            fold: CaseFold::PRESERVE,
        }),
        ..Answers::default()
    };
    let request = s.plain(SaveTurn::Direct);
    let why = refusal(&mut s.docs, request, &moved);
    assert!(why.contains("/w/moved"), "{why}");
    s.assert_untouched();
    assert!(moved.asked.borrow().is_empty());

    // Refused before the store may queue it.
    s.docs.branch_switch = Some(s.dir.path().into());
    s.docs.document_saves.store_write_started(&s.sheet);
    let request = s.plain(SaveTurn::Direct);
    let why = refusal(&mut s.docs, request, &Answers::default());
    assert!(why.contains("branch switch"), "{why}");
    s.assert_untouched();
}

#[test]
fn a_save_without_a_store_is_refused_before_the_projects_table_changes() {
    let mut s = scene();
    let bare = Answers {
        has_store: false,
        ..Answers::default()
    };
    let request = s.plain(SaveTurn::Direct);
    let why = refusal(&mut s.docs, request, &bare);
    assert!(why.contains("no document store is installed"), "{why}");
    s.assert_untouched();
}

#[test]
fn a_save_that_waits_leaves_the_projects_table_as_it_is() {
    let mut s = scene();
    let binding = Answers {
        is_binding: true,
        ..Answers::default()
    };
    let request = s.plain(SaveTurn::Direct);
    let waits = step(&mut s.docs, request, &binding);
    assert!(matches!(waits, SaveStep::WaitsForBind));
    assert_eq!(s.docs.take_saves_after_bind().len(), 1, "kept");
    s.assert_untouched();

    let idle = Answers::default();
    s.docs.document_saves.store_write_started(&s.sheet);
    let request = s.plain(SaveTurn::Direct);
    let queued = step(&mut s.docs, request, &idle);
    assert!(matches!(queued, SaveStep::Queued));
    s.assert_untouched();

    let lost = Some(ContentHash::of(b"lost"));
    s.docs.document_saves.store_write_ended(&s.sheet, lost);
    let request = s.plain(SaveTurn::Direct);
    let reads = step(&mut s.docs, request, &idle);
    assert!(matches!(reads, SaveStep::ReadFirst(_)));
    s.assert_untouched();
    assert!(idle.asked.borrow().is_empty());
}

#[test]
fn a_save_that_is_written_carries_its_bytes_and_its_pictures() {
    let mut s = scene();
    let loaded = ContentHash::of(b"loaded");
    (s.docs.document_saves).set_baseline(s.sheet.clone(), loaded);
    let answers = Answers::default();
    let request = s.plain(SaveTurn::Guarded);
    let write = write(&mut s.docs, request, &answers);

    let text = String::from_utf8(write.bytes).expect("text");
    assert!(text.contains(PICTURE), "{text}");
    assert_eq!(write.revision, s.docs.engines[&s.sheet].revision());
    assert_eq!(write.expect, SaveExpect::Recorded);
    assert_eq!(write.recorded, Some(loaded));
    assert_eq!((&write.source, &write.target), (&s.sheet, &s.sheet));
    assert_eq!(write.copies.len(), 1);
    assert_eq!(write.copies[0].root, s.dir.path());

    assert_eq!(*answers.asked.borrow(), [s.project_file()], "asked once");
    let project = &s.docs.projects[0];
    assert_eq!(project.data.lib_symbols.refs().count(), 1);
    assert!(s.docs.is_document_dirty(&project.path));
    // Only planned: the copy runs, and the token is taken, after this.
    assert_eq!(s.docs.image_copies.len(), 1, "it waits until it landed");
    assert!(!s.docs.document_saves.is_store_writing(&s.sheet));
}

/// A copy may be renamed when it lands, and the sheet then names it. The
/// write's token is taken before a copy runs, and the sheet lands last.
#[test]
fn a_sheet_with_pictures_is_encoded_again_and_written_after_them() {
    let mut s = scene();
    let request = s.plain(SaveTurn::Direct);
    let first = write(&mut s.docs, request, &Answers::default());
    assert!(first.encodes_again());
    s.docs.image_copies.clear();
    let request = s.plain(SaveTurn::Direct);
    let next = write(&mut s.docs, request, &Answers::default());
    assert!(!next.encodes_again(), "nothing to copy");

    let mut begun = Vec::new();
    let run = copies_then_write(
        &mut begun,
        |begun| {
            begun.push("copies");
            vec!["copies run"]
        },
        |begun| {
            begun.push("token taken");
            vec!["sheet written"]
        },
        |copies, write| [copies, write].concat(),
    );
    assert_eq!(begun, ["copies", "token taken"]);
    assert_eq!(run, ["copies run", "sheet written"]);
}

#[test]
fn a_held_project_file_keeps_its_table_and_the_sheet_is_still_written() {
    let mut s = scene();
    let held = Answers {
        lease: StepLease::Held,
        ..Answers::default()
    };
    let request = s.plain(SaveTurn::Direct);
    let write = write(&mut s.docs, request, &held);
    assert!(write.form.refs_only().is_none());
    assert_eq!(write.copies.len(), 1);
    s.assert_untouched();
}

/// The collision is handed out beside the step, so it is said also when the
/// encoding then refuses the save; the sheet keeps its bodies.
#[test]
fn a_body_the_table_holds_otherwise_is_said_and_the_sheet_is_still_written() {
    let mut s = scene();
    let mut other = sheet_with_body_and_picture();
    for body in other.lib_symbols.values_mut() {
        body.pin_name_offset = 0.75;
    }
    let table = &mut s.docs.projects[0].data.lib_symbols;
    table.hoist_sheets([("b.snxsch", &other)]).expect("held");

    let request = s.plain(SaveTurn::Direct);
    let planned = plan(&mut s.docs, request, &Answers::default());
    let collision = planned.collision.expect("another body under its ref");
    assert_eq!(collision.second, "a.snxsch");
    let Ok(SaveStep::Write(write)) = planned.next else {
        panic!("it is written");
    };
    assert!(write.form.refs_only().is_none());
    assert!(!s.docs.is_document_dirty(&s.project_file()));
}

/// The encoding comes before the copies: a sheet that cannot be encoded
/// sends no picture to its project.
#[test]
fn a_sheet_that_cannot_be_encoded_copies_no_picture() {
    let mut s = scene();
    let mut newer = sheet_with_body_and_picture();
    newer.unknown.newer_minor_source = Some("snxsch/1.99".into());
    open_with(&mut s.docs, &s.sheet, newer);
    let request = s.plain(SaveTurn::Direct);
    let why = refusal(&mut s.docs, request, &Answers::default());
    assert!(why.starts_with("encode schematic "), "{why}");
    s.assert_untouched();
}

/// `Lib.snxsch` and `lib.snxsch` open with other content, in no project.
fn two_spellings() -> (DocumentState, SaveRequest, SaveRequest) {
    let app = app_workspace("/w/p", &[]);
    let asked_by = app.window_subject();
    let mut docs = app.document_state;
    for (name, paper) in [("Lib.snxsch", "A4"), ("lib.snxsch", "A3")] {
        let sheet = SchematicSheet {
            paper_size: paper.to_string(),
            ..Default::default()
        };
        open_with(&mut docs, &Path::new(LOOSE).join(name), sheet);
    }
    let ask =
        |turn| SaveRequest::plain(Path::new(LOOSE).join("Lib.snxsch"), asked_by.clone(), turn);
    let asked = (ask(SaveTurn::Guarded), ask(SaveTurn::AfterFolder));
    (docs, asked.0, asked.1)
}

#[test]
fn the_folder_is_asked_before_the_save_and_an_unknown_answer_waits() {
    let (mut docs, asked, waited) = two_spellings();
    // Before every other question: there is not even a store.
    let bare = Answers {
        has_store: false,
        ..Answers::default()
    };
    for request in [asked, waited] {
        let asks = step(&mut docs, request, &bare);
        assert!(matches!(asks, SaveStep::AsksTheFolder));
        let kept = docs.dir_case.take_deferred_saves(Path::new(LOOSE));
        assert_eq!(kept.len(), 1, "it runs once the folder answered");
    }
}

#[test]
fn the_folders_answer_lets_the_save_go_on_or_refuses_it() {
    let bare = Answers {
        has_store: false,
        ..Answers::default()
    };
    for (is_one_file, line) in [(true, "Nothing was saved"), (false, "no document store")] {
        let (mut docs, _, waited) = two_spellings();
        let answer = CaseProbeOutcome::Decided(is_one_file);
        assert!(docs.dir_case.record(Path::new(LOOSE), answer));
        let why = refusal(&mut docs, waited, &bare);
        assert!(why.contains(line), "{why}");
    }
}

#[test]
fn a_queued_save_of_a_closed_sheet_has_nothing_to_write() {
    let mut s = scene();
    s.docs.engines.remove(&s.sheet);
    // Done before it is checked: no reason refuses it any more.
    s.docs.branch_switch = Some(s.dir.path().into());
    let request = s.plain(SaveTurn::Queued(PathOpId::from_mark(1)));
    let done = step(&mut s.docs, request, &Answers::default());
    assert!(matches!(done, SaveStep::NothingToWrite));
    s.assert_untouched();

    s.docs.branch_switch = None;
    let request = s.plain(SaveTurn::Direct);
    let why = refusal(&mut s.docs, request, &Answers::default());
    assert!(why.starts_with("no open schematic at "), "{why}");
}

#[test]
fn a_save_as_writes_a_copy_and_leaves_the_projects_table() {
    let mut s = scene();
    let target = s.dir.path().join("b.snxsch");
    let request = SaveRequest::save_as(s.sheet.clone(), target.clone(), s.asked_by.clone());
    let answers = Answers::default();
    let write = write(&mut s.docs, request, &answers);
    assert_eq!(*answers.asked.borrow(), [s.project_file()], "asked once");
    assert!(write.form.is_copy());
    assert_eq!((&write.source, &write.target), (&s.sheet, &target));
    assert_eq!(write.expect, SaveExpect::Found);
    assert_eq!(write.recorded, None);
    s.assert_untouched();
}

#[test]
fn a_save_as_onto_its_own_file_is_compared_and_writes_a_missing_one() {
    let s = scene();
    let save_as = |target: &str| {
        let target = s.dir.path().join(target);
        SaveRequest::save_as(s.sheet.clone(), target, s.asked_by.clone())
    };
    let same = save_as("a.snxsch");
    assert_eq!(same.check, DiskCheck::CompareWritingMissing);
    assert_eq!(same.save_as_from, None);
    let respelled = save_as("A.snxsch");
    assert_eq!(respelled.check, DiskCheck::CompareWritingMissing);
    assert_eq!(respelled.save_as_from.as_ref(), Some(&s.sheet));
    let other = save_as("b.snxsch");
    assert_eq!(other.check, DiskCheck::Compare);
    assert_eq!(other.save_as_from.as_ref(), Some(&s.sheet));
}
