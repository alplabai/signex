//! The IoPorts safety net (epic #2326, ADR-0006 N12): what a headless run
//! decides differently from a person at the window, pinned by its outcome
//! (refused, confined, the step's origin, the answer) before `UiState.io` is
//! taken apart. The headless side boots through the real configurator,
//! `Signex::boot_headless`, so the pins follow it wherever the decision
//! moves. Its config-root override is process-wide, so each headless
//! scenario runs in a child process of this test binary ([`probe`]).

mod board_fills;
mod confine;
#[cfg(unix)]
mod confine_loose;
mod glb_sheets;
mod shown;
mod surface;

use signex_types::project::{ErcRules, RuleProfile};

use crate::app::Signex;
use crate::task_driver::TaskDriver;

const PROBE_ENV: &str = "SIGNEX_HEADLESS_RUN_PROBE";

/// The line a probe child prints once its scenario passed. libtest exits 0
/// when `--exact` matches no test, so the exit status alone proves nothing.
fn ran_marker(scenario: &str) -> String {
    format!("probe-ran:{scenario}")
}

/// Run `scenario` in a child process that runs only the `probe` test of
/// `module` (the caller's `module_path!()`); the child must say it ran it.
#[allow(
    clippy::disallowed_methods,
    reason = "the test re-runs its own binary as a child process"
)]
pub(in crate::app) fn run_probe(module: &str, scenario: &str) {
    let test = module
        .split_once("::")
        .map(|(_, rest)| format!("{rest}::probe"))
        .expect("a module path");
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([test.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(PROBE_ENV, scenario)
        .output()
        .expect("run the probe");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        // libtest prints `test …::probe ... ` on the marker's line.
        output.status.success() && stdout.contains(&ran_marker(scenario)),
        "scenario {scenario} failed or never ran ({test}):\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// In a probe child: say that `scenario` ran to its end.
pub(in crate::app) fn say_probe_ran(scenario: &str) {
    println!("{}", ran_marker(scenario));
}

/// Run `scenario` under this module's [`probe`].
fn run_here(scenario: &str) {
    run_probe(module_path!(), scenario);
}

/// The scenario a probe child was started for; `None` in a normal run.
pub(in crate::app) fn probe_scenario() -> Option<String> {
    std::env::var(PROBE_ENV).ok()
}

/// Point the config root at a fresh folder, as the CLI does; the folder
/// lives as long as the returned guard. Called first in a probe child: the
/// override is refused once any app has read the root.
#[must_use = "the config root is removed when the guard drops"]
pub(in crate::app) fn isolate_config_root() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("override root");
    crate::config_root::set_config_root_override(root.path().to_path_buf()).expect("override");
    root
}

/// An app booted by the headless configurator holding `desktop`'s documents
/// and output-job state: the same project, now in a headless run.
pub(in crate::app) fn into_headless_run(mut desktop: Signex) -> Box<Signex> {
    let rules = RuleProfile::new("Headless", "1", ErcRules::default());
    let (mut app, boot) = Signex::boot_headless(Vec::new(), &rules).expect("a headless boot");
    TaskDriver::new()
        .settle(&mut app, boot)
        .expect("boot settled");
    std::mem::swap(&mut app.document_state, &mut desktop.document_state);
    // The configurator's admission (its confine rule) stays with the run.
    std::mem::swap(
        &mut app.document_state.admission,
        &mut desktop.document_state.admission,
    );
    std::mem::swap(
        &mut app.ui_state.output_jobs,
        &mut desktop.ui_state.output_jobs,
    );
    app
}

#[test]
fn probe() {
    let Some(scenario) = probe_scenario() else {
        return;
    };
    let _root = isolate_config_root();
    let known = confine::run_scenario(&scenario)
        || surface::run_scenario(&scenario)
        || shown::run_scenario(&scenario)
        || board_fills::run_scenario(&scenario)
        || glb_sheets::run_scenario(&scenario);
    #[cfg(unix)]
    let known = known || confine_loose::run_scenario(&scenario);
    assert!(known, "unknown scenario {scenario}");
    say_probe_ran(&scenario);
}
