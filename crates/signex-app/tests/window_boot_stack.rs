//! #3797: the window's boot fits a small stack. iced runs it on the main
//! thread, which Windows gives 1 MB, and keeps what it returns in its own
//! frames; a boot that held the app by value overflowed before the first
//! window. The config root override is process-wide, so the boot runs in a
//! child process of this binary ([`probe`]).

#![allow(
    clippy::disallowed_methods,
    reason = "the test re-runs its own binary as a child process"
)]

use std::path::PathBuf;

use signex_app::app::Signex;
use signex_app::config_root::set_config_root_override;
use signex_app::extension::ExtensionHost;
use signex_app::fonts::catalog::{FontSet, install_before_boot};
use signex_app::launch::{Branding, boot_window};
use signex_app::pan_zoom_bench::BenchConfig;

const PROBE_ENV: &str = "SIGNEX_WINDOW_BOOT_STACK_PROBE";

/// Half the Windows main stack: room for the frames above the boot (iced's
/// run loop, the runtime, `main`) and for codegen differences between
/// targets and builds.
const STACK_BYTES: usize = 512 * 1024;

fn run_probe(scenario: &str) {
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "window_boot_stack::probe",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(PROBE_ENV, scenario)
        .output()
        .expect("run the probe");
    // The child ran its probe: one test, not none (#3969).
    let ran = String::from_utf8_lossy(&output.stdout);
    assert!(
        ran.contains("ok. 1 passed;"),
        "the probe ran no test:\n{ran}"
    );
    assert!(
        output.status.success(),
        "scenario {scenario} failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// iced keeps the boot's result in its `Instance` and then in its main
/// future, both built on the main stack, so the boot hands it a pointer to
/// the app, not the app.
#[test]
fn the_window_boot_hands_iced_the_app_boxed() {
    type Boot<T> = fn(Option<&BenchConfig>, Vec<PathBuf>, Branding, ExtensionHost, bool) -> T;
    fn returned<T>(_: Boot<T>) -> usize {
        std::mem::size_of::<T>()
    }
    let size = returned(boot_window);
    assert!(
        size < 1024,
        "the window boot returns {size} bytes; box the app"
    );
}

/// The whole window boot on a 512 KB thread. Not limited to debug builds:
/// a release build inlines the boot into fewer, larger frames, and #3797
/// overflowed in release.
#[test]
fn the_window_boot_fits_a_512_kb_stack() {
    run_probe("small_stack");
}

/// The app's own size. The boot builds it in its box, but its parts are
/// still made on the stack first, so its size bounds the boot's deepest
/// frame. Raise the ceiling only with this file's stack test passing.
#[test]
fn the_app_state_stays_under_its_ceiling() {
    const CEILING: usize = if cfg!(windows) { 86 * 1024 } else { 80 * 1024 };
    let size = std::mem::size_of::<Signex>();
    assert!(size <= CEILING, "Signex is {size} B, over {CEILING} B");
}

#[test]
fn probe() {
    let Ok(scenario) = std::env::var(PROBE_ENV) else {
        return;
    };
    match scenario.as_str() {
        "small_stack" => small_stack(),
        other => panic!("unknown scenario {other}"),
    }
}

fn small_stack() {
    let isolated = tempfile::tempdir().expect("override root");
    set_config_root_override(isolated.path().to_path_buf()).expect("override");
    install_before_boot(FontSet::BundledOnly).expect("fonts");
    std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(|| {
            let host = ExtensionHost::install(Vec::new()).expect("no extensions");
            let (app, task) = boot_window(None, Vec::new(), Branding::default(), host, false);
            drop(task);
            drop(app);
        })
        .expect("spawn")
        .join()
        .expect("the window boot fits the stack");
}
