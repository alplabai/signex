//! #2326: a notebook's unsaved text is kept in a recovery copy like a
//! sheet's. Real files and the real recovery store: a notebook typed in by
//! one run is offered by the next, and Restore, Discard, Decide later, Save
//! and Reload from disk each do to the copy what they do for a sheet.
//! Restoring runs no cell and gives no permission to run one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_cell_runtime::{InstalledRuntime, RuntimeManifest};
use signex_notebook::Template;
use signex_notebook::attachment::DesignValues;
use signex_notebook::cell::{
    CELL_CACHE_PATH, CachedCell, CellCache, CellState, RunInputs, RunOutput, Trigger,
    TrustQuestion, TrustSession, cells_in, helpers_hash, source_hash, state_of, trusted_cache,
};

use super::tests::{NOTEBOOK, app_in, body, is_dirty, notebook_file, open, send};
use super::{Load, NotebookMsg};
use crate::app::notebook_cells::{
    NewResults, NotebookCellsMsg, RecordUse, Running, RuntimeState, result_record,
};
use crate::app::state::ProjectId;
use crate::app::{Message, OverlayMsg, Signex};
use crate::autosave::{AutosaveMsg, RecoveryChoice, sidecar};
use crate::config_root::scoped::TestConfigRoot;

/// When the stored result of a cell was made.
const RAN_AT: &str = "2026-11-28T10:00";

const WITH_CELL: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Ripple\n\
    #python(label: \"ripple\")[```python\nprint(1)\n```]\n";

/// A project folder beside the recovery folder its runs share.
struct Bench {
    root: tempfile::TempDir,
}

impl Bench {
    fn empty() -> Self {
        let root = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir(root.path().join("p")).expect("the project folder");
        Bench { root }
    }

    fn holding(text: impl AsRef<[u8]>) -> Self {
        let bench = Self::empty();
        let folder = bench.project().join("notebook");
        std::fs::create_dir(folder).expect("the notebook folder");
        std::fs::write(bench.file(), text).expect("the notebook");
        bench
    }

    fn project(&self) -> PathBuf {
        self.root.path().join("p")
    }

    fn file(&self) -> PathBuf {
        notebook_file(&self.project())
    }

    fn recovery(&self) -> PathBuf {
        self.root.path().join("recovery")
    }

    fn copy(&self) -> PathBuf {
        sidecar::sidecar_path(&self.recovery(), &self.file())
    }

    /// Where the copy is while the notebook has no file: filed by its
    /// project too, which has no id here.
    fn new_copy(&self) -> PathBuf {
        sidecar::never_saved_path(&self.recovery(), &self.file(), None)
    }

    /// A run of the app with autosave on and the project's notebook open.
    fn run(&self) -> (Signex, ProjectId) {
        let (mut app, id) = app_in(&self.project());
        let autosave = &mut app.document_state.autosave;
        autosave.set_dir(Some(self.recovery()));
        app.ui_state.autosave_enabled = true;
        open(&mut app, id);
        (app, id)
    }

    /// A run that typed an `x` and was autosaved, then ended without a save.
    fn crash_after_typing(&self) {
        let (mut app, id) = self.run();
        type_x(&mut app, id);
        tick(&mut app);
        assert!(self.copy().is_file(), "the tick kept a copy");
    }

    /// An earlier run's copy of the notebook holding `text`.
    fn leave_copy(&self, text: impl AsRef<[u8]>) {
        sidecar::write(&self.recovery(), &self.file(), text.as_ref()).expect("the copy");
    }
}

fn settle(app: &mut Signex, message: Message) {
    let task = app.update(message);
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

fn send_cells(app: &mut Signex, msg: NotebookCellsMsg) {
    settle(app, msg.into());
}

fn type_x(app: &mut Signex, id: ProjectId) {
    let action = super::edit::typed('x');
    send(
        app,
        NotebookMsg::TextActed {
            project_id: id,
            action,
        },
    );
}

fn tick(app: &mut Signex) {
    settle(app, Message::Autosave(AutosaveMsg::Ticked));
}

fn answer(app: &mut Signex, choice: RecoveryChoice) {
    settle(app, Message::Autosave(AutosaveMsg::Recovery(choice)));
}

fn save(app: &mut Signex, id: ProjectId) {
    send(app, NotebookMsg::SavePressed { project_id: id });
}

fn offered(app: &Signex) -> Option<PathBuf> {
    let offer = app.document_state.autosave.current_offer();
    offer.map(|offer| offer.path.clone())
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("readable")
}

#[test]
fn a_tick_keeps_a_copy_of_unsaved_text_and_leaves_the_file_alone() {
    let bench = Bench::holding(NOTEBOOK);
    let (mut app, id) = bench.run();
    tick(&mut app);
    assert!(!bench.copy().exists(), "nothing unsaved, no copy");

    type_x(&mut app, id);
    tick(&mut app);

    assert_eq!(
        read(&bench.copy()),
        NOTEBOOK.replacen("#import", "x#import", 1)
    );
    assert_eq!(read(&bench.file()), NOTEBOOK);
    assert!(is_dirty(&app, id));
}

#[test]
fn no_copy_is_written_while_autosave_is_off() {
    let bench = Bench::holding(NOTEBOOK);
    let (mut app, id) = bench.run();
    app.ui_state.autosave_enabled = false;
    type_x(&mut app, id);
    assert!(is_dirty(&app, id), "a tick has text to write");
    tick(&mut app);
    assert!(!bench.copy().exists());
}

#[test]
fn unsaved_text_comes_back_after_a_crash() {
    let bench = Bench::holding(NOTEBOOK);
    bench.crash_after_typing();

    let (mut app, id) = bench.run();
    assert_eq!(offered(&app), Some(bench.file()));
    assert!(!is_dirty(&app, id), "nothing changes before the answer");
    answer(&mut app, RecoveryChoice::Restore);

    assert!(body(&app, id).starts_with("x#import"));
    assert!(is_dirty(&app, id), "as unsaved text");
    assert_eq!(read(&bench.file()), NOTEBOOK, "the file is not written");
    assert!(bench.copy().is_file(), "the copy stays until a save");

    save(&mut app, id);
    assert!(read(&bench.file()).contains("x#import"));
    assert!(!bench.copy().exists());
}

/// A notebook with no file yet has nothing to compare its copy with.
#[test]
fn a_notebook_never_saved_comes_back_after_a_crash() {
    let bench = Bench::empty();
    let (mut app, id) = bench.run();
    send(
        &mut app,
        NotebookMsg::TemplatePicked {
            project_id: id,
            template: Template::DesignReport,
        },
    );
    let typed = body(&app, id);
    tick(&mut app);
    drop(app);

    assert!(bench.new_copy().is_file(), "filed as never saved");

    let (mut app, id) = bench.run();
    assert_eq!(offered(&app), Some(bench.file()));
    answer(&mut app, RecoveryChoice::Restore);

    assert_eq!(app.document_state.notebooks[&id].load, Load::Open);
    assert_eq!(body(&app, id), typed);
    assert!(is_dirty(&app, id));
    assert!(!bench.file().exists(), "written only by Save");
    save(&mut app, id);
    assert!(read(&bench.file()).ends_with(&typed));
    assert!(!bench.copy().exists());
    assert!(!bench.new_copy().exists());
}

/// The notebook's file is gone when its tab opens (another branch), and back
/// when it opens again in the same run. Its copy is filed by the path, as
/// that of every document with a file, so it is offered then.
#[test]
fn the_copy_is_offered_once_a_missing_file_is_back() {
    let bench = Bench::holding(NOTEBOOK);
    bench.crash_after_typing();
    let file_copy = bench.copy();
    std::fs::remove_file(bench.file()).expect("the file goes");
    let (mut app, id) = bench.run();
    assert_eq!(app.document_state.notebooks[&id].load, Load::Missing);
    assert_eq!(offered(&app), None, "no copy of a notebook never saved");
    assert!(file_copy.is_file());

    std::fs::write(bench.file(), NOTEBOOK).expect("the file is back");
    let idx = app.notebook_tab_index(id).expect("the tab");
    let _closed = app.close_tab_now(idx);
    open(&mut app, id);

    assert_eq!(offered(&app), Some(bench.file()));
    answer(&mut app, RecoveryChoice::Restore);
    assert!(body(&app, id).starts_with("x#import"));
    assert!(is_dirty(&app, id));
    assert_eq!(read(&bench.file()), NOTEBOOK);
}

#[test]
fn a_save_removes_the_copy_with_autosave_off_too() {
    let bench = Bench::holding(NOTEBOOK);
    let (mut app, id) = bench.run();
    type_x(&mut app, id);
    tick(&mut app);
    assert!(bench.copy().is_file(), "the tick kept a copy");
    app.ui_state.autosave_enabled = false;
    save(&mut app, id);
    assert!(!bench.copy().exists());
}

/// A save refused because the file changed leaves the text unsaved.
#[test]
fn a_refused_save_keeps_the_copy() {
    let bench = Bench::holding(NOTEBOOK);
    let (mut app, id) = bench.run();
    type_x(&mut app, id);
    tick(&mut app);
    let theirs = NOTEBOOK.replace("Power stage", "Charger");
    std::fs::write(bench.file(), theirs).expect("the other program writes");
    save(&mut app, id);
    assert!(is_dirty(&app, id));
    assert!(read(&bench.copy()).contains("x#import"));
}

#[test]
fn discard_in_the_prompt_removes_the_copy_and_changes_nothing_else() {
    let bench = Bench::holding(NOTEBOOK);
    bench.crash_after_typing();
    let (mut app, id) = bench.run();
    answer(&mut app, RecoveryChoice::Discard);
    assert!(!bench.copy().exists());
    assert!(!is_dirty(&app, id));
    assert!(body(&app, id).starts_with("#import"));
    drop(app);
    assert_eq!(offered(&bench.run().0), None);
}

#[test]
fn discarding_the_text_or_reloading_the_file_removes_the_copy() {
    let bench = Bench::holding(NOTEBOOK);
    let (mut app, id) = bench.run();
    type_x(&mut app, id);
    tick(&mut app);
    let discarded = app.discard_document_draft(&bench.file());
    let swept = app.autosave_sweep();
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, iced::Task::batch([discarded, swept]))
        .expect("the discard settles");
    assert!(!bench.copy().exists(), "discarded");

    open(&mut app, id);
    type_x(&mut app, id);
    tick(&mut app);
    assert!(bench.copy().is_file());
    std::fs::write(bench.file(), NOTEBOOK.replace("Power stage", "Charger"))
        .expect("the other program writes");
    save(&mut app, id);
    settle(
        &mut app,
        Message::Overlay(OverlayMsg::DiskConflictReloadChosen),
    );
    assert!(body(&app, id).contains("Charger"));
    assert!(!bench.copy().exists(), "reloaded");
}

/// "Decide later": this run's text neither replaces nor removes the copy.
#[test]
fn a_copy_kept_for_later_is_offered_when_the_tab_opens_again() {
    let bench = Bench::holding(NOTEBOOK);
    bench.crash_after_typing();
    let earlier = read(&bench.copy());
    let (mut app, id) = bench.run();
    answer(&mut app, RecoveryChoice::Later);

    type_x(&mut app, id);
    type_x(&mut app, id);
    tick(&mut app);
    assert_eq!(read(&bench.copy()), earlier, "a tick keeps it");
    save(&mut app, id);
    assert_eq!(read(&bench.copy()), earlier, "a save keeps it");
    open(&mut app, id);
    assert_eq!(offered(&app), None, "not asked while the tab stays open");

    let idx = app.notebook_tab_index(id).expect("the tab");
    let _closed = app.close_tab_now(idx);
    open(&mut app, id);
    assert_eq!(offered(&app), Some(bench.file()));
    answer(&mut app, RecoveryChoice::Restore);
    assert!(body(&app, id).starts_with("x#import"));
}

#[test]
fn a_copy_that_holds_nothing_new_is_removed() {
    let bench = Bench::holding(NOTEBOOK);
    bench.leave_copy(NOTEBOOK);
    let (mut app, id) = bench.run();
    assert_eq!(offered(&app), None, "identical to the file");
    assert!(!bench.copy().exists());

    type_x(&mut app, id);
    tick(&mut app);
    assert!(bench.copy().is_file());
    let undo = iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Backspace);
    send(
        &mut app,
        NotebookMsg::TextActed {
            project_id: id,
            action: undo,
        },
    );
    tick(&mut app);
    assert!(!bench.copy().exists(), "the text is the file's again");
}

/// The same text under another header is no unsaved text: the notebook
/// keeps the header of its file.
#[test]
fn a_copy_of_the_same_text_changes_nothing_when_restored() {
    let bench = Bench::holding(NOTEBOOK);
    bench.leave_copy(NOTEBOOK.replace("format = ", "format   = "));
    let (mut app, id) = bench.run();
    answer(&mut app, RecoveryChoice::Restore);
    assert!(!is_dirty(&app, id));
    assert_eq!(app.notebook_tab_file_text(id).as_deref(), Some(NOTEBOOK));
    assert!(!bench.copy().exists());
}

#[test]
fn a_copy_that_is_no_notebook_leaves_the_open_one_as_it_is() {
    let bench = Bench::holding(NOTEBOOK);
    bench.leave_copy("+++\nno header end");
    let (mut app, id) = bench.run();
    answer(&mut app, RecoveryChoice::Restore);
    assert!(app.document_view.error_notice.is_some(), "it says so");
    assert!(!is_dirty(&app, id));
    assert!(body(&app, id).starts_with("#import"));
}

/// The copy may hold what only that version knows, so it is kept: text typed
/// after the refusal is not written over it. A newer minor parses here, a
/// newer major does not.
#[test]
fn a_copy_a_newer_signex_wrote_is_refused_for_that_reason_and_stays() {
    for token in ["snxnbk/1.99", "snxnbk/2"] {
        let bench = Bench::holding(NOTEBOOK);
        let newer = NOTEBOOK.replace("snxnbk/1", token);
        bench.leave_copy(&newer);
        let (mut app, id) = bench.run();
        answer(&mut app, RecoveryChoice::Restore);

        let notice = app.document_view.error_notice.as_ref().expect("a card");
        let line = notice.detail_line_en_us();
        assert!(line.contains("written by a newer Signex"), "{line}");
        assert!(!line.contains("holds no"), "{line}");
        assert!(!is_dirty(&app, id), "{token}");
        assert_eq!(offered(&app), Some(bench.file()), "on offer again");

        type_x(&mut app, id);
        assert!(is_dirty(&app, id), "{token}: a tick has text to write");
        tick(&mut app);
        assert_eq!(read(&bench.copy()), newer, "{token}");
    }
}

/// Nothing can be restored into a file that takes no edit: its copy stays
/// for a run that can.
#[test]
fn a_file_that_takes_no_edit_is_not_offered_its_copy() {
    let newer = NOTEBOOK.replace("snxnbk/1", "snxnbk/1.2").into_bytes();
    let not_text = vec![0xff, 0xfe, b'=', b' ', b'A'];
    for file in [newer, not_text] {
        let bench = Bench::holding(file);
        bench.leave_copy(NOTEBOOK);
        let (mut app, _) = bench.run();
        tick(&mut app);
        assert_eq!(offered(&app), None);
        assert_eq!(read(&bench.copy()), NOTEBOOK);
    }
}

/// A run, a question waiting and the answers given this session are about
/// the text the copy replaces. None of them reaches the restored cells.
#[test]
fn a_restore_runs_no_cell_and_every_question_is_asked_again() {
    let bench = Bench::holding(WITH_CELL);
    bench.crash_after_typing();
    let (mut app, id) = bench.run();
    app.ui_state.notebook_tabs.cells.runs_here_as = Some(true);
    let kept = app.ui_state.notebook_tabs.cells.prefs.trust.clone();
    let stop = signex_cell_runtime::StopFlag::new();
    let asker = app.window_subject();
    let cells = &mut app.ui_state.notebook_tabs.get_mut(&id).expect("tab").cells;
    cells.generation = 4;
    cells.running = Some(Running {
        generation: 4,
        trigger: Trigger::All,
        asker,
        confine: None,
        stop: stop.clone(),
    });
    cells.session = TrustSession {
        notebook: Some(true),
        project: Some(true),
    };
    cells.asking = Some((TrustQuestion::Project, Trigger::All));

    answer(&mut app, RecoveryChoice::Restore);

    assert!(body(&app, id).starts_with("x#import"));
    let cells = &app.ui_state.notebook_tabs[&id].cells;
    assert!(stop.is_stopped(), "the run of the replaced text ends");
    assert!(!cells.is_running(), "no cell runs");
    assert_eq!(cells.generation, 4, "no run was started");
    assert_eq!(cells.session, TrustSession::default());
    assert!(cells.asking.is_none() && cells.last_run.is_none());
    let trust = &app.ui_state.notebook_tabs.cells.prefs.trust;
    assert_eq!(*trust, kept, "the kept answers are untouched");

    send_cells(&mut app, NotebookCellsMsg::RunAllPressed { project_id: id });
    let cells = &app.ui_state.notebook_tabs[&id].cells;
    let asked = Some((TrustQuestion::Project, Trigger::All));
    assert_eq!(cells.asking, asked, "the person is asked again");
    assert_eq!(cells.generation, 4, "and nothing runs before the answer");
}

/// Everything that could start a run is in place: cells run here, and the
/// person's kept answer covers these very cells. A worker process is started
/// by a run alone, and each run counts `generation` up.
#[test]
fn a_restore_asks_for_no_worker_and_shows_its_cells_as_not_run() {
    let bench = Bench::holding(WITH_CELL);
    bench.crash_after_typing();
    let (mut app, id) = bench.run();
    let shared = &mut app.ui_state.notebook_tabs.cells;
    shared.runs_here_as = Some(true);
    let inputs = RunInputs::of_cells(&cells_in("design.snxnbk", WITH_CELL).0);
    let root = bench.project().to_string_lossy().into_owned();
    shared.prefs.trust.record_project(&root, &inputs, true);

    let reading = app.update(Message::Autosave(AutosaveMsg::Recovery(
        RecoveryChoice::Restore,
    )));
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, reading)
        .expect("everything the restore started ends");

    assert!(body(&app, id).starts_with("x#import"), "the copy is in");
    let tab = &app.ui_state.notebook_tabs[&id];
    assert_eq!(tab.cells.generation, 0, "no run was asked for");
    assert!(!tab.cells.is_running() && tab.cells.last_run.is_none());
    assert!(tab.cells.asking.is_none(), "nor a question");
    let page = tab.compile.last.as_ref().expect("the page is compiled");
    let summary = &page.cells.summary;
    assert_eq!((summary.cells, summary.not_run), (1, 1), "{summary:?}");
}

/// A Python runtime as last checked; its folder holds no worker to start.
fn runtime_ready(root: PathBuf) -> RuntimeState {
    let manifest = RuntimeManifest {
        format: String::new(),
        python: "3.12.7".into(),
        platform: String::new(),
        worker: "worker".into(),
        protocol: 0,
        files: BTreeMap::new(),
    };
    RuntimeState::Ready(Arc::new(InstalledRuntime { root, manifest }))
}

/// Store the result the cell of [`WITH_CELL`] gave at [`RAN_AT`] in `id`'s
/// project, as a run does.
fn store_result(app: &Signex, id: ProjectId) {
    let project = app.document_state.project_by_id(id).expect("the project");
    let project_dir = project.dir().to_path_buf();
    let mut cache = CellCache::default();
    cache.insert(
        "ripple",
        CachedCell {
            source_hash: source_hash(&cells_in("design.snxnbk", WITH_CELL).0[0].source),
            runtime: "Python 3.12.7".into(),
            inputs: Vec::new(),
            output: RunOutput::default(),
            ran_at: RAN_AT.into(),
        },
    );
    let helpers = signex_cell_runtime::notebook_helpers(&project_dir).expect("the helpers");
    let asker = app.window_subject();
    let record = result_record(app, &asker, &project_dir, RecordUse::Save);
    let results = NewResults {
        project_dir,
        cache,
        helpers: helpers_hash(&helpers),
    };
    results.save(&record).expect("the results are stored");
}

/// The state of the notebook's one cell, from the result stored in the
/// project.
fn cell_state(app: &Signex, id: ProjectId) -> CellState {
    let project = app.document_state.project_by_id(id).expect("the project");
    let asker = app.window_subject();
    let kept = result_record(app, &asker, project.dir(), RecordUse::Read).read();
    let cells = cells_in("design.snxnbk", &body(app, id)).0;
    let results = std::fs::read(project.dir().join(CELL_CACHE_PATH)).expect("the stored results");
    let helpers = signex_cell_runtime::notebook_helpers(project.dir()).expect("the helpers");
    let record = kept.record.as_ref();
    let cache = trusted_cache(Some(&results), record, &helpers_hash(&helpers));
    let runtime = app.ui_state.notebook_tabs.cells.runtime.status();
    state_of(&cells[0], &cache, &DesignValues::new(), &runtime)
}

/// A result an earlier run stored is shown for the cell it came from, with
/// the date it had; for a cell the copy changed it is out of date. Neither
/// runs the cell.
#[test]
fn a_restored_cell_shows_its_stored_result_with_its_date_or_as_out_of_date() {
    let _data = TestConfigRoot::fresh();
    let cached = CellState::Cached {
        ran_at: RAN_AT.into(),
    };
    let out_of_date = CellState::OutOfDate {
        source_changed: true,
        runtime_changed: false,
        changes: Vec::new(),
    };
    for (was, typed, state, counts) in [
        ("= Ripple", "= Ripple, again", cached, (1, 0)),
        ("print(1)", "print(2)", out_of_date, (0, 1)),
    ] {
        let bench = Bench::holding(WITH_CELL);
        bench.leave_copy(WITH_CELL.replace(was, typed));
        let (mut app, id) = bench.run();
        store_result(&app, id);
        let shared = &mut app.ui_state.notebook_tabs.cells;
        shared.runs_here_as = Some(true);
        shared.runtime = runtime_ready(bench.root.path().join("python"));

        answer(&mut app, RecoveryChoice::Restore);

        assert!(body(&app, id).contains(typed), "the copy is in");
        let tab = &app.ui_state.notebook_tabs[&id];
        assert_eq!(tab.cells.generation, 0, "{typed}: no run was asked for");
        assert!(!tab.cells.is_running() && tab.cells.last_run.is_none());
        assert!(tab.cells.asking.is_none(), "{typed}: nor a question");
        let page = tab.compile.last.as_ref().expect("the page is compiled");
        let summary = &page.cells.summary;
        let shown = (summary.cached, summary.out_of_date);
        assert_eq!(shown, counts, "{typed}: {summary:?}");
        assert_eq!(cell_state(&app, id), state, "{typed}");
    }
}
