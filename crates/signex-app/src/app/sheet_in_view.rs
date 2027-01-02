//! Which sheet is in view: the one place the shell asks (#2326). Which sheet a
//! window shows is the shell's to know (ADR-0006, H7); it hands the answer to
//! the core as an argument.

use std::path::Path;

use super::Signex;
use super::state::LoadedProject;

impl Signex {
    /// The sheet of the window that acts: the main window's, or that of an
    /// undocked one while it handles an event (`run_in_window`; for an
    /// undocked board window the path is its board's, #494). `None` with no
    /// schematic in view. A path does not say that a schematic is open there:
    /// a caller that needs one asks for its engine. An agent's edit target is
    /// not in view (`DocumentState::edit_path`).
    pub(crate) fn sheet_in_view(&self) -> Option<&Path> {
        in_view(self)
    }
}

/// Kept in the core until the last read of it has moved here.
fn in_view(app: &Signex) -> Option<&Path> {
    app.document_state.active_path.as_deref()
}

/// The open project that owns [`Signex::sheet_in_view`]; `None` for a sheet of
/// no project. With no schematic in view (a board or an editor tab, or nothing
/// open) the project last active. An action asks once and hands the answer on.
/// `Signex::project_in_view` is another question: it counts a board in view.
pub(crate) fn project_of_sheet_in_view(app: &Signex) -> Option<&LoadedProject> {
    app.document_state.active_document_project()
}

/// The project last active, whatever is in view: it stays when a document of
/// no project comes to the front. `None` when none was, or it is closed. Not
/// about a window: an undocked one has the same (`run_in_window`).
pub(crate) fn last_active_project(app: &Signex) -> Option<&LoadedProject> {
    app.document_state.active_loaded_project()
}

/// The open schematic at [`Signex::sheet_in_view`]; `None` when the path in
/// view holds none (a board window, or nothing open).
pub(crate) fn engine_in_view(app: &Signex) -> Option<&signex_engine::Engine> {
    app.document_state.engines.get(app.sheet_in_view()?)
}

/// Which opened sheet [`engine_in_view`] is (`Engine::instance_id`), for an
/// answer that comes later: a rename keeps it, a reload or a reopen gives
/// another.
pub(crate) fn opened_sheet_in_view(app: &Signex) -> Option<u64> {
    engine_in_view(app).map(signex_engine::Engine::instance_id)
}

#[cfg(test)]
mod tests {
    use iced::Task;
    use iced::window::Id;

    use crate::app::command::queries::tests::{app_with, path};
    use crate::app::state::WindowKind;
    use crate::canvas::CanvasSlot;

    #[test]
    fn the_sheet_in_view_is_that_of_the_window_that_acts() {
        let mut app = app_with(&[("b.snxsch", 101), ("a.snxsch", 100)]);
        let (a, b) = (path("a.snxsch"), path("b.snxsch"));
        app.ui_state.main_window_id = Some(Id::unique());
        let window = Id::unique();
        let shown = WindowKind::UndockedTab {
            path: b.clone(),
            title: "b".to_string(),
        };
        app.ui_state.windows.insert(window, shown);
        let canvases = &mut app.interaction_state.canvases;
        canvases.insert(window, CanvasSlot::default());
        assert_eq!(app.sheet_in_view(), Some(a.as_path()));

        let mut seen = None;
        let _task = app.run_in_window(window, false, |app| {
            seen = app.sheet_in_view().map(std::path::Path::to_path_buf);
            Task::none()
        });

        assert_eq!(seen, Some(b.clone()), "the window's while it acts");
        assert_eq!(app.sheet_in_view(), Some(a.as_path()), "main's after it");
        app.on_edit_target(&b, |app| {
            assert_eq!(app.sheet_in_view(), Some(a.as_path()), "no edit target");
        });
    }
}
