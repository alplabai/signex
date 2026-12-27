//! The app's own record of a project's cell results (#4205): where a run
//! keeps it, and what the page, a run and a command-line export do with the
//! results file when the record matches it, does not, or is not there. It
//! pins today's behaviour before the record moves behind a port.

use std::path::{Path, PathBuf};

use signex_cell_runtime::notebook_helpers;
use signex_notebook::NotebookSources;
use signex_notebook::cell::{
    CELL_CACHE_PATH, CachedCell, CellCache, CellState, DesignValues, PythonCell, RunContext,
    RunInputs, RunOutput, RuntimeStatus, SandboxPolicy, Trigger, Trust, TrustAnswers,
    cache_file_hash, cells_in, helpers_hash, run_cells, source_hash,
};

use super::page::{CellsInput, page_cells};
use super::{CellPrefs, CellsRight, ExportCellsPlan, export_runner};
use super::{read_cells_on_disk, write_cache};
use crate::config_root::scoped::TestConfigRoot;

const NOTEBOOK: &str = "design.snxnbk";
const PYTHON: &str = "Python 3.12.7";
const RAN_AT: &str = "2026-11-28T10:00";
const TEXT: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Ripple\n\
    #python(label: \"ripple\")[```python\nprint(1)\n```]\n";

struct NoValues;

impl DesignValues for NoValues {
    fn value(&self, _: &str) -> Option<String> {
        None
    }

    fn param(&self, _: &str, _: &str) -> Option<String> {
        None
    }
}

/// A project with one cell, and a data folder of the test's own.
struct Project {
    data: TestConfigRoot,
    dir: tempfile::TempDir,
    cells: Vec<PythonCell>,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a project folder");
        std::fs::create_dir(dir.path().join("notebook")).expect("the notebook folder");
        std::fs::write(dir.path().join("notebook").join(NOTEBOOK), TEXT).expect("the notebook");
        Self {
            data: TestConfigRoot::fresh(),
            dir,
            cells: cells_in(NOTEBOOK, TEXT).0,
        }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn results_file(&self) -> PathBuf {
        self.path().join(CELL_CACHE_PATH)
    }

    /// Where the record is: by the hash of the project's real path.
    fn record_file(&self) -> PathBuf {
        let real = std::fs::canonicalize(self.path()).expect("the real path");
        let name = cache_file_hash(real.to_string_lossy().as_bytes());
        let folder = self.data.path().join("cell-results");
        folder.join(format!("{name}.json"))
    }

    fn helpers(&self) -> String {
        helpers_hash(&notebook_helpers(self.path()).expect("the helpers"))
    }

    /// What a run that finished keeps: its results, then the record.
    fn save(&self, stdout: &str) -> Result<(), String> {
        let mut cache = CellCache::default();
        cache.insert(
            "ripple",
            CachedCell {
                source_hash: source_hash(&self.cells[0].source),
                runtime: PYTHON.into(),
                inputs: Vec::new(),
                output: RunOutput {
                    stdout: stdout.into(),
                    ..RunOutput::default()
                },
                ran_at: RAN_AT.into(),
            },
        );
        write_cache(self.path(), &cache, &self.helpers())
    }

    /// The person's kept answer for this folder, given while the project
    /// had no results file that this computer did not write.
    fn kept_answer(&self) -> TrustAnswers {
        let helpers = notebook_helpers(self.path()).expect("the helpers");
        let inputs = RunInputs::new(&self.cells, &helpers, String::new());
        let mut answers = TrustAnswers::default();
        answers.record_project(&self.path().to_string_lossy(), &inputs, true);
        answers
    }

    /// A command-line PDF export: whether its cells may run, and when the
    /// result it prints was made (`None`: it prints no result). `allowed`
    /// holds the kept answers of a run given `--allow run-cells`.
    fn export(&self, allowed: Option<&TrustAnswers>) -> (Trust, Option<String>) {
        let on_disk = read_cells_on_disk(self.path(), &self.cells);
        let plan = ExportCellsPlan::new(CellsRight::Headless, &CellPrefs::default(), allowed);
        let notebook = self.path().join("notebook").join(NOTEBOOK);
        let runner = export_runner(&plan, self.path(), &notebook, &self.cells, &on_disk);
        let mut cache = on_disk.cache;
        let context = RunContext {
            cells: &self.cells,
            design: &NoValues,
            runner: runner.runner.as_ref(),
            policy: &SandboxPolicy::new(&self.path().to_string_lossy()),
            trust: runner.trust,
            now: RAN_AT,
        };
        // A test has no Python runtime, so a cell shows its saved result.
        let report = run_cells(&context, &mut cache, Trigger::Export);
        match &report.cells[0].state {
            CellState::NoRuntime { cached_at } => (runner.trust, cached_at.clone()),
            other => panic!("no runtime in a test: {other:?}"),
        }
    }

    /// How many cells the page shows with a current saved result.
    fn shown_saved(&self) -> usize {
        let folder = self.path().join("notebook");
        let (sources, problems) =
            NotebookSources::load(NOTEBOOK, |path| std::fs::read(folder.join(path)));
        assert!(problems.is_empty(), "the notebook reads");
        let input = CellsInput {
            project_dir: self.path().to_path_buf(),
            runtime: RuntimeStatus::Ready {
                version: PYTHON.into(),
            },
            last_run: None,
            waiting: false,
            refused: false,
        };
        page_cells(&input, &sources, &NoValues).1.summary.cached
    }

    /// Nothing of the results file is used, and the kept answer does not
    /// cover the project while the file is there.
    fn assert_untrusted(&self, answers: &TrustAnswers, why: &str) {
        assert_eq!(self.shown_saved(), 0, "the page, {why}");
        assert_eq!(self.export(None), (Trust::Unasked, None), "{why}");
        assert_eq!(self.export(Some(answers)), (Trust::Unasked, None), "{why}");
    }

    /// The results print and the kept answer covers the project.
    fn assert_trusted(&self, answers: &TrustAnswers, why: &str) {
        let printed = Some(RAN_AT.to_string());
        assert_eq!(self.shown_saved(), 1, "the page, {why}");
        let without = self.export(None);
        assert_eq!(without, (Trust::Unasked, printed.clone()), "{why}");
        assert_eq!(
            self.export(Some(answers)),
            (Trust::Trusted, printed),
            "{why}"
        );
    }
}

#[test]
fn a_run_keeps_its_record_in_the_data_folder_by_the_projects_real_path() {
    let project = Project::new();

    project.save("1.02 A\n").expect("saved");

    let results = std::fs::read(project.results_file()).expect("the results file");
    let expected = format!(
        r#"{{"cache":"{}","helpers":"{}"}}"#,
        cache_file_hash(&results),
        project.helpers()
    );
    let record = std::fs::read_to_string(project.record_file()).expect("the record");
    assert_eq!(record, expected);
    let kept = std::fs::read_dir(project.data.path().join("cell-results")).expect("the folder");
    assert_eq!(kept.count(), 1, "the record and nothing else");
}

/// The window ran the cells; a command-line export prints their results
/// with and without `--allow run-cells`, and so does the export after it.
#[test]
fn an_export_prints_the_results_this_computer_recorded() {
    let project = Project::new();
    let answers = project.kept_answer();

    project.save("1.02 A\n").expect("saved");

    project.assert_trusted(&answers, "after the run");
    project.assert_trusted(&answers, "after an earlier export");
    project.save("1.03 A\n").expect("saved again");
    project.assert_trusted(&answers, "after a second run");
}

/// With no results file the kept answer covers the project, so a run
/// starts and leaves the file and its record.
#[test]
fn a_project_without_results_runs_by_the_kept_answer() {
    let project = Project::new();
    let answers = project.kept_answer();

    assert_eq!(project.export(None), (Trust::Unasked, None));
    assert_eq!(project.export(Some(&answers)), (Trust::Trusted, None));
    assert_eq!(project.shown_saved(), 0);
    assert!(!project.record_file().exists(), "a read makes no record");
}

#[test]
fn results_without_their_record_are_not_used_and_the_answer_does_not_cover_them() {
    let project = Project::new();
    let answers = project.kept_answer();
    project.save("1.02 A\n").expect("saved");

    std::fs::remove_file(project.record_file()).expect("the record is gone");

    project.assert_untrusted(&answers, "no record");
}

#[test]
fn results_changed_after_the_record_are_not_used() {
    let project = Project::new();
    let answers = project.kept_answer();
    project.save("1.02 A\n").expect("saved");
    let kept = std::fs::read_to_string(project.results_file()).expect("the results");

    let changed = kept.replace("1.02 A", "9.99 A");
    std::fs::write(project.results_file(), changed).expect("edited");
    project.assert_untrusted(&answers, "edited results");

    std::fs::write(project.results_file(), kept).expect("put back");
    project.assert_trusted(&answers, "the recorded bytes again");
}

/// A changed helper drops the results, and an answer given for the old
/// helpers does not cover the new ones. The answer for the new ones does:
/// the results file is still this computer's own.
#[test]
fn a_changed_helper_drops_the_results_and_keeps_the_file_our_own() {
    let project = Project::new();
    let before = project.kept_answer();
    project.save("1.02 A\n").expect("saved");

    std::fs::write(project.path().join("notebook/helpers.py"), "x = 2\n").expect("a helper");

    project.assert_untrusted(&before, "a changed helper");
    let after = project.kept_answer();
    assert_eq!(project.export(Some(&after)), (Trust::Trusted, None));
}

/// The results land first and the record last: when the record cannot be
/// written the run says so, and the new results are not trusted.
#[test]
fn a_record_that_cannot_be_written_leaves_the_new_results_untrusted() {
    let project = Project::new();
    let answers = project.kept_answer();
    std::fs::create_dir_all(project.record_file()).expect("a folder in the record's place");

    let why = project.save("1.02 A\n").expect_err("no record");

    let name = project.record_file();
    let name = name.file_name().expect("a name").to_string_lossy();
    assert!(why.contains(&*name), "names the record: {why}");
    assert!(project.results_file().exists(), "the results landed first");
    project.assert_untrusted(&answers, "the record was not written");
}

#[test]
fn a_record_that_cannot_be_read_counts_as_none_and_the_next_run_replaces_it() {
    let project = Project::new();
    let answers = project.kept_answer();
    project.save("1.02 A\n").expect("saved");

    std::fs::write(project.record_file(), "{\"cache\":").expect("a cut record");
    project.assert_untrusted(&answers, "a cut record");

    project.save("1.02 A\n").expect("saved again");
    project.assert_trusted(&answers, "the record is whole again");
}

/// A link in the record's place is neither read nor written through.
#[cfg(unix)]
#[test]
fn a_link_in_the_records_place_is_not_followed() {
    let project = Project::new();
    let answers = project.kept_answer();
    project.save("1.02 A\n").expect("saved");
    let elsewhere = tempfile::tempdir().expect("another folder");
    let target = elsewhere.path().join("record.json");
    std::fs::rename(project.record_file(), &target).expect("moved away");
    let before = std::fs::read(&target).expect("the moved record");
    std::os::unix::fs::symlink(&target, project.record_file()).expect("a link");

    project.assert_untrusted(&answers, "a link");
    let why = project.save("1.03 A\n").expect_err("not through a link");

    assert!(why.ends_with(" is a link"), "{why}");
    assert_eq!(std::fs::read(&target).expect("kept"), before);
}

/// Another project folder has no record, though its results are the same.
#[test]
fn a_copied_project_has_no_record_of_its_own() {
    let project = Project::new();
    project.save("1.02 A\n").expect("saved");
    let copy = Project {
        data: project.data,
        dir: tempfile::tempdir().expect("the copy"),
        cells: project.cells.clone(),
    };
    for folder in ["notebook", ".signex"] {
        std::fs::create_dir(copy.path().join(folder)).expect("a folder");
    }
    std::fs::write(copy.path().join("notebook").join(NOTEBOOK), TEXT).expect("the notebook");
    std::fs::copy(
        project.dir.path().join(CELL_CACHE_PATH),
        copy.results_file(),
    )
    .expect("the results");

    copy.assert_untrusted(&copy.kept_answer(), "a copied project");
}
