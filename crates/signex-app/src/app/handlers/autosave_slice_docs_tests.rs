//! #4512, #2326: the unsaved edits of a block diagram, of an Export Job and
//! of a Design Notebook are kept in a recovery copy like a sheet's. Real files
//! and the real recovery store: what one run edited is offered by the next,
//! and Restore, Discard, Save, Reload and a close each do to the copy what
//! they do for a sheet. That a restored job runs nothing is in
//! `output_job/recovery_tests.rs`, and that a restored notebook runs no cell
//! in `notebook_tab/tests_recovery.rs`.

use std::path::{Path, PathBuf};

use iced::widget::text_editor::{Action, Edit};
use signex_notebook::{NotebookFile, NotebookLoad};
use signex_types::block_diagram::{
    BlockDiagram, BlockFields, encode_block_diagram, read_block_diagram,
};
use signex_types::document_id::DocumentId;
use signex_types::output_job::{JobOutput, OutputJob, OutputKind, parse_output_job};
use signex_types::schematic::Point;

use crate::app::block_diagram::{BlockDiagramMsg, TabEvent};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::notebook_tab::NotebookMsg;
use crate::app::output_job::file::{read_output_job, write_output_job};
use crate::app::output_job::{JobTabMsg, ListPurpose};
use crate::app::path_ops::{settle, settle_task};
use crate::app::state::ErrorNotice;
use crate::app::{FileMsg, Message, OverlayMsg, Signex};
use crate::autosave::{AutosaveMsg, RecoveryChoice, sidecar};
use crate::persist::DiskDrift;

mod conditions;
mod project_ids;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Diagram,
    Job,
    Notebook,
}

const KINDS: [Kind; 3] = [Kind::Diagram, Kind::Job, Kind::Notebook];

/// What [`Run::edit`] types into a notebook. No other text of these tests'
/// notebooks has the letter, so counting it counts the edits.
const TYPED: char = 'x';

/// How often a notebook's text was edited.
fn edits_in(body: &str) -> usize {
    body.chars().filter(|c| *c == TYPED).count()
}

/// A project folder beside the recovery folder its runs share. The file
/// names are those New gives a first document of the project.
struct Bench {
    root: tempfile::TempDir,
    kind: Kind,
}

impl Bench {
    /// A project with no document of the kind.
    fn empty(kind: Kind) -> Self {
        let root = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir(root.path().join("p")).expect("the project folder");
        Self { root, kind }
    }

    /// A project with a saved document that has nothing in it.
    fn saved(kind: Kind) -> Self {
        let bench = Self::empty(kind);
        match kind {
            Kind::Diagram => {
                let text = encode_block_diagram(&BlockDiagram::new()).expect("encodes");
                std::fs::write(bench.file(), text).expect("the diagram");
            }
            Kind::Job => write_output_job(&bench.file(), &OutputJob::default()).expect("the job"),
            Kind::Notebook => bench.write_notebook("= N\n"),
        }
        bench
    }

    fn write_notebook(&self, text: &str) {
        let file = self.file();
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
        std::fs::write(file, text).expect("the notebook");
    }

    fn project(&self) -> PathBuf {
        self.root.path().join("p")
    }

    fn file(&self) -> PathBuf {
        self.file_in(&self.project())
    }

    /// The document of the same name in the project folder `project`.
    fn file_in(&self, project: &Path) -> PathBuf {
        project.join(match self.kind {
            Kind::Diagram => "ProjectA.snxblk",
            Kind::Job => "ProjectA.snxout",
            Kind::Notebook => "notebook/design.snxnbk",
        })
    }

    /// A copy no document of the kind is read from.
    fn no_document(&self) -> &'static [u8] {
        match self.kind {
            Kind::Diagram | Kind::Job => b"no document",
            // Any other text is a notebook's.
            Kind::Notebook => b"+++\nno document",
        }
    }

    fn recovery(&self) -> PathBuf {
        self.root.path().join("recovery")
    }

    /// Where the document's copy is: one with no file yet is filed by its
    /// project too, which has no id here.
    fn copy(&self) -> PathBuf {
        if self.file().exists() {
            return sidecar::sidecar_path(&self.recovery(), &self.file());
        }
        self.new_copy(None)
    }

    /// Where the copy of the document is while it was never saved, in the
    /// project `project`.
    fn new_copy(&self, project: Option<DocumentId>) -> PathBuf {
        sidecar::never_saved_path(&self.recovery(), &self.file(), project)
    }

    /// A run of the app with autosave on and nothing of the kind open.
    fn start(&self) -> Run<'_> {
        let mut app = app_workspace(&self.project().to_string_lossy(), &[]);
        app.document_state.active_project = Some(app.document_state.projects[0].id);
        (app.document_state.autosave).set_dir(Some(self.recovery()));
        app.ui_state.autosave_enabled = true;
        Run { app, bench: self }
    }

    /// [`Self::start`] with the document's tab open.
    fn run(&self) -> Run<'_> {
        let mut run = self.start();
        run.open();
        run
    }

    /// A run that edited the document and was autosaved, then ended without
    /// a save.
    fn crash_after_an_edit(&self) {
        let mut run = self.run();
        run.edit();
        run.tick();
        assert!(self.copy().is_file(), "{:?}: a copy is kept", self.kind);
    }

    /// The outputs, blocks or edits in the file.
    fn on_disk(&self) -> usize {
        match self.kind {
            Kind::Diagram => {
                let read = read_block_diagram(&self.file()).expect("reads");
                read.diagram.blocks.len()
            }
            Kind::Job => read_output_job(&self.file()).expect("reads").outputs.len(),
            Kind::Notebook => {
                let text = std::fs::read_to_string(self.file()).expect("text");
                edits_in(&NotebookFile::parse(&text).expect("reads").body)
            }
        }
    }

    /// Another program writes a document with two blocks, outputs or edits.
    fn write_outside(&self) {
        match self.kind {
            Kind::Diagram => {
                let mut diagram = BlockDiagram::new();
                for name in ["A", "B"] {
                    let fields = BlockFields::named(name, Point::new(0.0, 0.0));
                    let ids = &mut signex_types::object_id::UuidV7Ids;
                    diagram.add_block(ids, fields).expect("a block");
                }
                let text = encode_block_diagram(&diagram).expect("encodes");
                std::fs::write(self.file(), text).expect("writes");
            }
            Kind::Job => {
                let job = OutputJob {
                    outputs: vec![
                        JobOutput::new("A", OutputKind::Bom),
                        JobOutput::new("B", OutputKind::Bom),
                    ],
                    ..OutputJob::default()
                };
                write_output_job(&self.file(), &job).expect("writes");
            }
            Kind::Notebook => self.write_notebook("= Theirs\nxx\n"),
        }
    }
}

struct Run<'a> {
    app: Signex,
    bench: &'a Bench,
}

impl Run<'_> {
    fn send(&mut self, message: impl Into<Message>) {
        settle(&mut self.app, message.into());
    }

    fn open(&mut self) {
        let path = self.bench.file();
        match self.bench.kind {
            Kind::Diagram => self.send(Message::File(FileMsg::Opened(Some(path)))),
            Kind::Job => {
                let task = self.app.open_output_job_tab(path);
                settle_task(&mut self.app, task);
                self.wake();
            }
            Kind::Notebook => self.open_notebook(),
        }
    }

    /// File ▸ New for the kind. A project has one notebook, whose tab is
    /// empty while it has no file.
    fn new_document(&mut self) {
        match self.bench.kind {
            Kind::Diagram => self.send(BlockDiagramMsg::NewRequested),
            Kind::Job => {
                let task = self.app.list_project_jobs(ListPurpose::New);
                settle_task(&mut self.app, task);
            }
            Kind::Notebook => self.open_notebook(),
        }
    }

    fn open_notebook(&mut self) {
        let project = self.app.document_state.active_project;
        self.send(NotebookMsg::OpenRequested { project });
    }

    /// Any message: `update` starts the recovery checks that are due.
    fn wake(&mut self) {
        self.send(Message::noop());
    }

    /// Add one block or output, or type one letter.
    fn edit(&mut self) {
        self.edit_at(self.bench.file());
        assert!(self.is_dirty(), "{:?}: edited", self.bench.kind);
    }

    fn edit_at(&mut self, path: PathBuf) {
        match self.bench.kind {
            Kind::Diagram => self.send(BlockDiagramMsg::Tab {
                path,
                event: TabEvent::AddBlockPressed,
            }),
            Kind::Job => self.send(JobTabMsg::OutputAdded {
                job: path,
                kind: OutputKind::Gerber,
            }),
            Kind::Notebook => self.type_in_notebook(&path),
        }
    }

    /// The first letter starts a notebook that has no file.
    fn type_in_notebook(&mut self, path: &Path) {
        let project_id = self.app.notebook_at_path(path).expect("held");
        let notebook = &self.app.document_state.notebooks[&project_id];
        self.send(match notebook.load {
            NotebookLoad::Missing => NotebookMsg::ImportRead {
                project_id,
                result: Ok(TYPED.to_string()),
            },
            _ => NotebookMsg::TextActed {
                project_id,
                action: Action::Edit(Edit::Insert(TYPED)),
            },
        });
    }

    /// The blocks, outputs or edits in the open document.
    fn shown(&self) -> usize {
        self.shown_at(&self.bench.file())
    }

    fn shown_at(&self, path: &Path) -> usize {
        let docs = &self.app.document_state;
        match self.bench.kind {
            Kind::Diagram => docs.block_diagrams.editors[path].diagram.blocks.len(),
            Kind::Job => docs.output_jobs[path].outputs.len(),
            Kind::Notebook => {
                let id = docs.notebook_at_path(path).expect("held");
                edits_in(docs.notebooks[&id].body.as_deref().unwrap_or_default())
            }
        }
    }

    fn is_dirty(&self) -> bool {
        (self.app.document_state).is_document_dirty(&self.bench.file())
    }

    fn tick(&mut self) {
        self.send(Message::Autosave(AutosaveMsg::Ticked));
    }

    fn answer(&mut self, choice: RecoveryChoice) {
        self.send(Message::Autosave(AutosaveMsg::Recovery(choice)));
    }

    /// Ctrl+S, its write not run yet.
    fn begin_save(&mut self) -> iced::Task<Message> {
        crate::test_adapter::saves_to_disk(&mut self.app);
        if self.bench.kind == Kind::Notebook {
            // Its tab saves it, not the save of the active document.
            let asked_by = self.app.window_subject();
            let save = (self.app).begin_notebook_save_at(&self.bench.file(), asked_by);
            return save.expect("the save starts");
        }
        self.app.save_active_document().expect("the save starts")
    }

    fn save(&mut self) {
        let task = self.begin_save();
        settle_task(&mut self.app, task);
    }

    /// Close the document's tab as its × does, unsaved edits kept.
    fn close(&mut self) {
        let path = self.bench.file();
        let tabs = &self.app.document_state.tabs;
        let idx = (tabs.iter().position(|tab| tab.path == path)).expect("its tab");
        let task = self.app.close_tab_parking_dirty(idx);
        settle_task(&mut self.app, task);
    }

    fn offered(&self) -> Option<PathBuf> {
        let offer = self.app.document_state.autosave.current_offer();
        offer.map(|offer| offer.path.clone())
    }
}

fn bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).expect("readable")
}

#[test]
fn a_tick_copies_the_unsaved_edits_and_leaves_the_file_alone() {
    for kind in KINDS {
        let bench = Bench::saved(kind);
        let before = bytes(&bench.file());
        let mut run = bench.run();
        run.tick();
        assert!(!bench.copy().exists(), "{kind:?}: nothing unsaved");

        run.edit();
        run.tick();

        assert!(bench.copy().is_file(), "{kind:?}");
        assert_eq!(bytes(&bench.file()), before, "{kind:?}");
        assert!(run.is_dirty(), "{kind:?}");
    }
}

#[test]
fn unsaved_edits_come_back_after_a_crash() {
    for kind in KINDS {
        let bench = Bench::saved(kind);
        bench.crash_after_an_edit();
        let before = bytes(&bench.file());

        let mut run = bench.run();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
        assert_eq!(run.shown(), 0, "{kind:?}: nothing before the answer");
        run.answer(RecoveryChoice::Restore);

        assert_eq!(run.shown(), 1, "{kind:?}");
        assert!(run.is_dirty(), "{kind:?}: as unsaved edits");
        assert_eq!(bytes(&bench.file()), before, "{kind:?}: not written");
        assert!(bench.copy().is_file(), "{kind:?}: kept until a save");

        run.save();
        assert_eq!(bench.on_disk(), 1, "{kind:?}");
        assert!(!run.is_dirty(), "{kind:?}");
        assert!(!bench.copy().exists(), "{kind:?}");
    }
}

/// A closed tab keeps its unsaved edits, and so does a crash after it.
#[test]
fn edits_behind_a_closed_tab_come_back_after_a_crash() {
    for kind in KINDS {
        let bench = Bench::saved(kind);
        let mut run = bench.run();
        run.edit();
        run.close();
        run.tick();
        assert!(bench.copy().is_file(), "{kind:?}");
        drop(run);

        let mut run = bench.run();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
        run.answer(RecoveryChoice::Restore);
        assert_eq!(run.shown(), 1, "{kind:?}");
    }
}

/// A new document has no file yet, so nothing opens it after a crash: its
/// copy is offered to the next new one, which has the same name.
#[test]
fn a_document_never_saved_comes_back_after_a_crash() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let mut run = bench.start();
        run.new_document();
        run.edit();
        run.tick();
        assert!(bench.copy().is_file(), "{kind:?}");
        drop(run);

        let mut run = bench.start();
        run.new_document();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
        run.answer(RecoveryChoice::Restore);

        assert_eq!(run.shown(), 1, "{kind:?}");
        assert!(run.is_dirty(), "{kind:?}");
        assert!(!bench.file().exists(), "{kind:?}: written only by Save");
        run.save();
        assert_eq!(bench.on_disk(), 1, "{kind:?}");
        assert!(!bench.new_copy(None).exists(), "{kind:?}");
        assert!(!bench.copy().exists(), "{kind:?}");
    }
}

/// New marks a job unsaved at once. Until it is edited there is nothing to
/// copy, and the next new one is offered nothing.
#[test]
fn an_untouched_new_job_has_no_copy() {
    let bench = Bench::empty(Kind::Job);
    let mut run = bench.start();
    run.new_document();
    assert!(run.is_dirty());
    run.tick();
    assert!(!bench.copy().exists());

    run.edit();
    run.tick();
    assert!(bench.copy().is_file());
    let jobs = &mut run.app.document_state.output_jobs;
    jobs.insert(bench.file(), OutputJob::default());
    run.tick();
    assert!(!bench.copy().exists(), "empty again");
    drop(run);

    let mut run = bench.start();
    run.new_document();
    assert_eq!(run.offered(), None);
}

/// A save refused because the file changed leaves the edits unsaved, with
/// their copy. Reload drops the edits, and the copy with them.
///
/// A job's refused save asks with the File Changed on Disk card. A diagram's
/// says so in a plain notice; the card comes up for it when a History restore
/// finds the changed file (`restore_found_disk_drift`), so it is put up here.
#[test]
fn a_refused_save_keeps_the_copy_and_a_reload_removes_it() {
    for kind in KINDS {
        let bench = Bench::saved(kind);
        let mut run = bench.run();
        run.edit();
        run.tick();
        bench.write_outside();
        run.save();
        assert!(run.is_dirty(), "{kind:?}");
        assert!(bench.copy().is_file(), "{kind:?}: nothing was saved");
        assert_eq!(bench.on_disk(), 2, "{kind:?}: the other program's");
        if kind == Kind::Diagram {
            let card = ErrorNotice::disk_changed(bench.file(), DiskDrift::Changed);
            run.app.document_view.error_notice = Some(card);
        }

        run.send(Message::Overlay(OverlayMsg::DiskConflictReloadChosen));
        assert_eq!(run.shown(), 2, "{kind:?}: the file's");
        assert!(!run.is_dirty(), "{kind:?}");
        assert!(!bench.copy().exists(), "{kind:?}");
    }
}

/// The copy goes once the write has landed, and not when the document was
/// edited on while it ran.
#[test]
fn a_save_in_flight_keeps_the_copy_of_edits_it_does_not_write() {
    for kind in KINDS {
        let bench = Bench::saved(kind);
        let mut run = bench.run();
        run.edit();
        run.tick();
        let save = run.begin_save();
        assert!(bench.copy().is_file(), "{kind:?}: not landed yet");
        run.edit();
        settle_task(&mut run.app, save);

        assert_eq!(bench.on_disk(), 1, "{kind:?}");
        assert!(run.is_dirty(), "{kind:?}: the later edit");
        assert!(bench.copy().is_file(), "{kind:?}");
    }
}

#[test]
fn a_save_removes_the_copy_with_autosave_off_too() {
    for kind in KINDS {
        let bench = Bench::saved(kind);
        let mut run = bench.run();
        run.edit();
        run.tick();
        run.app.ui_state.autosave_enabled = false;
        run.save();
        assert!(!bench.copy().exists(), "{kind:?}");
    }
}

/// Discard All, for a document open or behind a closed tab.
#[test]
fn discarded_edits_leave_no_copy() {
    for kind in KINDS {
        for closed in [false, true] {
            let bench = Bench::saved(kind);
            let mut run = bench.run();
            run.edit();
            run.tick();
            if closed {
                run.close();
                assert!(bench.copy().is_file(), "{kind:?}: kept by the close");
            }
            let discarded = run.app.discard_document_draft(&bench.file());
            let swept = run.app.autosave_sweep();
            settle_task(&mut run.app, iced::Task::batch([discarded, swept]));
            assert!(!bench.copy().exists(), "{kind:?}, closed {closed}");
        }
    }
}

#[test]
fn discard_in_the_prompt_removes_the_copy_and_changes_nothing_else() {
    for kind in KINDS {
        let bench = Bench::saved(kind);
        bench.crash_after_an_edit();
        let mut run = bench.run();
        run.answer(RecoveryChoice::Discard);
        assert!(!bench.copy().exists(), "{kind:?}");
        assert_eq!(run.shown(), 0, "{kind:?}");
        assert!(!run.is_dirty(), "{kind:?}");
    }
}

/// The prompt goes with the tab it is about. The copy stays, and is offered
/// when the document opens again. A notebook is held until its project
/// closes, so its prompt stays up.
#[test]
fn closing_the_tab_before_an_answer_keeps_the_copy_for_the_next_open() {
    for kind in [Kind::Diagram, Kind::Job] {
        let bench = Bench::saved(kind);
        bench.crash_after_an_edit();
        let mut run = bench.run();
        assert!(run.offered().is_some(), "{kind:?}");
        run.close();
        assert_eq!(run.offered(), None, "{kind:?}");
        assert!(bench.copy().is_file(), "{kind:?}");
        run.open();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
    }
}

/// "Decide later": this run's edits neither replace nor remove the copy.
#[test]
fn a_copy_kept_for_later_is_not_replaced() {
    for kind in KINDS {
        let bench = Bench::saved(kind);
        bench.crash_after_an_edit();
        let earlier = bytes(&bench.copy());
        let mut run = bench.run();
        run.answer(RecoveryChoice::Later);
        run.edit();
        run.edit();
        run.tick();
        assert_eq!(bytes(&bench.copy()), earlier, "{kind:?}: a tick");
        run.save();
        assert_eq!(bytes(&bench.copy()), earlier, "{kind:?}: a save");
    }
}

/// The failed restore removes no copy. The next tick with unsaved edits
/// writes over it, as for every kind.
#[test]
fn a_copy_that_cannot_be_read_is_said_and_changes_nothing() {
    for kind in KINDS {
        let bench = Bench::saved(kind);
        let copy = bench.no_document();
        sidecar::write(&bench.recovery(), &bench.file(), copy).expect("a copy");
        let mut run = bench.run();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
        run.answer(RecoveryChoice::Restore);
        assert!(run.app.document_view.error_notice.is_some(), "{kind:?}");
        assert!(!run.is_dirty(), "{kind:?}");
        assert_eq!(run.shown(), 0, "{kind:?}");
        assert_eq!(bytes(&bench.copy()), copy, "{kind:?}");
    }
}

/// A diagram of a newer format takes no edit, so nothing can be restored
/// into it: its copy stays for a Signex that can.
#[test]
fn a_read_only_diagram_is_not_offered_its_copy() {
    let bench = Bench::saved(Kind::Diagram);
    bench.crash_after_an_edit();
    let copy = bytes(&bench.copy());
    let text = std::fs::read_to_string(bench.file()).expect("text");
    let newer = text.replacen("snxblk/1\"", "snxblk/1.1\"", 1);
    assert_ne!(newer, text, "fixture");
    std::fs::write(bench.file(), newer).expect("the newer file");

    let mut run = bench.run();
    run.tick();

    assert_eq!(run.offered(), None);
    assert_eq!(bytes(&bench.copy()), copy);
}

/// A job whose folder is half typed cannot be saved, and is copied.
#[test]
fn a_job_that_cannot_be_saved_yet_is_copied_and_comes_back() {
    let bench = Bench::saved(Kind::Job);
    let mut run = bench.run();
    run.edit();
    run.send(JobTabMsg::FolderEdited {
        job: bench.file(),
        text: "../".into(),
    });
    let draft = run.app.document_state.output_jobs[&bench.file()].clone();
    assert!(draft.fault().is_some(), "fixture: Save refuses it");
    run.tick();
    let text = std::fs::read_to_string(bench.copy()).expect("a copy");
    assert_eq!(parse_output_job(&text).expect("reads"), draft);
    drop(run);

    let mut run = bench.run();
    run.answer(RecoveryChoice::Restore);
    assert_eq!(run.app.document_state.output_jobs[&bench.file()], draft);
}
