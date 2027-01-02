//! What each kind of document does, and skips, at the four boundaries: save,
//! close, autosave and re-key. One app holds an unsaved document of every
//! kind, so a kind dropped from a boundary, or added to one it skips today,
//! fails here by name.

use std::path::{Path, PathBuf};

use signex_types::block_diagram::BlockDiagram;
use signex_types::document_id::DocumentId;
use signex_types::output_job::OutputJob;
use signex_types::path_key::CaseFold;

use super::close_readers::{NO_BACKING, save_all_failure};
use super::{Kind, fixture, tab};
use crate::app::block_diagram::BlockDiagramEditor;
use crate::app::path_ops::settle_task;
use crate::app::state::document_kinds::{document_kind_shown, document_kinds, in_reverse_order};
use crate::app::{Message, Signex, TabKind};
use crate::autosave::{AutosaveMsg, sidecar};

mod behaviour_matrix;
mod claims;
mod closes;
mod copy_landing;
mod copy_reads;
mod discarded_documents;
mod disk_changes;
mod edit_stamps;
mod finished_opens;
mod installs;
mod listed_names;
mod loose_folders;
mod opens;
mod pages;
mod path_operations;
mod put_back;
mod read_only;
mod revisions;
mod save_refused;
mod saved_marks;
mod saves;
mod sheet_names;
mod status;
mod step_stamps;
mod steps;
mod tab_files;

const OLD: &[u8] = b"OLD";

const NO_BACKING_BY_PATH: &str =
    "no open editor, engine or project backs this file, so it cannot be saved";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Doc {
    Sheet,
    Board,
    Symbol,
    Footprint,
    Diagram,
    Project,
    Row,
    Notebook,
    Report,
    Job,
}

const ALL: [Doc; 10] = [
    Doc::Sheet,
    Doc::Board,
    Doc::Symbol,
    Doc::Footprint,
    Doc::Diagram,
    Doc::Project,
    Doc::Row,
    Doc::Notebook,
    Doc::Report,
    Doc::Job,
];

/// One app with an unsaved document of every kind, each with its tab.
struct World {
    app: Signex,
    dir: tempfile::TempDir,
}

impl World {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, project_tab) = fixture(dir.path(), Kind::Project, true);
        app.document_state.tabs.push(project_tab);
        for kind in [Kind::Schematic, Kind::Symbol, Kind::Footprint, Kind::Row] {
            add_fixture(&mut app, dir.path(), kind);
        }
        let mut world = World { app, dir };
        world.add_board("b.snxpcb");
        world.add_diagram();
        world.add_job();
        world.add_notebook();
        world.add_report();
        world
    }

    /// [`Self::new`] with its saves landing on disk, the board's and the
    /// project's files there before them.
    fn on_disk() -> Self {
        let mut world = Self::new();
        for doc in [Doc::Board, Doc::Project] {
            std::fs::write(world.path(doc), OLD).unwrap();
        }
        crate::test_adapter::saves_to_disk(&mut world.app);
        world
    }

    fn path(&self, doc: Doc) -> PathBuf {
        let dir = self.dir.path();
        match doc {
            Doc::Sheet => dir.join("a.snxsch"),
            Doc::Board => dir.join("b.snxpcb"),
            Doc::Symbol => dir.join("lib.snxlib").join("s.snxsym"),
            Doc::Footprint => dir.join("lib.snxlib").join("f.snxfpt"),
            Doc::Diagram => dir.join("d.snxblk"),
            Doc::Project => dir.join("p.snxprj"),
            Doc::Row => (self.app.document_state.row_drafts.keys().next())
                .expect("the row is held")
                .synthetic_tab_path(),
            Doc::Notebook => signex_notebook::notebook_path(dir),
            Doc::Report => dir.join(signex_notebook::generate::generated_path()),
            Doc::Job => dir.join("j.snxout"),
        }
    }

    fn add_board(&mut self, name: &str) {
        self.add_board_at(self.dir.path().join(name));
    }

    /// A second board, dirty, open at `path` as it is spelled: a path the
    /// code computes keeps its own separators on Windows.
    fn add_board_at(&mut self, path: PathBuf) {
        let engine = signex_engine::pcb::BoardEngine::new(super::save_routing::board(), 1);
        let docs = &mut self.app.document_state;
        docs.push_pcb_tab("b".into(), path.clone(), None, engine)
            .expect("the path holds no board");
        docs.mark_document_dirty(&path);
    }

    fn add_unsaved(&mut self, path: &Path, kind: TabKind) {
        let docs = &mut self.app.document_state;
        docs.tabs.push(tab(path, kind));
        docs.mark_document_dirty(path);
    }

    fn add_diagram(&mut self) {
        let path = self.path(Doc::Diagram);
        let editor = BlockDiagramEditor::created(BlockDiagram::with_id(DocumentId::new()));
        let diagrams = &mut self.app.document_state.block_diagrams;
        diagrams.editors.insert(path.clone(), editor);
        self.add_unsaved(&path, TabKind::BlockDiagram(path.clone()));
    }

    fn add_job(&mut self) {
        let path = self.path(Doc::Job);
        let jobs = &mut self.app.document_state.output_jobs;
        jobs.insert(path.clone(), OutputJob::default());
        self.add_unsaved(&path, TabKind::OutputJob);
    }

    /// Put something in the diagram and the job, which are as New made them.
    fn edit_new_documents(&mut self) {
        let (diagram, job) = (self.path(Doc::Diagram), self.path(Doc::Job));
        let docs = &mut self.app.document_state;
        let editor = docs.block_diagrams.editors.get_mut(&diagram);
        let origin = signex_types::schematic::Point::new(0.0, 0.0);
        let fields = signex_types::block_diagram::BlockFields::named("typed", origin);
        let ids = &mut signex_types::object_id::UuidV7Ids;
        (editor.expect("held").diagram)
            .add_block(ids, fields)
            .expect("a block");
        let draft = docs.output_jobs.get_mut(&job);
        draft.expect("held").folder = "typed".into();
    }

    fn add_notebook(&mut self) {
        let path = self.path(Doc::Notebook);
        let id = self.app.document_state.projects[0].id;
        let mut notebook = signex_notebook::NotebookDocument::reading(path.clone());
        notebook.load = signex_notebook::NotebookLoad::Open;
        notebook.body = Some("= Power stage\n".into());
        self.app.document_state.notebooks.insert(id, notebook);
        self.add_unsaved(&path, TabKind::Notebook(id));
    }

    fn add_report(&mut self) {
        let path = self.path(Doc::Report);
        let id = self.app.document_state.projects[0].id;
        let reports = &mut self.app.document_state.generated_reports;
        reports.insert(id, report());
        self.add_unsaved(&path, TabKind::DesignReport(id));
    }

    fn holds(&self, doc: Doc, path: &Path) -> bool {
        let docs = &self.app.document_state;
        match doc {
            Doc::Sheet => docs.engines.contains_key(path),
            Doc::Board => docs.holds_pcb(path),
            Doc::Symbol => docs.symbol_editors.contains_key(path),
            Doc::Footprint => docs.footprint_editors.contains_key(path),
            Doc::Diagram => docs.block_diagrams.editors.contains_key(path),
            Doc::Project => docs.projects.iter().any(|p| p.path == path),
            Doc::Row => (docs.row_drafts.keys()).any(|a| a.synthetic_tab_path() == path),
            Doc::Notebook => self.app.notebook_at_path(path).is_some(),
            Doc::Report => self.app.generated_report_at(path).is_some(),
            Doc::Job => docs.output_jobs.contains_key(path),
        }
    }

    fn tab_of(&self, doc: Doc) -> usize {
        let tabs = &self.app.document_state.tabs;
        tabs.iter()
            .position(|tab| match doc {
                Doc::Sheet => matches!(tab.kind, TabKind::Schematic),
                Doc::Board => matches!(tab.kind, TabKind::Pcb),
                Doc::Symbol => matches!(tab.kind, TabKind::SymbolEditor(_)),
                Doc::Footprint => matches!(tab.kind, TabKind::FootprintEditor(_)),
                Doc::Diagram => matches!(tab.kind, TabKind::BlockDiagram(_)),
                Doc::Project => matches!(tab.kind, TabKind::Project(_)),
                Doc::Row => matches!(tab.kind, TabKind::ComponentEditor(_)),
                Doc::Notebook => matches!(tab.kind, TabKind::Notebook(_)),
                Doc::Report => matches!(tab.kind, TabKind::DesignReport(_)),
                Doc::Job => matches!(tab.kind, TabKind::OutputJob),
            })
            .expect("the document has its tab")
    }
}

/// Add the unsaved document `kind`'s fixture holds, and its tab, to `app`.
fn add_fixture(app: &mut Signex, dir: &Path, kind: Kind) {
    let (other, tab) = fixture(dir, kind, true);
    let (docs, from) = (&mut app.document_state, other.document_state);
    docs.symbol_editors.extend(from.symbol_editors);
    docs.footprint_editors.extend(from.footprint_editors);
    docs.row_drafts.extend(from.row_drafts);
    app.library.editors.extend(other.library.editors);
    if matches!(kind, Kind::Schematic) {
        let mut engine = signex_engine::Engine::new(Default::default()).unwrap();
        engine.set_path(Some(tab.path.clone()));
        docs.insert_engine(tab.path.clone(), engine);
        docs.mark_document_dirty(&tab.path);
    }
    docs.tabs.push(tab);
}

fn report() -> signex_notebook::generate::GeneratedNotebook {
    use signex_notebook::generate::{GenerateStatus, GenerateSummary, GeneratedNotebook};
    let path = signex_notebook::generate::generated_path();
    GeneratedNotebook {
        path: path.clone(),
        text: "+++\nformat = \"snxnbk/1\"\n+++\n= Summary\n".into(),
        summary: GenerateSummary {
            command: "notebook.generate",
            project: "p.snxprj".into(),
            revision: None,
            variant: String::new(),
            output: path,
            pages: 1,
            sections: Vec::new(),
            requirements: Default::default(),
            checks: Default::default(),
            open_items: Vec::new(),
            stale_references: 0,
            written: false,
            status: GenerateStatus::Ok,
            sources: Vec::new(),
            not_read: Vec::new(),
            problems: Vec::new(),
            failed_on: Vec::new(),
        },
    }
}

/// The kinds `answers` is true for, each asked in a world of its own.
fn kinds_where(mut answers: impl FnMut(&mut World, Doc) -> bool) -> Vec<Doc> {
    ALL.into_iter()
        .filter(|doc| answers(&mut World::new(), *doc))
        .collect()
}

#[test]
fn save_all_starts_a_write_for_every_kind_but_a_row() {
    for doc in ALL {
        let mut world = World::new();
        crate::test_adapter::saves_to_disk(&mut world.app);
        let path = world.path(doc);
        let want = (doc == Doc::Row).then_some(NO_BACKING);
        let got = save_all_failure(&mut world.app, &path);
        assert_eq!(got.as_deref(), want, "{doc:?}");
    }
}

/// `save_document` on a path refuses a board, a row, a notebook and a report.
#[test]
fn a_save_by_path_starts_a_write_for_six_kinds_and_refuses_the_others() {
    for doc in ALL {
        let mut world = World::new();
        crate::test_adapter::saves_to_disk(&mut world.app);
        let path = world.path(doc);
        let refused = matches!(doc, Doc::Board | Doc::Row | Doc::Notebook | Doc::Report);
        let got = (world.app.begin_document_path_save(&path))
            .err()
            .map(|error| error.to_string());
        let want = refused.then_some(NO_BACKING_BY_PATH);
        assert_eq!(got.as_deref(), want, "{doc:?}");
    }
}

/// Ctrl+S on a tab starts the write of that tab's document. A notebook tab
/// answers the key itself, so what is left for this save is the project.
#[test]
fn a_save_of_the_active_tab_writes_its_own_document() {
    for doc in [Doc::Board, Doc::Diagram, Doc::Project] {
        assert_eq!(written_by_save_on(&mut World::on_disk(), doc), [doc]);
    }
}

#[test]
fn a_save_on_a_notebook_tab_writes_the_unsaved_project_only() {
    let mut world = World::on_disk();
    let docs = &mut world.app.document_state;
    docs.active_project = Some(docs.projects[0].id);
    assert_eq!(
        written_by_save_on(&mut world, Doc::Notebook),
        [Doc::Project]
    );
}

/// The documents whose files changed by Ctrl+S on `doc`'s tab.
fn written_by_save_on(world: &mut World, doc: Doc) -> Vec<Doc> {
    world.app.document_state.active_tab = world.tab_of(doc);
    let task = world.app.save_active_document().expect("the save starts");
    settle_task(&mut world.app, task);
    ALL.into_iter()
        .filter(|doc| std::fs::read(world.path(*doc)).is_ok_and(|bytes| bytes != OLD))
        .collect()
}

/// A file open under two spellings is guarded for these kinds only.
#[test]
fn a_case_variant_finds_a_held_sheet_draft_or_project() {
    let fold = CaseFold::from_probe(true);
    let guarded = kinds_where(|world, doc| {
        let held = world.path(doc);
        let name = held.file_name().unwrap().to_string_lossy().to_uppercase();
        let other = held.with_file_name(name);
        world.app.document_state.held_spellings(&other, fold) == [held]
    });
    assert_eq!(
        guarded,
        [Doc::Sheet, Doc::Symbol, Doc::Footprint, Doc::Project]
    );
}

#[test]
fn every_unsaved_document_is_asked_about() {
    let world = World::new();
    let unsaved = world.app.unsaved_set();
    let mut want: Vec<PathBuf> = ALL
        .into_iter()
        .filter(|doc| *doc != Doc::Row)
        .map(|doc| world.path(doc))
        .collect();
    want.sort();
    assert_eq!(unsaved.files, want);
    assert_eq!(world.app.unsaved_file_count(), want.len());
    assert!(world.app.has_unsaved());
    let rows: Vec<PathBuf> = (unsaved.rows.iter())
        .map(|row| row.synthetic_tab_path())
        .collect();
    assert_eq!(rows, [world.path(Doc::Row)]);
    let mut drafts = [world.path(Doc::Symbol), world.path(Doc::Footprint)];
    drafts.sort();
    assert_eq!(world.app.document_state.unsaved_drafts(), drafts);
}

/// Closing a tab with unsaved edits keeps the document, whatever its kind.
#[test]
fn a_tab_the_user_closes_keeps_the_unsaved_document() {
    for doc in ALL {
        let mut world = World::new();
        let path = world.path(doc);
        let idx = world.tab_of(doc);
        let _ = world.app.close_tab_parking_dirty(idx);
        assert!(world.holds(doc, &path), "{doc:?}");
        if doc != Doc::Row {
            assert!(world.app.document_state.is_document_dirty(&path), "{doc:?}");
        }
    }
}

/// A close that keeps nothing drops these; the others are dropped by the
/// discard, or outlive the tab.
#[test]
fn a_tab_closed_without_parking_drops_the_kinds_it_holds() {
    let dropped = kinds_where(|world, doc| {
        let path = world.path(doc);
        let idx = world.tab_of(doc);
        let _ = world.app.close_tab_now(idx);
        !world.holds(doc, &path)
    });
    assert_eq!(
        dropped,
        [Doc::Board, Doc::Symbol, Doc::Footprint, Doc::Row, Doc::Job]
    );
}

/// Discard All clears every file's mark. An open board, diagram, project and
/// Export Job stay held: what closes them is their project's close.
#[test]
fn a_discard_clears_every_mark_and_drops_five_kinds() {
    let dropped = kinds_where(|world, doc| {
        let path = world.path(doc);
        let _ = world.app.discard_document_draft(&path);
        assert!(
            !world.app.document_state.is_document_dirty(&path),
            "{doc:?}"
        );
        !world.holds(doc, &path)
    });
    assert_eq!(
        dropped,
        [
            Doc::Sheet,
            Doc::Symbol,
            Doc::Footprint,
            Doc::Notebook,
            Doc::Report
        ]
    );
}

/// A board and an Export Job without a tab hold nothing after a discard.
#[test]
fn a_discard_drops_a_parked_board_and_a_parked_job() {
    for doc in [Doc::Board, Doc::Job] {
        let mut world = World::new();
        let path = world.path(doc);
        let idx = world.tab_of(doc);
        let _ = world.app.close_tab_parking_dirty(idx);
        let _ = world.app.discard_document_draft(&path);
        assert!(!world.holds(doc, &path), "{doc:?}");
    }
}

/// A report keeps no recovery copy. The diagram and the job are edited first:
/// an untouched new one has nothing to copy.
#[test]
fn a_tick_copies_nine_kinds() {
    const COPIED: [Doc; 9] = [
        Doc::Sheet,
        Doc::Board,
        Doc::Symbol,
        Doc::Footprint,
        Doc::Diagram,
        Doc::Project,
        Doc::Row,
        Doc::Notebook,
        Doc::Job,
    ];
    let mut world = World::new();
    world.edit_new_documents();
    let recovery = world.dir.path().join("recovery");
    let autosave = &mut world.app.document_state.autosave;
    autosave.set_dir(Some(recovery.clone()));
    world.app.ui_state.autosave_enabled = true;
    let protected: Vec<Doc> = ALL
        .into_iter()
        .filter(|doc| world.app.holds_recoverable_edits(&world.path(*doc)))
        .collect();
    assert_eq!(protected, COPIED);

    let task = world.app.update(Message::Autosave(AutosaveMsg::Ticked));
    settle_task(&mut world.app, task);
    let copied: Vec<Doc> = ALL
        .into_iter()
        .filter(|doc| sidecar::sidecar_path(&recovery, &world.path(*doc)).exists())
        .collect();
    assert_eq!(copied, COPIED);
}

/// The document moves with its file for six kinds. The others are not keyed
/// by a path a rename of one file changes, or stay where they are today.
#[test]
fn a_rekey_moves_six_kinds_and_every_stored_mark() {
    let moved = kinds_where(|world, doc| {
        let old = world.path(doc);
        let new = old.with_file_name("moved");
        let marked = world.app.document_state.is_document_stored_dirty(&old);
        world.app.rekey_document(&old, &new);
        let docs = &world.app.document_state;
        assert_eq!(docs.is_document_stored_dirty(&new), marked, "{doc:?}");
        assert!(!docs.is_document_stored_dirty(&old), "{doc:?}");
        world.holds(doc, &new) && !world.holds(doc, &old)
    });
    assert_eq!(
        moved,
        [
            Doc::Sheet,
            Doc::Board,
            Doc::Symbol,
            Doc::Footprint,
            Doc::Diagram,
            Doc::Job
        ]
    );
}

#[test]
fn a_rekeyed_draft_is_saved_and_shown_at_its_new_path() {
    for doc in [Doc::Sheet, Doc::Symbol, Doc::Footprint] {
        let mut world = World::new();
        let old = world.path(doc);
        let new = old.with_file_name("moved");
        let idx = world.tab_of(doc);
        world.app.rekey_document(&old, &new);
        let docs = &world.app.document_state;
        let own = match doc {
            Doc::Sheet => docs.engines[&new].path().map(Path::to_path_buf),
            Doc::Symbol => Some(docs.symbol_editors[&new].path.clone()),
            _ => Some(docs.footprint_editors[&new].path.clone()),
        };
        assert_eq!(own.as_deref(), Some(new.as_path()), "{doc:?}");
        assert_eq!(docs.tabs[idx].path, new, "{doc:?}");
        match &docs.tabs[idx].kind {
            TabKind::SymbolEditor(shown) | TabKind::FootprintEditor(shown) => {
                assert_eq!(shown, &new, "{doc:?}");
            }
            kind => assert!(matches!(kind, TabKind::Schematic)),
        }
    }
}

/// #2971: a board is never moved onto another open one.
#[test]
fn a_rekey_onto_an_open_board_moves_nothing() {
    let mut world = World::new();
    world.add_board("c.snxpcb");
    let old = world.path(Doc::Board);
    let taken = world.dir.path().join("c.snxpcb");
    let idx = world.tab_of(Doc::Board);
    world.app.rekey_document(&old, &taken);
    let docs = &world.app.document_state;
    assert!(docs.holds_pcb(&old) && docs.holds_pcb(&taken));
    assert_eq!(docs.tabs[idx].path, old, "the tab stays with its board");
    assert!(docs.is_document_dirty(&old));
}

#[test]
fn one_kind_holds_each_document_and_shows_its_tab() {
    let world = World::new();
    for doc in ALL {
        let path = world.path(doc);
        let holding = document_kinds()
            .into_iter()
            .filter(|kind| kind.holds(&world.app, &path))
            .count();
        assert_eq!(holding, usize::from(doc != Doc::Row), "{doc:?}");
        let tab = &world.app.document_state.tabs[world.tab_of(doc)].kind;
        let showing = document_kinds()
            .into_iter()
            .filter(|kind| kind.shows(tab))
            .count();
        assert_eq!(showing, 1, "{doc:?}");
    }
    let library = TabKind::LibraryBrowser(world.dir.path().join("lib.snxlib"));
    for tab in [library, TabKind::GerberViewer] {
        assert!(document_kind_shown(&tab).is_none(), "{tab:?}");
    }
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn every_boundary_answers_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 15] = [
        save_all_starts_a_write_for_every_kind_but_a_row,
        a_save_by_path_starts_a_write_for_six_kinds_and_refuses_the_others,
        a_save_of_the_active_tab_writes_its_own_document,
        a_save_on_a_notebook_tab_writes_the_unsaved_project_only,
        a_case_variant_finds_a_held_sheet_draft_or_project,
        every_unsaved_document_is_asked_about,
        a_tab_the_user_closes_keeps_the_unsaved_document,
        a_tab_closed_without_parking_drops_the_kinds_it_holds,
        a_discard_clears_every_mark_and_drops_five_kinds,
        a_discard_drops_a_parked_board_and_a_parked_job,
        a_tick_copies_nine_kinds,
        a_rekey_moves_six_kinds_and_every_stored_mark,
        a_rekeyed_draft_is_saved_and_shown_at_its_new_path,
        a_rekey_onto_an_open_board_moves_nothing,
        one_kind_holds_each_document_and_shows_its_tab,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
