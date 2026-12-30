//! #4200 pins: which rule set a new project starts with. The default rule
//! profile is read from `prefs.json` at boot (`default_rule_profile`), held
//! live on the app, and the New Project commands copy it into the new
//! `.snxprj`. These tests go through the public headless entry, so the
//! default's home could move into the core without them changing: only the
//! setter (`Signex::set_default_rule_profile`) changed when it did. The
//! config-root override is process-wide, so each scenario runs in a child
//! process.

#![allow(
    clippy::disallowed_methods,
    reason = "the test re-runs its own binary as a child process"
)]

use std::path::{Path, PathBuf};

use signex_app::app::Signex;
use signex_app::config_root::set_config_root_override;
use signex_app::fonts::catalog::{FontSet, install_before_boot};
use signex_app::headless::{CommandArgs, CommandOutcome};
use signex_app::keymap::AppCommandId;
use signex_app::rule_profiles;
use signex_app::task_driver::TaskDriver;
use signex_types::project::{ErcRules, RuleProfile, RuleProfileRef};

const PROBE_ENV: &str = "SIGNEX_HEADLESS_DEFAULT_RULE_PROFILE_PROBE";
const RULE: &str = "dangling_wire";

fn run_probe(scenario: &str) {
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "headless_default_rule_profile::probe",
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
fn a_picked_default_profile_is_copied_into_a_new_project_by_both_commands() {
    run_probe("picked");
}

#[test]
fn with_no_pick_the_machine_profile_is_copied_and_without_one_the_shipped_profile() {
    run_probe("automatic");
}

#[test]
fn a_picked_profile_that_is_gone_still_makes_the_project_with_the_shipped_rules() {
    run_probe("picked_gone");
}

#[test]
fn a_picked_profile_that_cannot_be_read_still_makes_the_project_with_the_shipped_rules() {
    run_probe("picked_unreadable");
}

#[test]
fn the_live_choice_wins_over_the_file_it_was_read_from_at_boot() {
    run_probe("live_choice");
}

#[test]
fn a_project_keeps_the_rules_it_was_made_with_when_the_profile_or_the_choice_change() {
    run_probe("existing_project");
}

#[test]
fn a_new_project_copies_a_machine_rule_edit_that_is_still_waiting_to_be_written() {
    run_probe("pending_edit");
}

#[test]
fn probe() {
    let Ok(scenario) = std::env::var(PROBE_ENV) else {
        return;
    };
    match scenario.as_str() {
        "picked" => picked(),
        "automatic" => automatic(),
        "picked_gone" => picked_gone(),
        "picked_unreadable" => picked_unreadable(),
        "live_choice" => live_choice(),
        "existing_project" => existing_project(),
        "pending_edit" => pending_edit(),
        other => panic!("unknown scenario {other}"),
    }
}

/// The machine's config root, `prefs.json` in it, and the profile library.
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

    fn library(&self) -> PathBuf {
        rule_profiles::profiles_dir().expect("profile library")
    }

    fn prefs(&self, json: &str) {
        std::fs::write(self.root.path().join("prefs.json"), json).expect("prefs.json");
    }

    fn named(&self, name: &str, severity: &str) {
        rule_profiles::save_named_profile(&self.library(), name, "1", erc_with(severity), false)
            .expect("save the profile");
    }

    /// Replace the profile `name` with one whose rule has `severity`.
    fn rewrite(&self, name: &str, severity: &str) {
        rule_profiles::save_named_profile(&self.library(), name, "2", erc_with(severity), true)
            .expect("rewrite the profile");
    }

    fn user_default(&self, severity: &str) {
        rule_profiles::write_user_default(&self.library(), erc_with(severity))
            .expect("write User Default");
    }
}

fn erc_with(severity: &str) -> ErcRules {
    let mut erc = ErcRules::default();
    erc.severity.insert(RULE.into(), severity.into());
    erc
}

struct Session {
    app: Box<Signex>,
    driver: TaskDriver,
}

impl Session {
    fn boot() -> Self {
        Self::boot_with(ErcRules::default())
    }

    /// `run_rules` stand for an explicit rule selection of a headless run
    /// (`--rules`): the rules the checks use, not the default of new projects.
    fn boot_with(run_rules: ErcRules) -> Self {
        let run_rules = RuleProfile::new("Headless", "1", run_rules);
        let (mut app, boot) = Signex::boot_headless(Vec::new(), &run_rules).expect("boot");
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

/// The rules stored in a new project: the `dangling_wire` severity and the
/// profile reference the project recorded.
fn stored(project: &Path) -> (Option<String>, RuleProfileRef) {
    let data = signex_types::project::parse_project(project).expect("project");
    let rules = data.rules.expect("the new project stores rules");
    let severity = rules.erc.severity.get(RULE).cloned();
    (severity, rules.profile.expect("the profile it came from"))
}

fn picked() {
    let machine = Machine::new();
    machine.named("Company", "error");
    machine.named("Other", "info");
    // The machine's own rule set is there too: the pick still wins.
    machine.user_default("off");
    machine.prefs(r#"{"default_rule_profile": "Company"}"#);
    // A run's own rules do not change what a new project starts from.
    let mut session = Session::boot_with(erc_with("warning"));
    let place = tempfile::tempdir().expect("location");

    let by_command = session.create_with_command("ByCommand", place.path());
    let (severity, reference) = stored(&by_command);
    assert_eq!(severity.as_deref(), Some("error"));
    assert_eq!(reference.name, "Company");
    assert_eq!(reference.source, "user");
    assert!(!reference.sha256.is_empty(), "the content hash is recorded");

    let by_dialog = session.create_with_dialog_path("ByDialog", place.path());
    let (severity, reference) = stored(&by_dialog);
    assert_eq!(severity.as_deref(), Some("error"));
    assert_eq!(reference.name, "Company");
}

fn automatic() {
    let machine = Machine::new();
    machine.prefs("{}");
    let mut session = Session::boot();
    let place = tempfile::tempdir().expect("location");

    // No pick, no machine rule set: the shipped profile, by its own source.
    let first = session.create_with_command("Shipped", place.path());
    let (_, reference) = stored(&first);
    assert_eq!(reference.name, "Signex Default");
    assert_eq!(reference.source, "builtin");

    // No pick, a machine rule set: that one.
    machine.user_default("error");
    let second = session.create_with_command("Machine", place.path());
    let (severity, reference) = stored(&second);
    assert_eq!(severity.as_deref(), Some("error"));
    assert_eq!(reference.name, "User Default");
    assert_eq!(reference.source, "user");
}

fn picked_gone() {
    let machine = Machine::new();
    machine.user_default("error");
    machine.prefs(r#"{"default_rule_profile": "Gone"}"#);
    let mut session = Session::boot();
    let place = tempfile::tempdir().expect("location");

    // The project is made; a missing pick does not fall to User Default.
    let made = session.create_with_command("Fallback", place.path());
    let (_, reference) = stored(&made);
    assert_eq!(reference.name, "Signex Default");
    assert_eq!(reference.source, "builtin");
}

fn picked_unreadable() {
    let machine = Machine::new();
    machine.user_default("error");
    // The file the pick would be stored in, with content that is no profile.
    let library = machine.library();
    std::fs::create_dir_all(&library).expect("library");
    std::fs::write(
        library.join(rule_profiles::file_name_for("Broken")),
        b"not a profile",
    )
    .expect("broken profile");
    machine.prefs(r#"{"default_rule_profile": "Broken"}"#);
    let mut session = Session::boot();
    let place = tempfile::tempdir().expect("location");

    let made = session.create_with_command("Unreadable", place.path());
    let (_, reference) = stored(&made);
    assert_eq!(reference.name, "Signex Default");
    assert_eq!(reference.source, "builtin");
}

fn existing_project() {
    let machine = Machine::new();
    machine.named("Company", "error");
    machine.named("Other", "info");
    machine.prefs(r#"{"default_rule_profile": "Company"}"#);
    let mut session = Session::boot();
    let place = tempfile::tempdir().expect("location");
    let made = session.create_with_command("Made", place.path());
    let (_, recorded) = stored(&made);

    // The profile it copied changes, and so does the choice: the project's
    // stored rules and their provenance stay as made.
    machine.rewrite("Company", "off");
    session.app.set_default_rule_profile(Some("Other".into()));
    let _later = session.create_with_command("Later", place.path());
    let (severity, reference) = stored(&made);
    assert_eq!(severity.as_deref(), Some("error"));
    assert_eq!(reference.name, "Company");
    assert_eq!(
        reference.sha256, recorded.sha256,
        "the recorded hash is kept"
    );
}

fn pending_edit() {
    let machine = Machine::new();
    machine.prefs("{}");
    let mut session = Session::boot();
    let place = tempfile::tempdir().expect("location");

    // Edit a machine rule and hold the write's task: the edit is queued, not
    // on disk, when New Project is chosen.
    let _held = session.app.update(signex_app::app::Message::Erc(
        signex_app::app::ErcMsg::SeverityChanged(
            signex_erc::RuleKind::UnusedPin,
            signex_erc::Severity::Off,
        ),
    ));
    let made = session.create_with_command("Queued", place.path());
    let data = signex_types::project::parse_project(&made).expect("project");
    let rules = data.rules.expect("rules");
    assert_eq!(
        rules.erc.severity.get("unused_pin").map(String::as_str),
        Some("off")
    );
    assert_eq!(rules.profile.expect("profile").name, "User Default");
}

fn live_choice() {
    let machine = Machine::new();
    machine.named("FromFile", "error");
    machine.named("FromSession", "info");
    machine.prefs(r#"{"default_rule_profile": "FromFile"}"#);
    let mut session = Session::boot();
    let place = tempfile::tempdir().expect("location");

    // The pick is read at boot and then held live: a later edit of the file
    // changes nothing, a change of the live value does.
    machine.prefs(r#"{"default_rule_profile": "FromSession"}"#);
    let before = session.create_with_command("Before", place.path());
    assert_eq!(stored(&before).1.name, "FromFile");

    session
        .app
        .set_default_rule_profile(Some("FromSession".into()));
    let after = session.create_with_command("After", place.path());
    let (severity, reference) = stored(&after);
    assert_eq!(severity.as_deref(), Some("info"));
    assert_eq!(reference.name, "FromSession");
}
