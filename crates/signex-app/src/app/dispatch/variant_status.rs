//! The status bar's Variant segment and its popover (#3152, mockup row 59
//! a). A pick switches the active variant through the Variant Manager's own
//! Active variant message, so it is the same General step and every open
//! sheet and the board follow it as they follow that select.

use iced::Task;

use super::super::*;
use crate::status_bar::{VariantEvent, VariantPopover};

impl Signex {
    /// An event of the Variant segment or of its popover.
    pub(super) fn variant_status_event(&mut self, event: VariantEvent) -> Task<Message> {
        variant_status_event(self, event)
    }

    /// Open the Variant popover over `window`, above its Variant segment
    /// (#3374), or close it when it is open there. One status-bar popup at a
    /// time. Opening it starts the Variant Manager's parts read when none
    /// holds, for the fitted counts its rows show once the read lands.
    fn toggle_variant_popover(&mut self, window: iced::window::Id) -> Task<Message> {
        toggle_variant_popover(self, window)
    }

    /// While the Variant popover is open, start its project's parts read
    /// when the last one no longer holds (after a sheet edit), so its
    /// counts come back once the new read lands. `finish_update` calls it.
    pub(crate) fn read_variant_parts_for_popover(&mut self) -> Task<Message> {
        read_variant_parts_for_popover(self)
    }

    /// The project of the window the open popover belongs to.
    fn variant_popover_project(&self) -> Option<ProjectId> {
        variant_popover_project(self)
    }

    /// Compare variants…: the project's Variant Manager opens on the
    /// comparison of Base and the active variant (with Base active, the
    /// first variant, as its own Compare variants… does).
    fn compare_active_variant(&mut self, project_id: ProjectId) -> Task<Message> {
        compare_active_variant(self, project_id)
    }
}

fn variant_status_event(app: &mut Signex, event: VariantEvent) -> Task<Message> {
    match event {
        VariantEvent::SegmentClicked { window } => match window.or(app.ui_state.main_window_id) {
            Some(window) => app.toggle_variant_popover(window),
            None => Task::none(),
        },
        VariantEvent::Picked(name) => {
            let Some(project_id) = app.variant_popover_project() else {
                app.ui_state.variant_popover = None;
                return Task::none();
            };
            app.ui_state.variant_popover = None;
            app.update(Message::Project(ProjectMsg::Tab(
                ProjectTabMsg::ActiveVariantPicked { project_id, name },
            )))
        }
        VariantEvent::CompareRequested => {
            let Some(project_id) = app.variant_popover_project() else {
                app.ui_state.variant_popover = None;
                return Task::none();
            };
            app.ui_state.variant_popover = None;
            app.compare_active_variant(project_id)
        }
        VariantEvent::ManageRequested => {
            let Some(project_id) = app.variant_popover_project() else {
                app.ui_state.variant_popover = None;
                return Task::none();
            };
            app.ui_state.variant_popover = None;
            app.open_variant_manager_of(project_id, false)
        }
        VariantEvent::Dismissed => {
            app.ui_state.variant_popover = None;
            Task::none()
        }
    }
}

fn toggle_variant_popover(app: &mut Signex, window: iced::window::Id) -> Task<Message> {
    let open_here = app
        .ui_state
        .variant_popover
        .as_deref()
        .is_some_and(|popover| popover.window == window);
    let project_id = app.window_variant_project(window).map(|project| project.id);
    let Some(project_id) = project_id.filter(|_| !open_here) else {
        app.ui_state.variant_popover = None;
        return Task::none();
    };
    app.ui_state.variant_popover = Some(Box::new(VariantPopover::new(window)));
    app.ui_state.grid_snap_popover = None;
    app.ui_state.board_status.popover = None;
    app.ui_state.panel_list_open = false;
    app.read_variant_parts_unless_current(project_id)
}

fn read_variant_parts_for_popover(app: &mut Signex) -> Task<Message> {
    match app.variant_popover_project() {
        Some(project_id) => app.read_variant_parts_unless_current(project_id),
        None => Task::none(),
    }
}

fn variant_popover_project(app: &Signex) -> Option<ProjectId> {
    let window = app.ui_state.variant_popover.as_deref()?.window;
    app.window_variant_project(window).map(|project| project.id)
}

fn compare_active_variant(app: &mut Signex, project_id: ProjectId) -> Task<Message> {
    let active = app
        .document_state
        .project_by_id(project_id)
        .and_then(|project| project.data.active_variant.clone())
        .filter(|name| !signex_types::project::is_base_variant(name));
    let opened = app.open_variant_manager_of(project_id, false);
    let tab = |msg| Message::Project(ProjectMsg::Tab(msg));
    let selected = app.update(tab(ProjectTabMsg::VariantSelected {
        project_id,
        name: active,
    }));
    let compared = app.update(tab(ProjectTabMsg::VariantManager {
        project_id,
        msg: crate::app::project_tab::VariantManagerMsg::CompareOpened,
    }));
    Task::batch([opened, selected, compared])
}
