//! A BOM Studio file is of the branch the project is on when it is written,
//! though it was made before its place was named (#4445).

use std::path::PathBuf;

use super::msg::{ExportEvent, ExportKind};
use super::settled::MadeFrom;
use crate::app::bom_tab::msg::BomStudioMsg;
use crate::app::bom_tab::tests_data::tab;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};
use crate::app::path_ops::{settle, settle_task};
use crate::app::project_git::{ProjectGitMsg, SwitchDone};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::io_ports::SavePick;

const SHEET: &str = "main.snxsch";

struct Studio {
    app: Signex,
    id: ProjectId,
    dir: tempfile::TempDir,
}

impl Studio {
    /// The BOM Studio tab of a project whose open sheet has R1.
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let mut app = app_workspace(&dir.path().to_string_lossy(), &[SHEET]);
        let sheet = sheet_with_net("R1", "NET_A", &[]);
        open_with(&mut app.document_state, &dir.path().join(SHEET), sheet);
        let id = app.document_state.projects[0].id;
        let opened = app.open_bom_studio_tab(id);
        settle_task(&mut app, opened);
        let built = app.request_bom_studio_build(id);
        settle_task(&mut app, built);
        Self { app, id, dir }
    }

    fn csv(&self) -> PathBuf {
        self.dir.path().join("bom.csv")
    }

    /// CSV… made now, and the answer of its save dialog, not sent yet.
    fn pick_csv(&self) -> Message {
        let file = (self.app).prepare_export(self.id, ExportKind::Csv);
        let made_from = MadeFrom::of(&self.app, self.id, ExportKind::Csv);
        assert!(made_from.is_some(), "the model was built from the project");
        Message::from(BomStudioMsg::Export(ExportEvent::FilePicked {
            file: file.expect("a CSV"),
            made_from,
            path: Some(SavePick::for_test(self.csv())),
        }))
    }

    /// Switch to a branch whose sheet has R2 in place of R1, the reload of
    /// the open sheet included.
    fn switch(&mut self) {
        let root = self.dir.path().to_path_buf();
        self.app.document_state.begin_branch_switch(root.clone());
        self.app.begin_checkout("other".to_string());
        let done = SwitchDone {
            root: root.clone(),
            branch: "other".to_string(),
            changed: Vec::new(),
            reopen: Vec::new(),
            projects: Vec::new(),
        };
        let switched = ProjectGitMsg::BranchSwitched {
            project_id: self.id,
            result: Ok(done),
        };
        let landed = self.app.update(switched.into());
        settle_task(&mut self.app, landed);
        let other = sheet_with_net("R2", "NET_B", &[]);
        open_with(&mut self.app.document_state, &root.join(SHEET), other);
    }
}

#[test]
fn a_switch_while_the_save_dialog_is_open_makes_the_file_again() {
    let mut studio = Studio::new();
    let picked = studio.pick_csv();
    studio.switch();

    settle(&mut studio.app, picked);

    let text = std::fs::read_to_string(studio.csv()).expect("the CSV");
    assert!(text.contains("R2"), "{text}");
    assert!(!text.contains("R1"), "{text}");
    assert!(tab(&studio.app, studio.id).owed_files.is_empty());
}

#[test]
fn with_no_switch_the_file_made_is_written_without_a_new_build() {
    let mut studio = Studio::new();
    let builds = tab(&studio.app, studio.id).build.generation;
    let picked = studio.pick_csv();

    settle(&mut studio.app, picked);

    let text = std::fs::read_to_string(studio.csv()).expect("the CSV");
    assert!(text.contains("R1"), "{text}");
    assert_eq!(tab(&studio.app, studio.id).build.generation, builds);
}

#[test]
fn a_sheet_left_behind_writes_no_file_and_says_so() {
    let mut studio = Studio::new();
    let picked = studio.pick_csv();
    studio.switch();
    let sheet = studio.dir.path().join(SHEET);
    let saves = &mut studio.app.document_state.document_saves;
    saves.note_behind_switch(sheet);

    settle(&mut studio.app, picked);

    assert!(!studio.csv().exists());
    assert!(studio.app.document_view.error_notice.is_some());
}

/// The switch opened the project again without its BOM Studio tab.
#[test]
fn a_file_whose_tab_is_gone_is_not_written() {
    let mut studio = Studio::new();
    let picked = studio.pick_csv();
    studio.switch();
    let tabs = &mut studio.app.document_view.bom_studio_tabs;
    tabs.remove(&studio.id);

    settle(&mut studio.app, picked);

    assert!(!studio.csv().exists());
    assert!(studio.app.document_view.error_notice.is_some());
}
