//! The one read of a board's last Run DRC result (#3032). The layout plan,
//! `board_status`, the DRC panel and the status bar's DRC popover all ask
//! [`Signex::drc_run_for`], so they agree on what the run is and whether
//! the board or its project's net classes changed since.

use std::path::Path;

use crate::app::Signex;
use crate::app::state::pcb_drc::DrcDone;

/// The last finished DRC run of one board, with its state against the
/// board as it is now.
pub(crate) struct DrcRun<'a> {
    pub done: &'a DrcDone,
    /// The board's revision or its project's net classes changed since.
    pub stale: bool,
    /// The board's edits since the run (see [`DrcDone::edits_since`]).
    pub edits_since: u64,
}

impl Signex {
    /// The last finished run for the board at `path`; `None` before any
    /// run, or when the last run was of another board.
    pub(crate) fn drc_run_for(&self, path: &Path) -> Option<DrcRun<'_>> {
        let done = self.interaction_state.pcb_drc.done_for(path)?;
        let revision = self.board_revision(path);
        Some(DrcRun {
            done,
            stale: done.is_stale(revision, self.board_net_classes(path)),
            edits_since: done.edits_since(revision),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::{Value, json};
    use signex_engine::pcb::BoardCommand;
    use signex_types::pcb::PcbBoard;
    use uuid::Uuid;

    use crate::app::command::{CommandArgs, CommandOutcome};
    use crate::app::handlers::menu::export::settle;
    use crate::app::handlers::menu::export::tests::app_workspace;
    use crate::app::state::pcb_edit::CheckedStep;
    use crate::app::{Message, Signex};
    use crate::keymap::AppCommandId;
    use crate::menu_bar::MenuMessage;

    fn board() -> PcbBoard {
        serde_json::from_value(json!({
            "uuid": Uuid::from_u128(1),
            "setup": {"grid_size": 1.27},
            "outline": [
                {"x": 0.0, "y": 0.0}, {"x": 50.0, "y": 0.0},
                {"x": 50.0, "y": 40.0}, {"x": 0.0, "y": 40.0}
            ],
            "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
            "nets": [],
            "footprints": []
        }))
        .expect("the fixture board")
    }

    fn query(app: &mut Signex, id: &str, path: &std::path::Path) -> Value {
        let command = AppCommandId::new(id).unwrap();
        let document = format!("document={}", path.display());
        let args = CommandArgs::parse_operands(&command, &[&document]).expect("operands parse");
        match app.run_headless_command_in_test(&command, args).0 {
            CommandOutcome::Answered(answer) => answer,
            other => panic!("not answered: {other:?}"),
        }
    }

    fn panel_stale(app: &Signex, path: &std::path::Path) -> bool {
        let pcb = app.document_state.pcb_board(path).expect("board");
        let panel = app.pcb_drc_panel_for(path, pcb);
        assert!(panel.ran);
        panel.stale
    }

    /// After a run, and after an edit that DRC reads, the plan, the status
    /// answer, the panel and the accessor say the same.
    #[test]
    fn the_readers_agree_after_a_run_and_after_an_invalidating_edit() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
        app.ui_state.first_run_tour_open = false;
        app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
        let path: PathBuf = dir.path().join("board.snxpcb");
        app.open_pcb_tab(path.clone(), "board".into(), board());

        assert!(app.drc_run_for(&path).is_none());
        let task = app.update(Message::Menu(MenuMessage::command("run_drc")));
        settle(&mut app, task);

        let run = app.drc_run_for(&path).expect("the run landed");
        assert!(!run.stale);
        assert_eq!(run.edits_since, 0);
        assert!(!panel_stale(&app, &path));
        let plan = query(&mut app, "layout_plan_status", &path);
        assert_eq!(plan["drc_current"], true, "{plan}");
        let status = query(&mut app, "board_status", &path);
        assert_eq!(status["drc"]["ran"], true, "{status}");
        assert_eq!(status["drc"]["stale"], false, "{status}");
        assert_eq!(status["drc"]["edits_since"], 0, "{status}");

        // An edit DRC reads would be a track; any board edit bumps the
        // revision, which is all the accessor looks at.
        let (revision, mut options) = {
            let engine = app.document_state.board_engine(&path).unwrap();
            (engine.revision(), engine.board().options.clone())
        };
        options.layout_plan.placement.keep.push("R1".into());
        let step = CheckedStep {
            label: "edit",
            expected_revision: revision,
        };
        let command = BoardCommand::SetBoardOptions {
            options: Box::new(options),
        };
        app.execute_board_commands(&path, vec![command], Some(step))
            .expect("the edit applies");

        let run = app.drc_run_for(&path).expect("still the last run");
        assert!(run.stale);
        assert_eq!(run.edits_since, 1);
        assert!(panel_stale(&app, &path));
        let plan = query(&mut app, "layout_plan_status", &path);
        assert_eq!(plan["drc_current"], false, "{plan}");
        let status = query(&mut app, "board_status", &path);
        assert_eq!(status["drc"]["stale"], true, "{status}");
        assert_eq!(status["drc"]["edits_since"], 1, "{status}");
    }
}
