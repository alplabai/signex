//! What the person can rely on, for every kind of document: eight promises,
//! one answer for each kind. `answer` names what holds each cell, so a kind
//! that is added has to give its eight answers here.

use std::path::Path;

use signex_i18n::RenderTranslatable;

use super::{ALL, Doc, OLD, World};
use crate::app::contracts::SaveAllNext;
use crate::app::path_ops::{settle, settle_task};
use crate::app::state::document_kinds::{document_kinds, in_reverse_order};
use crate::app::{
    Message, ProjectCloseChoice, ProjectRenameJob, RemoveChoice, RemoveDialogState, RemoveMsg,
};
use crate::io_ports::{BinRefusal, FakeBin};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Promise {
    /// A save that fails keeps the edits, and says so.
    SaveFails,
    /// Discarded content is held no longer, so a later save cannot write it.
    Discard,
    /// A cancelled Exit or Close Project changes nothing.
    Cancel,
    /// A delete that fails keeps the content in memory.
    DeleteFails,
    /// After a rename nothing is written to the old path.
    Rename,
    /// A recovery copy is taken by an open document of its own kind alone.
    Recovery,
    /// What is said to be read-only is what edits refuse. A document that
    /// takes edits but cannot be saved here is another state.
    ReadOnly,
    /// A child sheet is not given a file name of another kind, and the
    /// refused request changes nothing.
    SheetFile,
}

const PROMISES: [Promise; 8] = [
    Promise::SaveFails,
    Promise::Discard,
    Promise::Cancel,
    Promise::DeleteFails,
    Promise::Rename,
    Promise::Recovery,
    Promise::ReadOnly,
    Promise::SheetFile,
];

/// What holds a promise for a kind.
enum Answer {
    /// The check of this file.
    Checked(fn(Doc)),
    /// A test elsewhere: its source, and its name.
    Tested(&'static str, &'static str),
    /// As `Tested`, and what that test leaves out.
    TestedInPart(&'static str, &'static str, &'static str),
    /// Kept by a change that is not on trunk yet: which one, and its test by
    /// file and name. `Tested` once that change has landed.
    Expected(&'static str, &'static str),
    /// The promise means nothing for the kind, and why.
    DoesNotApply(&'static str),
    /// Not kept, or not known to be kept, and why.
    Open(&'static str),
}

use Answer::{Checked, DoesNotApply, Expected, Open, Tested, TestedInPart};

const NOTEBOOK_COPIES: &str = "recovery copies of notebooks, not on trunk yet";

const BOUNDARIES: &str = include_str!("../kind_boundaries.rs");
const COPY_LANDING: &str = include_str!("copy_landing.rs");
const READ_ONLY: &str = include_str!("read_only.rs");
const SAVE_REFUSED: &str = include_str!("save_refused.rs");
const DISCARDS: &str = include_str!("discarded_documents.rs");
const PROJECT_DISCARD: &str = include_str!("../../../read_only_project_discard_tests.rs");
const ROW_SAVES: &str = include_str!("../../../dispatch/library/datasheet_save/tests.rs");
const SHEET_NAMES: &str = include_str!("sheet_names.rs");
const LIBRARY_REMOVALS: &str =
    include_str!("../../../handlers/dock/project_navigation/remove_library_tests.rs");

fn answer(promise: Promise, doc: Doc) -> Answer {
    match promise {
        Promise::SaveFails => save_fails(doc),
        Promise::Discard => discard(doc),
        Promise::Cancel => Checked(a_cancel_changes_nothing),
        Promise::DeleteFails => delete_fails(doc),
        Promise::Rename => rename(doc),
        Promise::Recovery => recovery(doc),
        Promise::ReadOnly => read_only(doc),
        Promise::SheetFile => sheet_file(doc),
    }
}

fn save_fails(doc: Doc) -> Answer {
    match doc {
        Doc::Row => Tested(
            ROW_SAVES,
            "save_all_with_a_failing_store_reports_it_and_does_not_quit",
        ),
        Doc::Sheet
        | Doc::Board
        | Doc::Symbol
        | Doc::Footprint
        | Doc::Diagram
        | Doc::Project
        | Doc::Notebook
        | Doc::Report
        | Doc::Job => Checked(a_failed_save_keeps_the_edits),
    }
}

fn discard(doc: Doc) -> Answer {
    match doc {
        Doc::Sheet | Doc::Symbol | Doc::Footprint | Doc::Notebook | Doc::Report => Tested(
            BOUNDARIES,
            "a_discard_clears_every_mark_and_drops_five_kinds",
        ),
        Doc::Board | Doc::Job => TestedInPart(
            BOUNDARIES,
            "a_discard_drops_a_parked_board_and_a_parked_job",
            "only with its tab closed: one with a tab is still held after the discard itself",
        ),
        Doc::Diagram => Tested(
            DISCARDS,
            "a_diagram_discarded_with_its_library_opens_from_its_file",
        ),
        Doc::Project => Tested(PROJECT_DISCARD, "the_discard_alone_closes_the_project"),
        Doc::Row => Tested(
            LIBRARY_REMOVALS,
            "exclude_then_discard_all_drops_the_row_and_unmounts",
        ),
    }
}

fn delete_fails(doc: Doc) -> Answer {
    match doc {
        Doc::Sheet | Doc::Board | Doc::Symbol | Doc::Footprint | Doc::Notebook | Doc::Report => {
            Checked(a_delete_that_fails_keeps_the_document)
        }
        Doc::Diagram | Doc::Job => {
            Tested(DISCARDS, "a_delete_that_fails_keeps_the_unsaved_documents")
        }
        Doc::Project => DoesNotApply("Signex deletes files of a project, not the project's own"),
        // Its library's delete is refused before it starts.
        Doc::Row => Tested(
            LIBRARY_REMOVALS,
            "delete_with_a_dirty_component_editor_is_refused",
        ),
    }
}

fn rename(doc: Doc) -> Answer {
    match doc {
        Doc::Sheet
        | Doc::Board
        | Doc::Symbol
        | Doc::Footprint
        | Doc::Diagram
        | Doc::Project
        | Doc::Notebook
        | Doc::Report
        | Doc::Job => Checked(a_renamed_folder_takes_every_later_write),
        Doc::Row => DoesNotApply(
            "a row is saved in its library, and a project folder that lists a library is not \
             renamed",
        ),
    }
}

fn recovery(doc: Doc) -> Answer {
    match doc {
        Doc::Sheet | Doc::Board | Doc::Symbol | Doc::Footprint | Doc::Project | Doc::Row => Tested(
            COPY_LANDING,
            "a_copy_finds_the_open_document_of_its_own_kind_alone",
        ),
        Doc::Notebook => Expected(
            NOTEBOOK_COPIES,
            "notebook_tab/tests_recovery.rs: unsaved_text_comes_back_after_a_crash",
        ),
        Doc::Diagram | Doc::Job => {
            Open("it keeps no recovery copy, so a crash loses its unsaved edits")
        }
        Doc::Report => DoesNotApply("a report is generated from its project again"),
    }
}

fn read_only(doc: Doc) -> Answer {
    match doc {
        Doc::Sheet | Doc::Board | Doc::Symbol | Doc::Diagram => Tested(
            READ_ONLY,
            "a_read_only_document_is_so_for_the_list_the_query_and_the_edit",
        ),
        // Of a newer format it cannot be saved here, and is not read-only.
        Doc::Project => Tested(
            READ_ONLY,
            "a_project_whose_save_is_refused_still_takes_edits",
        ),
        // Never read-only: in a library mounted read-only it takes edits, and
        // `save_refused` says that it cannot be saved here.
        Doc::Footprint => Tested(
            SAVE_REFUSED,
            "a_symbol_or_footprint_of_a_read_only_library_takes_edits_and_no_save",
        ),
        Doc::Row => Open(
            "in a library mounted read-only its editor refuses edits too, so it is read-only and \
             not only a row that cannot be saved here; no test compares that with what is said",
        ),
        Doc::Notebook => Open("the document list leaves notebooks out"),
        Doc::Report => DoesNotApply("a report is generated, not read from a file"),
        Doc::Job => DoesNotApply("a job of a newer format is refused when it is read"),
    }
}

fn sheet_file(doc: Doc) -> Answer {
    match doc {
        Doc::Board
        | Doc::Symbol
        | Doc::Footprint
        | Doc::Diagram
        | Doc::Project
        | Doc::Notebook
        | Doc::Report
        | Doc::Job => Tested(
            SHEET_NAMES,
            "a_list_of_edits_with_another_kinds_name_changes_nothing",
        ),
        Doc::Sheet => Tested(
            SHEET_NAMES,
            "a_sheet_file_takes_no_extension_another_kind_claims",
        ),
        Doc::Row => DoesNotApply("a row has no file"),
    }
}

/// `doc` is held at `path` with its edits, and still counts as unsaved.
fn assert_kept(world: &World, doc: Doc, path: &Path, after: &str) {
    assert!(world.holds(doc, path), "{doc:?} is gone after {after}");
    let docs = &world.app.document_state;
    let is_unsaved = match doc {
        Doc::Row => docs.row_drafts.values().any(|draft| draft.dirty),
        _ => docs.is_document_dirty(path),
    };
    assert!(is_unsaved, "{doc:?} counts as saved after {after}");
    let has_tab = docs.tabs.iter().any(|tab| tab.path == path);
    assert!(has_tab, "{doc:?} lost its tab after {after}");
}

fn save_all(world: &mut World, path: &Path) {
    let paths = [path.to_path_buf()];
    let app = &mut world.app;
    let save = app.begin_save_all("Save All", &paths, &[], SaveAllNext::Nothing);
    settle_task(app, save);
}

/// A folder where the file belongs makes every write of it fail.
fn a_failed_save_keeps_the_edits(doc: Doc) {
    let mut world = World::new();
    let path = world.path(doc);
    std::fs::create_dir_all(&path).unwrap();
    crate::test_adapter::saves_to_disk(&mut world.app);

    save_all(&mut world, &path);

    assert!(path.is_dir(), "{doc:?}: nothing was written");
    assert_kept(&world, doc, &path, "a failed save");
    let notice = &world.app.document_view.error_notice;
    assert!(notice.is_some(), "{doc:?}: nobody was told");
}

fn a_cancel_changes_nothing(doc: Doc) {
    let mut world = World::on_disk();
    let path = world.path(doc);

    let exit = world.app.handle_app_quit_requested();
    settle_task(&mut world.app, exit);
    assert!(world.app.ui_state.app_quit_confirm.is_some(), "Exit asks");
    let _ = (world.app).handle_app_quit_choice(ProjectCloseChoice::Cancel);
    assert!(world.app.ui_state.app_quit_confirm.is_none());
    assert_kept(&world, doc, &path, "a cancelled Exit");

    let project = world.app.document_state.projects[0].id;
    let close = world.app.close_project_by_id(project, false);
    settle_task(&mut world.app, close);
    let asked = world.app.ui_state.project_close_confirm.is_some();
    assert!(asked, "Close Project asks");
    let cancel = (world.app).handle_project_close_choice(ProjectCloseChoice::Cancel);
    settle_task(&mut world.app, cancel);
    assert!(world.app.ui_state.project_close_confirm.is_none());
    assert_kept(&world, doc, &path, "a cancelled Close Project");
}

/// The bin refuses the file.
fn a_delete_that_fails_keeps_the_document(doc: Doc) {
    const WHY: &str = "the bin is full";
    let mut world = World::new();
    let bin = FakeBin::refusing(BinRefusal::Failed(WHY.into()));
    crate::test_adapter::deletes_into(&mut world.app, bin);
    let path = world.path(doc);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, OLD).unwrap();
    let project = &world.app.document_state.projects[0];
    signex_types::project::write_project(&project.path, &project.data).unwrap();
    world.app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: path.clone(),
        tree_path: vec![0],
        project_id: Some(project.id),
        display_name: format!("{doc:?}"),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });

    let delete = RemoveMsg::Confirm(RemoveChoice::DeleteFile);
    settle(&mut world.app, Message::Remove(delete));

    let notice = world.app.document_view.error_notice.as_ref();
    let said = notice.map(|notice| notice.detail.render_en_us());
    let is_told = said.as_deref().is_some_and(|said| said.contains(WHY));
    assert!(is_told, "{doc:?}: {said:?}");
    assert_eq!(std::fs::read(&path).unwrap(), OLD, "{doc:?}");
    assert_kept(&world, doc, &path, "a failed delete");
}

/// The project's folder moves on the disk and in memory; then all is saved.
fn a_renamed_folder_takes_every_later_write(doc: Doc) {
    let mut world = World::new();
    let old_dir = world.dir.path().to_path_buf();
    let elsewhere = tempfile::tempdir().unwrap();
    let new_dir = elsewhere.path().join("moved");
    let path = world.path(doc);
    let moved = new_dir.join(path.strip_prefix(&old_dir).unwrap());
    std::fs::rename(&old_dir, &new_dir).unwrap();
    std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
    // Read from their files; the others were never saved.
    if matches!(doc, Doc::Board | Doc::Project) {
        std::fs::write(&moved, OLD).unwrap();
    }
    let job = ProjectRenameJob {
        project_id: world.app.document_state.projects[0].id,
        recent_key: old_dir.join("p.snxprj"),
        old_dir: old_dir.clone(),
        new_dir,
        old_stem: "p".into(),
        new_stem: "p".into(),
    };
    world.app.rekey_project_folder(0, &job);
    crate::test_adapter::saves_to_disk(&mut world.app);

    save_all(&mut world, &moved);

    let is_written = std::fs::read(&moved).is_ok_and(|bytes| bytes != OLD);
    assert!(is_written, "{doc:?} is not in the new folder");
    let is_unsaved = world.app.document_state.is_document_dirty(&moved);
    assert!(!is_unsaved, "{doc:?} is saved");
    assert!(!old_dir.exists(), "{doc:?} was written to the old folder");
}

fn assert_test_is_there(cell: &str, source: &str, test: &str) {
    let is_there = source.contains(&format!("fn {test}("));
    assert!(is_there, "{cell}: no test `{test}`");
}

#[test]
fn every_kind_answers_every_promise() {
    let kinds = document_kinds().len();
    assert_eq!(kinds, ALL.len(), "a kind has no answers here");
    for promise in PROMISES {
        for doc in ALL {
            let cell = format!("{promise:?} of {doc:?}");
            match answer(promise, doc) {
                Checked(_) => {}
                Tested(source, test) => assert_test_is_there(&cell, source, test),
                TestedInPart(source, test, left_out) => {
                    assert_test_is_there(&cell, source, test);
                    assert!(!left_out.is_empty(), "{cell}: not said what is left out");
                }
                Expected(missing, test) => {
                    let is_named = !missing.is_empty() && test.contains(".rs: ");
                    assert!(is_named, "{cell}: no change and test");
                }
                DoesNotApply(why) | Open(why) => {
                    assert!(!why.is_empty(), "{cell}: no reason");
                }
            }
        }
    }
}

/// Run the checks this file has for `promise`.
fn check(promise: Promise) {
    for doc in ALL {
        if let Checked(check) = answer(promise, doc) {
            check(doc);
        }
    }
}

#[test]
fn a_failed_save_keeps_the_edits_of_every_kind() {
    check(Promise::SaveFails);
}

#[test]
fn a_cancelled_exit_or_close_keeps_the_work_of_every_kind() {
    check(Promise::Cancel);
}

#[test]
fn a_failed_delete_keeps_what_is_held_of_every_kind() {
    check(Promise::DeleteFails);
}

#[test]
fn nothing_is_written_to_the_old_path_of_any_kind() {
    check(Promise::Rename);
}

#[test]
fn the_promises_hold_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 5] = [
        every_kind_answers_every_promise,
        a_failed_save_keeps_the_edits_of_every_kind,
        a_cancelled_exit_or_close_keeps_the_work_of_every_kind,
        a_failed_delete_keeps_what_is_held_of_every_kind,
        nothing_is_written_to_the_old_path_of_any_kind,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
