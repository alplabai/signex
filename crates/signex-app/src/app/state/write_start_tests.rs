//! Each write that is no plain save: what it waits for, what refuses it, and
//! which of them is named first.

use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;
use signex_types::block_diagram::parse_block_diagram;

use super::{FileWritePlan, NotLetIn, PrimitiveAsk, PrimitiveStart, plan_file_edit};
use crate::app::Signex;
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::core::block_diagram_editor::BlockDiagramEditor;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{
    CaseFold, FileSaveAnswers, ProjectId, SaveCause, SaveExpect, StoreAnswers,
};
use crate::app::{DocumentState, SymbolDocument};
use crate::persist::ContentHash;

const DCDC: &str =
    include_str!("../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

const FREE: fn(ProjectId) -> bool = |_| false;
const BINDING: fn(ProjectId) -> bool = |_| true;

/// The project of `/w/foo`, whose folder is not bound, and who asks.
fn unbound() -> (DocumentState, Subject, PathBuf) {
    let app = app_workspace("/w/foo", &[]);
    let asked_by = app.window_subject();
    (app.document_state, asked_by, "/w/foo/a.snxblk".into())
}

/// A project in `dir`, its folder bound.
fn bound(dir: &Path) -> (Signex, Subject, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    bound_project(&mut app, dir);
    let asked_by = app.window_subject();
    (app, asked_by, dir.join("a.snxblk"))
}

fn said<T>(result: anyhow::Result<T>) -> String {
    format!("{:#}", result.err().expect("refused"))
}

#[test]
fn a_file_write_waits_for_the_write_of_its_file_before_anything_else() {
    let (mut docs, asked_by, path) = unbound();
    docs.document_saves.store_write_started(&path);

    // No store and no bound folder: neither is asked yet.
    let plan = docs.plan_file_write(&path, &asked_by, false, FREE);
    assert!(matches!(plan, Ok(FileWritePlan::Waits(_))));

    docs.document_saves.store_write_overdue(&path);
    let why = said(docs.plan_file_write(&path, &asked_by, true, FREE));
    assert!(why.contains("has not answered the last write"), "{why}");
}

#[test]
fn a_file_write_needs_a_store_then_waits_for_its_bind_then_is_admitted() {
    let (mut docs, asked_by, path) = unbound();
    let why = said(docs.plan_file_write(&path, &asked_by, false, BINDING));
    assert!(why.contains("no document store is installed"), "{why}");

    let plan = docs.plan_file_write(&path, &asked_by, true, BINDING);
    assert!(matches!(plan, Ok(FileWritePlan::Waits(_))));
    assert_eq!(docs.take_waiting_file_writes().len(), 1);

    let why = said(docs.plan_file_write(&path, &asked_by, true, FREE));
    assert!(why.contains("is not bound for writing"), "{why}");
    assert!(docs.take_waiting_file_writes().is_empty(), "a refusal");

    let dir = tempfile::tempdir().expect("dir");
    let (mut app, asked_by, path) = bound(dir.path());
    let plan = (app.document_state).plan_file_write(&path, &asked_by, true, FREE);
    assert!(matches!(plan, Ok(FileWritePlan::Write(_))));
}

/// A diagram made from the sheets is not written under one open in a tab,
/// also when the tab opened while the write waited; that is said before a
/// folder that moves, and that before the store.
#[test]
fn a_derived_diagram_is_not_written_under_its_open_tab() {
    let dir = tempfile::tempdir().expect("dir");
    let (app, asked_by, path) = bound(dir.path());
    let mut docs = app.document_state;
    let plan = |docs: &mut DocumentState, derived, has_store, is_binding: fn(ProjectId) -> bool| {
        let answers = FileSaveAnswers {
            store: StoreAnswers {
                has_store,
                is_binding: &is_binding,
            },
            moved_away: None,
        };
        docs.plan_unopened_write(&path, &asked_by, derived, answers)
    };
    let derived = Some(CaseFold::PRESERVE);
    let waits = plan(&mut docs, derived, true, BINDING);
    assert!(matches!(waits, Ok(FileWritePlan::Waits(_))));
    assert_eq!(docs.take_waiting_file_writes().len(), 1);

    let opened = BlockDiagramEditor::opened(parse_block_diagram(DCDC).expect("reads"));
    docs.block_diagrams.editors.insert(path.clone(), opened);
    let id = docs.projects[0].id;
    docs.project_folder_renames.insert(id);
    let open = plan(&mut docs, derived, false, BINDING);
    assert!(matches!(open, Ok(FileWritePlan::OpenInTab)));
    assert!(docs.take_waiting_file_writes().is_empty(), "it ended");

    // A write that is no diagram made from the sheets does not look for one.
    let why = said(plan(&mut docs, None, false, BINDING));
    assert!(why.contains("is being renamed"), "{why}");
    docs.project_folder_renames.clear();
    let why = said(plan(&mut docs, None, false, BINDING));
    assert!(why.contains("no document store is installed"), "{why}");

    docs.block_diagrams.editors.clear();
    let written = plan(&mut docs, derived, true, FREE);
    assert!(matches!(written, Ok(FileWritePlan::Write(_))));
}

/// The waiting writes are taken up in the order they were asked, and one
/// that waits again goes behind them.
#[test]
fn the_writes_that_waited_keep_their_order() {
    let (mut docs, asked_by, path) = unbound();
    let wait =
        |docs: &mut DocumentState| match docs.plan_file_write(&path, &asked_by, true, BINDING) {
            Ok(FileWritePlan::Waits(ticket)) => ticket,
            _ => panic!("it waits for the bind"),
        };
    let asked = [wait(&mut docs), wait(&mut docs), wait(&mut docs)];

    assert_eq!(docs.take_waiting_file_writes(), asked);
    let again = wait(&mut docs);
    assert!(!asked.contains(&again), "a ticket is never given twice");
    assert_eq!(docs.take_waiting_file_writes(), [again]);
}

#[test]
fn a_replacement_names_the_bind_then_the_lost_write_then_the_admission() {
    let (mut docs, asked_by, path) = unbound();
    let lost = Some(ContentHash::of(b"lost"));
    docs.document_saves.store_write_ended(&path, lost);

    let why = said(docs.admit_replace(&path, asked_by.clone(), BINDING));
    assert!(why.contains("still being bound"), "{why}");
    let why = said(docs.admit_replace(&path, asked_by.clone(), FREE));
    assert!(why.contains("its last write was not answered"), "{why}");

    docs.document_saves.store_write_verified(&path);
    assert!(docs.admit_replace(&path, asked_by, FREE).is_err());

    let dir = tempfile::tempdir().expect("dir");
    let (app, asked_by, path) = bound(dir.path());
    let admitted = (app.document_state).admit_replace(&path, asked_by, FREE);
    assert!(admitted.is_ok());
}

#[test]
fn a_commands_write_is_refused_where_another_write_would_wait() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, asked_by, path) = bound(dir.path());
    let docs = &mut app.document_state;
    assert!(docs.admit_command_write(&path, &asked_by, FREE).is_ok());

    let why = said(docs.admit_command_write(&path, &asked_by, BINDING));
    assert!(why.contains("run the command again"), "{why}");
    docs.document_saves.store_write_started(&path);
    let why = said(docs.admit_command_write(&path, &asked_by, FREE));
    assert!(why.contains("run the command again"), "{why}");
    assert!(docs.take_waiting_file_writes().is_empty(), "it never waits");
}

fn store(has_store: bool, is_binding: &fn(ProjectId) -> bool) -> StoreAnswers<'_> {
    StoreAnswers {
        has_store,
        is_binding,
    }
}

/// Without a store nothing is asked; then the admission's own refusal
/// stands, and only an unbound folder whose bind runs is told to wait.
#[test]
fn a_read_before_an_edit_names_the_store_then_a_bind_that_still_runs() {
    let (docs, asked_by, path) = unbound();
    let read = |has_store, binds: fn(ProjectId) -> bool| {
        said(docs.admit_file_read(&path, &asked_by, store(has_store, &binds)))
    };
    let why = read(false, BINDING);
    assert!(why.contains("no document store is installed"), "{why}");
    let why = read(true, BINDING);
    assert!(why.contains("has not finished; run the command"), "{why}");
    let why = read(true, FREE);
    assert!(why.contains("is not bound for writing"), "{why}");

    let dir = tempfile::tempdir().expect("dir");
    let (app, asked_by, path) = bound(dir.path());
    let docs = &app.document_state;
    let admitted = docs.admit_file_read(&path, &asked_by, store(true, &FREE));
    assert!(admitted.is_ok());
    // Bound already, its opening not over yet.
    let why = said(docs.admit_file_read(&path, &asked_by, store(true, &BINDING)));
    assert!(why.contains("has not finished; run the command"), "{why}");
}

#[test]
fn an_edit_is_written_only_over_the_version_it_was_made_from() {
    let path = Path::new("/w/foo/a.snxblk");
    let edit = |mut bytes: Vec<u8>| {
        bytes.push(b'!');
        Ok(bytes)
    };
    let planned = plan_file_edit(path, Some(b"mine".to_vec()), edit).expect("planned");
    let before = ContentHash::of(b"mine");
    assert_eq!(planned.bytes, b"mine!");
    assert_eq!(planned.expect, SaveExpect::Seen(Some(before)));
    assert_eq!(planned.versions, (before, ContentHash::of(b"mine!")));

    let gone = plan_file_edit(path, None, |_| panic!("there is nothing to edit"));
    assert_eq!(gone, Err("/w/foo/a.snxblk is not there".into()));
    let refused = plan_file_edit(path, Some(Vec::new()), |_| Err("no row".into()));
    assert_eq!(refused, Err("no row".into()));
}

#[test]
fn an_operation_names_its_project_then_the_store_then_the_bind_then_the_folder() {
    let (docs, asked_by, _) = unbound();
    let id = docs.projects[0].id;
    let outside = Path::new("/elsewhere/a.snxsch");
    let plan = |id, has_store, binds: fn(ProjectId) -> bool| {
        said(docs.plan_path_op(id, outside, asked_by.clone(), store(has_store, &binds)))
    };
    let why = plan(ProjectId::test_id(99), false, BINDING);
    assert!(why.contains("is not open any more"), "{why}");
    let why = plan(id, false, BINDING);
    assert!(why.contains("no document store is installed"), "{why}");
    let why = plan(id, true, BINDING);
    assert!(why.contains("is still being bound"), "{why}");
    let why = plan(id, true, FREE);
    assert!(why.contains("is not bound for writing"), "{why}");

    let dir = tempfile::tempdir().expect("dir");
    let (app, asked_by, path) = bound(dir.path());
    let docs = &app.document_state;
    let id = docs.projects[0].id;
    let why = said(docs.plan_path_op(id, outside, asked_by.clone(), store(true, &FREE)));
    assert!(why.contains("outside the project folder"), "{why}");
    let planned = docs.plan_path_op(id, &path, asked_by, store(true, &FREE));
    assert_eq!(planned.expect("planned").folder, docs.projects[0].dir());
}

/// What undoes an operation runs in the folder it began in, also for a
/// project that is closed by now.
#[test]
fn an_undo_does_not_ask_whether_its_project_is_open() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, asked_by, path) = bound(dir.path());
    let docs = &mut app.document_state;
    let id = docs.projects[0].id;
    let folder = docs.projects[0].dir().to_path_buf();
    docs.projects.clear();
    let undo = docs.plan_path_op_in(id, folder, &path, asked_by.clone(), store(true, &FREE));
    assert!(undo.is_ok());
    let again = said(docs.plan_path_op(id, &path, asked_by, store(true, &FREE)));
    assert!(again.contains("is not open any more"), "{again}");
}

#[test]
fn a_delete_needs_its_own_grant_beside_the_folders() {
    let dir = tempfile::tempdir().expect("dir");
    let (app, person, _) = bound(dir.path());
    let docs = &app.document_state;
    let id = docs.projects[0].id;
    let (folder, _grant) = docs
        .plan_path_delete(id, &person, store(true, &FREE))
        .expect("planned");
    assert_eq!(folder.folder, docs.projects[0].dir());

    let agent = app.agent_subject();
    let file = docs.projects[0].path.clone();
    let rename = docs.plan_path_op(id, &file, agent.clone(), store(true, &FREE));
    assert!(rename.is_ok(), "an agent renames");
    let why = said(docs.plan_path_delete(id, &agent, store(true, &FREE)));
    assert!(why.contains("it was not admitted"), "{why}");

    let why = said(docs.plan_path_delete(id, &person, store(true, &BINDING)));
    assert!(why.contains("is still being bound"), "{why}");
}

#[test]
fn a_librarys_file_is_let_into_its_project_or_told_why_not() {
    let (docs, asked_by, _) = unbound();
    let file = Path::new("/w/foo/Lib.snxlib");
    let refused = docs.let_into_project_folder(file, &asked_by, BINDING);
    assert!(matches!(refused, Err(NotLetIn::Binding)));
    let refused = docs.let_into_project_folder(file, &asked_by, FREE);
    assert!(matches!(refused, Err(NotLetIn::Unbound(_))));
    let outside = Path::new("/elsewhere/Lib.snxlib");
    let let_in = docs.let_into_project_folder(outside, &asked_by, BINDING);
    assert!(matches!(let_in, Ok(None)), "a file of no project");

    let dir = tempfile::tempdir().expect("dir");
    let (app, asked_by, _) = bound(dir.path());
    let file = dir.path().join("Lib.snxlib");
    let let_in = (app.document_state).let_into_project_folder(&file, &asked_by, FREE);
    assert!(matches!(let_in, Ok(Some(_))));
}

#[test]
fn a_running_symbol_save_queues_a_save_and_refuses_save_as_and_overwrite() {
    let (mut docs, ..) = unbound();
    let path = Path::new("/w/foo/a.snxsym");
    let save = PrimitiveAsk::Save {
        cause: SaveCause::Other,
        agent_asked: false,
    };
    for ask in [save, PrimitiveAsk::SaveAs, PrimitiveAsk::Overwrite] {
        let start = docs.plan_primitive_save(path, ask).expect("starts");
        assert_eq!(start, PrimitiveStart::Now, "{ask:?}");
    }

    let _running = docs.document_saves.begin_work(path.to_path_buf());
    let why = said(docs.plan_primitive_save(path, save));
    assert!(why.contains("no open editor backs"), "{why}");

    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("S"));
    let editor = SymbolDocument::new(path.to_path_buf(), file);
    docs.symbol_editors.insert(path.to_path_buf(), editor);
    for is_news in [true, false] {
        let start = docs.plan_primitive_save(path, save).expect("queued");
        assert_eq!(start, PrimitiveStart::AfterTheRunning { is_news });
    }
    let why = said(docs.plan_primitive_save(path, PrimitiveAsk::SaveAs));
    assert!(why.contains("try again once it finishes"), "{why}");
    let why = said(docs.plan_primitive_save(path, PrimitiveAsk::Overwrite));
    assert!(why.contains("save again once it finishes"), "{why}");

    // A restore is named before the running save, and nothing more is queued.
    (docs.pending_restores.begin(path.to_path_buf())).expect("it begins");
    for ask in [save, PrimitiveAsk::SaveAs] {
        let why = said(docs.plan_primitive_save(path, ask));
        assert!(why.contains("History restore"), "{why}");
    }
    let why = said(docs.plan_primitive_save(path, PrimitiveAsk::Overwrite));
    assert!(why.contains("save again once it finishes"), "{why}");
}

#[test]
fn only_an_agents_plain_save_is_its_own_and_only_save_as_replaces_the_file() {
    let agents = PrimitiveAsk::Save {
        cause: SaveCause::Other,
        agent_asked: true,
    };
    assert!(agents.is_agents());
    assert_eq!(agents.cause(), SaveCause::Other);
    assert!(!agents.replaces_the_file() && !agents.overwrites_their_changes());
    for ask in [PrimitiveAsk::SaveAs, PrimitiveAsk::Overwrite] {
        assert!(!ask.is_agents(), "{ask:?}");
        assert_eq!(ask.cause(), SaveCause::Explicit, "{ask:?}");
        assert_eq!(ask.replaces_the_file(), ask == PrimitiveAsk::SaveAs);
        let overwrites = ask.overwrites_their_changes();
        assert_eq!(overwrites, ask == PrimitiveAsk::Overwrite);
    }
}
