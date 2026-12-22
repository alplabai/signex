//! #4201 pins: the editing and placement values that slice 4c classifies,
//! read from `prefs.json` at boot of a headless run (the second driver of the
//! same core) and copied into a new project. A project stores the Annotate
//! undo scope and the PCB dimension defaults it was made with, and keeps
//! them when the preference changes. The tests go through the public headless
//! entry, so the values' home can move into the core without them changing.
//! The config-root override is process-wide, so each scenario runs in a child
//! process.

#![allow(
    clippy::disallowed_methods,
    reason = "the test re-runs its own binary as a child process"
)]

use std::path::{Path, PathBuf};

use signex_app::annotate_undo::AnnotateUndo;
use signex_app::app::Signex;
use signex_app::config_root::set_config_root_override;
use signex_app::fonts::catalog::{FontSet, install_before_boot};
use signex_app::headless::{CommandArgs, CommandOutcome};
use signex_app::keymap::AppCommandId;
use signex_app::paste_prefs::PasteDesignators;
use signex_app::task_driver::TaskDriver;
use signex_types::pcb_dimension_style::DimensionDefaults;
use signex_types::project::{ErcRules, RuleProfile};

const PROBE_ENV: &str = "SIGNEX_HEADLESS_CORE_SETTINGS_PROBE";

fn run_probe(scenario: &str) {
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "headless_core_settings::probe",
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

#[test]
fn with_no_saved_values_a_headless_run_has_the_defaults_and_a_new_project_stores_them() {
    run_probe("defaults");
}

#[test]
fn saved_values_reach_a_headless_run_and_a_new_project_stores_the_scope_and_the_dimensions() {
    run_probe("saved");
}

#[test]
fn the_live_values_win_over_the_file_they_were_read_from_at_boot() {
    run_probe("live_values");
}

#[test]
fn probe() {
    let Ok(scenario) = std::env::var(PROBE_ENV) else {
        return;
    };
    match scenario.as_str() {
        "defaults" => defaults(),
        "saved" => saved(),
        "live_values" => live_values(),
        other => panic!("unknown scenario {other}"),
    }
}

/// The machine's config root, with a `prefs.json` in it.
struct Machine {
    root: tempfile::TempDir,
}

impl Machine {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("override root");
        set_config_root_override(root.path().to_path_buf()).expect("override");
        install_before_boot(FontSet::BundledOnly).expect("fonts");
        Self { root }
    }

    fn prefs(&self, json: &serde_json::Value) {
        let text = serde_json::to_string(json).expect("prefs text");
        std::fs::write(self.root.path().join("prefs.json"), text).expect("prefs.json");
    }
}

/// The values of the issue's candidates as `prefs.json` holds them, with
/// every one different from its default.
fn non_default_prefs(line_width: f64) -> serde_json::Value {
    let mut prefs = serde_json::Map::new();
    prefs.insert(
        "annotate_undo".into(),
        AnnotateUndo::PerSheet.token().into(),
    );
    prefs.insert("move_keeps_wires".into(), false.into());
    prefs.insert("cross_out_not_fitted".into(), false.into());
    prefs.insert("increment_step".into(), 4.into());
    prefs.insert(
        "paste_designators".into(),
        PasteDesignators::NextFree.token().into(),
    );
    let defaults = DimensionDefaults {
        line_width,
        ..DimensionDefaults::default()
    };
    signex_app::pcb_defaults_prefs::write_into(&defaults, &mut prefs);
    serde_json::Value::Object(prefs)
}

struct Session {
    app: Box<Signex>,
    driver: TaskDriver,
}

impl Session {
    fn boot() -> Self {
        let rules = RuleProfile::new("Headless", "1", ErcRules::default());
        let (mut app, boot) = Signex::boot_headless(Vec::new(), &rules).expect("boot");
        let mut driver = TaskDriver::new();
        driver.settle(&mut app, boot).expect("boot settled");
        Self { app, driver }
    }

    fn run(&mut self, name: &str, operands: &[&str]) -> CommandOutcome {
        let command = AppCommandId::new(name).expect("id");
        let args = if operands.is_empty() {
            CommandArgs::none()
        } else {
            CommandArgs::parse_operands(&command, operands).expect("operands")
        };
        let (outcome, task) = self.app.dispatch_command_headless(&command, args);
        self.driver.settle(&mut self.app, task).expect("settled");
        outcome
    }

    /// `new_project_with_profile`: the project file it made.
    fn create_with_command(&mut self, name: &str, place: &Path) -> PathBuf {
        let location = format!("location={}", place.display());
        let name = format!("name={name}");
        answered_path(self.run("new_project_with_profile", &[&name, &location]))
    }

    /// `new_document`, the New Project dialog's route, with its path answered.
    fn create_with_dialog_path(&mut self, name: &str, place: &Path) -> PathBuf {
        let chosen = place.join(format!("{name}.snxprj"));
        self.app
            .headless_answers()
            .expect("headless answers")
            .replace_all([("path".to_string(), chosen.display().to_string())]);
        answered_path(self.run("new_document", &[]))
    }
}

fn answered_path(outcome: CommandOutcome) -> PathBuf {
    match outcome {
        CommandOutcome::Answered(value) => {
            PathBuf::from(value["path"].as_str().expect("path").to_string())
        }
        other => panic!("not answered: {other:?}"),
    }
}

/// What a new project stored: its own Annotate undo choice and the line width
/// of its own dimension defaults.
fn stored(project: &Path) -> (Option<AnnotateUndo>, Option<f64>) {
    let data = signex_types::project::parse_project(project).expect("project");
    (
        data.annotate_undo(),
        data.project_defaults
            .dimension
            .map(|dimension| dimension.line_width),
    )
}

fn defaults() {
    let machine = Machine::new();
    machine.prefs(&serde_json::json!({}));
    let mut session = Session::boot();
    let ui = &session.app.ui_state;
    let core = &session.app.document_state.settings;

    assert_eq!(core.annotate_undo, AnnotateUndo::Project);
    assert!(ui.move_keeps_wires, "wires follow a move by default");
    assert!(
        core.cross_out_not_fitted,
        "not-fitted parts are crossed out"
    );
    assert_eq!(
        ui.increment_step,
        signex_types::text_increment::STEP_DEFAULT
    );
    assert_eq!(core.paste_designators, PasteDesignators::KeepIfFree);
    assert_eq!(core.pcb_dimension_defaults, DimensionDefaults::default());

    let place = tempfile::tempdir().expect("location");
    let made = session.create_with_command("Defaults", place.path());
    assert_eq!(
        stored(&made),
        (
            Some(AnnotateUndo::Project),
            Some(DimensionDefaults::default().line_width)
        ),
        "a new project stores the machine's values, defaults included"
    );
}

fn saved() {
    let machine = Machine::new();
    machine.prefs(&non_default_prefs(0.37));
    let mut session = Session::boot();
    let ui = &session.app.ui_state;
    let core = &session.app.document_state.settings;

    assert_eq!(core.annotate_undo, AnnotateUndo::PerSheet);
    assert!(!ui.move_keeps_wires);
    assert!(!core.cross_out_not_fitted);
    assert_eq!(ui.increment_step, 4);
    assert_eq!(core.paste_designators, PasteDesignators::NextFree);
    assert_eq!(core.pcb_dimension_defaults.line_width, 0.37);

    let place = tempfile::tempdir().expect("location");
    let by_command = session.create_with_command("ByCommand", place.path());
    assert_eq!(
        stored(&by_command),
        (Some(AnnotateUndo::PerSheet), Some(0.37))
    );
    let by_dialog = session.create_with_dialog_path("ByDialog", place.path());
    assert_eq!(
        stored(&by_dialog),
        (Some(AnnotateUndo::PerSheet), Some(0.37))
    );
}

fn live_values() {
    let machine = Machine::new();
    machine.prefs(&non_default_prefs(0.37));
    let mut session = Session::boot();
    let place = tempfile::tempdir().expect("location");
    let before = session.create_with_command("Before", place.path());

    // A saved change of the machine's values after boot. The file is not
    // read again, so only the live values can reach the next project; these
    // lines name the values' new home, `CoreSettings` (#4201).
    session.app.document_state.settings.annotate_undo = AnnotateUndo::Project;
    session.app.document_state.settings.pcb_dimension_defaults = DimensionDefaults {
        line_width: 0.51,
        ..DimensionDefaults::default()
    };
    let after = session.create_with_command("After", place.path());

    assert_eq!(
        stored(&before),
        (Some(AnnotateUndo::PerSheet), Some(0.37)),
        "an existing project keeps what it was made with"
    );
    assert_eq!(stored(&after), (Some(AnnotateUndo::Project), Some(0.51)));
}
