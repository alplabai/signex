//! Close Project's Discard All and the work it drops: an edit an agent made
//! behind the prompt, also to a sheet the prompt already lists, is asked
//! about before anything goes (#4561), and a close that is refused discards
//! nothing (#4516). Real files and the real recovery
//! store; the edits run as an agent's `apply_edits`.

use std::path::PathBuf;

use signex_types::schematic::SchematicSheet;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::path_ops::PathOpKind;
use crate::app::state::CaseFold;
use crate::app::{Message, ProjectCloseChoice, ProjectMsg, Signex};
use crate::autosave::{AutosaveMsg, sidecar};
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::task_driver::TaskDriver;

const SHEET: &str = "a.snxsch";

/// A project with one sheet, open, autosave on.
struct Fixture {
    app: Signex,
    driver: TaskDriver,
    root: tempfile::TempDir,
}

fn opened() -> Fixture {
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("p");
    std::fs::create_dir(&dir).expect("the project folder");
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        grid_mm: 1.0,
        ..Default::default()
    };
    signex_engine::Engine::new_with_path(sheet, Some(dir.join(SHEET)))
        .expect("engine")
        .save()
        .expect("write the sheet");
    let mut app = app_workspace(&dir.to_string_lossy(), &[SHEET]);
    app.document_state.active_project = Some(app.document_state.projects[0].id);
    (app.document_state.autosave).set_dir(Some(root.path().join("recovery")));
    app.ui_state.autosave_enabled = true;
    app.ui_state.snap_enabled = false;
    let mut fx = Fixture {
        app,
        driver: TaskDriver::new(),
        root,
    };
    let open = (fx.app.open_document_path(fx.sheet())).expect("the sheet opens");
    fx.driver.settle(&mut fx.app, open).expect("settled");
    crate::test_adapter::saves_to_disk(&mut fx.app);
    assert!(!fx.is_unsaved(), "nothing is unsaved yet");
    fx
}

impl Fixture {
    fn sheet(&self) -> PathBuf {
        self.root.path().join("p").join(SHEET)
    }

    fn send(&mut self, message: Message) {
        (self.driver.send(&mut self.app, message)).expect("the message settled");
    }

    /// An agent's junction on the sheet, then an autosave tick.
    fn agent_edits(&mut self, at: i32) {
        let sheet = self.sheet();
        let revision = self.app.document_state.engines[&sheet].revision();
        let edits = serde_json::json!([{"id": "place_junction", "args": {"at": [at, at]}}]);
        let operands = [
            format!("document={}", sheet.display()),
            format!("expect_revision={revision}"),
            format!("edits={edits}"),
        ];
        let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
        let command = AppCommandId::new("apply_edits").expect("a valid id");
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        let (outcome, task) = self.app.run_operands_settled(&command, &args);
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
        self.driver.settle(&mut self.app, task).expect("settled");
        self.send(Message::Autosave(AutosaveMsg::Ticked));
        assert!(self.is_unsaved() && self.copy().is_some());
    }

    /// The junctions the open sheet holds; `None` when it is not open.
    fn junctions(&self) -> Option<usize> {
        let engine = self.app.document_state.engines.get(&self.sheet())?;
        Some(engine.document().junctions.len())
    }

    fn is_unsaved(&self) -> bool {
        self.app.document_state.is_document_dirty(&self.sheet())
    }

    /// The sheet's recovery copy.
    fn copy(&self) -> Option<Vec<u8>> {
        let recovery = self.root.path().join("recovery");
        std::fs::read(sidecar::sidecar_path(&recovery, &self.sheet())).ok()
    }

    /// File ▸ Close Project, up to its prompt.
    fn close(&mut self) {
        self.send(Message::Menu(MenuMessage::CloseProject));
        self.assert_asks();
    }

    fn assert_asks(&self) {
        let prompt = self.app.ui_state.project_close_confirm.as_ref();
        let prompt = prompt.expect("the Close Project prompt is up");
        assert_eq!(prompt.dirty_paths, [self.sheet()]);
    }

    fn discard_all(&mut self) {
        self.send(Message::Project(ProjectMsg::CloseConfirm(
            ProjectCloseChoice::DiscardAll,
        )));
    }

    /// The project closed without its edits, and no copy is left.
    fn assert_closed(&self) {
        assert!(self.app.document_state.projects.is_empty(), "it closed");
        assert!(!self.is_unsaved());
        assert_eq!(self.copy(), None, "the copy went with the edits");
    }
}

#[test]
fn an_edit_behind_the_close_project_prompt_is_asked_about_before_it_is_discarded() {
    let mut fx = opened();
    fx.agent_edits(20);
    fx.close();
    fx.agent_edits(30);
    let copy = fx.copy();

    fx.discard_all();

    assert_eq!(fx.junctions(), Some(2), "both edits are there");
    assert!(fx.is_unsaved());
    assert_eq!(fx.copy(), copy, "and so is their recovery copy");
    fx.assert_asks();

    fx.discard_all();
    fx.assert_closed();
}

/// A delete in the project that started behind the prompt refuses the close,
/// and it does so before Discard All dropped anything (#4516).
#[test]
fn a_close_refused_for_a_running_delete_discards_nothing() {
    let mut fx = opened();
    fx.agent_edits(20);
    fx.close();
    let deleted = fx.sheet().with_file_name("b.snxsch");
    let delete = fx.app.document_state.pending_path_ops.begin(
        PathOpKind::Delete,
        vec![deleted],
        CaseFold::PRESERVE,
    );
    let copy = fx.copy();

    fx.discard_all();

    assert_eq!(fx.app.document_state.projects.len(), 1, "still open");
    assert_eq!(fx.junctions(), Some(1), "the edit is there");
    assert!(fx.is_unsaved());
    assert_eq!(fx.copy(), copy, "and so is its recovery copy");
    assert!(fx.app.document_view.error_notice.is_some(), "it says why");

    assert!(fx.app.document_state.pending_path_ops.finish(delete));
    fx.close();
    fx.discard_all();
    fx.assert_closed();
}

#[test]
fn nothing_edited_behind_the_close_project_prompt_discards_at_the_first_click() {
    let mut fx = opened();
    fx.agent_edits(20);
    fx.close();

    fx.discard_all();

    fx.assert_closed();
}
