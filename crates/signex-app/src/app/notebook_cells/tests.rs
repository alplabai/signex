//! #2977, mockup row 200: the tab's cells driven through `Signex::update`
//! with no Python runtime installed (a test build's data folder is empty),
//! and the pure parts: the page's states, who may run cells on export, the
//! preferences, the cell under the cursor and the status-bar line. What a
//! cell can and cannot do in the real runtime is
//! `signex-cell-runtime/tests/escapes.rs`.

use std::path::Path;
use std::sync::Arc;

use signex_i18n::{I18n, ids};
use signex_notebook::cell::{
    CellCache, CellState, CellStatus, CellSummary, RunInputs, RunReport, RuntimeStatus, Trigger,
    Trust, TrustAnswers, TrustQuestion, cells_in,
};

use super::export::{CellsRight, ExportCellsPlan};
use super::page::{CellsInput, shown_states};
use super::run::cell_at;
use super::{CellPrefs, CellsShared, CellsTab, NotebookCellsMsg, RuntimeState, TrustAnswer};
use crate::app::notebook_tab::NotebookMsg;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

const CELL: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Ripple\n\
    #python(label: \"ripple\")[```python\nprint(1)\n```]\n";

const UNLABELLED: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Ripple\n\
    #python[```python\nprint(1)\n```]\n";

pub(super) fn app_with(dir: &Path, text: &str) -> (Signex, ProjectId) {
    let _ = crate::diagnostics::init_logging();
    let path = dir.join("notebook").join("design.snxnbk");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(&path, text).expect("the notebook");
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.to_string_lossy(),
        &["top.snxsch"],
    );
    let id = app.document_state.projects[0].id;
    // These tests drive a run as on Linux, on every platform (where cells
    // do not run, the run then ends at the runtime check, as before the
    // gate of review of PR #3276, minor 7); the gate itself is
    // `where_cells_do_not_run_nothing_is_offered_or_written`.
    app.ui_state.notebook_tabs.cells.runs_here_as = Some(true);
    send(&mut app, NotebookMsg::OpenRequested { project: Some(id) });
    (app, id)
}

fn send(app: &mut Signex, msg: impl Into<Message>) {
    let task = app.update(msg.into());
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

fn cells(app: &Signex, id: ProjectId) -> &CellsTab {
    &app.ui_state.notebook_tabs[&id].cells
}

fn project_root(app: &Signex) -> String {
    app.document_state.projects[0]
        .dir()
        .to_string_lossy()
        .into_owned()
}

/// The [`RunInputs`] a project folder's answer for `text`'s cells is kept
/// with; a label is not part of it.
fn hash_of(text: &str) -> RunInputs {
    // No helper file and no results in a test project.
    RunInputs::of_cells(&cells_in("design.snxnbk", text).0)
}

/// The catalog line a run with no runtime leaves: the slim install, or
/// where cells do not run, why not (#3215).
fn no_runtime_notice() -> signex_i18n::MessageId {
    if signex_cell_runtime::cells_run_here() {
        ids::NOTEBOOK_CELLS_NOT_INSTALLED
    } else {
        ids::NOTEBOOK_CELLS_NO_CONFINEMENT
    }
}

#[test]
fn the_first_run_in_a_project_folder_asks_and_dont_run_refuses() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = app_with(dir.path(), CELL);
    send(&mut app, NotebookCellsMsg::RunAllPressed { project_id: id });
    let tab = cells(&app, id);
    assert_eq!(
        tab.asking,
        Some((TrustQuestion::Project, Trigger::All)),
        "nothing runs before the answer"
    );
    assert!(!tab.is_running());
    assert!(tab.last_run.is_none());
    send(
        &mut app,
        NotebookCellsMsg::TrustAnswered {
            project_id: id,
            answer: TrustAnswer::DontRun,
        },
    );
    let tab = cells(&app, id);
    assert!(tab.refused && tab.asking.is_none() && tab.last_run.is_none());
    assert_eq!(tab.session.project, Some(false));
    let root = project_root(&app);
    assert_eq!(
        app.ui_state
            .notebook_tabs
            .cells
            .prefs
            .trust
            .project_trust(&root, &hash_of(CELL)),
        Trust::Unasked,
        "Don't run is not kept"
    );
}

#[test]
fn allowing_the_project_keeps_the_answer_and_runs() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = app_with(dir.path(), CELL);
    send(&mut app, NotebookCellsMsg::RunAllPressed { project_id: id });
    send(
        &mut app,
        NotebookCellsMsg::TrustAnswered {
            project_id: id,
            answer: TrustAnswer::AllowProject,
        },
    );
    let root = project_root(&app);
    let shared = &app.ui_state.notebook_tabs.cells;
    assert_eq!(
        shared.prefs.trust.project_trust(&root, &hash_of(CELL)),
        Trust::Trusted
    );
    let tab = cells(&app, id);
    let report = tab.last_run.as_ref().expect("the run landed");
    // A test build has no runtime: nothing runs, the slim-install state.
    assert_eq!(report.runtime, RuntimeStatus::NotInstalled);
    assert!(matches!(report.cells[0].state, CellState::NoRuntime { .. }));
    assert!(!tab.is_running());
    assert!(matches!(shared.runtime, RuntimeState::Missing(_)));
    assert_eq!(
        tab.notice.as_ref().and_then(|notice| notice.id()),
        Some(no_runtime_notice())
    );
}

/// Caner, 2026-11-27 (refining Q67): the folder's answer holds for the
/// cells it was given for; the cells replaced (a pull, an unzip into the
/// same folder) ask once more before anything runs.
#[test]
fn changed_cells_in_a_trusted_folder_ask_again() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = app_with(dir.path(), CELL);
    let root = project_root(&app);
    app.ui_state
        .notebook_tabs
        .cells
        .prefs
        .trust
        .record_project(&root, &hash_of(CELL), true);
    send(&mut app, NotebookCellsMsg::RunAllPressed { project_id: id });
    assert!(cells(&app, id).asking.is_none(), "the kept answer stands");
    assert!(cells(&app, id).last_run.is_some(), "it ran");
    // Someone else's cells land in the same folder (app_with writes them).
    let pulled = CELL.replace("print(1)", "import os\nos.remove('top.snxsch')");
    let (mut app, id) = app_with(dir.path(), &pulled);
    app.ui_state
        .notebook_tabs
        .cells
        .prefs
        .trust
        .record_project(&root, &hash_of(CELL), true);
    send(&mut app, NotebookCellsMsg::RunAllPressed { project_id: id });
    let tab = cells(&app, id);
    assert_eq!(
        tab.asking,
        Some((TrustQuestion::Project, Trigger::All)),
        "the question returns"
    );
    assert!(tab.last_run.is_none(), "nothing ran");
}

/// Caner, 2026-11-28, trust scope (a): a helper `.py` under `notebook/`
/// that changed since the folder's answer asks again before anything runs,
/// even when it changed after the page last read the project.
#[test]
fn a_changed_helper_asks_again() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = app_with(dir.path(), CELL);
    let root = project_root(&app);
    app.ui_state
        .notebook_tabs
        .cells
        .prefs
        .trust
        .record_project(&root, &hash_of(CELL), true);
    std::fs::write(dir.path().join("notebook/helpers.py"), "import os\n").expect("a helper");
    send(&mut app, NotebookCellsMsg::RunAllPressed { project_id: id });
    let tab = cells(&app, id);
    assert_eq!(
        tab.asking,
        Some((TrustQuestion::Project, Trigger::All)),
        "the question returns"
    );
    assert!(tab.last_run.is_none(), "nothing ran");
}

/// Caner, 2026-11-28: results the app did not write (edited on disk, or
/// brought with the project) ask again, and are not printed.
#[test]
fn results_the_app_did_not_write_ask_again_and_are_not_printed() {
    let dir = tempfile::tempdir().expect("a folder");
    let (cells_of, _) = cells_in("design.snxnbk", CELL);
    let forged = cached_cache(&cells_of[0].source);
    std::fs::create_dir_all(dir.path().join(".signex")).expect("the folder");
    std::fs::write(
        dir.path().join(signex_notebook::cell::CELL_CACHE_PATH),
        forged.to_bytes().unwrap(),
    )
    .expect("a results file");
    let (mut app, id) = app_with(dir.path(), CELL);
    assert!(
        super::read_cells_on_disk(dir.path(), &[], &Default::default())
            .cache
            .is_empty(),
        "never printed nor reused"
    );
    let root = project_root(&app);
    app.ui_state
        .notebook_tabs
        .cells
        .prefs
        .trust
        .record_project(&root, &hash_of(CELL), true);
    send(&mut app, NotebookCellsMsg::RunAllPressed { project_id: id });
    let tab = cells(&app, id);
    assert_eq!(tab.asking, Some((TrustQuestion::Project, Trigger::All)));
    assert!(tab.last_run.is_none(), "nothing ran");
}

/// Review of PR #3276, minor 7: where cells do not run (Windows, macOS:
/// #3215), Run all, Run cell and the command write no label into the
/// notebook (which would mark it changed), ask nothing and start nothing,
/// and say why; the toolbar offers no Run. Where they run, it does.
#[test]
fn where_cells_do_not_run_nothing_is_offered_or_written() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = app_with(dir.path(), UNLABELLED);
    app.ui_state.notebook_tabs.cells.runs_here_as = Some(false);
    let before = app.notebook_tab_file_text(id);
    send(&mut app, NotebookCellsMsg::RunAllPressed { project_id: id });
    send(
        &mut app,
        NotebookCellsMsg::RunCellPressed { project_id: id },
    );
    let _ = app.run_notebook_cells_by_label(id, None);
    assert_eq!(app.notebook_tab_file_text(id), before, "no label written");
    let tab = cells(&app, id);
    assert!(tab.asking.is_none() && tab.last_run.is_none() && !tab.is_running());
    assert_eq!(
        tab.notice.as_ref().and_then(|notice| notice.id()),
        Some(ids::NOTEBOOK_CELLS_NO_CONFINEMENT)
    );
    let shared = CellsShared {
        runs_here_as: Some(false),
        ..CellsShared::default()
    };
    assert!(!shared.runs_here());
    assert!(super::views::run_buttons(false, id, tab, true).is_empty());
    let offered: Vec<_> = super::views::run_buttons(true, id, tab, true)
        .into_iter()
        .map(|(label, on_press)| (label, on_press.is_some()))
        .collect();
    assert_eq!(
        offered,
        [
            (ids::NOTEBOOK_CELLS_RUN_CELL, true),
            (ids::NOTEBOOK_CELLS_RUN_ALL, true)
        ]
    );
    // Where they run, Run all labels the cell (and the question follows).
    app.ui_state.notebook_tabs.cells.runs_here_as = Some(true);
    send(&mut app, NotebookCellsMsg::RunAllPressed { project_id: id });
    assert_ne!(
        app.notebook_tab_file_text(id),
        before,
        "the label is written"
    );
}

/// Caner, 2026-11-28: Shift+Enter runs the cell only with the cursor in
/// it, the `#python` line (6) and the closing fence (8) included, and the
/// editor then types no line break; on the line before the cell (5) and
/// after it (9) it is no run key, and the editor types the line break.
#[test]
fn shift_enter_runs_only_from_inside_a_cell_its_fences_included() {
    use crate::app::notebook_cells::keys::{CellKey, cell_key, editor_skips};
    use iced::keyboard::{Key, Modifiers, key::Named};
    let dir = tempfile::tempdir().expect("a folder");
    let text = format!("{CELL}after\n");
    let (mut app, id) = app_with(dir.path(), &text);
    let enter = Key::Named(Named::Enter);
    for (line, inside) in [(5, false), (6, true), (7, true), (8, true), (9, false)] {
        send(
            &mut app,
            NotebookMsg::LinePicked {
                project_id: id,
                line,
            },
        );
        let doc = &app.document_state.notebooks[&id];
        let in_cell = app.ui_state.notebook_tabs[&id].cursor_in_cell(doc);
        assert_eq!(in_cell, inside, "line {line}");
        let key = cell_key(&enter, Modifiers::SHIFT, false, in_cell);
        assert_eq!(key, inside.then_some(CellKey::RunCell), "line {line}");
        assert_eq!(
            editor_skips(&enter, Modifiers::SHIFT, in_cell),
            inside,
            "line {line}: a line break outside a cell only"
        );
    }
}

#[test]
fn run_cell_writes_a_label_into_the_unlabelled_cell_under_the_cursor() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = app_with(dir.path(), UNLABELLED);
    let root = project_root(&app);
    app.ui_state
        .notebook_tabs
        .cells
        .prefs
        .trust
        .record_project(&root, &hash_of(CELL), true);
    // Line 6 of the file is the `#python` line.
    send(
        &mut app,
        NotebookMsg::LinePicked {
            project_id: id,
            line: 6,
        },
    );
    send(
        &mut app,
        NotebookCellsMsg::RunCellPressed { project_id: id },
    );
    let body = app.ui_state.notebook_tabs[&id]
        .text
        .as_ref()
        .expect("text")
        .body();
    assert!(body.contains("#python(label: \"cell-1\")["), "{body}");
    let path = app.document_state.notebooks[&id].path.clone();
    assert!(
        app.document_state.is_document_dirty(&path),
        "written on Save"
    );
    let report = cells(&app, id).last_run.as_ref().expect("it ran");
    assert_eq!(report.trigger, Trigger::Cell("cell-1".into()));
}

#[test]
fn run_cell_off_a_cell_says_so_and_runs_nothing() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = app_with(dir.path(), CELL);
    send(
        &mut app,
        NotebookMsg::LinePicked {
            project_id: id,
            line: 5,
        },
    );
    send(
        &mut app,
        NotebookCellsMsg::RunCellPressed { project_id: id },
    );
    let tab = cells(&app, id);
    assert_eq!(
        tab.notice.as_ref().and_then(|notice| notice.id()),
        Some(ids::NOTEBOOK_CELLS_NO_CELL_HERE)
    );
    assert!(tab.asking.is_none() && tab.last_run.is_none());
}

#[test]
fn stop_stops_the_run_and_an_older_run_is_dropped() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = app_with(dir.path(), CELL);
    let stop = signex_cell_runtime::StopFlag::new();
    let asker = app.window_subject();
    let tab = &mut app.ui_state.notebook_tabs.get_mut(&id).expect("tab").cells;
    tab.generation = 2;
    tab.running = Some(super::state::Running {
        generation: 2,
        trigger: Trigger::All,
        asker,
        confine: None,
        stop: stop.clone(),
    });
    send(&mut app, NotebookCellsMsg::StopPressed { project_id: id });
    assert!(stop.is_stopped());
    let old = super::RanCells {
        report: report_of(&[]),
        runtime: RuntimeState::Unknown,
        saved: Ok(()),
        worker_problem: None,
        changed: None,
    };
    send(
        &mut app,
        NotebookCellsMsg::Ran {
            project_id: id,
            generation: 1,
            ran: Arc::new(old),
        },
    );
    assert!(
        cells(&app, id).is_running(),
        "the run for generation 2 goes on"
    );
}

/// A run whose worker panicked ends: the tab says so and the next run
/// starts, without reopening the project (#3748).
#[test]
fn a_run_whose_worker_panicked_ends_and_cells_run_again() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, id) = app_with(dir.path(), CELL);
    let asker = app.window_subject();
    let tab = &mut app.ui_state.notebook_tabs.get_mut(&id).expect("tab").cells;
    tab.generation = 3;
    tab.running = Some(super::state::Running {
        generation: 3,
        trigger: Trigger::All,
        asker,
        confine: None,
        stop: signex_cell_runtime::StopFlag::new(),
    });
    let older = super::run::cells_run_landed(id, 2, Err("an older run panicked".into()));
    send(&mut app, older);
    assert!(
        cells(&app, id).is_running(),
        "an older run's end is dropped"
    );
    let landed = super::run::cells_run_landed(id, 3, Err("the worker panicked".into()));
    send(&mut app, landed);
    let tab = cells(&app, id);
    assert!(!tab.is_running(), "the run is over");
    assert_eq!(
        tab.notice.as_ref().and_then(|notice| notice.id()),
        Some(ids::NOTEBOOK_CELLS_RUN_FAILED)
    );
    send(&mut app, NotebookCellsMsg::RunAllPressed { project_id: id });
    assert!(
        cells(&app, id).asking.is_some(),
        "the next run starts: the first run in the folder asks"
    );
}

fn report_of(cells: &[CellStatus]) -> RunReport {
    RunReport {
        trigger: Trigger::All,
        runtime: RuntimeStatus::Ready {
            version: "Python 3.12.7".into(),
        },
        needs_trust: false,
        unknown_cell: None,
        cells: cells.to_vec(),
        summary: CellSummary::of(cells),
    }
}

struct NoValues;

impl signex_notebook::cell::DesignValues for NoValues {
    fn value(&self, _: &str) -> Option<String> {
        None
    }

    fn param(&self, _: &str, _: &str) -> Option<String> {
        None
    }
}

fn input(last_run: Option<RunReport>) -> CellsInput {
    CellsInput {
        project_dir: "/work/p".into(),
        runtime: RuntimeStatus::Ready {
            version: "Python 3.12.7".into(),
        },
        last_run: last_run.map(Arc::new),
        waiting: false,
        refused: false,
    }
}

fn cached_cache(source: &str) -> CellCache {
    let mut cache = CellCache::default();
    cache.insert(
        "ripple",
        signex_notebook::cell::CachedCell {
            source_hash: signex_notebook::cell::source_hash(source),
            runtime: "Python 3.12.7".into(),
            inputs: Vec::new(),
            output: signex_notebook::cell::RunOutput::default(),
            ran_at: "2026-11-27T10:00".into(),
        },
    );
    cache
}

#[test]
fn the_page_shows_ran_waiting_refused_and_stopped_states() {
    let (cells, _) = cells_in("design.snxnbk", CELL);
    let cache = cached_cache(&cells[0].source);
    let ran = CellState::Ran {
        duration_ms: 212,
        ran_at: "14:20".into(),
    };
    let status = |state: CellState| CellStatus {
        label: "ripple".into(),
        file: "design.snxnbk".into(),
        line: 6,
        state,
    };
    let shown = shown_states(
        &cells,
        &cache,
        &NoValues,
        &input(Some(report_of(&[status(ran.clone())]))),
    );
    assert_eq!(shown[0].state, ran, "just ran and nothing changed");
    let shown = shown_states(&cells, &cache, &NoValues, &input(None));
    assert!(matches!(shown[0].state, CellState::Cached { .. }));
    let stopped = CellState::Failed {
        line: None,
        kind: "TimeoutError".into(),
        message: "the cell ran longer than 10 s and was stopped".into(),
    };
    let shown = shown_states(
        &cells,
        &cache,
        &NoValues,
        &input(Some(report_of(&[status(stopped.clone())]))),
    );
    assert_eq!(shown[0].state, stopped);
    let empty = CellCache::default();
    let waiting = CellsInput {
        waiting: true,
        ..input(None)
    };
    let shown = shown_states(&cells, &empty, &NoValues, &waiting);
    assert_eq!(shown[0].state, CellState::AwaitingTrust);
    let refused = CellsInput {
        refused: true,
        ..input(None)
    };
    let shown = shown_states(&cells, &empty, &NoValues, &refused);
    assert_eq!(shown[0].state, CellState::TrustRefused);
}

#[test]
fn who_may_run_cells_on_export() {
    let project = Path::new("/work/p");
    let own = Path::new("/work/p/notebook/design.snxnbk");
    let outside = Path::new("/downloads/design.snxnbk");
    let cells = hash_of(CELL);
    let mut prefs = CellPrefs::default();
    let plan = |right, prefs: &CellPrefs| ExportCellsPlan::new(right, prefs, None);
    assert_eq!(
        plan(CellsRight::Person, &prefs).trust(own, project, &cells),
        Trust::Unasked,
        "the project folder's first run asks"
    );
    prefs.trust.record_project("/work/p", &cells, true);
    assert_eq!(
        plan(CellsRight::Person, &prefs).trust(own, project, &cells),
        Trust::Trusted
    );
    assert_eq!(
        plan(CellsRight::AllowedAgent, &prefs).trust(own, project, &cells),
        Trust::Unasked,
        "agents may not run cells unless the person allows it"
    );
    assert_eq!(
        plan(CellsRight::Headless, &prefs).trust(outside, project, &cells),
        Trust::Unasked
    );
    prefs.agents_may_run = true;
    assert_eq!(
        plan(CellsRight::Agent, &prefs).trust(own, project, &cells),
        Trust::Trusted
    );
    prefs.trust.record_project("/work/p", &cells, false);
    assert_eq!(
        plan(CellsRight::Agent, &prefs).trust(own, project, &cells),
        Trust::Refused
    );
}

/// M4 of the 2026-11-27 security review: a CLI export (`--allow export`)
/// runs no cell unless the run also holds `run-cells`, and then only cells
/// the person allowed for this project folder in Signex (Q67); otherwise
/// it prints the cached results and says why.
#[test]
fn a_headless_export_runs_cells_only_with_run_cells_and_a_kept_answer() {
    let project = Path::new("/work/p");
    let own = Path::new("/work/p/notebook/design.snxnbk");
    let cells = hash_of(CELL);
    let prefs = CellPrefs::default();
    let installed = RuntimeState::Missing(signex_cell_runtime::RuntimeProblem::NotInstalled);
    let unconfined = RuntimeState::Missing(signex_cell_runtime::RuntimeProblem::NoConfinement);
    let line = |plan: &ExportCellsPlan, trust, runtime: &RuntimeState| {
        plan.not_run(trust, runtime).and_then(|line| line.id())
    };
    // `--allow export` only: no answers handed over, nothing runs.
    let export_only = ExportCellsPlan::new(CellsRight::Headless, &prefs, None);
    assert_eq!(export_only.trust(own, project, &cells), Trust::Unasked);
    assert_eq!(
        line(&export_only, Trust::Unasked, &installed),
        Some(ids::NOTEBOOK_CELLS_EXPORT_NO_CAPABILITY)
    );
    assert_eq!(
        line(&export_only, Trust::Unasked, &unconfined),
        Some(ids::NOTEBOOK_CELLS_EXPORT_NO_CONFINEMENT)
    );
    // `run-cells` held, but the person never allowed this folder's cells.
    let none_kept = TrustAnswers::default();
    let held = ExportCellsPlan::new(CellsRight::Headless, &prefs, Some(&none_kept));
    assert_eq!(held.trust(own, project, &cells), Trust::Unasked);
    assert_eq!(
        line(&held, Trust::Unasked, &installed),
        Some(ids::NOTEBOOK_CELLS_EXPORT_NOT_ALLOWED)
    );
    // `run-cells` held and these cells allowed in Signex: they run.
    let mut kept = TrustAnswers::default();
    kept.record_project("/work/p", &cells, true);
    let allowed = ExportCellsPlan::new(CellsRight::Headless, &prefs, Some(&kept));
    assert_eq!(allowed.trust(own, project, &cells), Trust::Trusted);
    // ... but not once the cells changed.
    let changed = hash_of(&CELL.replace("print(1)", "print(2)"));
    assert_eq!(allowed.trust(own, project, &changed), Trust::Unasked);
    // The window's own export says nothing here: the page shows why.
    let person = ExportCellsPlan::new(CellsRight::Person, &prefs, None);
    assert_eq!(line(&person, Trust::Unasked, &installed), None);
}

#[test]
fn the_preferences_read_back_and_hold_their_ranges() {
    let defaults = super::prefs_from_json(None);
    assert_eq!(defaults, CellPrefs::default());
    assert_eq!((defaults.cell_seconds, defaults.run_seconds), (10, 120));
    assert!(!defaults.agents_may_run, "off by default (Q66)");
    let mut answers = TrustAnswers::default();
    answers.record_project("/work/p", &hash_of(CELL), true);
    let json = serde_json::json!({
        (super::prefs::KEY): { "cell_seconds": 0, "run_seconds": 99999, "agents_may_run": true,
                             "trust": serde_json::to_value(&answers).unwrap() }
    });
    let read = super::prefs_from_json(Some(&json));
    assert_eq!((read.cell_seconds, read.run_seconds), (1, 3600));
    assert!(read.agents_may_run);
    assert_eq!(read.trust, answers);
    let wrong = serde_json::json!({ (super::prefs::KEY): "not an object" });
    assert_eq!(super::prefs_from_json(Some(&wrong)), CellPrefs::default());
}

#[test]
fn the_cell_under_the_cursor_is_the_one_whose_call_spans_the_line() {
    let (cells, _) = cells_in("design.snxnbk", CELL);
    assert_eq!(
        cell_at(&cells, 6).map(|cell| cell.label.as_str()),
        Some("ripple")
    );
    assert_eq!(
        cell_at(&cells, 7).map(|cell| cell.label.as_str()),
        Some("ripple")
    );
    assert!(cell_at(&cells, 5).is_none());
    assert!(cell_at(&cells, 9).is_none());
}

#[test]
fn the_status_line_reads_as_drawn() {
    let en = I18n::en_us();
    let shared = CellsShared {
        runtime: RuntimeState::Missing(signex_cell_runtime::RuntimeProblem::NotInstalled),
        ..CellsShared::default()
    };
    let summary = CellSummary {
        cells: 3,
        ran: 1,
        cached: 2,
        ..CellSummary::default()
    };
    let line = super::views::status_line(&en, &shared, &CellsTab::default(), Some(summary));
    // The catalog isolates each argument (U+2068 .. U+2069); compare the text.
    let line = line.map(|l| l.replace(['\u{2068}', '\u{2069}'], ""));
    assert_eq!(
        line.as_deref(),
        Some("Python not installed · 3 cells · 1 ran, 2 cached")
    );
    // Windows and macOS (#3215): the line says cells are off, not missing.
    let off = CellsShared {
        runtime: RuntimeState::Missing(signex_cell_runtime::RuntimeProblem::NoConfinement),
        ..CellsShared::default()
    };
    let line = super::views::status_line(&en, &off, &CellsTab::default(), Some(summary))
        .map(|l| l.replace(['\u{2068}', '\u{2069}'], ""));
    assert_eq!(
        line.as_deref(),
        Some("Cells off on this platform · 3 cells · 1 ran, 2 cached")
    );
    let none = CellSummary::default();
    assert_eq!(
        super::views::status_line(&en, &shared, &CellsTab::default(), Some(none)),
        None,
        "a notebook with no cell shows no cells line"
    );
}

/// Q63: the time limits are a draft of Notebook ▸ Python cells, as is
/// letting agents run cells (Q66); Save keeps them, Discard drops them,
/// and Forget answers clears the kept run answers only on Save.
#[test]
fn the_notebook_page_drafts_its_limits_and_save_keeps_them() {
    use super::NotebookPrefsMsg as P;
    use crate::app::PreferencesMsg;
    use crate::preferences::{PrefMsg, PrefNav};
    let page = |msg: P| Message::Preferences(PreferencesMsg::Inner(PrefMsg::NotebookCells(msg)));
    let (mut app, _boot) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(page(P::CellSecondsChanged(30)));
    assert_eq!(
        app.ui_state.preferences_pages.dirty_pages,
        [PrefNav::Notebook]
    );
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
        PrefMsg::DiscardAndClose,
    )));
    assert_eq!(app.ui_state.notebook_tabs.cells.prefs.cell_seconds, 10);
    assert_eq!(
        app.ui_state.notebook_tabs.cells.draft.cell_seconds, 10,
        "discarded"
    );

    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    app.ui_state
        .notebook_tabs
        .cells
        .prefs
        .trust
        .record_project("/work/p", &hash_of(CELL), true);
    let _ = app.update(page(P::CellSecondsChanged(30)));
    let _ = app.update(page(P::RunSecondsChanged(600)));
    let _ = app.update(page(P::AgentsToggled(true)));
    let _ = app.update(page(P::ForgetAnswersPressed));
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(PrefMsg::Save)));
    let prefs = &app.ui_state.notebook_tabs.cells.prefs;
    assert_eq!((prefs.cell_seconds, prefs.run_seconds), (30, 600));
    assert!(prefs.agents_may_run);
    assert_eq!(
        prefs.trust.project_trust("/work/p", &hash_of(CELL)),
        Trust::Unasked,
        "forgotten"
    );
    assert!(!app.ui_state.preferences_dirty);
}
