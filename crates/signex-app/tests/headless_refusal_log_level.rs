//! #4064: a headless open that makes no document answers with its reason
//! when the log level drops every warning. The reason is the command's own
//! answer, never a line read back from Messages. The log level and the
//! config-root override are process-wide, so the scenario runs in a child
//! process of this binary ([`probe`]) started with `SIGNEX_LOG=error`.

#![allow(
    clippy::disallowed_methods,
    reason = "the test re-runs its own binary as a child process"
)]

use signex_app::app::Signex;
use signex_app::config_root::set_config_root_override;
use signex_app::fonts::catalog::{FontSet, install_before_boot};
use signex_app::headless::{CommandArgs, CommandOutcome};
use signex_app::keymap::AppCommandId;
use signex_app::task_driver::TaskDriver;
use signex_i18n::RenderTranslatable;
use signex_types::project::{ErcRules, RuleProfile};

const PROBE_ENV: &str = "SIGNEX_HEADLESS_REFUSAL_LOG_LEVEL_PROBE";

#[test]
fn an_open_refusal_keeps_its_reason_with_the_log_level_at_error() {
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "headless_refusal_log_level::probe",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(PROBE_ENV, "1")
        .env("SIGNEX_LOG", "error")
        .env_remove("RUST_LOG")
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
        "the probe failed:\n{ran}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn probe() {
    if std::env::var(PROBE_ENV).is_err() {
        return;
    }
    signex_app::diagnostics::init_logging().expect("logger");
    assert_eq!(signex_app::diagnostics::configured_level_label(), "error");
    let root = tempfile::tempdir().expect("override root");
    set_config_root_override(root.path().to_path_buf()).expect("override");
    install_before_boot(FontSet::BundledOnly).expect("fonts");
    let rules = RuleProfile::new("Headless", "1", ErcRules::default());
    let (mut app, boot) = Signex::boot_headless(Vec::new(), &rules).expect("boot");
    signex_app::test_adapter::saves_in_run_folder(&mut app, root.path());
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, boot).expect("boot settled");

    let gone = root.path().join("gone4064.snxsch");
    let command = AppCommandId::new("open_document").expect("a catalog id");
    let operand = format!("path={}", gone.display());
    let args = CommandArgs::parse_operands(&command, &[operand.as_str()]).expect("operands");
    let (outcome, task) = app.dispatch_command_headless(&command, args);
    driver.settle(&mut app, task).expect("settled");

    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("the open is refused: {outcome:?}");
    };
    let reason = reason.render_en_us();
    assert!(reason.contains("made no document: "), "{reason}");
    assert!(reason.contains("read schematic"), "{reason}");
    assert!(reason.contains("gone4064.snxsch"), "{reason}");
    assert!(!reason.contains("gave no reason"), "{reason}");
}
