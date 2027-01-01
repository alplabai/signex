//! Discarded means gone: after an Exclude with Discard, or a Delete, the next
//! open of the path shows the file there, never the edits that were thrown
//! away, and a document nobody discarded stays. Through the routes of the
//! Remove dialog, for every kind a file backs. Related: #3796.

use std::path::{Path, PathBuf};

use signex_types::block_diagram::{BlockDiagram, encode_block_diagram, read_block_diagram};
use signex_types::output_job::{JobOutput, JobProfile, OutputJob, OutputKind};
use signex_types::project::{LibraryEntry, LibraryEntryKind};

use super::{ALL, Doc, OLD, World};
use crate::app::block_diagram::{BlockDiagramMsg, TabEvent};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::output_job::JobTabMsg;
use crate::app::output_job::file::{read_output_job, write_output_job};
use crate::app::path_ops::{settle, settle_task};
use crate::app::{
    ExcludeDirtyChoice, FileMsg, Message, RemoveChoice, RemoveDialogState, RemoveMsg, Signex,
};
use crate::io_ports::{BinRefusal, FakeBin};

/// The two ways out of the Remove dialog that throw edits away.
#[derive(Debug, Clone, Copy)]
enum Route {
    ExcludeAndDiscard,
    Delete,
}

/// The kinds with a file the Remove dialog's routes can be given. The tests
/// build the dialog's state themselves: no row of the Projects tree removes a
/// diagram, a notebook, a report or a job today. A row of a library goes with
/// its library, and a project file is not removed so.
const REMOVABLE: [Doc; 8] = [
    Doc::Sheet,
    Doc::Board,
    Doc::Symbol,
    Doc::Footprint,
    Doc::Diagram,
    Doc::Notebook,
    Doc::Report,
    Doc::Job,
];

/// Show the Remove dialog for `target` of the first project.
fn open_dialog(app: &mut Signex, target: &Path) {
    let name = target.file_name().expect("a file name").to_string_lossy();
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: target.to_path_buf(),
        tree_path: vec![0],
        project_id: Some(app.document_state.projects[0].id),
        display_name: name.into_owned(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: target.is_dir(),
        choice: None,
    });
}

/// What the Delete card of the open dialog warns of.
fn delete_warnings(app: &Signex) -> Vec<String> {
    let dialog = app.ui_state.remove_dialog.as_ref().expect("open");
    let content = app.remove_content(dialog, signex_i18n::I18n::en_us_ref());
    content.delete_warnings()
}

/// Take `target` out of the first project by `route`, as the dialog does.
fn remove(app: &mut Signex, target: &Path, route: Route) {
    open_dialog(app, target);
    let confirm = |choice| Message::Remove(RemoveMsg::Confirm(choice));
    match route {
        Route::ExcludeAndDiscard => {
            settle(app, confirm(RemoveChoice::ExcludeFromProject));
            let dialog = app.ui_state.remove_dialog.as_ref().expect("still open");
            assert!(dialog.unsaved_prompt, "the unsaved edits are asked about");
            let discard = RemoveMsg::ExcludeDirty(ExcludeDirtyChoice::Discard);
            settle(app, Message::Remove(discard));
        }
        Route::Delete => settle(app, confirm(RemoveChoice::DeleteFile)),
    }
    assert!(app.ui_state.remove_dialog.is_none(), "the dialog is done");
}

/// A project with `parts.snxlib` in it, and a saved diagram and Export Job
/// in that library's folder.
struct Library {
    app: Signex,
    dir: tempfile::TempDir,
}

impl Library {
    fn new() -> Self {
        Self::deleting_into(FakeBin::default())
    }

    fn deleting_into(bin: FakeBin) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
        crate::test_adapter::deletes_into(&mut app, bin);
        let entry = LibraryEntry {
            path: PathBuf::from("parts.snxlib"),
            kind: LibraryEntryKind::ProjectLocal,
            library_id: None,
            unknown: Default::default(),
        };
        app.document_state.projects[0].data.libraries.push(entry);
        let library = Self { app, dir };
        library.write_files();
        library
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("parts.snxlib")
    }

    fn diagram(&self) -> PathBuf {
        self.root().join("power.snxblk")
    }

    fn job(&self) -> PathBuf {
        self.root().join("fab.snxout")
    }

    /// Take the whole library out by `route`.
    fn remove(&mut self, route: Route) {
        let root = self.root();
        remove(&mut self.app, &root, route);
    }

    /// A diagram with no block and a job with one output.
    fn write_files(&self) {
        std::fs::create_dir_all(self.root()).unwrap();
        let text = encode_block_diagram(&BlockDiagram::new()).unwrap();
        std::fs::write(self.diagram(), text).unwrap();
        let job = OutputJob {
            outputs: vec![JobOutput::new("PDF", OutputKind::SchematicPdf)],
            profiles: vec![JobProfile::new("Release", vec!["PDF".into()])],
            ..OutputJob::default()
        };
        write_output_job(&self.job(), &job).unwrap();
    }

    /// File > Open on the diagram.
    fn open_diagram(&mut self) {
        let open = FileMsg::Opened(Some(self.diagram()));
        settle(&mut self.app, Message::File(open));
    }

    fn add_block(&mut self) {
        let edit = BlockDiagramMsg::Tab {
            path: self.diagram(),
            event: TabEvent::AddBlockPressed,
        };
        settle(&mut self.app, Message::from(edit));
        assert!(self.app.document_state.is_document_dirty(&self.diagram()));
    }

    fn blocks_shown(&self) -> usize {
        let diagrams = &self.app.document_state.block_diagrams;
        diagrams.editors[&self.diagram()].diagram.blocks.len()
    }

    fn blocks_on_disk(&self) -> usize {
        let read = read_block_diagram(&self.diagram()).unwrap();
        read.diagram.blocks.len()
    }

    /// The job's row in the Projects tree.
    fn open_job(&mut self) {
        let open = self.app.open_output_job_tab(self.job());
        settle_task(&mut self.app, open);
    }

    fn add_output(&mut self) {
        let edit = JobTabMsg::OutputAdded {
            job: self.job(),
            kind: OutputKind::Gerber,
        };
        settle(&mut self.app, Message::from(edit));
        assert!(self.app.document_state.is_document_dirty(&self.job()));
    }

    /// Close the tab in view, its edits kept.
    fn close_tab(&mut self) {
        let shown = self.app.document_state.active_tab;
        let close = self.app.close_tab_parking_dirty(shown);
        settle_task(&mut self.app, close);
    }

    /// The diagram with one unsaved block and its tab closed.
    fn with_parked_diagram() -> Self {
        let mut library = Self::new();
        library.open_diagram();
        library.add_block();
        library.close_tab();
        assert_eq!(library.blocks_shown(), 1, "the edit is kept");
        library
    }

    /// The job with one unsaved output and its tab closed.
    fn with_parked_job() -> Self {
        let mut library = Self::new();
        library.open_job();
        library.add_output();
        library.close_tab();
        assert_eq!(library.app.document_state.output_jobs.len(), 1, "kept");
        library
    }

    /// Open the diagram again: it is the file's, with nothing unsaved.
    fn assert_diagram_opens_from_its_file(&mut self) {
        self.open_diagram();
        assert_eq!(self.blocks_on_disk(), 0, "the discard wrote nothing");
        assert_eq!(self.blocks_shown(), 0, "the discarded block is back");
        assert!(!self.app.document_state.is_document_dirty(&self.diagram()));
    }

    /// As [`Self::assert_diagram_opens_from_its_file`], for the job.
    fn assert_job_opens_from_its_file(&mut self) {
        self.open_job();
        let on_disk = read_output_job(&self.job()).unwrap();
        assert_eq!(on_disk.outputs.len(), 1, "the discard wrote nothing");
        let shown = &self.app.document_state.output_jobs[&self.job()];
        assert_eq!(shown, &on_disk, "the discarded output is back");
        assert!(!self.app.document_state.is_document_dirty(&self.job()));
    }
}

#[test]
fn a_diagram_discarded_with_its_library_opens_from_its_file() {
    let mut library = Library::with_parked_diagram();
    library.remove(Route::ExcludeAndDiscard);
    library.assert_diagram_opens_from_its_file();
}

/// The tab's side of the diagram, where a Properties value still being typed
/// waits, goes with the edits.
#[test]
fn a_discarded_diagram_leaves_no_view_behind() {
    for route in [Route::ExcludeAndDiscard, Route::Delete] {
        let mut library = Library::with_parked_diagram();
        let path = library.diagram();
        let views = &library.app.document_view.block_diagrams;
        assert!(views.contains_key(&path), "kept with the parked diagram");
        library.remove(route);
        let views = &library.app.document_view.block_diagrams;
        assert!(!views.contains_key(&path), "{route:?}");
    }
}

/// The same for a notebook, whose view stays with its project when its tab
/// closes.
#[test]
fn a_discarded_notebook_leaves_no_view_behind() {
    for route in [Route::ExcludeAndDiscard, Route::Delete] {
        let mut world = World::new();
        crate::test_adapter::deletes_into(&mut world.app, FakeBin::default());
        let path = world.path(Doc::Notebook);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, OLD).unwrap();
        let id = world.app.document_state.projects[0].id;
        world.app.ui_state.notebook_tabs.entry(id).or_default();
        let tab = world.tab_of(Doc::Notebook);
        let close = world.app.close_tab_parking_dirty(tab);
        settle_task(&mut world.app, close);
        assert!(world.app.ui_state.notebook_tabs.contains_key(&id), "kept");
        remove(&mut world.app, &path, route);
        let views = &world.app.ui_state.notebook_tabs;
        assert!(!views.contains_key(&id), "{route:?}");
    }
}

#[test]
fn a_job_discarded_with_its_library_opens_from_its_file() {
    let mut library = Library::with_parked_job();
    library.remove(Route::ExcludeAndDiscard);
    library.assert_job_opens_from_its_file();
}

#[test]
fn a_diagram_discarded_while_its_tab_is_open_opens_from_its_file() {
    let mut library = Library::new();
    library.open_diagram();
    library.add_block();
    library.remove(Route::ExcludeAndDiscard);
    library.assert_diagram_opens_from_its_file();
}

#[test]
fn a_job_discarded_while_its_tab_is_open_opens_from_its_file() {
    let mut library = Library::new();
    library.open_job();
    library.add_output();
    library.remove(Route::ExcludeAndDiscard);
    library.assert_job_opens_from_its_file();
}

/// The files are put back after the delete, as a version control checkout or
/// a copy from the bin does.
#[test]
fn a_diagram_deleted_with_its_library_opens_from_the_file_put_back() {
    let mut library = Library::with_parked_diagram();
    library.remove(Route::Delete);
    assert!(!library.root().exists(), "deleted");
    library.write_files();
    library.assert_diagram_opens_from_its_file();
}

#[test]
fn a_job_deleted_with_its_library_opens_from_the_file_put_back() {
    let mut library = Library::with_parked_job();
    library.remove(Route::Delete);
    assert!(!library.root().exists(), "deleted");
    library.write_files();
    library.assert_job_opens_from_its_file();
}

/// The harm: the discarded block reaches the file with the next edit's save.
#[test]
fn the_next_save_after_a_discard_writes_only_the_new_edit() {
    let mut library = Library::with_parked_diagram();
    library.remove(Route::ExcludeAndDiscard);
    library.open_diagram();
    library.add_block();
    let path = library.diagram();
    let save = library.app.begin_document_path_save(&path).expect("saves");
    settle_task(&mut library.app, save);
    assert_eq!(library.blocks_on_disk(), 1);
}

/// The kinds of [`REMOVABLE`] still held, or still marked unsaved, after
/// `route` took their own file out with the tab closed.
fn left_after(route: Route) -> Vec<Doc> {
    REMOVABLE
        .into_iter()
        .filter(|doc| {
            let (world, path) = world_without(*doc, route);
            world.holds(*doc, &path) || world.app.document_state.is_document_dirty(&path)
        })
        .collect()
}

/// A world whose unsaved `doc`, its tab closed, was taken out by `route`,
/// and the path it was held at.
fn world_without(doc: Doc, route: Route) -> (World, PathBuf) {
    let mut world = World::new();
    crate::test_adapter::deletes_into(&mut world.app, FakeBin::default());
    let path = world.path(doc);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, OLD).unwrap();
    let tab = world.tab_of(doc);
    let close = world.app.close_tab_parking_dirty(tab);
    settle_task(&mut world.app, close);
    assert!(world.holds(doc, &path), "{doc:?} is kept");
    remove(&mut world.app, &path, route);
    let is_deleted = matches!(route, Route::Delete);
    assert_eq!(!path.exists(), is_deleted, "{doc:?}: {route:?}");
    (world, path)
}

#[test]
fn no_kind_is_held_after_an_exclude_with_discard() {
    let left = left_after(Route::ExcludeAndDiscard);
    assert!(left.is_empty(), "still held: {left:?}");
}

#[test]
fn no_kind_is_held_after_a_delete() {
    let left = left_after(Route::Delete);
    assert!(left.is_empty(), "still held: {left:?}");
}

/// The opposite loss: only what was taken out goes. Every other unsaved
/// document stays, and stays marked unsaved.
#[test]
fn the_documents_nobody_discarded_stay_unsaved() {
    for route in [Route::ExcludeAndDiscard, Route::Delete] {
        for gone in REMOVABLE {
            let (world, _) = world_without(gone, route);
            for kept in ALL.into_iter().filter(|doc| *doc != gone) {
                let path = world.path(kept);
                let docs = &world.app.document_state;
                assert!(world.holds(kept, &path), "{route:?} {gone:?}: {kept:?}");
                let is_marked = kept == Doc::Row || docs.is_document_dirty(&path);
                assert!(is_marked, "{route:?} {gone:?}: {kept:?}");
            }
        }
    }
}

/// A delete the bin refused discards nothing.
#[test]
fn a_delete_that_fails_keeps_the_unsaved_documents() {
    let refusal = BinRefusal::Failed("the bin is full".into());
    let mut library = Library::deleting_into(FakeBin::refusing(refusal));
    library.open_diagram();
    library.add_block();
    library.close_tab();
    library.open_job();
    library.add_output();
    library.close_tab();
    library.remove(Route::Delete);
    assert!(library.root().exists(), "nothing moved");
    let (diagram, job) = (library.diagram(), library.job());
    let docs = &library.app.document_state;
    assert_eq!(library.blocks_shown(), 1);
    assert_eq!(docs.output_jobs[&job].outputs.len(), 2);
    assert!(docs.is_document_dirty(&diagram) && docs.is_document_dirty(&job));
    let views = &library.app.document_view.block_diagrams;
    assert!(views.contains_key(&diagram), "its view stays too");
}

const LOST: &str = "has unsaved edits. Delete does not save them, so they are lost.";

/// The Delete card names the unsaved document before the click, for every
/// kind a file backs.
#[test]
fn the_delete_card_names_an_unsaved_document_of_every_kind() {
    let mut world = World::new();
    for doc in REMOVABLE {
        let path = world.path(doc);
        open_dialog(&mut world.app, &path);
        let name = path.file_name().unwrap().to_string_lossy();
        assert_eq!(
            delete_warnings(&world.app),
            [format!("{name} {LOST}")],
            "{doc:?}"
        );
    }
}

/// A folder counts what is inside it, held without a tab too, and the card
/// follows documents that become unsaved while the dialog is open.
#[test]
fn the_delete_card_of_a_folder_counts_what_is_unsaved_in_it_right_now() {
    let mut library = Library::with_parked_diagram();
    let root = library.root();
    open_dialog(&mut library.app, &root);
    let said = delete_warnings(&library.app);
    assert_eq!(said, [format!("power.snxblk {LOST}")]);

    library.open_job();
    library.add_output();
    let said = delete_warnings(&library.app);
    let two = "2 documents have unsaved edits: fab.snxout, power.snxblk. \
               Delete does not save them, so they are lost.";
    assert_eq!(said, [two]);

    // The sheet beside the folder is not in it.
    let beside = library.dir.path().join("beside.snxsch");
    for path in [root.join("s1.snxsym"), root.join("s2.snxsym"), beside] {
        library.app.document_state.mark_document_dirty(&path);
    }
    let said = delete_warnings(&library.app);
    let four = "4 documents have unsaved edits: fab.snxout, power.snxblk, s1.snxsym \
                and 1 more. Delete does not save them, so they are lost.";
    assert_eq!(said, [four]);
}

/// Nothing unsaved: no warning, and one press of Delete is enough, as before.
#[test]
fn a_delete_with_nothing_unsaved_warns_of_nothing() {
    let mut library = Library::new();
    library.open_diagram();
    let root = library.root();
    open_dialog(&mut library.app, &root);
    assert!(delete_warnings(&library.app).is_empty());
    library.remove(Route::Delete);
    assert!(!root.exists(), "deleted");
}

/// Cancel after the warning leaves the files and the edits as they were.
#[test]
fn cancel_after_the_warning_keeps_the_files_and_the_edits() {
    let mut library = Library::with_parked_diagram();
    let root = library.root();
    open_dialog(&mut library.app, &root);
    let pick = RemoveMsg::ChoicePicked(RemoveChoice::DeleteFile);
    settle(&mut library.app, Message::Remove(pick));
    settle(&mut library.app, Message::Remove(RemoveMsg::Close));
    assert!(library.app.ui_state.remove_dialog.is_none());
    assert!(library.diagram().exists() && library.job().exists());
    assert_eq!(library.blocks_shown(), 1);
    let docs = &library.app.document_state;
    assert!(docs.is_document_dirty(&library.diagram()));
}
