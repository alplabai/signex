//! Mockup row 114, "Automation", in a headless run: a save runs no profile
//! and closing a project runs or names none, where the window would
//! (`auto_tests`). The headless app comes from the real configurator, whose
//! config-root override is process-wide, so each case runs in a child
//! process of this test binary ([`probe`]).

use signex_types::output_job::{BeforeClose, JobOutput, JobProfile, OutputJob, OutputKind};

use super::pipeline_tests::write_job;
use super::tests::project_app;
use crate::app::handlers::menu::export::settle;
use crate::app::headless_run_tests::{
    into_headless_run, isolate_config_root, probe_scenario, run_probe, say_probe_ran,
};

/// A PDF output that profile `Auto` ticks, with no Validate and no wait;
/// `set` adds its trigger.
fn pdf_job(set: impl FnOnce(&mut JobProfile)) -> OutputJob {
    let mut auto = JobProfile::new("Auto", vec!["PDF".into()]);
    auto.validate = false;
    auto.triggers.wait_seconds = 0;
    set(&mut auto);
    OutputJob {
        outputs: vec![JobOutput::new("PDF", OutputKind::SchematicPdf)],
        profiles: vec![auto],
        ..OutputJob::default()
    }
}

/// A save of the watched sheet in a headless run starts no run.
fn a_save_runs_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let app = project_app(dir.path());
    let job = write_job(dir.path(), &pdf_job(|p| p.triggers.on_save = true));
    let mut app = into_headless_run(app);
    let task =
        app.auto_runs_after_save(&dir.path().join("main.snxsch"), Some(app.window_subject()));
    settle(&mut app, task);
    assert!(!dir.path().join("out").exists(), "no profile ran");
    assert!(app.output_jobs().runs.latest(&job).is_none());
}

/// A project whose Always profile is out of date, closed in a headless run:
/// nothing runs and no notice names it.
fn closing_runs_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(
        dir.path(),
        &pdf_job(|p| p.triggers.before_close = BeforeClose::Always),
    );
    // The window's save marks the PDF out of date and runs nothing.
    let task =
        app.auto_runs_after_save(&dir.path().join("main.snxsch"), Some(app.window_subject()));
    settle(&mut app, task);
    assert_eq!(app.output_jobs().auto.stale_count(&job, &["PDF".into()]), 1);
    let mut app = into_headless_run(app);
    let project = app.document_state.projects[0].id;
    let task = app.auto_runs_before_close(project);
    settle(&mut app, task);
    assert!(!dir.path().join("out").exists(), "no profile ran");
    assert!(app.document_view.error_notice.is_none(), "nothing named");
}

#[test]
fn probe() {
    let Some(scenario) = probe_scenario() else {
        return;
    };
    let _root = isolate_config_root();
    match scenario.as_str() {
        "auto_after_save" => a_save_runs_nothing(),
        "auto_before_close" => closing_runs_nothing(),
        other => panic!("unknown scenario {other}"),
    }
    say_probe_ran(&scenario);
}

/// The control on the same job: the window's save runs the profile.
#[test]
fn a_save_at_the_window_runs_the_watching_profile() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    write_job(dir.path(), &pdf_job(|p| p.triggers.on_save = true));
    let task =
        app.auto_runs_after_save(&dir.path().join("main.snxsch"), Some(app.window_subject()));
    settle(&mut app, task);
    assert!(dir.path().join("out").join("ProjectA.pdf").is_file());
}

#[test]
fn a_save_in_a_headless_run_starts_no_automatic_run() {
    run_probe(module_path!(), "auto_after_save");
}

#[test]
fn closing_a_project_in_a_headless_run_runs_and_names_no_out_of_date_profile() {
    run_probe(module_path!(), "auto_before_close");
}
