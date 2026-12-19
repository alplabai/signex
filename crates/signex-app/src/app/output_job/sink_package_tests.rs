//! IO grant series S3: a person's Export Job run writes its package through
//! admission, the run's performer and the installed `ArtifactSink` over the
//! project's bound root. Driven as the app drives it: the palette's
//! `run_output_job` picks the job and every task settles, against a real
//! folder. Each refusal case is one the old direct write would have written
//! (an unbound project, a link at an output's name), so a file appearing
//! there would mean the old path ran.

use std::path::Path;

use signex_types::output_job::{JobOutput, JobProfile, OutputJob, OutputKind};

use super::pipeline_tests::{tree, write_job};
use super::tests::{answer_picker, headless, project_app, unbound_project_app};
use crate::app::command::CommandOutcome;
use crate::app::handlers::menu::export::settle;
use crate::app::{Message, Signex};
use crate::menu_bar::MenuMessage;

/// The BOM's file name in `ProjectA`.
const BOM: &str = "ProjectA-bom.csv";

/// A BOM and a netlist into `out`, zipped beside it, no Validate.
fn job() -> OutputJob {
    let mut release = JobProfile::new("Release", vec!["BOM".into(), "Netlist".into()]);
    release.validate = false;
    release.folder = Some("out".into());
    release.zip = true;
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
fn stopped_because(app: &Signex, job: &Path) -> String {
    let run = app.output_jobs().runs.latest(job).expect("the run");
    let stopped = run.stopped.as_ref().expect("the run stopped");
    assert_eq!(stopped.at, "package", "it stopped at package");
    stopped.reason.clone()
}

/// The person's run writes the same files and the same zip, byte for byte,
/// as the CLI's run of the same job writes on the direct file system.
#[test]
fn a_persons_run_writes_the_same_package_through_the_sink() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &job());
    let operand = format!("path={}", job.display());
    let outcome = headless(&mut app, "run_output_job", &[&operand]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let out = dir.path().join("out");
    let zip = dir.path().join("out.zip");
    let by_cli = (tree(&out), std::fs::read(&zip).expect("the CLI's zip"));
    std::fs::remove_dir_all(&out).expect("cleared");
    std::fs::remove_file(&zip).expect("cleared");

    run_by_person(&mut app, &job);

    let by_person = (tree(&out), std::fs::read(&zip).expect("the person's zip"));
    assert_eq!(by_person, by_cli);
    assert!(by_person.0.contains_key(BOM), "{:?}", by_person.0.keys());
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
    assert!(why.contains("not inside the project folder"), "{why}");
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
