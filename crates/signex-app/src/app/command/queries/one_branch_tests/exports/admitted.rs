//! An export of a command meets admission again before it starts after a wait
//! and before it writes what it made (#3703): what its caller may do can
//! change in between.

use iced::Task;

use super::super::{BOARD, Scene, brought_by, refused};
use super::{Export, LATER, export, exports, went_through};
use crate::app::Message;
use crate::app::agent::Origin;
use crate::app::command::CommandOutcome;

impl Scene {
    /// [`Scene::export`] for an agent's headless run.
    fn export_for_an_agent(&mut self, export: &Export) -> (CommandOutcome, Task<Message>) {
        let (command, args) = self.export_command(export);
        let origin = Origin::agent(Some(4445));
        (self.app).with_origin(origin, |app| app.run_operands(&command, &args))
    }

    /// From here on no agent may do anything.
    fn take_the_ceiling_away(&mut self) {
        self.app.document_state.admission.forget_membership();
    }

    fn assert_turned_away(&self, id: &str, outcome: CommandOutcome) {
        let text = refused(id, outcome);
        assert!(text.contains("no-ceiling"), "{id}: {text}");
        assert!(!self.has_output(), "`{id}` wrote");
        assert!(self.app.agent.readings.is_empty(), "{id}");
    }
}

#[test]
fn an_export_that_waited_is_turned_away_when_its_caller_may_no_longer_run_it() {
    for export in exports() {
        let mut scene = Scene::exporting();
        let reloads = scene.switch();
        let asked = scene.export_for_an_agent(&export);
        assert!(scene.is_waiting(), "`{}` did not wait", export.id);
        scene.take_the_ceiling_away();

        let outcome = scene.outcome(asked, reloads);

        scene.assert_turned_away(export.id, outcome);
    }
}

#[test]
fn an_export_is_turned_away_before_its_first_file_when_its_caller_may_no_longer_run_it() {
    for export in LATER {
        let mut scene = Scene::exporting();
        let (asked, work) = scene.export_for_an_agent(&export);
        let made = brought_by(work);
        scene.take_the_ceiling_away();

        let left = scene.report(made);
        let outcome = scene.outcome((asked, left), Task::none());

        scene.assert_turned_away(export.id, outcome);
    }
}

/// It takes the one open board and no sheet, so it never waits; its model is
/// made on a worker all the same.
const STEP: Export = export("export_board_step", BOARD, "board.step");

#[test]
fn a_step_file_is_not_written_when_its_caller_may_no_longer_write_it() {
    let mut scene = Scene::exporting();
    let (asked, work) = scene.export_for_an_agent(&STEP);
    let made = brought_by(work);
    scene.take_the_ceiling_away();

    let left = scene.report(made);
    let outcome = scene.outcome((asked, left), Task::none());

    scene.assert_turned_away(STEP.id, outcome);
}

#[test]
fn an_agents_export_goes_through_while_it_may_run_it() {
    for export in LATER.into_iter().chain([STEP]) {
        let id = export.id;
        let mut scene = Scene::exporting();

        let asked = scene.export_for_an_agent(&export);
        let outcome = scene.outcome(asked, Task::none());

        went_through(id, &outcome);
        assert!(scene.has_output(), "`{id}` wrote nothing");
    }
}
