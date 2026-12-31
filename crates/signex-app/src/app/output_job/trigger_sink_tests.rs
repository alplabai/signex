//! Every way an Export Job run starts writes its package through the
//! `ArtifactSink`, under the stamp of whoever asked for it: the tab, a
//! command, a save, and a project's close, whose run still writes after the
//! project closed and before its folder is released.

use std::path::Path;
use std::sync::{Arc, Mutex};

use signex_io::{
    ArtifactOutcome, ArtifactSink, ArtifactWrite, BindOutcome, EffectScope, FolderListAsk,
    FolderListOutcome, OriginClass, PackageWrite, PackageWritten, PickedFileWrite,
    PickedFolderOutcome, PickedFolderWrite, ProbeOutcome, Reply, StoreKey, StoreRoots,
};
use signex_io_native::{NativeArtifactSink, NativeRoots, ScopedFs};
use signex_types::output_job::{BeforeClose, JobOutput, JobProfile, OutputJob, OutputKind};

use super::pipeline_tests::write_job;
use super::sink_package_tests::{
    notice_text, ports_over, run_by_person, run_from_tab, stopped_because,
};
use super::tests::{headless, project_app_with, refusal, unbound_project_app};
use crate::app::Signex;
use crate::app::agent::journal::Journal;
use crate::app::command::CommandOutcome;
use crate::app::handlers::menu::export::settle;
use crate::app::output_job::file::write_output_job;
use crate::configure::PortSet;

/// What the ports were asked, in order.
#[derive(Debug, Clone, PartialEq)]
enum Asked {
    /// An output file or a whole package was written, for this origin.
    Wrote(OriginClass),
    /// A root was released.
    Released,
}

type Log = Arc<Mutex<Vec<Asked>>>;

fn note(log: &Log, asked: Asked) {
    log.lock().expect("the log").push(asked);
}

/// The native sink, noting each write.
struct NotingSink {
    inner: NativeArtifactSink,
    log: Log,
    /// The answer to a package never comes back.
    loses_package: bool,
}

impl ArtifactSink for NotingSink {
    fn write(&self, scope: &EffectScope, write: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        note(&self.log, Asked::Wrote(scope.origin().clone()));
        self.inner.write(scope, write, reply);
    }

    fn write_package(
        &self,
        scope: &EffectScope,
        write: PackageWrite,
        reply: Reply<PackageWritten>,
    ) {
        if self.loses_package {
            return drop(reply);
        }
        let (origin, log) = (scope.origin().clone(), Arc::clone(&self.log));
        let noted = reply.map(move |done: PackageWritten| {
            if done.landed > 0 {
                note(&log, Asked::Wrote(origin));
            }
            done
        });
        self.inner.write_package(scope, write, noted);
    }

    fn write_picked(
        &self,
        scope: &EffectScope,
        write: PickedFileWrite,
        reply: Reply<ArtifactOutcome>,
    ) {
        self.inner.write_picked(scope, write, reply);
    }

    fn write_picked_folder(
        &self,
        scope: &EffectScope,
        write: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        self.inner.write_picked_folder(scope, write, reply);
    }

    fn write_folder_by_path(
        &self,
        scope: &EffectScope,
        write: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        self.inner.write_folder_by_path(scope, write, reply);
    }

    fn make_folder(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ArtifactOutcome>) {
        self.inner.make_folder(scope, folder, reply);
    }

    fn probe(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ProbeOutcome>) {
        self.inner.probe(scope, key, reply);
    }

    fn list_folder(
        &self,
        scope: &EffectScope,
        ask: FolderListAsk,
        reply: Reply<FolderListOutcome>,
    ) {
        self.inner.list_folder(scope, ask, reply);
    }
}

/// The native root store, noting each release.
struct NotingRoots {
    inner: NativeRoots,
    log: Log,
}

impl StoreRoots for NotingRoots {
    fn bind(&self, scope: &EffectScope, root: StoreKey, reply: Reply<BindOutcome>) {
        self.inner.bind(scope, root, reply);
    }

    fn release(&self, scope: &EffectScope, root: StoreKey, reply: Reply<bool>) {
        note(&self.log, Asked::Released);
        self.inner.release(scope, root, reply);
    }

    fn rebind(&self, scope: &EffectScope, from: StoreKey, to: StoreKey, reply: Reply<BindOutcome>) {
        self.inner.rebind(scope, from, to, reply);
    }
}

fn noting_ports(log: &Log, loses_package: bool) -> PortSet {
    let held = Arc::new(ScopedFs::default());
    let sink = NotingSink {
        inner: NativeArtifactSink::new(Arc::clone(&held)),
        log: Arc::clone(log),
        loses_package,
    };
    let roots = NotingRoots {
        inner: NativeRoots::new(Arc::clone(&held)),
        log: Arc::clone(log),
    };
    ports_over(held, sink).with_store_roots(Box::new(roots))
}

/// A project in `dir` over [`noting_ports`], and their log.
fn noting_app(dir: &Path) -> (Signex, Log) {
    let log = Log::default();
    let app = project_app_with(dir, noting_ports(&log, false));
    (app, log)
}

/// The store was asked for the package and its answer was lost: neither the
/// person nor a command is told that nothing was written.
#[test]
fn a_package_whose_answer_was_lost_may_be_unfinished() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app_with(dir.path(), noting_ports(&Log::default(), true));
    let job = write_job(dir.path(), &bom_job(|_| {}));

    run_by_person(&mut app, &job);
    let to_the_person = notice_text(&app);
    let operand = format!("path={}", job.display());
    let to_a_command = refusal(&headless(&mut app, "run_output_job", &[&operand]));

    for said in [to_the_person, to_a_command] {
        assert!(said.contains("the package may be unfinished"), "{said}");
        assert!(!said.contains("wrote nothing"), "{said}");
    }
    let run = app.output_jobs().runs.latest(&job).expect("the run");
    assert!(run.is_package_unknown, "the tab says it too");
}

fn asked(log: &Log) -> Vec<Asked> {
    log.lock().expect("the log").clone()
}

/// A BOM into `out`, in the default profile, with no Validate and no wait;
/// `set` adds its trigger.
fn bom_job(set: impl FnOnce(&mut JobProfile)) -> OutputJob {
    let mut auto = JobProfile::new("Auto", vec!["BOM".into()]);
    auto.validate = false;
    auto.folder = Some("out".into());
    auto.triggers.wait_seconds = 0;
    set(&mut auto);
    OutputJob {
        default_profile: Some("Auto".into()),
        outputs: vec![JobOutput::new("BOM", OutputKind::Bom)],
        profiles: vec![auto],
        ..OutputJob::default()
    }
}

fn bom_in(dir: &Path) -> std::path::PathBuf {
    dir.join("out").join("ProjectA-bom.csv")
}

/// The person saved `main.snxsch`.
fn save_main(app: &mut Signex, dir: &Path) {
    let person = app.window_subject();
    let task = app.auto_runs_after_save(&dir.join("main.snxsch"), Some(person));
    settle(app, task);
}

/// The tab's Run, under the window's whole-store confine.
#[test]
fn a_run_from_the_tab_writes_as_the_person() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (mut app, log) = noting_app(dir.path());
    let job = write_job(dir.path(), &bom_job(|_| {}));

    run_from_tab(&mut app, &job);

    assert!(
        !app.confines_every_subject_to_project(),
        "the window's confine"
    );
    assert!(bom_in(dir.path()).is_file(), "written");
    assert_eq!(asked(&log), [Asked::Wrote(OriginClass::Person)]);
}

/// A command (the CLI, an agent) is admitted as the agent it is, never as
/// the window's person.
#[test]
fn a_run_by_a_command_writes_as_the_agent() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (mut app, log) = noting_app(dir.path());
    let job = write_job(dir.path(), &bom_job(|_| {}));
    let operand = format!("path={}", job.display());

    let outcome = headless(&mut app, "run_output_job", &[&operand]);

    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert!(bom_in(dir.path()).is_file(), "written");
    assert_eq!(asked(&log), [Asked::Wrote(OriginClass::Agent)]);
}

/// The same for a command that writes its files itself.
#[test]
fn an_export_by_a_command_writes_as_the_agent() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (mut app, log) = noting_app(dir.path());
    let sheet = format!("document={}", dir.path().join("main.snxsch").display());
    let path = format!("path={}", dir.path().join("png").display());

    let outcome = headless(&mut app, "export_sheet_png", &[&sheet, &path, "dpi=50"]);

    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(asked(&log), [Asked::Wrote(OriginClass::Agent)]);
}

/// A run started by a save writes as the subject the save was for.
#[test]
fn a_run_on_an_agents_save_writes_as_the_agent() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (mut app, log) = noting_app(dir.path());
    write_job(dir.path(), &bom_job(|p| p.triggers.on_save = true));

    let agent = app.agent_subject();
    let task = app.auto_runs_after_save(&dir.path().join("main.snxsch"), Some(agent));
    settle(&mut app, task);

    assert!(bom_in(dir.path()).is_file(), "written");
    assert_eq!(asked(&log), [Asked::Wrote(OriginClass::Agent)]);
}

#[test]
fn a_run_on_save_writes_through_the_sink() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (mut app, log) = noting_app(dir.path());
    write_job(dir.path(), &bom_job(|p| p.triggers.on_save = true));

    save_main(&mut app, dir.path());

    assert!(bom_in(dir.path()).is_file(), "written");
    assert_eq!(asked(&log), [Asked::Wrote(OriginClass::Person)]);
}

/// The person closes the project: its before-close run is still going when
/// the project leaves, writes its file, and only then is the folder
/// released.
#[test]
fn a_run_before_close_writes_and_then_the_folder_is_released() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (mut app, log) = noting_app(dir.path());
    let always = bom_job(|p| p.triggers.before_close = BeforeClose::Always);
    write_job(dir.path(), &always);
    save_main(&mut app, dir.path());
    assert!(!bom_in(dir.path()).exists(), "a save runs nothing");

    let task = app.close_active_project();
    settle(&mut app, task);

    assert!(app.document_state.projects.is_empty(), "closed");
    assert!(bom_in(dir.path()).is_file(), "written");
    let person = Asked::Wrote(OriginClass::Person);
    assert_eq!(asked(&log), [person, Asked::Released]);
}

/// The same close with a short and a long before-close job: the short one
/// ends first and does not release the folder under the other, whose files
/// would be lost.
#[test]
fn two_runs_before_close_both_write_before_the_folder_is_released() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (mut app, log) = noting_app(dir.path());
    let short = bom_job(|p| p.triggers.before_close = BeforeClose::Always);
    write_job(dir.path(), &short);
    let mut long = bom_job(|p| {
        p.triggers.before_close = BeforeClose::Always;
        p.folder = Some("out2".into());
        p.outputs = vec!["PDF".into(), "Netlist".into(), "BOM".into()];
    });
    long.outputs.extend([
        JobOutput::new("PDF", OutputKind::SchematicPdf),
        JobOutput::new("Netlist", OutputKind::Netlist),
    ]);
    write_output_job(&dir.path().join("long.snxout"), &long).expect("the job file");
    save_main(&mut app, dir.path());

    let task = app.close_active_project();
    settle(&mut app, task);

    assert!(app.document_state.projects.is_empty(), "closed");
    let person = Asked::Wrote(OriginClass::Person);
    let mut every_write = vec![person; 2];
    every_write.push(Asked::Released);
    assert_eq!(asked(&log), every_write);
    let second = dir.path().join("out2").join("ProjectA-bom.csv");
    assert!(bom_in(dir.path()).is_file() && second.is_file(), "written");
}

/// The same close with a run that cannot write its package (a file sits
/// where its output folder goes): the folder is released all the same, once.
#[test]
fn a_run_before_close_that_fails_still_releases_the_folder_once() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (mut app, log) = noting_app(dir.path());
    let always = bom_job(|p| p.triggers.before_close = BeforeClose::Always);
    write_job(dir.path(), &always);
    save_main(&mut app, dir.path());
    std::fs::write(dir.path().join("out"), b"in the way").expect("a file");

    let task = app.close_active_project();
    settle(&mut app, task);

    assert!(app.document_state.projects.is_empty(), "closed");
    let kept = std::fs::read(dir.path().join("out")).expect("kept");
    assert_eq!(kept, b"in the way");
    assert_eq!(asked(&log), [Asked::Released]);
}

/// The same close with an agent's journal line still queued: the line is
/// written too, and the folder is released once, last.
#[test]
fn a_close_with_a_run_and_a_queued_journal_line_writes_both_before_the_release() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (mut app, log) = noting_app(dir.path());
    let always = bom_job(|p| p.triggers.before_close = BeforeClose::Always);
    write_job(dir.path(), &always);
    save_main(&mut app, dir.path());
    let project = app.document_state.projects[0].path.clone();
    let agent = app.agent_subject();
    let line = "{\"kept\":true}".to_string();
    app.hold_journal_line(&project, Journal::Edits, line, agent);

    let task = app.close_active_project();
    settle(&mut app, task);

    assert!(bom_in(dir.path()).is_file(), "written");
    let journal = dir.path().join(".signex").join("agent-edits.jsonl");
    let lines = std::fs::read_to_string(journal).expect("the journal");
    assert!(lines.contains("kept"), "{lines}");
    let person = Asked::Wrote(OriginClass::Person);
    assert_eq!(asked(&log), [person, Asked::Released]);
}

/// A project whose folder is not bound: the run a save starts writes
/// nothing and says why, and so does a command's.
#[test]
fn a_run_with_no_person_on_an_unbound_project_writes_nothing_and_says_why() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = unbound_project_app(dir.path());
    let job = write_job(dir.path(), &bom_job(|p| p.triggers.on_save = true));

    save_main(&mut app, dir.path());

    let why = stopped_because(&app, &job);
    assert!(why.contains("not admitted for writing"), "{why}");
    let operand = format!("path={}", job.display());
    let outcome = headless(&mut app, "run_output_job", &[&operand]);
    let why = refusal(&outcome);
    assert!(why.contains("not admitted for writing"), "{why}");
    assert!(!dir.path().join("out").exists(), "no folder made");
}
