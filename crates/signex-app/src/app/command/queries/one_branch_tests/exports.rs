//! An export writes files of one state of its project (#4445). It waits while
//! a branch switch or a reload of an open document runs, within the one time
//! limit the queries have; and one that writes in a later step than it read
//! in checks again before its first file. When that is not possible it writes
//! nothing and says why, naming the document.

use std::path::PathBuf;
use std::time::Duration;

use iced::Task;
use signex_output::BomOptions;

use super::{
    AFTER, BEFORE, BOARD, CLOSED, OPEN, PROJECT, Scene, brought_by, closed_sheet, refused,
    write_sheet,
};
use crate::app::Message;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::io_ports::SavePick;
use crate::keymap::AppCommandId;
use crate::test_adapter::saves_to_disk;
use crate::test_scope::OwnLines;

mod admitted;
mod allowed;
mod replaced;
mod strings;
mod window;

/// The folder of the project every export here writes into.
const OUT: &str = "out";

/// A command that writes files made from its project.
struct Export {
    id: &'static str,
    document: &'static str,
    /// What it writes, in [`OUT`]; `None` when it has a place of its own.
    file: Option<&'static str>,
    operand: Option<&'static str>,
}

const fn export(id: &'static str, document: &'static str, file: &'static str) -> Export {
    Export {
        id,
        document,
        file: Some(file),
        operand: None,
    }
}

/// The exports that take all they write in the step they start in.
const AT_ONCE: [Export; 5] = [
    export("export_schematic_pdf", OPEN, "sheets.pdf"),
    export("export_sheet_png", OPEN, "pages"),
    export("fabrication_outputs", BOARD, "fab"),
    export("export_board_pdf", BOARD, "board.pdf"),
    export("export_assembly_svg", BOARD, "assembly"),
];

/// The exports that write once their work landed.
const LATER: [Export; 4] = [
    export("export_board_glb", BOARD, "board.glb"),
    export("export_notebook_pdf", PROJECT, "notebook.pdf"),
    Export {
        operand: Some("net=+3V3"),
        ..export("export_notebook_timeline", PROJECT, "ripple.csv")
    },
    Export {
        id: "generate_design_notebook",
        document: PROJECT,
        file: None,
        operand: Some("save=true"),
    },
];

fn exports() -> impl Iterator<Item = Export> {
    AT_ONCE.into_iter().chain(LATER)
}

impl Scene {
    /// [`Scene::with_board`] whose exports reach the disk.
    fn exporting() -> Self {
        let mut scene = Self::with_board();
        saves_to_disk(&mut scene.app);
        scene
    }

    fn export(&mut self, export: &Export) -> (CommandOutcome, Task<Message>) {
        let (command, args) = self.export_command(export);
        self.app.run_operands(&command, &args)
    }

    fn export_command(&self, export: &Export) -> (AppCommandId, CommandArgs) {
        let command = AppCommandId::new(export.id).expect("a catalog id");
        let document = self.folder.join(export.document);
        let mut operands = vec![format!("document={}", document.display())];
        if let Some(file) = export.file {
            let path = self.folder.join(OUT).join(file);
            operands.push(format!("path={}", path.display()));
        }
        operands.extend(export.operand.map(str::to_string));
        let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        (command, args)
    }

    /// Whether an export left a file or a folder.
    fn has_output(&self) -> bool {
        let report = self.folder.join("notebook").join("generated");
        self.folder.join(OUT).exists() || report.exists()
    }

    /// The BOM dialog's Export, its file picked.
    fn export_bom(&mut self) -> (PathBuf, Task<Message>) {
        let file = self.folder.join("parts.csv");
        let task = self.app.handle_export_bom_finished(
            self.folder.join(OPEN),
            BomOptions::default(),
            Ok(SavePick::for_test(file.clone())),
        );
        (file, task)
    }

    /// The reload of the open sheet cannot read it: it stays as it was before
    /// the switch.
    fn leave_the_open_sheet_behind(&mut self, reloads: Task<Message>) {
        std::fs::remove_file(self.folder.join(OPEN)).expect("remove the sheet");
        self.settle(reloads);
    }
}

fn went_through(id: &str, outcome: &CommandOutcome) {
    assert!(
        matches!(outcome, CommandOutcome::Answered(_) | CommandOutcome::Ran),
        "`{id}` did not go through: {outcome:?}"
    );
}

/// Whether Messages has a line with every one of `words`.
fn said(caught: &OwnLines, words: &[&str]) -> bool {
    let entries = caught.lines();
    (entries.iter()).any(|entry| words.iter().all(|word| entry.message.contains(word)))
}

#[test]
fn every_export_waits_for_the_reload_and_then_writes() {
    for export in exports() {
        let id = export.id;
        let mut scene = Scene::exporting();
        let reloads = scene.switch();
        scene.assert_sheets_are_of_two_branches();

        let asked = scene.export(&export);
        assert!(scene.is_waiting(), "`{id}` did not wait: {:?}", asked.0);
        assert!(!scene.has_output(), "`{id}` wrote while it waited");
        let outcome = scene.outcome(asked, reloads);

        went_through(id, &outcome);
        assert!(scene.has_output(), "`{id}` wrote nothing");
        assert!(scene.app.agent.readings.is_empty(), "{id}");
    }
}

#[test]
fn a_sheet_left_behind_refuses_every_export_by_its_name() {
    for export in exports() {
        let id = export.id;
        let mut scene = Scene::exporting();
        let reloads = scene.switch();
        scene.leave_the_open_sheet_behind(reloads);

        let asked = scene.export(&export);
        let text = refused(id, scene.outcome(asked, Task::none()));

        assert!(text.contains("Nothing was written"), "{id}: {text}");
        assert!(text.contains("before the branch switch"), "{id}: {text}");
        assert!(text.contains(OPEN), "{id}: {text}");
        assert!(!scene.has_output(), "{id}");
    }
}

#[test]
fn every_export_with_no_time_left_is_refused_by_the_name_of_the_document() {
    for export in exports() {
        let id = export.id;
        let mut scene = Scene::exporting();
        scene.app.agent.read_wait = Duration::ZERO;
        let _reloads = scene.switch();

        let asked = scene.export(&export);
        let text = refused(id, scene.outcome(asked, Task::none()));

        assert!(text.contains("is still being read again"), "{id}: {text}");
        assert!(text.contains(OPEN), "{id}: {text}");
        assert!(!scene.has_output(), "{id}");
    }
}

/// With no time to wait, an export that waited would be refused.
#[test]
fn with_no_switch_no_export_waits() {
    for export in exports() {
        let id = export.id;
        let mut scene = Scene::exporting();
        scene.app.agent.read_wait = Duration::ZERO;

        let asked = scene.export(&export);
        assert!(!scene.is_waiting(), "{id}");
        let outcome = scene.outcome(asked, Task::none());

        went_through(id, &outcome);
        assert!(scene.has_output(), "`{id}` wrote nothing");
        assert!(scene.app.agent.readings.is_empty(), "{id}");
    }
}

/// The switch lands after the export read its project and before it writes
/// its first file: what it made is dropped and it reads again.
#[test]
fn an_export_whose_project_changed_before_its_first_file_reads_again() {
    for export in LATER {
        let id = export.id;
        let mut scene = Scene::exporting();
        let (asked, work) = scene.export(&export);
        let made = brought_by(work);
        let reloads = scene.switch();

        let left = scene.report(made);

        assert!(scene.is_waiting(), "`{id}` went on with what it had read");
        assert!(!scene.has_output(), "`{id}` wrote what it had read");
        let outcome = scene.outcome((asked, left), reloads);
        went_through(id, &outcome);
        assert!(scene.has_output(), "`{id}` wrote nothing");
    }
}

#[test]
fn an_export_whose_project_changed_with_no_time_left_writes_nothing() {
    for export in LATER {
        let id = export.id;
        let mut scene = Scene::exporting();
        scene.app.agent.read_wait = Duration::ZERO;
        let (asked, work) = scene.export(&export);
        let made = brought_by(work);
        let _reloads = scene.switch();

        let left = scene.report(made);
        let text = refused(id, scene.outcome((asked, left), Task::none()));

        assert!(text.contains("Nothing was written"), "{id}: {text}");
        assert!(text.contains(OPEN), "{id}: {text}");
        assert!(!scene.has_output(), "{id}");
    }
}

/// The checkout holds what the export made, and the export reads again once
/// the switch is over.
#[test]
fn an_export_whose_work_lands_during_a_checkout_reads_again() {
    for export in LATER {
        let id = export.id;
        let mut scene = Scene::exporting();
        let (asked, work) = scene.export(&export);
        scene.begin_switch();

        let left = scene.step(work);

        assert!(!scene.has_output(), "`{id}` wrote during the checkout");
        // Only the closed sheet differs, so nothing waits for a reload.
        write_sheet(&scene.folder, CLOSED, closed_sheet(AFTER));
        let landed = scene.land_switch(&[CLOSED]);
        let outcome = scene.outcome((asked, left), landed);
        went_through(id, &outcome);
        assert!(scene.has_output(), "`{id}` wrote nothing");
    }
}

#[test]
fn a_bom_file_waits_for_the_reload_and_has_the_parts_of_the_new_branch() {
    let mut scene = Scene::exporting();
    let reloads = scene.switch();
    scene.assert_sheets_are_of_two_branches();

    let (file, waits) = scene.export_bom();
    assert!(scene.is_waiting());
    assert!(!file.exists());
    scene.settle(reloads);
    scene.settle(waits);

    let text = std::fs::read_to_string(&file).expect("the BOM is written");
    assert!(AFTER.iter().all(|part| text.contains(part)), "{text}");
    assert!(!BEFORE.iter().any(|part| text.contains(part)), "{text}");
}

#[test]
fn a_bom_file_with_a_sheet_left_behind_is_not_written_and_messages_names_it() {
    let caught = OwnLines::begin();
    let mut scene = Scene::exporting();
    let reloads = scene.switch();
    scene.leave_the_open_sheet_behind(reloads);

    let (file, task) = scene.export_bom();
    scene.settle(task);

    assert!(!file.exists());
    assert!(scene.app.document_view.error_notice.is_some());
    let sheet = scene.folder.join(OPEN).display().to_string();
    assert!(said(&caught, &["Nothing was written", &sheet]));
}

#[test]
fn a_bom_file_that_waits_ends_when_its_project_closes() {
    let caught = OwnLines::begin();
    let mut scene = Scene::exporting();
    let _reloads = scene.switch();
    let (file, _timer) = scene.export_bom();
    assert!(scene.is_waiting());

    let docs = &mut scene.app.document_state;
    docs.active_project = docs.projects.first().map(|project| project.id);
    let closing = scene.app.close_active_project();
    scene.settle(closing);

    assert!(scene.app.document_state.projects.is_empty(), "closed");
    assert!(scene.app.agent.readings.is_empty(), "the wait ended");
    assert!(!file.exists());
    let project = scene.folder.join(PROJECT).display().to_string();
    assert!(said(&caught, &["Nothing was written", &project]));
}

/// The prompt shows what the netlist leaves out of the branch it was asked
/// for; after a switch "Export anyway" does not write that one.
#[test]
fn export_anyway_after_a_switch_does_not_write_the_branch_left() {
    let mut scene = Scene::exporting();
    std::fs::remove_file(scene.folder.join(CLOSED)).expect("remove the sheet");
    let file = scene.folder.join("nets.net");
    let source = scene.folder.join(OPEN);
    let pick = SavePick::for_test(file.clone());
    let asked = (scene.app).handle_export_netlist_finished(source, Ok(pick));
    scene.settle(asked);
    let prompt = &scene.app.document_view.netlist_incomplete_prompt;
    assert!(prompt.is_some(), "fixture: a page is missing");
    let reloads = scene.switch();
    scene.settle(reloads);

    let anyway = scene.app.handle_netlist_export_anyway();
    scene.settle(anyway);

    let text = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(!text.contains(BEFORE[0]), "{text}");
    let asks_again = scene.app.document_view.netlist_incomplete_prompt.is_some();
    assert!(asks_again || text.contains(AFTER[0]), "{text}");
}
