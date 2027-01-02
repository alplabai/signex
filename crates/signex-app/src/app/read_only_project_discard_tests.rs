//! Discard '<project>' in the Exit and Close Project prompts, then an answer
//! that keeps the project open: its settings must still count as unsaved, or
//! be the file's again. The project is read from a file of a newer minor and
//! edited through the messages the Project tab and the prompts send.

use std::path::{Path, PathBuf};

use signex_types::schematic::SchematicSheet;

use crate::app::commit_waits::commit_wait;
use crate::app::contracts::CommitWaitMsg;
use crate::app::{
    Message, ProjectCloseChoice, ProjectId, ProjectMsg, ProjectTabMsg, Signex, WindowMsg,
};
use crate::io_ports::SavePick;
use crate::menu_bar::MenuMessage;
use crate::task_driver::TaskDriver;

/// The value typed into the Project tab's Description.
const CHANGED: &str = "changed";

/// The paper size the sheet is changed to; its file starts without it.
const EDITED_PAPER: &str = "A3";

struct Fixture {
    app: Signex,
    driver: TaskDriver,
    dir: tempfile::TempDir,
}

/// The project file `<root>/<name>/<name>.snxprj` of a newer minor, listing
/// one empty sheet beside it.
fn write_newer_project(root: &Path, name: &str) -> PathBuf {
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).expect("the folder");
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        ..Default::default()
    };
    signex_engine::Engine::new_with_path(sheet, Some(dir.join("a.snxsch")))
        .expect("engine")
        .save()
        .expect("write the sheet");
    let project = serde_json::json!({
        "format": "snxprj/1.99",
        "name": name,
        "dir": "",
        "schematic_root": "a.snxsch",
        "sheets": [{"name": "a", "filename": "a.snxsch"}],
    });
    let path = dir.join(format!("{name}.snxprj"));
    std::fs::write(&path, project.to_string()).expect("write the project");
    path
}

/// An app with the projects `names` open, read from their files.
fn opened(names: &[&str]) -> Fixture {
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, _boot) = Signex::new();
    let mut fx = Fixture {
        app,
        driver: TaskDriver::new(),
        dir,
    };
    for name in names {
        let path = write_newer_project(fx.dir.path(), name);
        fx.open(&path);
        let project = fx.project(name);
        assert!(project.1.is_none(), "the file has no description");
        assert!(!fx.is_unsaved(name), "nothing is unsaved yet");
    }
    fx
}

impl Fixture {
    fn send(&mut self, message: Message) {
        self.driver
            .send(&mut self.app, message)
            .expect("the message settled");
    }

    fn open(&mut self, path: &Path) {
        let task = (self.app.open_document_path(path.to_path_buf())).expect("the file opens");
        self.driver
            .settle(&mut self.app, task)
            .expect("the open settled");
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name).join(format!("{name}.snxprj"))
    }

    fn sheet(&self, name: &str) -> PathBuf {
        self.dir.path().join(name).join("a.snxsch")
    }

    /// The open project `name`: its id and its description in memory.
    fn project(&self, name: &str) -> (ProjectId, Option<String>) {
        let path = self.path(name);
        let project = (self.app.document_state.projects.iter()).find(|p| p.path == path);
        let project = project.expect("the project is open");
        assert!(project.data.is_from_newer_minor(), "it is read-only");
        (project.id, project.data.description.clone())
    }

    fn is_unsaved(&self, name: &str) -> bool {
        let path = self.path(name);
        self.app.document_state.is_document_dirty(&path)
    }

    /// Type `text` into the Description of project `name`.
    fn describe(&mut self, name: &str, text: &str) {
        let (project_id, _) = self.project(name);
        self.send(Message::Project(ProjectMsg::Tab(
            ProjectTabMsg::DescriptionEdited {
                project_id,
                text: text.to_string(),
            },
        )));
        assert!(self.is_unsaved(name), "the change is unsaved");
    }

    /// Open the sheet of project `name` and leave an unsaved change in it.
    fn edit_sheet(&mut self, name: &str) {
        let sheet = self.sheet(name);
        self.open(&sheet);
        let docs = &mut self.app.document_state;
        let engine = docs.engines.get_mut(&sheet).expect("the sheet is open");
        engine
            .execute(signex_engine::Command::SetPaperSize {
                paper_size: EDITED_PAPER.into(),
            })
            .expect("the edit runs");
        docs.mark_document_dirty(&sheet);
    }

    /// Whether the sheet's file holds the change of [`Self::edit_sheet`].
    fn sheet_file_is_edited(&self, name: &str) -> bool {
        let text = std::fs::read_to_string(self.sheet(name)).expect("the sheet");
        text.contains(EDITED_PAPER)
    }

    fn exit(&mut self) {
        self.send(Message::Window(WindowMsg::QuitRequested));
    }

    fn answer_exit(&mut self, choice: ProjectCloseChoice) {
        self.send(Message::Project(ProjectMsg::AppQuitConfirm(choice)));
    }

    /// File ▸ Close Project.
    fn close_project(&mut self) {
        self.send(Message::Menu(MenuMessage::CloseProject));
    }

    fn answer_close(&mut self, choice: ProjectCloseChoice) {
        self.send(Message::Project(ProjectMsg::CloseConfirm(choice)));
    }

    fn exit_lists(&self, path: &Path) -> bool {
        let prompt = self.app.ui_state.app_quit_confirm.as_ref();
        let prompt = prompt.expect("the Exit prompt is up");
        prompt.dirty_paths.iter().any(|listed| listed == path)
    }

    fn close_lists(&self, path: &Path) -> bool {
        let prompt = self.app.ui_state.project_close_confirm.as_ref();
        let prompt = prompt.expect("the Close Project prompt is up");
        prompt.dirty_paths.iter().any(|listed| listed == path)
    }

    /// The open project never claims a save that did not happen: it holds
    /// its file's settings, or it is unsaved.
    fn assert_no_false_save(&self, name: &str) {
        let (_, description) = self.project(name);
        assert!(
            description.is_none() || self.is_unsaved(name),
            "{name} holds {description:?}, which its file does not, and reads as saved"
        );
    }

    /// Exit, discard the settings of `P`, and reach the prompt for the sheet.
    fn exit_and_discard(&mut self) {
        self.exit();
        assert!(self.exit_lists(&self.path("P")) && self.exit_lists(&self.sheet("P")));
        self.answer_exit(ProjectCloseChoice::DiscardReadOnly);
        assert!(self.exit_lists(&self.sheet("P")), "the sheet is asked next");
        assert!(!self.exit_lists(&self.path("P")), "P was answered");
    }

    /// Close Project, discard its settings, and reach the prompt for the sheet.
    fn close_and_discard(&mut self) {
        self.close_project();
        assert!(self.close_lists(&self.path("P")) && self.close_lists(&self.sheet("P")));
        self.answer_close(ProjectCloseChoice::DiscardReadOnly);
        assert!(
            self.close_lists(&self.sheet("P")),
            "the sheet is asked next"
        );
        assert!(!self.close_lists(&self.path("P")), "P was answered");
    }

    /// The project is closed; opened again it has its file's settings.
    fn assert_closed_and_reopens_as_its_file(&mut self) {
        assert!(self.app.document_state.projects.is_empty(), "it closed");
        let path = self.path("P");
        assert!(
            !self.app.document_state.is_document_dirty(&path),
            "no unsaved mark outlives the project"
        );
        self.open(&path);
        assert_eq!(self.project("P").1, None, "the discarded value came back");
        assert!(!self.is_unsaved("P"));
    }
}

fn edited_project_and_sheet() -> Fixture {
    let mut fx = opened(&["P"]);
    fx.describe("P", CHANGED);
    fx.edit_sheet("P");
    fx
}

#[test]
fn an_exit_cancelled_after_the_discard_claims_no_save_and_the_next_exit_asks_again() {
    let mut fx = edited_project_and_sheet();
    fx.exit_and_discard();

    fx.answer_exit(ProjectCloseChoice::Cancel);

    fx.assert_no_false_save("P");
    fx.exit();
    assert!(fx.exit_lists(&fx.path("P")), "the next Exit asks about P");
    assert!(!fx.driver.has_exited());
}

/// File ▸ Save All after the Cancel writes the sheet and not the read-only
/// project, which stays unsaved, is asked about again, and has its file's
/// settings once it is closed and opened again.
#[test]
fn a_save_all_after_the_cancelled_exit_writes_the_sheet_and_leaves_the_project_unsaved() {
    let mut fx = edited_project_and_sheet();
    crate::test_adapter::saves_to_disk(&mut fx.app);
    let project_file = std::fs::read(fx.path("P")).expect("the file");
    assert!(!fx.sheet_file_is_edited("P"));
    fx.exit_and_discard();
    fx.answer_exit(ProjectCloseChoice::Cancel);

    fx.send(Message::Menu(MenuMessage::SaveAll));

    let sheet = fx.sheet("P");
    assert!(fx.sheet_file_is_edited("P"), "the sheet is written");
    assert!(!fx.app.document_state.is_document_dirty(&sheet));
    let after = std::fs::read(fx.path("P")).expect("the file");
    assert_eq!(after, project_file, "the project file is not");
    assert!(fx.is_unsaved("P"), "no save of the settings is claimed");

    fx.exit();
    assert!(fx.exit_lists(&fx.path("P")), "the next Exit asks about P");
    assert!(!fx.exit_lists(&sheet), "the sheet is saved");
    fx.answer_exit(ProjectCloseChoice::Cancel);

    fx.close_project();
    assert!(fx.close_lists(&fx.path("P")));
    fx.answer_close(ProjectCloseChoice::DiscardReadOnly);
    fx.assert_closed_and_reopens_as_its_file();
}

/// The prompt's own window closed: a Cancel.
#[test]
fn an_exit_prompt_window_closed_after_the_discard_claims_no_save() {
    let mut fx = edited_project_and_sheet();
    fx.exit_and_discard();

    let declined = fx.app.app_quit_prompt_vanished();
    fx.driver.settle(&mut fx.app, declined).expect("settled");

    fx.assert_no_false_save("P");
    fx.exit();
    assert!(fx.exit_lists(&fx.path("P")), "the next Exit asks about P");
}

#[test]
fn an_exit_cancelled_after_the_discard_of_two_projects_keeps_both_unsaved() {
    let mut fx = opened(&["P", "Q"]);
    fx.describe("P", CHANGED);
    fx.describe("Q", CHANGED);
    fx.edit_sheet("P");
    fx.exit_and_discard();
    assert!(
        !fx.exit_lists(&fx.path("Q")),
        "the discard named both projects"
    );

    fx.answer_exit(ProjectCloseChoice::Cancel);

    fx.assert_no_false_save("P");
    fx.assert_no_false_save("Q");
}

/// The Exit waits for an export after the discard, and the window stays
/// usable meanwhile.
#[test]
fn an_exit_waiting_for_an_export_after_the_discard_claims_no_save() {
    let mut fx = opened(&["P"]);
    fx.describe("P", CHANGED);
    fx.app.ui_state.main_window_opened = true;
    fx.app.ui_state.main_window_id = Some(iced::window::Id::unique());
    let picked = SavePick::for_test(fx.dir.path().join("report.txt"));
    let export = fx.app.admit_picked_file(&picked);
    fx.exit();
    assert!(fx.exit_lists(&fx.path("P")));

    let discard = ProjectCloseChoice::DiscardReadOnly;
    // The wait looks again by message; the test sends it itself below.
    let _looks_later = fx
        .app
        .update(Message::Project(ProjectMsg::AppQuitConfirm(discard)));
    assert!(fx.app.ui_state.running_exports.is_quit_waiting());
    fx.assert_no_false_save("P");

    // A sheet edited in the wait is asked about, the project is not again.
    fx.edit_sheet("P");
    drop(export);
    fx.send(commit_wait(CommitWaitMsg::QuitLooksAtExports));
    assert!(fx.exit_lists(&fx.sheet("P")));
    assert!(!fx.exit_lists(&fx.path("P")), "P was answered");
    fx.answer_exit(ProjectCloseChoice::Cancel);
    fx.assert_no_false_save("P");
}

/// An agent's edit is not held back by the prompt: a setting changed after
/// its discard was agreed is asked about, never dropped unseen.
#[test]
fn a_setting_changed_behind_the_second_exit_prompt_is_asked_about() {
    let mut fx = edited_project_and_sheet();
    fx.exit_and_discard();
    fx.describe("P", "changed again");

    fx.answer_exit(ProjectCloseChoice::DiscardAll);

    assert!(!fx.driver.has_exited(), "the new change was not shown yet");
    assert!(fx.exit_lists(&fx.path("P")), "the prompt lists it now");
}

/// A setting of `P` changed by an agent behind the Close Project prompt that
/// already lists it is not dropped by Discard 'P' unseen (#4561). A read-only
/// project has no recovery copy, so memory is the only place it is in.
#[test]
fn a_setting_changed_behind_the_close_prompt_is_asked_about_before_its_discard() {
    let mut fx = opened(&["P"]);
    fx.describe("P", CHANGED);
    fx.close_project();
    fx.describe("P", "changed again");

    fx.answer_close(ProjectCloseChoice::DiscardReadOnly);

    assert!(fx.close_lists(&fx.path("P")), "the prompt is back");
    assert_eq!(fx.project("P").1.as_deref(), Some("changed again"));
    assert!(fx.is_unsaved("P"));

    fx.answer_close(ProjectCloseChoice::DiscardReadOnly);
    fx.assert_closed_and_reopens_as_its_file();
}

/// Only what Discard 'P' drops is compared: a sheet edited behind the prompt
/// is asked about next anyway.
#[test]
fn a_sheet_edited_behind_the_close_prompt_does_not_repeat_the_discard_of_the_settings() {
    let mut fx = edited_project_and_sheet();
    fx.close_project();
    fx.edit_sheet("P");

    fx.answer_close(ProjectCloseChoice::DiscardReadOnly);

    assert!(fx.close_lists(&fx.sheet("P")), "the sheet is asked next");
    assert!(!fx.close_lists(&fx.path("P")), "P was answered");
}

/// The same behind the Exit prompt.
#[test]
fn a_setting_changed_behind_the_exit_prompt_is_asked_about_before_its_discard() {
    let mut fx = opened(&["P"]);
    fx.describe("P", CHANGED);
    fx.exit();
    fx.describe("P", "changed again");

    fx.answer_exit(ProjectCloseChoice::DiscardReadOnly);

    assert!(!fx.driver.has_exited(), "the new change was not shown yet");
    assert!(fx.exit_lists(&fx.path("P")), "the prompt is back");
    assert_eq!(fx.project("P").1.as_deref(), Some("changed again"));
    assert!(fx.is_unsaved("P"));

    fx.answer_exit(ProjectCloseChoice::DiscardReadOnly);
    assert!(fx.driver.has_exited());
}

/// Both answers given: Signex exits without asking about the project twice,
/// and both files are as they were.
#[test]
fn the_discard_then_discard_all_of_the_rest_exits_and_writes_nothing() {
    let mut fx = edited_project_and_sheet();
    crate::test_adapter::saves_to_disk(&mut fx.app);
    let on_disk = std::fs::read(fx.path("P")).expect("the file");
    fx.exit_and_discard();

    fx.answer_exit(ProjectCloseChoice::DiscardAll);

    assert!(fx.driver.has_exited());
    assert_eq!(std::fs::read(fx.path("P")).expect("the file"), on_disk);
    assert!(!fx.sheet_file_is_edited("P"), "the sheet is not written");
}

#[test]
fn a_close_cancelled_after_the_discard_claims_no_save_and_the_next_close_asks_again() {
    let mut fx = edited_project_and_sheet();
    fx.close_and_discard();

    fx.answer_close(ProjectCloseChoice::Cancel);

    fx.assert_no_false_save("P");
    fx.close_project();
    assert!(fx.close_lists(&fx.path("P")), "the next close asks about P");
    fx.answer_close(ProjectCloseChoice::Cancel);
    fx.exit();
    assert!(fx.exit_lists(&fx.path("P")), "and so does Exit");
}

/// Another setting changed after the Cancel, then the settings discarded and
/// the project closed: neither value is in the reopened project.
#[test]
fn a_later_change_and_discard_never_bring_the_first_value_back() {
    let mut fx = edited_project_and_sheet();
    fx.close_and_discard();
    fx.answer_close(ProjectCloseChoice::Cancel);
    let (project_id, _) = fx.project("P");
    fx.send(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::ParameterEdited {
            project_id,
            name: "Rev".into(),
            value: "2".into(),
        },
    )));

    fx.close_and_discard();
    fx.answer_close(ProjectCloseChoice::DiscardAll);

    fx.assert_closed_and_reopens_as_its_file();
}

/// Save All of the rest closes the project without asking about its settings
/// a second time.
#[test]
fn the_discard_then_save_all_of_the_rest_closes_the_project() {
    let mut fx = edited_project_and_sheet();
    crate::test_adapter::saves_to_disk(&mut fx.app);
    fx.close_and_discard();

    fx.answer_close(ProjectCloseChoice::SaveAll);

    assert!(fx.sheet_file_is_edited("P"), "the sheet is written");
    fx.assert_closed_and_reopens_as_its_file();
}

/// Nothing else unsaved: the discard closes the project at once.
#[test]
fn the_discard_alone_closes_the_project() {
    let mut fx = opened(&["P"]);
    fx.describe("P", CHANGED);
    fx.close_project();
    assert!(fx.close_lists(&fx.path("P")));

    fx.answer_close(ProjectCloseChoice::DiscardReadOnly);

    fx.assert_closed_and_reopens_as_its_file();
}
