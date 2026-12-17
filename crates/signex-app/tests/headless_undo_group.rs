//! #2959, #3513 findings 7 and 8: a headless run's plain sheet steps land in
//! one `UndoGroupKind::Command` group, end to end through
//! `RequestSurface::Headless` on an app booted headless (the unit tests read a
//! window run as the headless surface does, or go through the agent's own
//! group). The override is process-wide, so each scenario runs in a child
//! process of this binary ([`probe`]).

#![allow(
    clippy::disallowed_methods,
    reason = "the test re-runs its own binary as a child process"
)]

use std::path::{Path, PathBuf};

use signex_app::app::{Signex, UndoGroupKind};
use signex_app::config_root::set_config_root_override;
use signex_app::fonts::catalog::{FontSet, install_before_boot};
use signex_app::headless::{CommandArgs, CommandOutcome, CommandRequest, RequestSurface};
use signex_app::keymap::AppCommandId;
use signex_app::task_driver::TaskDriver;
use signex_types::project::{ErcRules, RuleProfile};
use signex_types::schematic::{Point, SchematicSheet, Wire};

const PROBE_ENV: &str = "SIGNEX_HEADLESS_UNDO_GROUP_PROBE";

fn run_probe(scenario: &str) {
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "headless_undo_group::probe",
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
fn a_headless_color_net_lands_in_one_command_group() {
    run_probe("color_net");
}

#[test]
fn a_headless_delete_selection_lands_in_one_command_group() {
    run_probe("delete_selection");
}

#[test]
fn probe() {
    let Ok(scenario) = std::env::var(PROBE_ENV) else {
        return;
    };
    match scenario.as_str() {
        "color_net" => color_net(),
        "delete_selection" => delete_selection(),
        other => panic!("unknown scenario {other}"),
    }
}

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a valid id")
}

/// A headless app with one saved sheet open: a wire from (0,0) to (10,0).
struct Session {
    app: Box<Signex>,
    driver: TaskDriver,
    path: PathBuf,
    wire: uuid::Uuid,
    _root: tempfile::TempDir,
}

impl Session {
    fn boot() -> Self {
        let root = tempfile::tempdir().expect("override root");
        set_config_root_override(root.path().to_path_buf()).expect("override");
        install_before_boot(FontSet::BundledOnly).expect("fonts");
        let rules = RuleProfile::new("Headless", "1", ErcRules::default());
        let (mut app, boot) = Signex::boot_headless(Vec::new(), &rules).expect("boot");
        let mut driver = TaskDriver::new();
        driver.settle(&mut app, boot).expect("boot settled");
        let path = root.path().join("grouped.snxsch");
        let wire = write_sheet(&path);
        app.headless_answers()
            .expect("headless answers")
            .replace_all([("path".to_string(), path.display().to_string())]);
        let (outcome, task) =
            app.dispatch_command_headless(&id("open_document"), CommandArgs::none());
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "open answers with the document: {outcome:?}"
        );
        driver.settle(&mut app, task).expect("open settled");
        Self {
            app,
            driver,
            path,
            wire,
            _root: root,
        }
    }

    fn document(&self) -> String {
        format!("document={}", self.path.display())
    }

    /// Run `name` as a headless request; the group it reports must be one
    /// Command group, held by the sheet and on top of its undo history.
    fn run_grouped(&mut self, name: &str, operands: &[&str]) {
        let command = id(name);
        let args = CommandArgs::parse_operands(&command, operands).expect("operands");
        let request = CommandRequest::new(command, args);
        let subject = self.app.agent_subject();
        let (outcome, task) =
            self.app
                .run_command_request(RequestSurface::Headless, subject, request);
        self.driver.settle(&mut self.app, task).expect("settled");
        let group = outcome
            .undo_group()
            .unwrap_or_else(|| panic!("{name} reports no group: {outcome:?}"));
        let record = &self.app.document_state.undo_groups[&group];
        assert_eq!(record.kind, UndoGroupKind::Command, "{name}");
        assert_eq!(record.live, std::slice::from_ref(&self.path), "{name}");
        let engine = &self.app.document_state.engines[&self.path];
        assert_eq!(engine.next_undo_group(), Some(group), "{name}");
    }

    /// The per-sheet `undo` the CLI sends, headless.
    fn undo(&mut self) {
        let command = id("undo");
        let document = self.document();
        let args = CommandArgs::parse_operands(&command, &[&document]).expect("operands");
        let (outcome, task) = self.app.dispatch_command_headless(&command, args);
        assert_eq!(outcome, CommandOutcome::Ran, "undo");
        self.driver
            .settle(&mut self.app, task)
            .expect("undo settled");
    }

    fn sheet(&self) -> &SchematicSheet {
        self.app.document_state.engines[&self.path].document()
    }
}

fn write_sheet(path: &Path) -> uuid::Uuid {
    let wire = Wire {
        color: None,
        uuid: uuid::Uuid::now_v7(),
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
        stroke_width: 0.0,
        unknown_columns: Default::default(),
        locked: false,
    };
    let uuid = wire.uuid;
    let sheet = SchematicSheet {
        wires: vec![wire],
        ..Default::default()
    };
    let mut seed =
        signex_engine::Engine::new_with_path(sheet, Some(path.to_path_buf())).expect("engine");
    seed.save().expect("seed file");
    uuid
}

/// `color_net` lands a plain `SetNetColors` sheet step; headless, it is put
/// in a Command group of its own, and the per-sheet undo takes it back.
fn color_net() {
    let mut session = Session::boot();
    let document = session.document();
    assert!(session.sheet().net_colors.is_empty());
    session.run_grouped("color_net", &["at=5,0", "color=#336699", &document]);
    assert!(!session.sheet().net_colors.is_empty(), "the net is painted");
    session.undo();
    assert!(
        session.sheet().net_colors.is_empty(),
        "one undo took the colour back"
    );
}

/// `delete_selection` with its operands, headless: one Command group.
fn delete_selection() {
    let mut session = Session::boot();
    let document = session.document();
    let ids = format!("ids={}", session.wire);
    session.run_grouped("delete_selection", &[&document, &ids]);
    assert!(session.sheet().wires.is_empty(), "the wire is deleted");
    session.undo();
    assert_eq!(session.sheet().wires.len(), 1, "one undo brought it back");
}
