//! IO grant series S3: a person's Export Job run writes its package through
//! admission, the run's performer and the installed `ArtifactSink` over the
//! project's bound root. Driven as the app drives it: the palette's
//! `run_output_job` picks the job and every task settles, against a real
//! folder. Each refusal case is one a direct write would have written (an
//! unbound project, a link at an output's name). The other ways a run
//! starts: `trigger_sink_tests.rs`.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use signex_io::{
    ArtifactOutcome, ArtifactSink, ArtifactWrite, EffectScope, Failure, FolderListOutcome,
    PickedFolderOutcome, PickedFolderWrite, ProbeOutcome, Reply, StoreKey,
};
use signex_io_native::{
    NativeArtifactSink, NativeDocumentStore, NativeJournalReader, NativeJournalSink, NativeRoots,
    ScopedFs,
};
use signex_types::output_job::{JobOutput, JobProfile, OutputJob, OutputKind};

use signex_i18n::RenderTranslatable;

use super::pipeline_tests::{tree, write_job};
use super::tests::{answer_picker, headless, project_app, project_app_with, unbound_project_app};
use crate::app::command::CommandOutcome;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::{open_with, sheet_with_net};
use crate::app::{Message, Signex};
use crate::configure::PortSet;
use crate::menu_bar::MenuMessage;

/// The BOM's file name in `ProjectA`.
const BOM: &str = "ProjectA-bom.csv";

/// The netlist's file name in `ProjectA`, the run's second output.
const NETLIST: &str = "ProjectA.NET";

/// A BOM and a netlist into `out`, zipped beside it, no Validate.
fn job() -> OutputJob {
    job_where(|_| {})
}

/// [`job`], its profile changed by `edit`.
fn job_where(edit: impl FnOnce(&mut JobProfile)) -> OutputJob {
    let mut release = JobProfile::new("Release", vec!["BOM".into(), "Netlist".into()]);
    release.validate = false;
    release.folder = Some("out".into());
    release.zip = true;
    edit(&mut release);
    OutputJob {
        default_profile: Some("Release".into()),
        outputs: vec![
            JobOutput::new("BOM", OutputKind::Bom),
            JobOutput::new("Netlist", OutputKind::Netlist),
        ],
        profiles: vec![release],
        ..OutputJob::default()
    }
}

/// The person runs `job` from the palette: its row opens the picker, which
/// answers with the job.
fn run_by_person(app: &mut Signex, job: &Path) {
    answer_picker(app, job);
    let task = app.update(Message::Menu(MenuMessage::command("run_output_job")));
    settle(app, task);
}

/// Why the run of `job` stopped at package: the reason its end says in
/// Messages (`finish.rs`, `say_run_ended`: "Export Job … wrote nothing: …").
pub(super) fn stopped_because(app: &Signex, job: &Path) -> String {
    let run = app.output_jobs().runs.latest(job).expect("the run");
    let stopped = run.stopped.as_ref().expect("the run stopped");
    assert_eq!(stopped.at, "package", "it stopped at package");
    stopped.reason.clone()
}

/// A project whose folder is not bound: the person's run is refused, says
/// why in Messages, and writes nothing.
#[test]
fn a_persons_run_on_an_unbound_project_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = unbound_project_app(dir.path());
    let job = write_job(dir.path(), &job());

    run_by_person(&mut app, &job);

    assert!(!dir.path().join("out").exists(), "no folder made");
    assert!(!dir.path().join("out.zip").exists(), "no zip written");
    let why = stopped_because(&app, &job);
    assert!(why.contains("not admitted for writing"), "{why}");
}

/// An output folder that is a link out of the project: refused, nothing
/// written there.
#[cfg(unix)]
#[test]
fn a_persons_run_through_a_link_out_of_the_project_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let away = tempfile::tempdir().expect("a temp folder");
    std::os::unix::fs::symlink(away.path(), dir.path().join("out")).expect("a link");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &job());

    run_by_person(&mut app, &job);

    assert!(tree(away.path()).is_empty(), "nothing written outside");
    assert!(!dir.path().join("out.zip").exists(), "no zip written");
    let why = stopped_because(&app, &job);
    assert!(why.contains(OUTSIDE_THE_RUN), "{why}");
}

/// The store's refusal of a place outside what the run may write, the same
/// words whether a link leads out or the project folder is not bound.
const OUTSIDE_THE_RUN: &str = "lies outside the project folders this run may write";

/// The same link with no zip, so the output folder is the run's whole
/// bound: refused as outside what the run may write, not as an unbound
/// project.
#[cfg(unix)]
#[test]
fn a_persons_unzipped_run_through_a_link_out_of_the_project_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let away = tempfile::tempdir().expect("a temp folder");
    std::os::unix::fs::symlink(away.path(), dir.path().join("out")).expect("a link");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &job_where(|profile| profile.zip = false));

    run_by_person(&mut app, &job);

    assert!(tree(away.path()).is_empty(), "nothing written outside");
    let why = stopped_because(&app, &job);
    assert!(why.contains(OUTSIDE_THE_RUN), "{why}");
    assert!(!why.contains("not bound"), "{why}");
}

/// A group folder inside the output folder that links elsewhere in the
/// project: refused before anything is written (fail closed), and the
/// folder it leads to is untouched. The old direct write wrote through it.
#[cfg(unix)]
#[test]
fn a_persons_run_through_a_link_out_of_its_output_folder_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let docs = dir.path().join("docs");
    std::fs::create_dir(&docs).expect("a folder");
    std::fs::write(docs.join("readme.txt"), b"keep").expect("a file");
    let out = dir.path().join("out");
    std::fs::create_dir(&out).expect("a folder");
    std::os::unix::fs::symlink(&docs, out.join("Reports")).expect("a link");
    let mut app = project_app(dir.path());
    let job = write_job(
        dir.path(),
        &job_where(|profile| profile.group_folders = true),
    );

    run_by_person(&mut app, &job);

    let kept = tree(&docs);
    assert_eq!(kept.keys().collect::<Vec<_>>(), ["readme.txt"], "{kept:?}");
    assert!(!dir.path().join("out.zip").exists(), "no zip written");
    let why = stopped_because(&app, &job);
    assert!(why.contains("the folder this run writes"), "{why}");
}

/// A group folder that is a link to another folder inside the output
/// folder: verified as staying inside it, so the run writes through it.
#[cfg(unix)]
#[test]
fn a_persons_run_writes_through_a_link_that_stays_inside_its_output_folder() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let out = dir.path().join("out");
    let real = out.join("real");
    std::fs::create_dir_all(&real).expect("a folder");
    std::os::unix::fs::symlink(&real, out.join("Reports")).expect("a link");
    let mut app = project_app(dir.path());
    let job = write_job(
        dir.path(),
        &job_where(|profile| profile.group_folders = true),
    );

    run_by_person(&mut app, &job);

    let run = app.output_jobs().runs.latest(&job).expect("the run");
    assert!(run.stopped.is_none(), "{:?}", run.stopped);
    assert!(
        real.join(BOM).is_file(),
        "the BOM landed in the linked folder"
    );
    assert!(real.join(NETLIST).is_file(), "the netlist landed there too");
}

/// A link at the run's third place (its zip, after two outputs) is found
/// before anything is written: no output and no zip is written at all.
#[cfg(unix)]
#[test]
fn a_link_at_the_third_place_writes_no_output_at_all() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let notes = dir.path().join("notes.txt");
    std::fs::write(&notes, b"keep").expect("a file");
    let out = dir.path().join("out");
    std::fs::create_dir(&out).expect("a folder");
    std::fs::write(out.join(BOM), b"old bom").expect("an old output");
    std::fs::write(out.join(NETLIST), b"old net").expect("an old output");
    std::os::unix::fs::symlink(&notes, dir.path().join("out.zip")).expect("a link");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &job());

    run_by_person(&mut app, &job);

    assert_eq!(std::fs::read(out.join(BOM)).expect("kept"), b"old bom");
    assert_eq!(std::fs::read(out.join(NETLIST)).expect("kept"), b"old net");
    assert_eq!(std::fs::read(&notes).expect("kept"), b"keep");
    let run = app.output_jobs().runs.latest(&job).expect("the run");
    assert!(run.report.outputs.is_empty(), "{:?}", run.report.outputs);
    let why = stopped_because(&app, &job);
    assert!(why.contains("a link sits at its name"), "{why}");
    let said = notice_text(&app);
    assert!(said.contains("wrote nothing"), "{said}");
    assert!(!said.contains("stopped part-way"), "{said}");
}

/// A sink that fails its output write numbered `failing` and passes every
/// other call to the native sink.
struct FailingWrite {
    inner: NativeArtifactSink,
    failing: usize,
    writes: AtomicUsize,
}

impl ArtifactSink for FailingWrite {
    fn write(&self, scope: &EffectScope, write: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        match self.writes.fetch_add(1, Ordering::SeqCst) == self.failing {
            true => reply.send(Err(Failure::Io("the disk is full".into()))),
            false => self.inner.write(scope, write, reply),
        }
    }

    fn write_picked(
        &self,
        scope: &EffectScope,
        write: ArtifactWrite,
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

    fn list_folder(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<FolderListOutcome>) {
        self.inner.list_folder(scope, folder, reply);
    }
}

/// The native ports with a sink that fails the output write numbered
/// `failing`, from 0.
fn ports_failing_write(failing: usize) -> PortSet {
    let held = Arc::new(ScopedFs::default());
    let sink = FailingWrite {
        inner: NativeArtifactSink::new(Arc::clone(&held)),
        failing,
        writes: AtomicUsize::new(0),
    };
    ports_over(held, sink)
}

/// The native ports over `held`, with `sink` as the artifact sink.
pub(super) fn ports_over(held: Arc<ScopedFs>, sink: impl ArtifactSink + 'static) -> PortSet {
    PortSet::default()
        .with_document_store(Box::new(NativeDocumentStore::new(Arc::clone(&held))))
        .with_artifact_sink(Box::new(sink))
        .with_journal_sink(Box::new(NativeJournalSink::new(Arc::clone(&held))))
        .with_journal_reader(Box::new(NativeJournalReader::new(Arc::clone(&held))))
        .with_store_roots(Box::new(NativeRoots::new(held)))
}

/// The person presses Run on the job's tab, as the window does: no picker
/// is answered, so the confine stays the window's whole store.
pub(super) fn run_from_tab(app: &mut Signex, job: &Path) {
    let task = app.open_output_job_tab(job.to_path_buf());
    settle(app, task);
    let task = app.update(Message::from(super::JobTabMsg::RunPressed {
        job: job.to_path_buf(),
        selected: false,
    }));
    settle(app, task);
}

/// The tab's Run when another folder is bound but the project's own is
/// not: the window's confine grants only the bound folder, so the output
/// folder lies outside it; nothing is written and the run says so, without
/// telling whether any folder there is bound (Hakan 2026-12-20).
#[test]
fn a_persons_run_from_the_tab_with_only_another_root_bound_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let other = tempfile::tempdir().expect("another folder");
    let mut app = unbound_project_app(dir.path());
    let mut second = app.document_state.projects[0].clone();
    second.id = app.document_state.mint_project_id();
    second.path = other.path().join("ProjectB.snxprj");
    second.data.dir = other.path().to_string_lossy().into_owned();
    let project = second.id;
    app.document_state.projects.push(second);
    let bind = app.bind_project_root(project, other.path());
    settle(&mut app, bind);
    let job = write_job(dir.path(), &job());

    run_from_tab(&mut app, &job);

    assert!(
        !app.confines_every_subject_to_project(),
        "the window's confine"
    );
    assert!(!dir.path().join("out").exists(), "no folder made");
    assert!(!dir.path().join("out.zip").exists(), "no zip written");
    let why = stopped_because(&app, &job);
    assert!(why.contains(OUTSIDE_THE_RUN), "{why}");
    assert!(!why.contains("not inside the project folder"), "{why}");
    assert!(!why.contains("bound"), "{why}");
}

/// No atomicity across files: a write that fails after the first output
/// landed leaves that output written, and the run reports exactly what it
/// wrote and why it stopped, never that it wrote nothing or everything.
#[test]
fn a_write_failing_part_way_reports_the_outputs_written_before_it() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app_with(dir.path(), ports_failing_write(1));
    let job = write_job(dir.path(), &job());

    run_by_person(&mut app, &job);

    let out = dir.path().join("out");
    assert!(out.join(BOM).is_file(), "the first output was written");
    assert!(!out.join(NETLIST).exists(), "the second was not");
    assert!(
        !dir.path().join("out.zip").exists(),
        "no zip after the stop"
    );
    let run = app.output_jobs().runs.latest(&job).expect("the run");
    let reported: Vec<(&str, &[String])> = run
        .report
        .outputs
        .iter()
        .map(|output| (output.name.as_str(), output.files.as_slice()))
        .collect();
    assert_eq!(reported, [("BOM", [BOM.to_string()].as_slice())]);
    let why = stopped_because(&app, &job);
    assert!(why.contains("the disk is full"), "{why}");
    assert!(
        why.contains(&out.join(NETLIST).display().to_string()),
        "{why}"
    );
}

/// What the notice card of the person's run says.
fn notice_text(app: &Signex) -> String {
    let notice = app.document_view.error_notice.as_ref().expect("a notice");
    notice.detail.render_en_us()
}

/// One output of two files, the second write failing: the output is
/// written in part, so the save that made it out of date still holds, and
/// neither the report nor the notice calls it written; both name the one
/// file that landed.
#[test]
fn an_output_written_in_part_stays_out_of_date_and_is_not_called_written() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app_with(dir.path(), ports_failing_write(1));
    let main = dir.path().join("main.snxsch");
    let child = sheet_with_net("R2", "NET_B", &[]);
    open_with(
        &mut app.document_state,
        &dir.path().join("child.snxsch"),
        child,
    );
    let top = sheet_with_net("R1", "NET_A", &["child.snxsch"]);
    open_with(&mut app.document_state, &main, top);
    let sheets = &mut app.document_state.projects[0].data.sheets;
    let mut listed = sheets[0].clone();
    "child.snxsch".clone_into(&mut listed.name);
    "child.snxsch".clone_into(&mut listed.filename);
    sheets.push(listed);
    let mut pages = JobOutput::new("Pages", OutputKind::SchematicPng);
    pages.dpi = Some(40);
    let mut release = JobProfile::new("Release", vec!["Pages".into()]);
    release.validate = false;
    release.folder = Some("out".into());
    let job = OutputJob {
        default_profile: Some("Release".into()),
        outputs: vec![pages],
        profiles: vec![release],
        ..OutputJob::default()
    };
    let job = write_job(dir.path(), &job);
    let saved = app.auto_runs_after_save(&main, Some(app.window_subject()));
    settle(&mut app, saved);
    let stale = |app: &Signex| app.output_jobs().auto.stale_count(&job, &["Pages".into()]);
    assert_eq!(stale(&app), 1, "the save made Pages out of date");

    run_by_person(&mut app, &job);

    let out = dir.path().join("out");
    assert!(
        out.join("ProjectA-1.png").is_file(),
        "the first page landed"
    );
    assert!(!out.join("ProjectA-2.png").exists(), "the second did not");
    assert_eq!(stale(&app), 1, "Pages is still out of date");
    let run = app.output_jobs().runs.latest(&job).expect("the run");
    assert!(run.stopped.is_some(), "the run did not finish");
    let reported: Vec<(&str, &[String])> = run
        .report
        .outputs
        .iter()
        .map(|output| (output.name.as_str(), output.files.as_slice()))
        .collect();
    assert_eq!(
        reported,
        [("Pages", ["ProjectA-1.png".to_string()].as_slice())]
    );
    let said = notice_text(&app);
    assert!(
        said.contains("stopped part-way after writing ProjectA-1.png: "),
        "{said}"
    );
    assert!(!said.contains("writing Pages"), "{said}");
    assert!(!said.contains("wrote nothing"), "{said}");
}

/// The zip fails before Clear deletes anything (Hakan 2026-12-20): the
/// earlier run's file is kept and the run's report names no delete.
#[test]
fn a_zip_failing_stops_the_run_before_clear_deletes_anything() {
    let dir = tempfile::tempdir().expect("a temp folder");
    // The earlier run writes the BOM and the netlist, so the person's BOM is
    // write 2 and their zip write 3.
    let mut app = project_app_with(dir.path(), ports_failing_write(3));
    let earlier = write_job(dir.path(), &job_where(|profile| profile.zip = false));
    let operand = format!("path={}", earlier.display());
    let outcome = headless(&mut app, "run_output_job", &[&operand]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let out = dir.path().join("out");
    assert!(out.join(NETLIST).is_file(), "an earlier run wrote it");
    let job = write_job(
        dir.path(),
        &job_where(|profile| {
            profile.outputs = vec!["BOM".into()];
            profile.clear_folder = true;
        }),
    );

    run_by_person(&mut app, &job);

    assert!(out.join(NETLIST).is_file(), "Clear deleted nothing");
    assert!(out.join(BOM).is_file(), "the BOM was written");
    assert!(!dir.path().join("out.zip").exists(), "the zip was not");
    let run = app.output_jobs().runs.latest(&job).expect("the run");
    assert!(run.report.removed.is_empty(), "{:?}", run.report.removed);
    let why = stopped_because(&app, &job);
    assert!(why.contains("the disk is full"), "{why}");
}

/// A folder at the second output's name is refused before anything is
/// written or cleared (Hakan 2026-12-20): the first output keeps its bytes
/// and its time, no zip is written, and Clear leaves the file it would
/// have deleted.
#[test]
fn a_folder_at_the_second_output_writes_nothing_and_clears_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let mut earlier = job_where(|profile| {
        profile.zip = false;
        profile.outputs.push("PDF".into());
    });
    earlier
        .outputs
        .push(JobOutput::new("PDF", OutputKind::SchematicPdf));
    let job = write_job(dir.path(), &earlier);
    let operand = format!("path={}", job.display());
    let outcome = headless(&mut app, "run_output_job", &[&operand]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let out = dir.path().join("out");
    let before = tree(&out);
    assert_eq!(before.len(), 3, "{:?}", before.keys());
    let bom_time = std::fs::metadata(out.join(BOM))
        .and_then(|meta| meta.modified())
        .expect("the BOM's time");
    std::fs::remove_file(out.join(NETLIST)).expect("cleared");
    std::fs::create_dir(out.join(NETLIST)).expect("a folder at its name");
    let job = write_job(
        dir.path(),
        &job_where(|profile| profile.clear_folder = true),
    );

    run_by_person(&mut app, &job);

    let after = tree(&out);
    assert_eq!(after.get(BOM), before.get(BOM), "the BOM's bytes are kept");
    let bom_time_after = std::fs::metadata(out.join(BOM))
        .and_then(|meta| meta.modified())
        .expect("the BOM's time");
    assert_eq!(bom_time_after, bom_time, "the BOM was not written again");
    let pdf = before
        .keys()
        .find(|name| name.as_str() != BOM && name.as_str() != NETLIST)
        .expect("the PDF");
    assert!(out.join(pdf).is_file(), "Clear did not run");
    assert!(out.join(NETLIST).is_dir(), "the folder is kept");
    assert!(!dir.path().join("out.zip").exists(), "no zip written");
    let why = stopped_because(&app, &job);
    assert!(
        why.contains(&out.join(NETLIST).display().to_string()),
        "{why}"
    );
}

/// A link at the second output's name is refused before the first output
/// is written: a link found in the check stops the run before the first
/// output is new and the rest old.
#[cfg(unix)]
#[test]
fn a_link_at_the_second_output_leaves_the_first_output_and_the_zip_as_they_were() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let notes = dir.path().join("notes.txt");
    std::fs::write(&notes, b"keep").expect("a file");
    let out = dir.path().join("out");
    std::fs::create_dir(&out).expect("a folder");
    std::fs::write(out.join(BOM), b"old bom").expect("an old output");
    std::fs::write(dir.path().join("out.zip"), b"old zip").expect("an old zip");
    std::os::unix::fs::symlink(&notes, out.join(NETLIST)).expect("a link");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &job());

    run_by_person(&mut app, &job);

    assert_eq!(std::fs::read(out.join(BOM)).expect("kept"), b"old bom");
    let zip = std::fs::read(dir.path().join("out.zip")).expect("kept");
    assert_eq!(zip, b"old zip");
    assert_eq!(std::fs::read(&notes).expect("kept"), b"keep");
    let why = stopped_because(&app, &job);
    assert!(why.contains("a link sits at its name"), "{why}");
    assert!(
        why.contains(&out.join(NETLIST).display().to_string()),
        "{why}"
    );
}

/// A link at an output's name: the output is not written and Messages says
/// so with its path; the link and the file it leads to are untouched. The
/// old direct write replaced the link with the output.
#[cfg(unix)]
#[test]
fn a_persons_run_refuses_a_link_at_an_output_name_and_keeps_its_target() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let notes = dir.path().join("notes.txt");
    std::fs::write(&notes, b"keep").expect("a file");
    let out = dir.path().join("out");
    std::fs::create_dir(&out).expect("a folder");
    std::os::unix::fs::symlink(&notes, out.join(BOM)).expect("a link");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &job());

    run_by_person(&mut app, &job);

    assert_eq!(std::fs::read(&notes).expect("kept"), b"keep");
    let link = std::fs::symlink_metadata(out.join(BOM)).expect("still there");
    assert!(link.file_type().is_symlink(), "the link is kept");
    assert!(!dir.path().join("out.zip").exists(), "the run stopped");
    let why = stopped_because(&app, &job);
    assert!(why.contains("a link sits at its name"), "{why}");
    assert!(why.contains(&out.join(BOM).display().to_string()), "{why}");
}
