//! Each write that is no plain save: what it waits for, what refuses it, and
//! which of them is named first.

use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;
use signex_types::block_diagram::parse_block_diagram;

use super::{FileWritePlan, NotLetIn, PrimitiveAsk, PrimitiveStart};
use crate::app::Signex;
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::core::block_diagram_editor::BlockDiagramEditor;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{CaseFold, FileSaveAnswers, ProjectId, SaveCause, StoreAnswers};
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
