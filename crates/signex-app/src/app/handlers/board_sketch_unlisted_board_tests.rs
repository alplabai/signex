//! Close Project and the sketch of a board the project file does not name
//! (#4569): a board in a tab of the project closes with it, so its sketch is
//! applied first, as the sketch of the project's own board is.

use std::path::{Path, PathBuf};

use super::refusal_tests::{add_project, open_outline};
use super::tests::{sketch_edit, sketching};
use crate::app::Signex;
use crate::app::state::ProjectId;
use crate::library::editor::footprint::SketchTool;
use crate::library::messages::FootprintEditorMsg;
use crate::task_driver::TaskDriver;

/// What ties the board to the project in its folder.
#[derive(Debug, Clone, Copy, PartialEq)]
enum HeldBy {
    /// The project file names it.
    Name,
    /// Only its tab, which is one of the project's.
    Tab,
    /// Nothing but the folder: it stays open when the project closes.
    Folder,
}

struct Closing {
    app: Signex,
    board: PathBuf,
    project: ProjectId,
    _tmp: tempfile::TempDir,
}

/// An unedited board in sketch mode and the project in its folder.
fn opened(held_by: HeldBy) -> Closing {
    let (mut app, tmp) = sketching();
    let board = app.active_tab_path().expect("the board tab");
    let project = add_project(&mut app, tmp.path());
    let docs = &mut app.document_state;
    let added = docs.projects.last_mut().expect("just added");
    added.data.pcb_file = (held_by == HeldBy::Name).then(|| "rover.snxpcb".to_string());
    let tab = docs.tabs.iter_mut().find(|tab| tab.path == board);
    let tab = tab.expect("the board tab");
    tab.project_id = (held_by != HeldBy::Folder).then_some(project);
    crate::test_adapter::saves_to_disk(&mut app);
    let owner = app.document_state.document_project(&board);
    assert_eq!(owner.is_some(), held_by == HeldBy::Name, "{held_by:?}");
    assert!(app.board_sketch_owed().is_none(), "nothing is drawn yet");
    assert!(!app.document_state.is_document_dirty(&board));
    Closing {
        app,
        board,
        project,
        _tmp: tmp,
    }
}

impl Closing {
    fn close(&mut self) {
        self.app.document_view.error_notice = None;
        let task = self.app.close_project_by_id(self.project, true);
        (TaskDriver::new().settle(&mut self.app, task)).expect("the close settled");
    }

    fn is_open(&self) -> bool {
        (self.app.document_state)
            .project_by_id(self.project)
            .is_some()
    }
}

/// A line that is no outline: a change every board takes.
fn draw_line(app: &mut Signex, board: &Path) {
    let tool = FootprintEditorMsg::SketchSetTool(SketchTool::Line);
    sketch_edit(app, board, tool);
    for x_mm in [15.0, 25.0] {
        let click = FootprintEditorMsg::SketchToolClick {
            x_mm,
            y_mm: 10.0,
            snap_id: None,
        };
        sketch_edit(app, board, click);
    }
    sketch_edit(app, board, FootprintEditorMsg::ToolEscape);
}

#[test]
fn a_sketch_is_applied_before_its_board_closes_with_the_project() {
    for held_by in [HeldBy::Name, HeldBy::Tab] {
        let mut closing = opened(held_by);
        let board = closing.board.clone();
        draw_line(&mut closing.app, &board);
        assert_eq!(closing.app.board_sketch_owed().as_ref(), Some(&board));

        closing.close();

        assert!(!closing.is_open(), "{held_by:?}: the project closed");
        let docs = &closing.app.document_state;
        let held = docs.pcb_board(&board).expect("the board stays open");
        assert!(held.sketch.is_some(), "{held_by:?}: it has the sketch");
        assert!(docs.is_document_dirty(&board), "{held_by:?}: unsaved");
        assert!(closing.app.has_tab_for(&board), "{held_by:?}");
        assert!(closing.app.board_sketch_owed().is_none(), "{held_by:?}");
    }
}

#[test]
fn a_refused_sketch_holds_the_close_of_the_project_its_board_closes_with() {
    for held_by in [HeldBy::Name, HeldBy::Tab] {
        let mut closing = opened(held_by);
        open_outline(&mut closing.app);

        closing.close();

        assert!(closing.is_open(), "{held_by:?}");
        let owed = closing.app.board_sketch_owed();
        assert_eq!(owed.as_ref(), Some(&closing.board), "{held_by:?}");
        assert!(closing.app.has_tab_for(&closing.board), "{held_by:?}");
        assert!(closing.app.document_view.error_notice.is_some(), "why");
    }
}

/// Close Project drops no board of a tab that is not its own, so an open
/// sketch there neither holds the close nor ends.
#[test]
fn a_board_that_stays_open_keeps_its_sketch_and_holds_no_close() {
    let mut closing = opened(HeldBy::Folder);
    open_outline(&mut closing.app);

    closing.close();

    assert!(!closing.is_open(), "the project closed");
    assert!(closing.app.has_tab_for(&closing.board));
    let owed = closing.app.board_sketch_owed();
    assert_eq!(owed.as_ref(), Some(&closing.board));
}
