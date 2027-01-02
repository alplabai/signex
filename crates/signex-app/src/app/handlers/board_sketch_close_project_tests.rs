//! Close Project and a board sketch drawn after the close began (#4563):
//! while the sheet references are read, behind the prompt's Save All, and
//! while that Save All writes. The close applies it to its board first, which
//! then stays open with the unsaved edit; a sketch the board refuses holds
//! the close.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable as _;
use signex_types::format::SnxPcb;

use super::refusal_tests::{add_project, open_outline};
use super::tests::{draw_closed_outline, sketching_with};
use crate::app::contracts::{SaveAllNext, SaveAllSettle};
use crate::app::state::ProjectId;
use crate::app::{FileMsg, Message, ProjectCloseChoice, ProjectMsg, Signex};
use crate::task_driver::TaskDriver;

/// A project with an unedited board in sketch mode, whose sketch has no
/// changes yet.
struct Closing {
    app: Signex,
    driver: TaskDriver,
    board: PathBuf,
    project: ProjectId,
    file: PathBuf,
    _tmp: tempfile::TempDir,
}

/// `outlined`: the board already has an outline.
fn opened(outlined: bool) -> Closing {
    let (mut app, tmp) = sketching_with(|board| {
        if !outlined {
            board.outline.clear();
        }
    });
    let board = app.active_tab_path().expect("the board tab");
    let project = add_project(&mut app, tmp.path());
    let docs = &mut app.document_state;
    let added = docs.projects.last_mut().expect("just added");
    added.data.pcb_file = Some("rover.snxpcb".to_string());
    let file = added.path.clone();
    let tab = docs.tabs.iter_mut().find(|tab| tab.path == board);
    tab.expect("the board tab").project_id = Some(project);
    crate::test_adapter::saves_to_disk(&mut app);
    assert!(app.board_sketch_owed().is_none(), "nothing is drawn yet");
    assert!(!app.document_state.is_document_dirty(&board));
    Closing {
        app,
        driver: TaskDriver::new(),
        board,
        project,
        file,
        _tmp: tmp,
    }
}

impl Closing {
    fn send(&mut self, message: Message) {
        (self.driver.send(&mut self.app, message)).expect("the message settled");
    }

    fn answer(&mut self, choice: ProjectCloseChoice) {
        self.send(Message::Project(ProjectMsg::CloseConfirm(choice)));
    }

    /// Close Project, with `meanwhile` done before the references are read.
    fn close(&mut self, meanwhile: impl FnOnce(&mut Signex)) {
        let reads = self.app.close_project_by_id(self.project, true);
        meanwhile(&mut self.app);
        self.app.document_view.error_notice = None;
        (self.driver.settle(&mut self.app, reads)).expect("the close settled");
    }

    /// Close Project up to its prompt, which asks about the project's own
    /// unsaved settings.
    fn close_to_the_prompt(&mut self) {
        self.app.document_state.mark_document_dirty(&self.file);
        self.close(|_| {});
        self.assert_asks(&[]);
    }

    /// The Save All of the prompt wrote everything and goes on to the close.
    fn saves_landed(&mut self) {
        let refs = self.app.resolve_sheet_refs_blocking().expect("read");
        let settle = SaveAllSettle {
            next: SaveAllNext::CloseProject {
                project_id: self.project,
                sheet_refs: refs,
                kept_paths: Vec::new(),
            },
            items: 1,
            paths: Vec::new(),
            failed: Vec::new(),
            rows: Vec::new(),
            batch: 0,
            case_variants: Vec::new(),
            stopped: Vec::new(),
        };
        self.send(Message::File(FileMsg::SaveAllSettled(Box::new(settle))));
    }

    fn is_open(&self) -> bool {
        (self.app.document_state)
            .project_by_id(self.project)
            .is_some()
    }

    /// The prompt is up, asks about the project file and names `kept` as
    /// what stays open.
    fn assert_asks(&self, kept: &[&Path]) {
        let prompt = self.app.ui_state.project_close_confirm.as_ref();
        let prompt = prompt.expect("the Close Project prompt is up");
        assert_eq!(prompt.dirty_paths, [self.file.as_path()]);
        assert_eq!(prompt.kept_paths, kept);
        assert!(self.is_open());
    }

    /// The board took the sketch and is open with it as an unsaved edit.
    fn assert_applied(&self) {
        let docs = &self.app.document_state;
        let board = docs.pcb_board(&self.board).expect("the board is open");
        assert_eq!(board.outline.len(), 4, "the board has the rectangle");
        assert!(self.app.has_tab_for(&self.board));
        assert!(docs.is_document_dirty(&self.board), "an unsaved edit");
        assert!(self.app.board_sketch_owed().is_none());
    }

    /// The project stays open, the sketch is as drawn, and the card says why.
    fn assert_held(&self) {
        assert!(self.is_open(), "the project stays");
        assert_eq!(self.app.board_sketch_owed().as_ref(), Some(&self.board));
        let card = self.app.document_view.error_notice.as_ref();
        let why = card.expect("the card").detail.render_en_us();
        assert!(why.contains("could not be applied"), "{why}");
    }
}

#[test]
fn a_sketch_drawn_while_the_references_are_read_is_in_the_prompt() {
    let mut closing = opened(false);
    closing
        .app
        .document_state
        .mark_document_dirty(&closing.file);
    closing.close(draw_closed_outline);
    closing.assert_asks(&[&closing.board]);
    closing.assert_applied();
}

/// With nothing else unsaved there is no prompt: a board stays open with its
/// edit when its project closes.
#[test]
fn a_sketch_drawn_while_the_references_are_read_outlives_the_project() {
    let mut closing = opened(false);
    closing.close(draw_closed_outline);
    assert!(!closing.is_open(), "the project closed");
    closing.assert_applied();
}

#[test]
fn a_refused_sketch_drawn_while_the_references_are_read_holds_the_close() {
    let mut closing = opened(true);
    closing.close(|app| {
        open_outline(app);
    });
    closing.assert_held();
    assert!(closing.app.ui_state.project_close_confirm.is_none());
}

/// Save All applies the sketch and asks again, as the board now stays open;
/// saving the board then writes it.
#[test]
fn a_sketch_drawn_behind_the_prompt_is_applied_by_its_save_all() {
    let mut closing = opened(false);
    closing.close_to_the_prompt();
    draw_closed_outline(&mut closing.app);

    closing.answer(ProjectCloseChoice::SaveAll);
    closing.assert_asks(&[&closing.board]);
    closing.assert_applied();

    closing.answer(ProjectCloseChoice::DiscardAll);
    assert!(!closing.is_open(), "the project closed");
    closing.assert_applied();
    crate::test_adapter::saves_to_disk(&mut closing.app);
    closing.send(Message::File(FileMsg::Save));
    let text = std::fs::read_to_string(&closing.board).expect("read");
    let saved = SnxPcb::parse(&text).expect("parse").board;
    assert_eq!(saved.outline.len(), 4, "the file has the rectangle");
    assert!(saved.sketch.is_some(), "and the sketch");
}

#[test]
fn a_refused_sketch_drawn_behind_the_prompt_leaves_the_prompt_up() {
    let mut closing = opened(true);
    closing.close_to_the_prompt();
    open_outline(&mut closing.app);
    closing.app.document_view.error_notice = None;

    closing.answer(ProjectCloseChoice::SaveAll);
    closing.assert_asks(&[]);
    closing.assert_held();
}

#[test]
fn a_sketch_drawn_while_save_all_writes_outlives_the_project() {
    let mut closing = opened(false);
    draw_closed_outline(&mut closing.app);
    closing.saves_landed();
    assert!(!closing.is_open(), "the project closed");
    closing.assert_applied();
}

#[test]
fn a_refused_sketch_drawn_while_save_all_writes_holds_the_close() {
    let mut closing = opened(true);
    open_outline(&mut closing.app);
    closing.app.document_view.error_notice = None;
    closing.saves_landed();
    closing.assert_held();
}
