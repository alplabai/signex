//! What a command typed in a window acts on, for every kind of window.

use std::path::PathBuf;

use signex_library::RowId;

use super::{AskingWindow, NotInWindow, WindowClose, WindowCommand, WindowRun};
use crate::app::state::DocumentState;
use crate::app::{ComponentEditorTab, Signex, TabInfo, TabKind};

/// The places of the tabs of [`scene`].
const SHEET_TAB: usize = 0;
const PREVIEW_TAB: usize = 1;
const NO_TAB: usize = 2;

/// A sheet's tab and a Component Preview's.
fn scene() -> DocumentState {
    let (app, _task) = Signex::new();
    let mut docs = app.document_state;
    let preview = TabKind::ComponentEditor(ComponentEditorTab {
        library_path: "parts.snxlib".into(),
        table: "Resistors".to_string(),
        row_id: RowId::new(),
    });
    docs.tabs = [TabKind::Schematic, preview]
        .map(|kind| TabInfo {
            title: String::new(),
            path: PathBuf::new(),
            project_id: None,
            kind,
        })
        .into();
    docs
}

#[test]
fn a_close_acts_on_the_window_it_comes_from() {
    for (window, closes) in [
        (AskingWindow::Main, WindowClose::MainTab),
        (AskingWindow::Tool, WindowClose::Nothing),
        (AskingWindow::Document(Some(1)), WindowClose::Tab(1)),
        (AskingWindow::Document(None), WindowClose::DocumentGone),
        (AskingWindow::Preview(Some(1)), WindowClose::Tab(1)),
        (AskingWindow::Preview(None), WindowClose::Window),
    ] {
        assert_eq!(window.plan_close(), closes, "{window:?}");
    }
}

#[test]
fn save_save_as_and_print_act_on_the_windows_own_document() {
    let docs = scene();
    for (window, runs) in [
        (AskingWindow::Main, WindowRun::MainDocument),
        (AskingWindow::Tool, WindowRun::MainDocument),
        (
            AskingWindow::Document(Some(SHEET_TAB)),
            WindowRun::OwnDocument,
        ),
        (AskingWindow::Document(None), WindowRun::DocumentGone),
        (
            AskingWindow::Document(Some(NO_TAB)),
            WindowRun::Refused(NotInWindow::NoTab),
        ),
        (
            AskingWindow::Preview(Some(PREVIEW_TAB)),
            WindowRun::Refused(NotInWindow::NoFile),
        ),
        (AskingWindow::Preview(None), WindowRun::DocumentGone),
    ] {
        let run = docs.plan_window_command(WindowCommand::UsesFile, window);
        assert_eq!(run, runs, "{window:?}");
    }
}

/// A window whose document is gone says that, not that it holds one
/// document; a preview says it holds one document, not that it has no file.
#[test]
fn a_document_window_has_no_tab_to_step_to() {
    let docs = scene();
    let one_document = WindowRun::Refused(NotInWindow::OneDocument);
    for (window, runs) in [
        (AskingWindow::Main, WindowRun::MainDocument),
        (AskingWindow::Tool, WindowRun::MainDocument),
        (AskingWindow::Document(Some(SHEET_TAB)), one_document),
        (AskingWindow::Document(None), WindowRun::DocumentGone),
        (AskingWindow::Document(Some(NO_TAB)), one_document),
        (AskingWindow::Preview(Some(PREVIEW_TAB)), one_document),
        (AskingWindow::Preview(None), WindowRun::DocumentGone),
    ] {
        let run = docs.plan_window_command(WindowCommand::StepsTabs, window);
        assert_eq!(run, runs, "{window:?}");
    }
}

#[test]
fn five_commands_besides_close_follow_their_window() {
    for id in ["save_document", "save_document_as", "print"] {
        assert_eq!(WindowCommand::of(id), Some(WindowCommand::UsesFile), "{id}");
    }
    for id in ["next_document_tab", "previous_document_tab"] {
        assert_eq!(
            WindowCommand::of(id),
            Some(WindowCommand::StepsTabs),
            "{id}"
        );
    }
    for id in ["close_active_document", "undo", "save_all"] {
        assert_eq!(WindowCommand::of(id), None, "{id}");
    }
}
