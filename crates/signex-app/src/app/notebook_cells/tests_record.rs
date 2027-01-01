//! The app's own record of a project's cell results (#4205): where a run
//! keeps it, and what the page, a run and a command-line export do with the
//! results file when the record matches it, does not, or is not there.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use signex_cell_runtime::notebook_helpers;
use signex_commands::admission::Subject;
use signex_io::{
    EffectScope, Expect, Failure, PersonalItem, PersonalReadOutcome, PersonalStore, PersonalWrite,
    Reply, VersionToken, WriteOutcome, answer_inline,
};
use signex_io_native::NativePersonalStore;
use signex_notebook::NotebookSources;
use signex_notebook::cell::{
    CELL_CACHE_PATH, CacheRecord, CachedCell, CellCache, CellState, CellSummary, DesignValues,
    PythonCell, RunInputs, RunOutput, RunReport, RuntimeStatus, Trigger, Trust, TrustAnswers,
    cache_file_hash, cells_in, helpers_hash, source_hash,
};
use signex_notebook::export::ExportOptions;

use super::jobs::run_and_save;
use super::page::{CellsInput, page_cells};
use super::record::{RecordRead, RecordUse, ResultRecord, result_record};
use super::{CellPrefs, CellsRight, ExportCellsPlan, NewResults, RanCells, RuntimeState};
use crate::app::Signex;
use crate::app::notebook_pdf::{BuildRequest, build, make, make_reported, save_results};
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

/// A project with one cell, in no app and bound by none, and a data folder
/// of the test's own.
struct Project {
    app: Signex,
    data: TestConfigRoot,
    dir: tempfile::TempDir,
    cells: Vec<PythonCell>,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a project folder");
        std::fs::create_dir(dir.path().join("notebook")).expect("the notebook folder");
        std::fs::write(dir.path().join("notebook").join(NOTEBOOK), TEXT).expect("the notebook");
        let data = TestConfigRoot::fresh();
        Self {
            app: Signex::new().0,
            data,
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

    /// The store of the person's own records, as the window's ports have it.
    fn own_store(&self) -> NativePersonalStore {
        NativePersonalStore::new(Some(self.data.path().to_path_buf()))
    }

    /// Use the window's ports with `store` for the person's own records.
    fn install(&mut self, store: impl PersonalStore + 'static) {
        let ports = crate::configure::native::native_ports().with_personal_store(Box::new(store));
        self.app.configure_ports(ports).expect("every port");
    }

    fn assert_new_results_on_disk(&self, output: &str) {
        let results = std::fs::read_to_string(self.results_file()).expect("the results file");
        assert!(results.contains(output), "{results}");
    }

    fn helpers(&self) -> String {
        helpers_hash(&notebook_helpers(self.path()).expect("the helpers"))
    }

    fn record_for(&self, asker: &Subject, reach: RecordUse) -> ResultRecord {
        result_record(&self.app, asker, self.path(), reach)
    }

    fn read(&self) -> RecordRead {
        self.record_for(&self.app.window_subject(), RecordUse::Read)
            .read()
    }

    /// What a run that finished keeps: its results, then the record.
    fn save(&self, stdout: &str) -> Result<(), String> {
        self.save_as(&self.app.window_subject(), stdout)
    }

    fn save_as(&self, asker: &Subject, stdout: &str) -> Result<(), String> {
        let record = self.record_for(asker, RecordUse::Save);
        self.results(stdout).save(&record)
    }

    fn results(&self, stdout: &str) -> NewResults {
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
        NewResults {
            project_dir: self.path().to_path_buf(),
            cache,
            helpers: self.helpers(),
        }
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
        let request = self.request(CellsRight::Headless, allowed);
        let (_, report, trust) = make_reported(&request, None, self.read()).expect("a PDF");
        // A test has no Python runtime, so a cell shows its saved result.
        match &report.cells[0].state {
            CellState::NoRuntime { cached_at } => (trust, cached_at.clone()),
            other => panic!("no runtime in a test: {other:?}"),
        }
    }

    fn request(&self, right: CellsRight, allowed: Option<&TrustAnswers>) -> BuildRequest {
        BuildRequest {
            project_dir: self.path().to_path_buf(),
            project_name: "ProjectA".into(),
            notebook: NOTEBOOK.into(),
            path: None,
            overwrite: None,
            confined: true,
            cells: ExportCellsPlan::new(right, &CellPrefs::default(), allowed),
            options: ExportOptions::default(),
            generation: None,
            waiting: None,
            hold: None,
            timings: None,
            clock: self.app.ui_state.io.clock,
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
        let kept = self.read();
        let (_, outcome) = page_cells(&input, &sources, &NoValues, &kept);
        outcome.summary.cached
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

/// `signex ../proj/x.snxprj` opens the project by a path with `..` in it.
#[test]
fn a_project_opened_by_a_path_with_a_parent_step_has_the_same_record() {
    let project = Project::new();
    let answers = project.kept_answer();
    project.save("1.02 A\n").expect("saved");
    let person = project.app.window_subject();
    let stepped = project.path().join("notebook").join("..");
    let record_by = |reach| result_record(&project.app, &person, &stepped, reach);

    let found = record_by(RecordUse::Read).read();
    assert_eq!(found.unread, None);
    assert!(found.record.is_some(), "the record of the run");

    let saved = project
        .results("1.03 A\n")
        .save(&record_by(RecordUse::Save));
    saved.expect("saved by the stepped path");
    project.assert_trusted(&answers, "after the save by the stepped path");
    let kept = std::fs::read_dir(project.data.path().join("cell-results")).expect("the folder");
    assert_eq!(kept.count(), 1, "one record for the one project");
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
    assert_eq!(project.read().unread, None, "none is not a failed read");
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

    assert!(why.starts_with("this computer's record of them: "), "{why}");
    assert!(project.results_file().exists(), "the results landed first");
    project.assert_untrusted(&answers, "the record was not written");
    assert!(project.read().unread.is_some(), "and the read says why");
}

#[test]
fn a_damaged_record_trusts_nothing_says_why_and_the_next_run_replaces_it() {
    let project = Project::new();
    let answers = project.kept_answer();
    project.save("1.02 A\n").expect("saved");

    std::fs::write(project.record_file(), "{\"cache\":").expect("a cut record");
    project.assert_untrusted(&answers, "a cut record");
    let why = project.read().unread.expect("said");
    assert!(why.starts_with("it is damaged ("), "{why}");

    project.save("1.02 A\n").expect("saved again");
    project.assert_trusted(&answers, "the record is whole again");
}

/// Signex holds the data folder it opened: another one at its path is not
/// used, and the reason says what to do.
#[test]
fn a_data_folder_made_again_is_refused_and_the_reason_names_the_restart() {
    let mut project = Project::new();
    // As the window does: one set of ports for the whole run.
    let ports = crate::configure::native::native_ports();
    project.app.configure_ports(ports).expect("every port");
    project.save("1.02 A\n").expect("saved");
    let elsewhere = tempfile::tempdir().expect("another folder");
    std::fs::rename(project.data.path(), elsewhere.path().join("old")).expect("moved away");
    std::fs::create_dir(project.data.path()).expect("made again");

    let why = project.read().unread.expect("said");

    assert_eq!(
        why,
        "this computer's data folder is not the one Signex opened, or a folder in it is a \
         link; if the data folder was made again, restart Signex"
    );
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

    assert!(why.contains("a link sits at its name"), "{why}");
    assert_eq!(std::fs::read(&target).expect("kept"), before);
}

/// Another project folder has no record, though its results are the same.
#[test]
fn a_copied_project_has_no_record_of_its_own() {
    let project = Project::new();
    project.save("1.02 A\n").expect("saved");
    let copy = Project {
        app: project.app,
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

/// An allowed agent's run in the window keeps the same one record.
#[test]
fn an_agents_run_in_the_window_is_trusted_as_the_persons_own() {
    let project = Project::new();
    let answers = project.kept_answer();

    let agent = project.app.agent_subject();
    project.save_as(&agent, "1.02 A\n").expect("saved");

    project.assert_trusted(&answers, "after an agent's run");
}

/// Another Signex changed the record between this one's look and its
/// write: the write is not forced.
#[test]
fn a_record_changed_meanwhile_is_kept_and_the_save_says_so() {
    let project = Project::new();
    project.save("1.02 A\n").expect("saved");
    let theirs = std::fs::read(project.record_file()).expect("the record");

    let record = project.record_for(&project.app.window_subject(), RecordUse::Save);
    let ours = CacheRecord::of(b"other results", "helpers");
    for seen in [
        Expect::Absent,
        Expect::Version(VersionToken::new(*b"older")),
    ] {
        let why = record.keep(&ours, seen).expect_err("a conflict");
        assert_eq!(why, "another Signex changed it at the same time");
    }

    assert_eq!(std::fs::read(project.record_file()).expect("kept"), theirs);
}

/// The person's own store, where another Signex keeps `theirs` as the
/// record at the first call after this one's results with `our_output`
/// are on disk.
struct OvertakenStore {
    own: NativePersonalStore,
    results_file: PathBuf,
    our_output: &'static str,
    record_file: PathBuf,
    theirs: Vec<u8>,
    is_overtaken: AtomicBool,
}

impl OvertakenStore {
    fn let_them_in(&self) {
        let has_ours = std::fs::read_to_string(&self.results_file)
            .is_ok_and(|results| results.contains(self.our_output));
        if !has_ours || self.is_overtaken.swap(true, Ordering::SeqCst) {
            return;
        }
        let folder = self.record_file.parent().expect("the records' folder");
        std::fs::create_dir_all(folder).expect("the records' folder is there");
        std::fs::write(&self.record_file, &self.theirs).expect("their record");
    }
}

impl PersonalStore for OvertakenStore {
    fn read(&self, scope: &EffectScope, at: PersonalItem, reply: Reply<PersonalReadOutcome>) {
        self.let_them_in();
        self.own.read(scope, at, reply);
    }

    fn write(&self, scope: &EffectScope, write: PersonalWrite, reply: Reply<WriteOutcome>) {
        self.let_them_in();
        self.own.write(scope, write, reply);
    }
}

/// Another Signex keeps its record after this one wrote the results file
/// and before it keeps its own, with and without a record before.
#[test]
fn a_record_changed_after_the_results_landed_stays_and_the_new_results_are_untrusted() {
    for earlier in [None, Some("1.02 A\n")] {
        let mut project = Project::new();
        let answers = project.kept_answer();
        if let Some(stdout) = earlier {
            project.save(stdout).expect("saved");
        }
        let theirs = CacheRecord::of(b"their results", &project.helpers());
        let theirs = serde_json::to_vec(&theirs).expect("their record");
        project.install(OvertakenStore {
            own: project.own_store(),
            results_file: project.results_file(),
            our_output: "1.03 A",
            record_file: project.record_file(),
            theirs: theirs.clone(),
            is_overtaken: AtomicBool::new(false),
        });

        let why = project.save("1.03 A\n").expect_err("a conflict");

        assert_eq!(
            why, "this computer's record of them: another Signex changed it at the same time",
            "earlier results: {earlier:?}"
        );
        let record = std::fs::read(project.record_file()).expect("their record");
        assert_eq!(record, theirs, "earlier results: {earlier:?}");
        project.assert_new_results_on_disk("1.03 A");
        project.assert_untrusted(&answers, "the record is another Signex's");
    }
}

/// The person's own store, which gives no certain answer to a write: the
/// record lands or not, and `answer` never says it did.
struct UncertainStore {
    own: NativePersonalStore,
    lands: bool,
    answer: fn(Reply<WriteOutcome>),
}

impl PersonalStore for UncertainStore {
    fn read(&self, scope: &EffectScope, at: PersonalItem, reply: Reply<PersonalReadOutcome>) {
        self.own.read(scope, at, reply);
    }

    fn write(&self, scope: &EffectScope, write: PersonalWrite, reply: Reply<WriteOutcome>) {
        if self.lands {
            let written = answer_inline(|inner| self.own.write(scope, write, inner));
            assert!(
                matches!(written, Ok(WriteOutcome::Written { .. })),
                "{written:?}"
            );
        }
        (self.answer)(reply);
    }
}

/// An answer that leaves open whether the record landed, and how the save
/// says it.
type UncertainAnswer = (fn(Reply<WriteOutcome>), &'static str);

const UNCERTAIN_ANSWERS: [UncertainAnswer; 2] = [
    (
        drop,
        "this computer's record of them: the port lost its work",
    ),
    (
        |reply| reply.send(WriteOutcome::Failed(Failure::TimedOut)),
        "this computer's record of them: the store did not answer in time",
    ),
];

#[test]
fn a_record_write_without_a_certain_answer_is_said_and_the_new_results_are_untrusted() {
    for (answer, said) in UNCERTAIN_ANSWERS {
        let mut project = Project::new();
        let answers = project.kept_answer();
        project.save("1.02 A\n").expect("saved");
        let before = std::fs::read(project.record_file()).expect("the record");
        project.install(UncertainStore {
            own: project.own_store(),
            lands: false,
            answer,
        });

        let why = project.save("1.03 A\n").expect_err("not certain");

        assert_eq!(why, said);
        let record = std::fs::read(project.record_file()).expect("the record");
        assert_eq!(record, before, "{said}");
        project.assert_new_results_on_disk("1.03 A");
        project.assert_untrusted(&answers, said);
    }
}

/// The record did land, though the store could not say so: the save still
/// says it is not certain, and what is on disk decides, so the results are
/// trusted.
#[test]
fn a_record_that_landed_without_a_certain_answer_is_said_and_trusts_the_results() {
    for (answer, said) in UNCERTAIN_ANSWERS {
        let mut project = Project::new();
        let answers = project.kept_answer();
        project.save("1.02 A\n").expect("saved");
        project.install(UncertainStore {
            own: project.own_store(),
            lands: true,
            answer,
        });

        let why = project.save("1.03 A\n").expect_err("not certain");

        assert_eq!(why, said);
        project.assert_new_results_on_disk("1.03 A");
        project.assert_trusted(&answers, said);
    }
}

/// The results file is read-only: the save says so, and the results and
/// the record of the run before stay a pair.
#[test]
fn results_that_cannot_be_written_leave_the_record_and_the_trust_in_the_old_ones() {
    let project = Project::new();
    let answers = project.kept_answer();
    project.save("1.02 A\n").expect("saved");
    let results = std::fs::read(project.results_file()).expect("the results");
    let record = std::fs::read(project.record_file()).expect("the record");
    let writable = std::fs::metadata(project.results_file())
        .expect("its mode")
        .permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    std::fs::set_permissions(project.results_file(), read_only).expect("read-only");

    let saved = project.save("1.03 A\n");

    // Windows removes no read-only file with the test's folder.
    std::fs::set_permissions(project.results_file(), writable).expect("writable again");
    let why = saved.expect_err("the results file is read-only");
    let file = project.results_file().display().to_string();
    assert!(why.starts_with(&file), "names the file: {why}");
    assert!(why.contains("is read-only"), "says why: {why}");
    let results_after = std::fs::read(project.results_file()).expect("the results");
    assert_eq!(results_after, results, "the results file");
    let record_after = std::fs::read(project.record_file()).expect("the record");
    assert_eq!(record_after, record, "the record");
    project.assert_trusted(&answers, "the results of the run before");
}

/// The record a headless run was to start with could not be read: its
/// saved results are not trusted, and it never looks like "no record".
#[test]
fn a_run_whose_start_could_not_read_the_record_trusts_nothing_and_says_why() {
    let mut project = Project::new();
    let answers = project.kept_answer();
    project.save("1.02 A\n").expect("saved");

    let failed = (project.path().to_path_buf(), "it is read-only".to_string());
    project.app.ui_state.notebook_tabs.cells.unread_record = Some(failed);

    project.assert_untrusted(&answers, "the start could not read it");
    assert_eq!(project.read().unread.as_deref(), Some("it is read-only"));
}

/// Hakan, 2026-12-28: what the cells of a standalone command-line export
/// gave goes into the PDF only. Neither the project's results file nor
/// this computer's record is written, and the export knows it.
#[test]
fn a_command_line_export_saves_neither_the_results_nor_the_record() {
    let project = Project::new();
    let allowed = project.kept_answer();
    let prefs = CellPrefs::default();
    let plan = ExportCellsPlan::new(CellsRight::Headless, &prefs, Some(&allowed));
    let save = |right: RecordUse, fresh: bool| {
        let asker = project.app.agent_subject();
        let record = project.record_for(&asker, RecordUse::Save);
        let results = Some(project.results("1.02 A\n"));
        save_results(results, fresh, right, &record)
    };

    assert_eq!(save(plan.record_use(), true), Some(false), "said");
    assert_eq!(save(plan.record_use(), false), None, "no cell ran");
    assert!(!project.path().join(".signex").exists(), "no results file");
    assert!(!project.record_file().exists(), "no record");

    let window = ExportCellsPlan::new(CellsRight::Person, &prefs, None);
    assert_eq!(save(window.record_use(), true), Some(true));
    assert!(project.results_file().exists() && project.record_file().exists());
}

/// What a job under test calls once it has started: it says so and waits
/// until the one who waited for the job is gone.
struct Started {
    said: mpsc::Sender<()>,
    go_on: mpsc::Receiver<()>,
}

impl Started {
    fn wait(&self) {
        self.said.send(()).expect("the test listens");
        self.go_on.recv().expect("the test lets it go on");
    }
}

/// Drop `job`'s future once its work has started, as quitting drops it, and
/// let what started run to its end.
fn dropped_once_started<F>(job: impl FnOnce(Started) -> F)
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .build()
        .expect("a runtime");
    let (said, started) = mpsc::channel();
    let (let_go_on, go_on) = mpsc::channel();
    let waiting = runtime.spawn(job(Started { said, go_on }));
    started.recv().expect("the work started");
    waiting.abort();
    let ended = runtime.block_on(waiting).err().expect("dropped");
    assert!(ended.is_cancelled());
    let_go_on.send(()).expect("the work still waits");
    // Waits for the blocking work that started.
    drop(runtime);
}

#[test]
fn a_run_that_started_keeps_its_results_when_nobody_waits_for_it() {
    let project = Project::new();
    let answers = project.kept_answer();
    let record = project.record_for(&project.app.window_subject(), RecordUse::Save);
    let results = project.results("1.02 A\n");

    dropped_once_started(|started| {
        let run = move |_: &RecordRead| {
            started.wait();
            (ran_nothing(), Some(results))
        };
        run_and_save(run, record)
    });

    project.assert_trusted(&answers, "after the run");
}

#[test]
fn an_export_that_started_keeps_its_results_when_nobody_waits_for_it() {
    let project = Project::new();
    let answers = project.kept_answer();
    let record = project.record_for(&project.app.window_subject(), RecordUse::Save);
    let results = project.results("1.02 A\n");
    let request = project.request(CellsRight::Person, None);

    dropped_once_started(|started| {
        let asked = request.clone();
        let work = move |kept: RecordRead| {
            let mut made = make(&asked, None, kept)?;
            made.results = Some(results);
            started.wait();
            Ok(made)
        };
        build(work, request, record)
    });

    project.assert_trusted(&answers, "after the export");
}

fn ran_nothing() -> RanCells {
    RanCells {
        report: RunReport {
            trigger: Trigger::All,
            runtime: RuntimeStatus::NotInstalled,
            needs_trust: false,
            unknown_cell: None,
            cells: Vec::new(),
            summary: CellSummary::of(&[]),
        },
        runtime: RuntimeState::Unknown,
        saved: Ok(()),
        worker_problem: None,
        changed: None,
    }
}
